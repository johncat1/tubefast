use std::cell::Cell;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, LazyLock};
use ureq::{ReadWrite, TlsConnector};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Pages,
    Songs,
    Covers,
    Lyrics,
    Updates,
}

pub const KINDS: usize = 5;

#[derive(Debug)]
pub struct Totals {
    used: [AtomicU64; KINDS],
    replayed: AtomicU64,
    shrunk: AtomicU64,
}

impl Totals {
    const fn new() -> Self {
        Self {
            used: [const { AtomicU64::new(0) }; KINDS],
            replayed: AtomicU64::new(0),
            shrunk: AtomicU64::new(0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub used: [u64; KINDS],
    pub replayed: u64,
    pub shrunk: u64,
}

thread_local! {
    static KIND: Cell<Kind> = const { Cell::new(Kind::Pages) };
}

static USED: Totals = Totals::new();
static CONNECTOR: LazyLock<Arc<Metered>> = LazyLock::new(|| Arc::new(Metered::trusting(webpki_roots::TLS_SERVER_ROOTS.iter().cloned())));

pub fn used() -> Tally {
    Tally {
        used: USED.used.each_ref().map(|used| used.load(Relaxed)),
        replayed: USED.replayed.load(Relaxed),
        shrunk: USED.shrunk.load(Relaxed),
    }
}

pub fn collect() -> Tally {
    Tally {
        used: USED.used.each_ref().map(|used| used.swap(0, Relaxed)),
        replayed: USED.replayed.swap(0, Relaxed),
        shrunk: USED.shrunk.swap(0, Relaxed),
    }
}

pub fn this_thread_loads(kind: Kind) {
    KIND.set(kind);
}

pub fn replayed(bytes: usize) {
    USED.replayed.fetch_add(bytes as u64, Relaxed);
}

pub fn shrunk(bytes: u64) {
    USED.shrunk.fetch_add(bytes, Relaxed);
}

pub fn agent() -> ureq::AgentBuilder {
    ureq::AgentBuilder::new().tls_connector(CONNECTOR.clone())
}

struct Metered {
    config: Arc<rustls::ClientConfig>,
    total: &'static Totals,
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
    total: &'static Totals,
}

impl Wire {
    fn count(&self, moved: usize) -> usize {
        self.total.used[KIND.get() as usize].fetch_add(moved as u64, Relaxed);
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
        static TOTAL: Totals = Totals::new();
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
        this_thread_loads(Kind::Lyrics);
        let mut answer = Vec::new();
        wire.read_to_end(&mut answer).unwrap();
        answering.join().unwrap();
        this_thread_loads(Kind::Pages);
        assert_eq!(answer.len(), 5000);
        assert_eq!(TOTAL.used.each_ref().map(|used| used.load(Relaxed)), [300, 0, 0, 5000, 0]);
        assert!(wire.socket().is_some());
    }
}
