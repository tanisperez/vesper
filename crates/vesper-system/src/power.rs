//! The battery, from UPower, and the energy modes, from power-profiles-daemon or whoever takes its place.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use futures_util::FutureExt as _;
use vesper_core::battery::{Battery, Mode, Power};
use zbus::Variant;

use crate::brightness;
use crate::bus::{self, Bus, Object, Properties, get};

/// All the batteries of the computer as one, without the ones of the mice.
const BATTERY: Object = Object {
    service: "org.freedesktop.UPower",
    path: "/org/freedesktop/UPower/devices/DisplayDevice",
    interface: "org.freedesktop.UPower.Device",
};
const MODES: Object = Object {
    service: "org.freedesktop.UPower.PowerProfiles",
    path: "/org/freedesktop/UPower/PowerProfiles",
    interface: "org.freedesktop.UPower.PowerProfiles",
};
const COMPUTER: Object = Object {
    service: "org.freedesktop.UPower",
    path: ROOT,
    interface: "org.freedesktop.UPower",
};
/// It has all of them.
const ROOT: &str = "/org/freedesktop/UPower";

/// What can be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Mode(Mode),
    /// The light of the screen, from 0 to 100.
    Brightness(u8),
    /// The light of the keys, from 0 to 100.
    KeyLight(u8),
    /// The battery stops charging there. The administrator has to say yes.
    Limit(u8),
}

/// Where the kernel has the batteries.
const BATTERIES: &str = "/sys/class/power_supply";
/// The percentage where one stops charging. Only some have it.
const LIMIT: &str = "charge_control_end_threshold";

/// Tells the state each time it changes and does what is asked, until one of both ends.
pub async fn run(requests: Receiver<Request>, states: Sender<Power>) {
    let bus = match Bus::system().await {
        Ok(bus) => bus,
        Err(error) => return log::warn!("no system bus for the battery: {error}"),
    };
    let own = bus.clone();
    let (nudge, nudges) = async_channel::unbounded();
    let follow = async move {
        let read = |bus: Bus| {
            async move {
                let battery = bus.properties(BATTERY).await;
                let computer = bus.properties(COMPUTER).await;
                Power {
                    limit: limit(Path::new(BATTERIES)),
                    lid: get(&computer, "LidIsPresent").unwrap_or_default(),
                    light: brightness::read().is_some(),
                    ..state(&battery, &bus.properties(MODES).await)
                }
            }
            .boxed()
        };
        if let Err(error) = own
            .follow(&[bus::changes(ROOT)], Some(nudges), &states, read)
            .await
        {
            log::warn!("the battery is not followed: {error}");
        }
        states.is_closed()
    };
    let answer = async move {
        let replaces = |new: &Request, old: &Request| {
            std::mem::discriminant(new) == std::mem::discriminant(old)
        };
        while let Some(next) = bus::next_requests(&requests, replaces).await {
            for request in next {
                let done = match request {
                    Request::Mode(mode) => {
                        let name = Variant::from(name(mode));
                        bus.set(MODES, "ActiveProfile", name).await
                    }
                    Request::Brightness(percent) => brightness::set(&bus, percent).await,
                    Request::KeyLight(percent) => brightness::set_keys(&bus, percent).await,
                    Request::Limit(percent) => {
                        let nudge = nudge.clone();
                        // The user may take their time with the password.
                        std::thread::spawn(move || {
                            if let Err(error) = set_limit(Path::new(BATTERIES), percent) {
                                log::warn!("the battery charges as before: {error}");
                            }
                            let _ = nudge.try_send(());
                        });
                        Ok(())
                    }
                };
                if let Err(error) = done {
                    log::warn!("could not do {request:?}: {error}");
                }
            }
        }
    };
    bus::until_one_ends(follow, answer).await;
}

fn name(mode: Mode) -> &'static str {
    match mode {
        Mode::Saver => "power-saver",
        Mode::Balanced => "balanced",
        Mode::Performance => "performance",
    }
}

fn state(battery: &Properties, modes: &Properties) -> Power {
    let all = get::<Vec<std::collections::HashMap<String, zbus::OwnedVariant>>>(modes, "Profiles");
    let offered: Vec<String> = all
        .unwrap_or_default()
        .iter()
        .filter_map(|mode| get(mode, "Profile"))
        .collect();
    let active = get::<String>(modes, "ActiveProfile");
    Power {
        battery: read_battery(battery),
        modes: Mode::ALL
            .into_iter()
            .filter(|mode| offered.iter().any(|offered| offered == name(*mode)))
            .collect(),
        mode: Mode::ALL
            .into_iter()
            .find(|mode| active.as_deref() == Some(name(*mode))),
        ..Power::default()
    }
}

fn limits(batteries: &Path) -> Vec<PathBuf> {
    let batteries = fs::read_dir(batteries).into_iter().flatten().flatten();
    let limits = batteries.map(|battery| battery.path().join(LIMIT));
    limits.filter(|limit| limit.exists()).collect()
}

/// The one of the first battery.
fn limit(batteries: &Path) -> Option<u8> {
    let text = fs::read_to_string(limits(batteries).first()?).ok()?;
    text.trim().parse().ok()
}

/// Waits for the password of the administrator.
fn set_limit(batteries: &Path, percent: u8) -> io::Result<()> {
    let mut writing = Command::new("pkexec")
        .arg("tee")
        .args(limits(batteries))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    if let Some(mut to) = writing.stdin.take() {
        to.write_all(percent.to_string().as_bytes())?;
    }
    match writing.wait()? {
        done if done.success() => Ok(()),
        done => Err(io::Error::other(done.to_string())),
    }
}

fn read_battery(properties: &Properties) -> Option<Battery> {
    const DISCHARGING: [u32; 3] = [2, 3, 6];
    const CHARGING: u32 = 1;
    if get::<bool>(properties, "IsPresent") != Some(true) {
        return None;
    }
    let state: u32 = get(properties, "State").unwrap_or_default();
    // It answers zero while it does not know.
    let time = |name| {
        let seconds = get::<i64>(properties, name).and_then(|time| u64::try_from(time).ok());
        seconds.filter(|time| *time > 0).map(Duration::from_secs)
    };
    let percent = get::<f64>(properties, "Percentage")?
        .round()
        .clamp(0.0, 100.0);
    Some(Battery {
        percent: percent as u8,
        plugged: !DISCHARGING.contains(&state),
        left: match state {
            CHARGING => time("TimeToFull"),
            state if DISCHARGING.contains(&state) => time("TimeToEmpty"),
            _ => None,
        },
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use std::collections::HashMap;

    use pretty_assertions::assert_eq;

    use super::*;

    fn properties(values: Vec<(&str, Variant<'static>)>) -> Properties {
        let owned = |value: Variant<'static>| value.try_into_owned().expect("a value");
        let values = values.into_iter();
        values
            .map(|(name, value)| (name.to_string(), owned(value)))
            .collect()
    }

    fn battery(state: u32, percent: f64) -> Properties {
        properties(vec![
            ("IsPresent", true.into()),
            ("State", state.into()),
            ("Percentage", percent.into()),
            ("TimeToEmpty", 15_000_i64.into()),
            ("TimeToFull", 0_i64.into()),
        ])
    }

    #[test]
    fn the_battery_tells_what_is_left() {
        let expected = Battery {
            percent: 82,
            plugged: false,
            left: Some(Duration::from_secs(15_000)),
        };
        assert_eq!(read_battery(&battery(2, 81.6)), Some(expected));
        let charging = read_battery(&battery(1, 81.6)).expect("a battery");
        assert_eq!((charging.plugged, charging.left), (true, None));
        let full = read_battery(&battery(4, 100.0)).expect("a battery");
        assert_eq!((full.plugged, full.left), (true, None));
    }

    #[test]
    fn the_limit_is_the_one_of_the_battery() {
        let folder = tempfile::tempdir().expect("a folder");
        assert_eq!(limit(folder.path()), None);
        fs::create_dir(folder.path().join("AC")).expect("a folder");
        assert_eq!(limit(folder.path()), None);
        let battery = folder.path().join("BAT0");
        fs::create_dir(&battery).expect("a folder");
        fs::write(battery.join(LIMIT), "80\n").expect("a file");
        assert_eq!(limit(folder.path()), Some(80));
        assert_eq!(limits(folder.path()), [battery.join(LIMIT)]);
    }

    #[test]
    fn a_desktop_has_neither_battery_nor_modes() {
        assert_eq!(
            state(&Properties::new(), &Properties::new()),
            Power::default()
        );
        let absent = properties(vec![("IsPresent", false.into())]);
        assert_eq!(read_battery(&absent), None);
    }

    #[test]
    fn only_the_offered_modes_are_there() {
        let mode = |name: &'static str| HashMap::from([("Profile", Variant::from(name))]);
        let modes = properties(vec![
            ("ActiveProfile", "balanced".into()),
            (
                "Profiles",
                vec![mode("balanced"), mode("power-saver"), mode("cool")].into(),
            ),
        ]);
        let power = state(&Properties::new(), &modes);
        assert_eq!(power.modes, [Mode::Saver, Mode::Balanced]);
        assert_eq!(power.mode, Some(Mode::Balanced));
    }
}
