//! The date and the time as the bar writes them.

use chrono::{DateTime, Datelike as _, Local, Timelike as _};
use rust_i18n::t;

/// `jue, 31 dic`, in `locale`.
pub fn date(now: &DateTime<Local>, locale: &str) -> String {
    let weekday = format!("clock.weekday.{}", now.weekday().number_from_monday());
    let month = format!("clock.month.{}", now.month());
    t!(
        "clock.date",
        locale = locale,
        weekday = t!(&weekday, locale = locale),
        month = t!(&month, locale = locale),
        day = now.day()
    )
    .into_owned()
}

/// `18:42`.
pub fn time(now: &DateTime<Local>) -> String {
    format!("{:02}:{:02}", now.hour(), now.minute())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use chrono::TimeZone as _;
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_date_follows_the_language() {
        let now = Local
            .with_ymd_and_hms(2026, 12, 31, 9, 5, 59)
            .single()
            .expect("a date");
        assert_eq!(date(&now, "en"), "Thu, Dec 31");
        assert_eq!(date(&now, "es"), "jue, 31 dic");
        assert_eq!(date(&now, "gl"), "xov, 31 dec");
        assert_eq!(date(&now, "it"), "gio, 31 dic");
        assert_eq!(time(&now), "09:05");
    }
}
