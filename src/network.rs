#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub name: String,
    pub metered: Option<bool>,
}

impl Network {
    pub fn marked(&self, hotspots: &[String]) -> bool {
        !self.name.is_empty() && hotspots.contains(&self.name)
    }

    pub fn hotspot(&self, hotspots: &[String]) -> Option<bool> {
        if self.marked(hotspots) { Some(true) } else { self.metered }
    }
}

#[cfg(windows)]
pub fn watch(tell: impl Fn(Option<Network>) + Send + 'static) {
    use std::sync::{Arc, Mutex, PoisonError};
    use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};

    std::thread::spawn(move || {
        let tell = Arc::new(Mutex::new(tell));
        let report = move || tell.lock().unwrap_or_else(PoisonError::into_inner)(current());
        let changed = report.clone();
        let handler = NetworkStatusChangedEventHandler::new(move |_| {
            changed();
            Ok(())
        });
        let _ = NetworkInformation::NetworkStatusChanged(&handler);
        report();
    });
}

#[cfg(not(windows))]
pub fn watch(_: impl Fn(Option<Network>) + Send + 'static) {}

#[cfg(windows)]
fn current() -> Option<Network> {
    use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};

    let profile = NetworkInformation::GetInternetConnectionProfile().ok()?;
    let metered = profile.GetConnectionCost().and_then(|cost| {
        Ok(match cost.NetworkCostType()? {
            NetworkCostType::Unrestricted => Some(cost.Roaming()?),
            NetworkCostType::Fixed | NetworkCostType::Variable => Some(true),
            _ => None,
        })
    });
    Some(Network {
        name: profile.ProfileName().map(|name| name.to_string()).unwrap_or_default(),
        metered: metered.ok().flatten(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_you_marked_is_a_hotspot_whatever_windows_says() {
        let marked = ["My iPhone".to_owned(), String::new()];
        let network = |name: &str, metered| Network {
            name: name.to_owned(),
            metered,
        };
        assert_eq!(network("My iPhone", Some(false)).hotspot(&marked), Some(true));
        assert_eq!(network("My iPhone", None).hotspot(&marked), Some(true));
        assert_eq!(network("Home", Some(false)).hotspot(&marked), Some(false));
        assert_eq!(network("Phone", Some(true)).hotspot(&marked), Some(true));
        assert_eq!(network("", None).hotspot(&marked), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_names_the_network_it_is_on() {
        let (sender, told) = std::sync::mpsc::channel();
        watch(move |network| {
            let _ = sender.send(network);
        });
        let network = told.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
        println!("{network:?}");
        assert!(network.is_none_or(|network| !network.name.is_empty()));
    }
}
