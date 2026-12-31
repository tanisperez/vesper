//! What the panel of the battery says.

use std::time::Duration;

use rust_i18n::t;
use vesper_core::battery::{Battery, Mode};

/// `Quedan 4 h 10 min`, in `locale`.
pub fn left(battery: Battery, locale: &str) -> String {
    let key = match (battery.plugged, battery.left) {
        (false, Some(_)) => "battery.left",
        (true, Some(_)) => "battery.until_full",
        (true, None) if battery.percent == 100 => "battery.full",
        (true, None) => "battery.plugged",
        (false, None) => "battery.unplugged",
    };
    let time = battery.left.map(|left| time(left, locale));
    t!(key, locale = locale, time = time.unwrap_or_default()).into_owned()
}

/// `4 h 10 min`. It is an estimate, so without seconds.
fn time(time: Duration, locale: &str) -> String {
    let minutes = time.as_secs().div_ceil(60);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    let key = match hours {
        0 => "battery.minutes",
        _ => "battery.hours",
    };
    t!(key, locale = locale, hours = hours, minutes = minutes).into_owned()
}

pub fn mode(mode: Mode, locale: &str) -> String {
    let key = match mode {
        Mode::Saver => "battery.saver",
        Mode::Balanced => "battery.balanced",
        Mode::Performance => "battery.performance",
    };
    t!(key, locale = locale).into_owned()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn it_says_what_is_left() {
        let text = |percent, plugged, seconds: Option<u64>, locale| {
            let left = seconds.map(Duration::from_secs);
            super::left(
                Battery {
                    percent,
                    plugged,
                    left,
                },
                locale,
            )
        };
        assert_eq!(text(82, false, Some(15_000), "es"), "Quedan 4 h 10 min");
        assert_eq!(text(82, true, Some(1_741), "es"), "Llena en 30 min");
        assert_eq!(text(82, false, Some(3_600), "en"), "1 h 0 min left");
        assert_eq!(text(100, true, None, "es"), "Cargada");
        assert_eq!(text(98, true, None, "gl"), "Enchufada");
        assert_eq!(text(98, false, None, "it"), "In uso");
    }
}
