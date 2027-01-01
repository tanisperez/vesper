//! The warmer colors of the night, which follow the sun where the user is.

use chrono::{DateTime, Utc};

use crate::fields::{Fields, Place, Value, choice, put};

/// The light of a screen as it is, and the one of the night, in kelvins.
pub const DAY: u16 = 6500;
pub const NIGHT: u16 = 4000;
/// How high the sun is, in degrees, when the colors start to change and when they are the ones of the night.
const STARTS: f64 = 0.0;
const ENDS: f64 = -6.0;

choice! {
    /// When the colors are warmer.
    When {
        #[default]
        Never => "never",
        Sun => "sun",
        Always => "always",
    }
}

impl Fields for When {
    fn fields(&self) -> Vec<(Place, Value)> {
        vec![(("screens", "night_light"), self.key().into())]
    }

    fn set(&mut self, _: Place, value: &Value) {
        put(self, value.text().and_then(Self::parse));
    }
}

/// How far north and east, in degrees.
pub type Where = (f64, f64);

impl When {
    /// The light of the screens at a moment, in kelvins.
    pub fn light(self, now: DateTime<Utc>, place: Where) -> u16 {
        match self {
            When::Never => DAY,
            When::Always => NIGHT,
            When::Sun => {
                let night = (STARTS - height(now, place)) / (STARTS - ENDS);
                let less = f64::from(DAY - NIGHT) * night.clamp(0.0, 1.0);
                // In steps that nobody sees, and not one for each minute.
                DAY - (less / 50.0).round() as u16 * 50
            }
        }
    }
}

/// How high the sun is, in degrees. It is right to a tenth of a degree, which is half a minute.
fn height(now: DateTime<Utc>, (north, east): Where) -> f64 {
    // From the noon of the first day of 2000.
    let days = (now.timestamp() - 946_728_000) as f64 / 86_400.0;
    let mean = (280.460 + 0.985_647_4 * days).to_radians();
    let from_near = (357.528 + 0.985_600_3 * days).to_radians();
    let along = mean + (1.915 * from_near.sin() + 0.020 * (2.0 * from_near).sin()).to_radians();
    let lean = 23.439_f64.to_radians();
    let declination = (lean.sin() * along.sin()).asin();
    let ascension = (lean.cos() * along.sin()).atan2(along.cos());
    let stars = (280.460_618 + 360.985_647_366 * days + east).to_radians();
    let hour = stars - ascension;
    let north = north.to_radians();
    let up = north.sin() * declination.sin() + north.cos() * declination.cos() * hour.cos();
    up.asin().to_degrees()
}

/// Where a time zone is, from the list of zones of the system: its biggest city.
pub fn of_zone(list: &str, zone: &str) -> Option<Where> {
    let line = list
        .lines()
        .find(|line| line.split('\t').nth(2) == Some(zone))?;
    let corner = line.split('\t').nth(1)?;
    let second = corner.rfind(['+', '-']).filter(|place| *place > 0)?;
    let (north, east) = corner.split_at(second);
    Some((degrees(north, 2)?, degrees(east, 3)?))
}

/// `+4024` are 40 degrees and 24 minutes, and it may have seconds too.
fn degrees(text: &str, digits: usize) -> Option<f64> {
    let sign = if text.starts_with('-') { -1.0 } else { 1.0 };
    let text = text.get(1..)?;
    let part =
        |from: usize, to: usize| text.get(from..to).and_then(|part| part.parse::<f64>().ok());
    let seconds = part(digits + 2, digits + 4).unwrap_or_default();
    Some(sign * (part(0, digits)? + part(digits, digits + 2)? / 60.0 + seconds / 3600.0))
}

/// How much of the red, the green and the blue there is in a light, from 0 to 1.
pub fn colors(light: u16) -> [f64; 3] {
    if light >= DAY {
        return [1.0; 3];
    }
    // The curves of Tanner Helland, divided by their value in the day so there is no jump.
    let green = |light: f64| 99.470_802_586_1 * light.ln() - 161.119_568_166_1;
    let blue = |light: f64| 138.517_731_223_1 * (light - 10.0).ln() - 305.044_792_730_7;
    let (now, day) = (f64::from(light.max(1900)) / 100.0, f64::from(DAY) / 100.0);
    [
        1.0,
        (green(now) / green(day)).clamp(0.0, 1.0),
        (blue(now) / blue(day)).clamp(0.0, 1.0),
    ]
}

/// What a graphics card does with each level of a color, for a part of it.
pub fn ramp(part: f64, steps: usize) -> Vec<u16> {
    let last = steps.saturating_sub(1).max(1) as f64;
    (0..steps)
        .map(|step| (step as f64 / last * part * f64::from(u16::MAX)).round() as u16)
        .collect()
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use chrono::TimeZone as _;
    use pretty_assertions::assert_eq;

    use super::*;

    const MADRID: Where = (40.4, -3.683);

    fn at(month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
        let at = Utc.with_ymd_and_hms(2026, month, day, hour, minute, 0);
        at.single().expect("a moment")
    }

    #[test]
    fn the_sun_rises_and_sets_when_it_does() {
        // In Madrid the sun of June is at 73 degrees at noon, and the one of December at 26.
        assert!((height(at(6, 21, 12, 16), MADRID) - 73.0).abs() < 0.3);
        assert!((height(at(12, 21, 12, 13), MADRID) - 26.2).abs() < 0.3);
        // It sets at 21:48 and at 17:51 of the clock there, a little after its middle does.
        assert!(height(at(6, 21, 19, 48), MADRID).abs() < 1.2);
        assert!(height(at(12, 21, 16, 51), MADRID).abs() < 1.2);
    }

    #[test]
    fn the_colors_change_little_by_little() {
        let light = |hour, minute| When::Sun.light(at(12, 21, hour, minute), MADRID);
        assert_eq!(light(12, 0), DAY);
        assert_eq!(light(20, 0), NIGHT);
        let (before, after) = (light(16, 55), light(17, 10));
        assert!(
            DAY > before && before > after && after > NIGHT,
            "{before} {after}"
        );
        assert_eq!(When::Always.light(at(6, 21, 12, 0), MADRID), NIGHT);
        assert_eq!(When::Never.light(at(6, 21, 0, 0), MADRID), DAY);
    }

    #[test]
    fn a_zone_has_a_place() {
        let list = "# a comment\nES\t+4024-00341\tEurope/Madrid\tmost of it\nUS\t+404251-0740023\tAmerica/New_York\n";
        let (north, east) = of_zone(list, "Europe/Madrid").expect("a place");
        assert!((north - 40.4).abs() < 0.01 && (east + 3.683).abs() < 0.01);
        let (north, east) = of_zone(list, "America/New_York").expect("a place");
        assert!((north - 40.714).abs() < 0.01 && (east + 74.006).abs() < 0.01);
        assert_eq!(of_zone(list, "Europe/Nowhere"), None);
    }

    #[test]
    fn the_night_has_less_blue() {
        assert_eq!(colors(DAY), [1.0; 3]);
        let [red, green, blue] = colors(NIGHT);
        assert!(red == 1.0 && green > blue && blue > 0.5, "{green} {blue}");
        let [_, near, _] = colors(DAY - 50);
        assert!(near > 0.99, "there is no jump");
        assert_eq!(ramp(1.0, 256)[255], u16::MAX);
        assert_eq!(ramp(0.5, 3), [0, 16384, 32768]);
    }
}
