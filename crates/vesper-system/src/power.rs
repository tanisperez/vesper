//! The battery, from UPower, and the energy modes, from power-profiles-daemon or whoever takes its place.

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
/// It has both.
const ROOT: &str = "/org/freedesktop/UPower";

/// What can be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Mode(Mode),
    /// The light of the screen, from 0 to 100.
    Brightness(u8),
}

/// Tells the state each time it changes and does what is asked, until one of both ends.
pub async fn run(requests: Receiver<Request>, states: Sender<Power>) {
    let bus = match Bus::system().await {
        Ok(bus) => bus,
        Err(error) => return log::warn!("no system bus for the battery: {error}"),
    };
    let own = bus.clone();
    let follow = async move {
        let read = |bus: Bus| {
            async move {
                let battery = bus.properties(BATTERY).await;
                state(&battery, &bus.properties(MODES).await)
            }
            .boxed()
        };
        if let Err(error) = own.follow(&[bus::changes(ROOT)], None, &states, read).await {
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
