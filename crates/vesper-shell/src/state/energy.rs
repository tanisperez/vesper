//! What the settings of the energy and the panel of the battery say.

use std::time::Duration;

use rust_i18n::t;
use vesper_core::battery::{Battery, Mode};
use vesper_core::energy::{Act, Field, Value};

/// `Quedan 4 h 10 min`, in `locale`. `limit` is the percentage where it stops charging.
pub fn left(battery: Battery, limit: Option<u8>, locale: &str) -> String {
    let limit = limit.filter(|limit| *limit < 100);
    let key = match (battery.plugged, battery.left) {
        (false, Some(_)) => "battery.left",
        (true, _) if limit.is_some() => "battery.until_limit",
        (true, Some(_)) => "battery.until_full",
        (true, None) if battery.percent == 100 => "battery.full",
        (true, None) => "battery.plugged",
        (false, None) => "battery.unplugged",
    };
    let time = battery.left.map(|left| time(left, locale));
    let (time, limit) = (time.unwrap_or_default(), limit.unwrap_or_default());
    t!(key, locale = locale, time = time, limit = limit).into_owned()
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

/// A value of a setting, as the user chooses it.
pub fn value(field: Field, value: Value, locale: &str) -> String {
    let key = match (field, value) {
        (_, Value::Mode(Some(chosen))) => return mode(chosen, locale),
        (_, Value::Mode(None)) | (Field::Light, Value::Number(0)) => "energy.leave",
        (_, Value::Act(act)) => match act {
            Act::Nothing => "energy.nothing",
            Act::Suspend => "energy.suspend",
            Act::Lock => "energy.lock",
            Act::ScreenOff => "energy.screen_off",
            Act::TurnOff => "energy.turn_off",
            Act::Ask => "energy.ask",
        },
        (Field::Light | Field::Low | Field::Critical, _) => "energy.percent",
        (Field::ScreenOffLocked, Value::Number(0)) => "energy.at_once",
        (Field::Suspend, Value::Number(0)) => "energy.nothing",
        (Field::Suspend, Value::Number(60)) => "energy.after_hour",
        (Field::Suspend, _) => "energy.after_minutes",
        (_, Value::Number(0)) => "energy.never",
        (_, Value::Number(1)) => "energy.minute",
        (_, Value::Number(60)) => "energy.hour",
        _ => "energy.minutes",
    };
    let number = match value {
        Value::Number(number) => number,
        _ => 0,
    };
    t!(key, locale = locale, number = number).into_owned()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn it_says_what_is_left() {
        let text = |percent, plugged, seconds: Option<u64>, limit, locale| {
            let left = seconds.map(Duration::from_secs);
            super::left(
                Battery {
                    percent,
                    plugged,
                    left,
                },
                limit,
                locale,
            )
        };
        assert_eq!(
            text(82, false, Some(15_000), Some(80), "es"),
            "Quedan 4 h 10 min"
        );
        assert_eq!(
            text(82, true, Some(1_741), Some(100), "es"),
            "Llena en 30 min"
        );
        assert_eq!(text(82, false, Some(3_600), None, "en"), "1 h 0 min left");
        assert_eq!(text(100, true, None, None, "es"), "Cargada");
        assert_eq!(text(98, true, None, None, "gl"), "Enchufada");
        assert_eq!(text(98, false, None, None, "it"), "In uso");
        assert_eq!(
            text(80, true, None, Some(80), "es"),
            "Enchufada, carga hasta el 80 %"
        );
    }

    #[test]
    fn each_value_has_its_words() {
        let text = |field, number| value(field, Value::Number(number), "es");
        assert_eq!(text(Field::Dim, 0), "Nunca");
        assert_eq!(text(Field::Dim, 1), "1 minuto");
        assert_eq!(text(Field::ScreenOff, 60), "1 hora");
        assert_eq!(text(Field::ScreenOffLocked, 0), "Al momento");
        assert_eq!(text(Field::Suspend, 0), "No hacer nada");
        assert_eq!(text(Field::Suspend, 15), "A los 15 minutos");
        assert_eq!(text(Field::Light, 0), "No cambiarlo");
        assert_eq!(text(Field::Light, 30), "30 %");
        for field in Field::OF_SOURCE.into_iter().chain(Field::ALWAYS) {
            for choice in field.choices() {
                let words = value(field, choice, "en");
                assert!(matches!(choice, Value::Switch(_)) || !words.contains("energy."));
            }
        }
    }
}
