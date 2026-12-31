//! The Wi-Fi networks around.

/// How well a network is received.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Signal {
    Lowest,
    Low,
    Good,
    Full,
}

impl Signal {
    /// From 0 to 100.
    pub fn of(strength: u8) -> Self {
        match strength {
            0..=29 => Signal::Lowest,
            30..=49 => Signal::Low,
            50..=69 => Signal::Good,
            _ => Signal::Full,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    Ghz2,
    Ghz5,
    Ghz6,
}

impl Band {
    pub fn of(megahertz: u32) -> Self {
        match megahertz {
            0..=2999 => Band::Ghz2,
            3000..=5924 => Band::Ghz5,
            _ => Band::Ghz6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    None,
    Connecting,
    Connected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// Any bytes, not always text.
    pub ssid: Vec<u8>,
    pub signal: Signal,
    pub band: Band,
    /// Whether it asks for a password.
    pub secured: bool,
    pub link: Link,
}

impl Network {
    pub fn name(&self) -> String {
        String::from_utf8_lossy(&self.ssid).into_owned()
    }
}

/// The password of a network is needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub ssid: Vec<u8>,
    /// The one that was given is not right.
    pub again: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wifi {
    /// Whether the computer has it.
    pub present: bool,
    pub enabled: bool,
    /// A switch of the computer turned it off, and only that switch turns it on.
    pub blocked: bool,
    /// See [`sorted`].
    pub networks: Vec<Network>,
    pub asks: Option<Ask>,
}

impl Wifi {
    /// The network in use, or on its way.
    pub fn current(&self) -> Option<&Network> {
        self.networks
            .first()
            .filter(|first| first.link != Link::None)
    }
}

/// One for each name, with its best access point: the one in use first and then the best received.
pub fn sorted(mut points: Vec<Network>) -> Vec<Network> {
    let used = |network: &Network| network.link == Link::None;
    points.sort_by(|a, b| {
        (
            used(a),
            std::cmp::Reverse(a.signal),
            a.name().to_lowercase(),
            &a.ssid,
        )
            .cmp(&(
                used(b),
                std::cmp::Reverse(b.signal),
                b.name().to_lowercase(),
                &b.ssid,
            ))
    });
    let mut networks: Vec<Network> = Vec::new();
    for point in points {
        // A hidden network has no name.
        if !point.ssid.is_empty() && !networks.iter().any(|known| known.ssid == point.ssid) {
            networks.push(point);
        }
    }
    networks
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn point(name: &str, strength: u8, link: Link) -> Network {
        Network {
            ssid: name.as_bytes().to_vec(),
            signal: Signal::of(strength),
            band: Band::Ghz5,
            secured: true,
            link,
        }
    }

    #[test]
    fn each_network_is_there_once() {
        let networks = sorted(vec![
            point("office", 90, Link::None),
            point("home", 20, Link::Connected),
            point("", 100, Link::None),
            point("Bar", 88, Link::None),
            point("home", 95, Link::None),
        ]);
        let names: Vec<String> = networks.iter().map(Network::name).collect();
        assert_eq!(names, ["home", "Bar", "office"]);
        assert_eq!(networks[0].signal, Signal::Lowest);
    }

    #[test]
    fn only_a_link_makes_a_network_the_current_one() {
        let wifi = |link| Wifi {
            networks: vec![point("home", 80, link)],
            ..Wifi::default()
        };
        assert!(wifi(Link::None).current().is_none());
        assert!(wifi(Link::Connecting).current().is_some());
        assert!(Wifi::default().current().is_none());
    }

    #[test]
    fn the_band_follows_the_frequency() {
        assert_eq!(Band::of(2437), Band::Ghz2);
        assert_eq!(Band::of(5180), Band::Ghz5);
        assert_eq!(Band::of(5955), Band::Ghz6);
    }
}
