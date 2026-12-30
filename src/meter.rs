use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, LazyLock};
use ureq::{ReadWrite, TlsConnector};

static USED: AtomicU64 = AtomicU64::new(0);
static CONNECTOR: LazyLock<Arc<Metered>> = LazyLock::new(|| Arc::new(Metered::trusting(webpki_roots::TLS_SERVER_ROOTS.iter().cloned())));

pub fn used() -> u64 {
    USED.load(Relaxed)
}

pub fn collect() -> u64 {
    USED.swap(0, Relaxed)
}

pub fn agent() -> ureq::AgentBuilder {
    ureq::AgentBuilder::new().tls_connector(CONNECTOR.clone())
}

struct Metered {
    config: Arc<rustls::ClientConfig>,
    total: &'static AtomicU64,
}

impl Metered {
    fn trusting(roots: impl Iterator<Item = rustls::pki_types::TrustAnchor<'static>>) -> Self {
        let config = rustls::ClientConfig::builder_with_provider(rustls::crypto::ring::default_provider().into())
            .with_protocol_versions(&[&rustls::version::TLS12, &rustls::version::TLS13])
            .expect("ring supports both TLS versions")
            .with_root_certificates(rustls::RootCertStore { roots: roots.collect() })
            .with_no_client_auth();
        Self {
            config: Arc::new(config),
            total: &USED,
        }
    }
}

impl TlsConnector for Metered {
    fn connect(&self, host: &str, inner: Box<dyn ReadWrite>) -> Result<Box<dyn ReadWrite>, ureq::Error> {
        let total = self.total;
        self.config.connect(host, Box::new(Wire { inner, total }))
    }
}

#[derive(Debug)]
struct Wire {
    inner: Box<dyn ReadWrite>,
    total: &'static AtomicU64,
}

impl Wire {
    fn count(&self, moved: usize) -> usize {
        self.total.fetch_add(moved as u64, Relaxed);
        moved
    }
}

impl Read for Wire {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(into).map(|moved| self.count(moved))
    }
}

impl Write for Wire {
    fn write(&mut self, from: &[u8]) -> std::io::Result<usize> {
        self.inner.write(from).map(|moved| self.count(moved))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

impl ReadWrite for Wire {
    fn socket(&self) -> Option<&TcpStream> {
        self.inner.socket()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn everything_that_crosses_the_connection_is_counted_once_both_ways() {
        static TOTAL: AtomicU64 = AtomicU64::new(0);
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let answering = std::thread::spawn(move || {
            let (mut socket, _) = server.accept().unwrap();
            let mut asked = [0; 300];
            socket.read_exact(&mut asked).unwrap();
            socket.write_all(&[7; 5000]).unwrap();
        });
        let mut wire = Wire {
            inner: Box::new(TcpStream::connect(address).unwrap()),
            total: &TOTAL,
        };
        wire.write_all(&[1; 300]).unwrap();
        let mut answer = Vec::new();
        wire.read_to_end(&mut answer).unwrap();
        answering.join().unwrap();
        assert_eq!((answer.len(), TOTAL.load(Relaxed)), (5000, 5300));
        assert!(wire.socket().is_some());
    }
}
