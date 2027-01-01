//! How much each application is used, so the ones of every day go first.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// After these seconds, two weeks, a use counts a half.
const HALF: f64 = 14.0 * 24.0 * 60.0 * 60.0;
/// What counts less than this is forgotten. It is about three months after the last use.
const LEAST: f64 = 0.01;

/// The uses of each application, by its id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Uses(BTreeMap<String, Use>);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Use {
    /// How much all of them counted the last time.
    score: f64,
    /// When that was, in seconds since 1970.
    at: i64,
}

impl Use {
    fn now(&self, now: i64) -> f64 {
        // The clock of the computer may go back.
        let since = (now - self.at).max(0) as f64;
        self.score * 0.5_f64.powf(since / HALF)
    }
}

impl Uses {
    pub fn add(&mut self, id: &str, now: i64) {
        self.0.retain(|_, known| known.now(now) >= LEAST);
        let score = self.score(id, now) + 1.0;
        self.0.insert(id.to_string(), Use { score, at: now });
    }

    pub fn forget(&mut self, id: &str) {
        self.0.remove(id);
    }

    /// Zero for what was never used.
    pub fn score(&self, id: &str, now: i64) -> f64 {
        self.0.get(id).map_or(0.0, |known| known.now(now))
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const DAY: i64 = 24 * 60 * 60;

    #[test]
    fn what_is_used_now_goes_before_what_was_used_more() {
        let mut uses = Uses::default();
        for _ in 0..6 {
            uses.add("old", 0);
        }
        uses.add("new", 60 * DAY);
        uses.add("new", 60 * DAY);
        let score = |id| uses.score(id, 60 * DAY);
        assert!(score("new") > score("old"), "{uses:?}");
        assert!(score("old") > 0.0);
        assert_eq!(score("never"), 0.0);
    }

    #[test]
    fn what_is_not_used_goes_away() {
        let mut uses = Uses::default();
        uses.add("old", 0);
        uses.add("other", 0);
        uses.forget("other");
        assert_eq!(uses.score("other", 0), 0.0);
        uses.add("new", 400 * DAY);
        assert_eq!(uses.0.len(), 1);
        assert_eq!(uses.score("new", 0), 1.0, "a clock that goes back");
    }
}
