//! When the clock has to change.

use std::time::Duration;

/// A little after the minute, so the new one is already there when the clock reads the time.
const AFTER: Duration = Duration::from_millis(20);

/// How long until the next minute. The clock shows no seconds, so it sleeps until then. `second`
/// is 60 in a leap second.
pub fn until_next_minute(second: u32, nanosecond: u32) -> Duration {
    let passed = Duration::new(second.into(), nanosecond);
    Duration::from_secs(60).saturating_sub(passed) + AFTER
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn it_wakes_just_after_the_minute() {
        assert_eq!(until_next_minute(0, 0), Duration::from_millis(60_020));
        assert_eq!(
            until_next_minute(59, 500_000_000),
            Duration::from_millis(520)
        );
    }

    #[test]
    fn a_leap_second_does_not_overflow() {
        assert_eq!(until_next_minute(60, 900_000_000), AFTER);
    }
}
