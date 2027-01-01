//! When the clock has to change.

use std::time::Duration;

use chrono::NaiveDateTime;

use crate::fields::{Fields, Place, Value, put};

/// A little after the minute, so the new one is already there when the clock reads the time.
const AFTER: Duration = Duration::from_millis(20);

/// How the user writes the time and the weeks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Region {
    /// `6:42 PM` and not `18:42`.
    pub twelve_hours: bool,
    /// The weeks start on Sunday and not on Monday.
    pub from_sunday: bool,
}

impl Fields for Region {
    fn fields(&self) -> Vec<(Place, Value)> {
        vec![
            (("region", "twelve_hours"), self.twelve_hours.into()),
            (("region", "week_from_sunday"), self.from_sunday.into()),
        ]
    }

    fn set(&mut self, (_, key): Place, value: &Value) {
        match key {
            "twelve_hours" => put(&mut self.twelve_hours, value.switch()),
            "week_from_sunday" => put(&mut self.from_sunday, value.switch()),
            _ => {}
        }
    }
}

/// How long ago something was, as a list of files says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ago {
    Now,
    Minutes(usize),
    Hours(usize),
    Yesterday,
    /// Too long ago to count.
    Date,
}

/// Both are in the time of the user, because the days are theirs.
pub fn ago(then: NaiveDateTime, now: NaiveDateTime) -> Ago {
    let passed = now - then;
    let days = (now.date() - then.date()).num_days();
    match (days, passed.num_minutes()) {
        // The clock of the computer may have moved back.
        (_, ..1) => Ago::Now,
        (_, minutes @ 1..60) => Ago::Minutes(minutes as usize),
        (0, minutes) => Ago::Hours((minutes / 60) as usize),
        (1, _) => Ago::Yesterday,
        _ => Ago::Date,
    }
}

/// How long until the next minute. The clock shows no seconds, so it sleeps until then. `second`
/// is 60 in a leap second.
pub fn until_next_minute(second: u32, nanosecond: u32) -> Duration {
    let passed = Duration::new(second.into(), nanosecond);
    Duration::from_secs(60).saturating_sub(passed) + AFTER
}

/// The same until the next second, for a clock that shows them.
pub fn until_next_second(nanosecond: u32) -> Duration {
    let passed = Duration::from_nanos(nanosecond.into());
    Duration::from_secs(1).saturating_sub(passed) + AFTER
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn it_wakes_just_after_the_second() {
        assert_eq!(until_next_second(0), Duration::from_millis(1_020));
        assert_eq!(until_next_second(900_000_000), Duration::from_millis(120));
        // A leap second.
        assert_eq!(until_next_second(1_500_000_000), Duration::from_millis(20));
    }

    #[test]
    fn it_wakes_just_after_the_minute() {
        assert_eq!(until_next_minute(0, 0), Duration::from_millis(60_020));
        assert_eq!(
            until_next_minute(59, 500_000_000),
            Duration::from_millis(520)
        );
    }

    #[test]
    fn the_last_hours_are_counted_and_then_the_days() {
        let at = |day, hour, minute| {
            let day = chrono::NaiveDate::from_ymd_opt(2026, 12, day);
            day.and_then(|day| day.and_hms_opt(hour, minute, 0))
                .unwrap_or_default()
        };
        let now = at(31, 0, 30);
        assert_eq!(ago(at(31, 0, 31), now), Ago::Now);
        assert_eq!(ago(at(30, 23, 50), now), Ago::Minutes(40));
        assert_eq!(ago(at(30, 23, 0), now), Ago::Yesterday);
        assert_eq!(ago(at(29, 23, 0), now), Ago::Date);
        assert_eq!(ago(at(31, 9, 10), at(31, 12, 0)), Ago::Hours(2));
    }

    #[test]
    fn a_leap_second_does_not_overflow() {
        assert_eq!(until_next_minute(60, 900_000_000), AFTER);
    }
}
