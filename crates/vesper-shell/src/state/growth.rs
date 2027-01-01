//! How much the icons of the bar have grown at each moment, from 0 to 1.

use std::time::{Duration, Instant};

use vesper_core::motion::ease;

#[derive(Debug, Clone, Copy)]
pub struct Growth {
    from: f32,
    to: f32,
    since: Instant,
}

impl Growth {
    pub fn new(now: Instant) -> Self {
        Self {
            from: 0.0,
            to: 0.0,
            since: now,
        }
    }

    /// Starts to grow or to come back, from where it is. Without a time it happens at once.
    pub fn go(&mut self, grows: bool, now: Instant, time: Option<Duration>) {
        let to = if grows { 1.0 } else { 0.0 };
        if self.to != to {
            *self = Self {
                from: self.at(now, time),
                to,
                since: now,
            };
        }
    }

    pub fn at(&self, now: Instant, time: Option<Duration>) -> f32 {
        let part = time.map_or(1.0, |time| {
            let since = now.saturating_duration_since(self.since);
            since.as_secs_f64() / time.as_secs_f64()
        });
        self.from + (self.to - self.from) * ease(part) as f32
    }

    /// Whether it is on its way.
    pub fn moves(&self, now: Instant, time: Option<Duration>) -> bool {
        let arrives = time.map(|time| self.since + time);
        self.from != self.to && arrives.is_some_and(|arrives| now < arrives)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn it_comes_back_from_where_it_was() {
        let (start, time) = (Instant::now(), Some(Duration::from_millis(100)));
        let after = |time| start + Duration::from_millis(time);
        let mut growth = Growth::new(start);
        assert!(!growth.moves(start, time), "nothing asked for it");
        growth.go(true, start, time);
        assert!(growth.moves(after(40), time));
        let middle = growth.at(after(40), time);
        assert!(middle > 0.0 && middle < 1.0);
        growth.go(true, after(40), time);
        assert_eq!(growth.at(after(40), time), middle, "it goes there already");
        growth.go(false, after(40), time);
        assert_eq!(growth.at(after(40), time), middle);
        assert_eq!(growth.at(after(140), time), 0.0);
        assert!(!growth.moves(after(140), time));
    }

    #[test]
    fn without_a_time_it_is_already_there() {
        let now = Instant::now();
        let mut growth = Growth::new(now);
        growth.go(true, now, None);
        assert_eq!(growth.at(now, None), 1.0);
        assert!(!growth.moves(now, None));
    }
}
