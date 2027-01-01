//! The month of the calendar panel.

use chrono::{Datelike as _, Days, Months, NaiveDate};

/// The days of a week.
pub const WEEK: usize = 7;
/// The weeks of the longest month.
pub const MAX_WEEKS: usize = 6;

/// A month of a year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Month {
    first: NaiveDate,
}

impl Month {
    /// The one with that day.
    pub fn of(day: NaiveDate) -> Self {
        Self {
            first: day.with_day(1).unwrap_or(day),
        }
    }

    pub fn year(self) -> i32 {
        self.first.year()
    }

    /// From 1 to 12.
    pub fn number(self) -> u32 {
        self.first.month()
    }

    pub fn contains(self, day: NaiveDate) -> bool {
        Self::of(day) == self
    }

    /// The same month at the end of the calendar.
    pub fn next(self) -> Self {
        let first = self.first.checked_add_months(Months::new(1));
        first.map_or(self, |first| Self { first })
    }

    pub fn previous(self) -> Self {
        let first = self.first.checked_sub_months(Months::new(1));
        first.map_or(self, |first| Self { first })
    }

    /// Whole weeks, with the days of the other months that complete them.
    pub fn days(self, from_sunday: bool) -> Vec<NaiveDate> {
        let first = self.first.weekday();
        let before = match from_sunday {
            true => first.num_days_from_sunday(),
            false => first.num_days_from_monday(),
        };
        let before = u64::from(before);
        let Some(start) = self.first.checked_sub_days(Days::new(before)) else {
            return Vec::new();
        };
        let mut days: Vec<NaiveDate> = start.iter_days().take(MAX_WEEKS * WEEK).collect();
        while days.len() > WEEK && !self.contains(days[days.len() - WEEK]) {
            days.truncate(days.len() - WEEK);
        }
        days
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("a day")
    }

    fn ends(month: Month) -> (NaiveDate, NaiveDate, usize) {
        let days = month.days(false);
        (days[0], days[days.len() - 1], days.len() / WEEK)
    }

    #[test]
    fn the_weeks_are_whole() {
        let december = Month::of(day(2026, 12, 31));
        assert_eq!(ends(december), (day(2026, 11, 30), day(2027, 1, 3), 5));
        // It starts on Monday and has four weeks.
        let february = Month::of(day(2027, 2, 14));
        assert_eq!(ends(february), (day(2027, 2, 1), day(2027, 2, 28), 4));
        let august = Month::of(day(2026, 8, 1));
        assert_eq!(ends(august), (day(2026, 7, 27), day(2026, 9, 6), 6));
        let days = february.days(true);
        assert_eq!((days[0], days.len()), (day(2027, 1, 31), 5 * WEEK));
    }

    #[test]
    fn the_year_changes_with_the_month() {
        let december = Month::of(day(2026, 12, 31));
        let january = december.next();
        assert_eq!((january.year(), january.number()), (2027, 1));
        assert_eq!(january.previous(), december);
        assert!(january.contains(day(2027, 1, 31)) && !january.contains(day(2026, 1, 31)));
    }

    #[test]
    fn the_ends_of_the_calendar_do_not_fail() {
        let last = Month::of(NaiveDate::MAX);
        assert_eq!(last.next(), last);
        assert!(!last.days(false).is_empty());
        let first = Month::of(NaiveDate::MIN);
        let _ = (first.previous(), first.days(true));
    }
}
