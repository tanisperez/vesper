//! The date and the time as the bar and the calendar write them.

use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Datelike as _, Local, Timelike as _};
use rust_i18n::t;
use vesper_core::calendar::Month;
use vesper_core::clock::{self, Ago};

/// Of the whole process, as the language.
static TWELVE_HOURS: AtomicBool = AtomicBool::new(false);

pub fn use_twelve_hours(on: bool) {
    TWELVE_HOURS.store(on, Ordering::Relaxed);
}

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

/// `jueves, 31 de diciembre`, in `locale`.
pub fn whole_date(now: &DateTime<Local>, locale: &str) -> String {
    let weekday = format!("gate.weekday.{}", now.weekday().number_from_monday());
    let month = format!("calendar.month.{}", now.month());
    let month = t!(&month, locale = locale);
    t!(
        "gate.date",
        locale = locale,
        weekday = t!(&weekday, locale = locale),
        // Only in English it has a capital letter.
        month = if locale == "en" {
            month.into_owned()
        } else {
            month.to_lowercase()
        },
        day = now.day()
    )
    .into_owned()
}

/// `18:42`, or `6:42 PM`.
pub fn time(now: &DateTime<Local>) -> String {
    written(now, false, TWELVE_HOURS.load(Ordering::Relaxed))
}

/// `18:42:07`.
pub fn time_with_seconds(now: &DateTime<Local>) -> String {
    written(now, true, TWELVE_HOURS.load(Ordering::Relaxed))
}

fn written(now: &DateTime<Local>, seconds: bool, twelve: bool) -> String {
    let (afternoon, hour) = now.hour12();
    let hour = match twelve {
        true => hour.to_string(),
        false => format!("{:02}", now.hour()),
    };
    // A leap second is the 60.
    let seconds = match seconds {
        true => format!(":{:02}", now.second()),
        false => String::new(),
    };
    let half = match (twelve, afternoon) {
        (false, _) => "",
        (true, false) => " AM",
        (true, true) => " PM",
    };
    format!("{hour}:{:02}{seconds}{half}", now.minute())
}

/// A time as wide as any other, with the same digit in all of it.
pub fn widest(digit: char, seconds: bool) -> String {
    let pattern = match seconds {
        true => "00:00:00",
        false => "00:00",
    };
    let half = match TWELVE_HOURS.load(Ordering::Relaxed) {
        true => " PM",
        false => "",
    };
    pattern.replace('0', &digit.to_string()) + half
}

/// `hace 22 min`, in `locale`.
pub fn ago(then: &DateTime<Local>, now: &DateTime<Local>, locale: &str) -> String {
    match clock::ago(then.naive_local(), now.naive_local()) {
        Ago::Now => t!("start.now", locale = locale).into_owned(),
        Ago::Minutes(count) => t!("start.minutes", locale = locale, count = count).into_owned(),
        Ago::Hours(count) => t!("start.hours", locale = locale, count = count).into_owned(),
        Ago::Yesterday => t!("start.yesterday", locale = locale).into_owned(),
        Ago::Date => date(then, locale),
    }
}

/// `Diciembre de 2026`, in `locale`.
pub fn month(month: Month, locale: &str) -> String {
    let name = format!("calendar.month.{}", month.number());
    t!(
        "calendar.title",
        locale = locale,
        month = t!(&name, locale = locale),
        year = month.year()
    )
    .into_owned()
}

/// The letter over a column of the calendar. The first day is Monday.
pub fn initial(weekday: usize, locale: &str) -> String {
    let key = format!("calendar.initial.{weekday}");
    t!(&key, locale = locale).into_owned()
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
        assert_eq!(written(&now, false, false), "09:05");
        assert_eq!(written(&now, true, true), "9:05:59 AM");
        let later = now + chrono::TimeDelta::hours(4);
        assert_eq!(written(&later, false, true), "1:05 PM");
    }

    #[test]
    fn the_month_follows_the_language() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).expect("a day");
        let name = |locale| month(Month::of(day), locale);
        assert_eq!(name("en"), "December 2026");
        assert_eq!(name("es"), "Diciembre de 2026");
        assert_eq!(name("gl"), "Decembro de 2026");
        assert_eq!(name("it"), "Dicembre 2026");
        assert_eq!(
            (initial(3, "es"), initial(4, "gl")),
            ("X".into(), "X".into())
        );
    }
}
