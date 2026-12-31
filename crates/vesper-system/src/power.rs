//! The battery, from `/sys/class/power_supply`.

use std::fs;
use std::path::Path;

use vesper_core::battery::Battery;

const SUPPLIES: &str = "/sys/class/power_supply";

/// The battery of this computer, `None` when it has none.
pub fn battery() -> Option<Battery> {
    battery_in(Path::new(SUPPLIES))
}

/// With several batteries, the charge is the average of them.
fn battery_in(supplies: &Path) -> Option<Battery> {
    let mut charges: Vec<u32> = Vec::new();
    let mut discharging = false;
    for supply in fs::read_dir(supplies).ok()?.flatten() {
        let read = |name: &str| {
            let text = fs::read_to_string(supply.path().join(name)).ok()?;
            Some(text.trim().to_string())
        };
        // A mouse or a headset has a battery too, and its scope is the device.
        if read("type").as_deref() != Some("Battery") || read("scope").as_deref() == Some("Device")
        {
            continue;
        }
        let Some(charge) = read("capacity").and_then(|text| text.parse::<u32>().ok()) else {
            continue;
        };
        charges.push(charge.min(100));
        discharging |= read("status").as_deref() == Some("Discharging");
    }
    let count = u32::try_from(charges.len())
        .ok()
        .filter(|count| *count > 0)?;
    Some(Battery {
        percent: u8::try_from(charges.iter().sum::<u32>() / count).unwrap_or(100),
        plugged: !discharging,
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn supply(folder: &Path, name: &str, files: &[(&str, &str)]) {
        let folder = folder.join(name);
        fs::create_dir(&folder).expect("a folder");
        for (name, text) in files {
            fs::write(folder.join(name), format!("{text}\n")).expect("a file");
        }
    }

    fn battery(folder: &Path, name: &str, capacity: &str, status: &str) {
        let files = [
            ("type", "Battery"),
            ("capacity", capacity),
            ("status", status),
        ];
        supply(folder, name, &files);
    }

    #[test]
    fn a_desktop_has_no_battery() {
        let folder = tempfile::tempdir().expect("a folder");
        supply(folder.path(), "AC", &[("type", "Mains"), ("online", "1")]);
        assert_eq!(battery_in(folder.path()), None);
        assert_eq!(battery_in(&folder.path().join("missing")), None);
    }

    #[test]
    fn the_battery_of_a_mouse_does_not_count() {
        let folder = tempfile::tempdir().expect("a folder");
        battery(folder.path(), "mouse", "5", "Discharging");
        fs::write(folder.path().join("mouse/scope"), "Device\n").expect("a file");
        assert_eq!(battery_in(folder.path()), None);
        battery(folder.path(), "BAT0", "82", "Not charging");
        let expected = Battery {
            percent: 82,
            plugged: true,
        };
        assert_eq!(battery_in(folder.path()), Some(expected));
    }

    #[test]
    fn two_batteries_are_one() {
        let folder = tempfile::tempdir().expect("a folder");
        battery(folder.path(), "BAT0", "100", "Unknown");
        battery(folder.path(), "BAT1", "50", "Discharging");
        let expected = Battery {
            percent: 75,
            plugged: false,
        };
        assert_eq!(battery_in(folder.path()), Some(expected));
    }
}
