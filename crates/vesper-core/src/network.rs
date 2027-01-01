//! The connections of the computer, without the list of the Wi-Fi networks.

use std::net::{IpAddr, Ipv4Addr};

/// A card with a cable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cable {
    /// How the system calls it, as `enp3s0`.
    pub card: String,
    pub connected: bool,
    pub address: Option<String>,
}

/// The connection in use, and how it is set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Current {
    pub id: String,
    pub name: String,
    pub card: String,
    /// The computer enters by itself.
    pub automatic: bool,
    /// The programs are told to use it little.
    pub metered: bool,
    /// The address of now, with the bits of its network: `192.168.1.34/24`.
    pub address: String,
    pub gateway: String,
    pub servers: Vec<String>,
    /// The user wrote the address, and not the network.
    pub fixed: bool,
    /// The user wrote the servers of names.
    pub own_servers: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vpn {
    pub id: String,
    pub name: String,
    pub on: bool,
    /// On its way.
    pub busy: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Network {
    pub cables: Vec<Cable>,
    pub current: Option<Current>,
    pub vpns: Vec<Vpn>,
    /// Why the last change was not possible, as the system says it.
    pub problem: Option<String>,
}

/// An address that the user writes, with the bits of its network: `192.168.1.34/24`.
pub fn is_address(text: &str) -> bool {
    let Some((address, bits)) = text.split_once('/') else {
        return false;
    };
    let bits = bits
        .parse::<u8>()
        .is_ok_and(|bits| (1..=32).contains(&bits));
    bits && is_gateway(address)
}

pub fn is_gateway(text: &str) -> bool {
    text.parse::<Ipv4Addr>().is_ok()
}

/// The servers of names that the user writes, with commas or spaces. `None` when one is not an address.
pub fn servers(text: &str) -> Option<Vec<IpAddr>> {
    let words = text.split([',', ' ']).filter(|word| !word.is_empty());
    words.map(|word| word.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn an_address_has_its_network() {
        assert!(is_address("192.168.1.34/24"));
        for text in [
            "192.168.1.34",
            "192.168.1/24",
            "1.2.3.4/0",
            "1.2.3.4/33",
            "-a/24",
            "",
        ] {
            assert!(!is_address(text), "{text}");
        }
        assert!(is_gateway("192.168.1.1") && !is_gateway("fe80::1"));
    }

    #[test]
    fn the_servers_are_split() {
        let text = |found: Option<Vec<IpAddr>>| {
            found.map(|all| all.iter().map(IpAddr::to_string).collect::<Vec<_>>())
        };
        let two = vec!["1.1.1.1".to_string(), "2606:4700::1111".to_string()];
        assert_eq!(text(servers("1.1.1.1, 2606:4700::1111")), Some(two));
        assert_eq!(text(servers("")), Some(Vec::new()));
        assert_eq!(text(servers("1.1.1.1 one")), None);
    }
}
