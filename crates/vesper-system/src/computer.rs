//! What this computer is, for the page that says it.

use std::fs;

use vesper_core::night::{self, Where};

use crate::bus::{Bus, Object, get};

/// The answer of a change that the administrator has to accept.
pub type Answer = zbus::Result<()>;

const HOST: Object = Object {
    service: "org.freedesktop.hostname1",
    path: "/org/freedesktop/hostname1",
    interface: "org.freedesktop.hostname1",
};

/// What is not known is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Computer {
    pub name: String,
    pub system: String,
    pub kernel: String,
    pub processor: String,
    /// In bytes.
    pub memory: u64,
    /// The size of the disk of the system and what is free, in bytes.
    pub disk: Option<(u64, u64)>,
}

/// It reads files.
pub fn read() -> Computer {
    let text = |file: &str| fs::read_to_string(file).unwrap_or_default();
    let line = |file: &str| text(file).trim().to_string();
    let disk = rustix::fs::statvfs("/").ok();
    Computer {
        name: line("/proc/sys/kernel/hostname"),
        system: field(&text("/etc/os-release"), "PRETTY_NAME", '='),
        kernel: line("/proc/sys/kernel/osrelease"),
        processor: field(&text("/proc/cpuinfo"), "model name", ':'),
        memory: memory(&text("/proc/meminfo")),
        disk: disk.map(|disk| (disk.f_blocks * disk.f_frsize, disk.f_bavail * disk.f_frsize)),
    }
}

/// The value after the first line with that name.
fn field(text: &str, name: &str, sign: char) -> String {
    let mut lines = text.lines().filter_map(|line| line.split_once(sign));
    let found = lines.find(|(key, _)| key.trim() == name);
    let value = found.map_or("", |(_, value)| value);
    value.trim().trim_matches('"').to_string()
}

fn memory(text: &str) -> u64 {
    let value = field(text, "MemTotal", ':');
    let kilobytes = value.trim_end_matches("kB").trim().parse::<u64>();
    kilobytes.unwrap_or_default() * 1024
}

/// Gives it another name. The administrator has to say yes.
pub async fn rename(name: &str) -> Answer {
    let bus = Bus::system().await?;
    let known = bus.properties(HOST).await;
    bus.call(HOST, "SetStaticHostname", &(name, true)).await?;
    // The one that people read, when it has one, would still be the old one.
    if get::<String>(&known, "PrettyHostname").is_some_and(|pretty| !pretty.is_empty()) {
        bus.call(HOST, "SetPrettyHostname", &(name, true)).await?;
    }
    Ok(())
}

/// Whether the network accepts it: letters, numbers and lines, and neither a line at its ends.
pub fn is_name(name: &str) -> bool {
    let plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
    (1..=63).contains(&name.len())
        && name.chars().all(plain)
        && !name.starts_with('-')
        && !name.ends_with('-')
}

const TIME: Object = Object {
    service: "org.freedesktop.timedate1",
    path: "/org/freedesktop/timedate1",
    interface: "org.freedesktop.timedate1",
};

/// How the computer knows the time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Time {
    /// From the network. `None` when the computer cannot.
    pub automatic: Option<bool>,
    /// As `Europe/Madrid`.
    pub zone: String,
}

/// `None` without the service.
pub async fn time() -> Option<Time> {
    let known = Bus::system().await.ok()?.properties(TIME).await;
    let can = get::<bool>(&known, "CanNTP").unwrap_or_default();
    Some(Time {
        automatic: get::<bool>(&known, "NTP").filter(|_| can),
        zone: get::<String>(&known, "Timezone")?,
    })
}

/// The administrator has to say yes, as with the zone.
pub async fn set_automatic(on: bool) -> Answer {
    let bus = Bus::system().await?;
    bus.call(TIME, "SetNTP", &(on, true)).await.map(drop)
}

pub async fn set_zone(zone: &str) -> Answer {
    let bus = Bus::system().await?;
    bus.call(TIME, "SetTimezone", &(zone, true)).await.map(drop)
}

/// Where the computer is, as its time zone says. Nobody asks the network for it.
pub fn place() -> Where {
    let known = || {
        let link = fs::read_link("/etc/localtime").ok()?;
        let zone = link.to_str()?.split_once("zoneinfo/")?.1.to_string();
        let lists = ["zone1970.tab", "zone.tab"].into_iter();
        lists.into_iter().find_map(|list| {
            let list = fs::read_to_string(format!("/usr/share/zoneinfo/{list}")).ok()?;
            night::of_zone(&list, &zone)
        })
    };
    known().unwrap_or_else(|| {
        // Only its hour is known, and there is a noon at every one.
        let east = f64::from(chrono::Local::now().offset().local_minus_utc()) / 240.0;
        (0.0, east)
    })
}

/// Every zone, by its name. It reads a file.
pub fn zones() -> Vec<String> {
    let list = fs::read_to_string("/usr/share/zoneinfo/tzdata.zi");
    let list = list.or_else(|_| fs::read_to_string("/usr/share/zoneinfo/zone1970.tab"));
    zones_in(&list.unwrap_or_default())
}

/// The ones with a place. Each file writes them in its own way: `Z Europe/Madrid ...` and `L Europe/Madrid Arctic/X`,
/// or with the name in the third column.
fn zones_in(list: &str) -> Vec<String> {
    const PLACES: [&str; 10] = [
        "Africa",
        "America",
        "Antarctica",
        "Arctic",
        "Asia",
        "Atlantic",
        "Australia",
        "Europe",
        "Indian",
        "Pacific",
    ];
    let words = list
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            match words.next()? {
                "Z" => words.next(),
                _ => words.nth(1),
            }
        });
    let mut zones: Vec<String> = words
        .filter(|zone| {
            let place = zone.split_once('/').map(|(place, _)| place);
            place.is_some_and(|place| PLACES.contains(&place))
        })
        .map(str::to_string)
        .chain(["UTC".to_string()])
        .collect();
    zones.sort();
    zones.dedup();
    zones
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_files_of_the_system_are_read() {
        let release = "NAME=\"CachyOS Linux\"\nPRETTY_NAME=\"CachyOS\"\n";
        assert_eq!(field(release, "PRETTY_NAME", '='), "CachyOS");
        let processor = "processor\t: 0\nmodel name\t: AMD Ryzen 7: 8840U\n";
        assert_eq!(field(processor, "model name", ':'), "AMD Ryzen 7: 8840U");
        assert_eq!(field("", "a", ':'), "");
        assert_eq!(
            memory("MemTotal:       2048 kB\nMemFree: 1 kB\n"),
            2_097_152
        );
    }

    #[test]
    fn the_zones_are_read_from_both_files() {
        let compact = "# version 2026a\nR A 1 2\nZ Europe/Madrid 0 - LMT\n1 x\nL Europe/Berlin Arctic/Longyearbyen\nL Etc/UTC UTC\n";
        assert_eq!(
            zones_in(compact),
            ["Arctic/Longyearbyen", "Europe/Madrid", "UTC"]
        );
        let columns = "#codes\tcoordinates\tTZ\nES\t+4024\tEurope/Madrid\tSpain\n";
        assert_eq!(zones_in(columns), ["Europe/Madrid", "UTC"]);
    }

    #[test]
    fn a_name_is_one_that_the_network_accepts() {
        for name in ["vesper", "my-pc", "A1"] {
            assert!(is_name(name), "{name}");
        }
        for name in ["", "-a", "a-", "a b", "ñ", "a.b", &"a".repeat(64)] {
            assert!(!is_name(name), "{name}");
        }
    }
}
