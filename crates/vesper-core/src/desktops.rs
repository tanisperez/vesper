//! The virtual desktops of Vesper: what their user changes, and where the windows go then.

use serde::{Deserialize, Serialize};

/// The ones that there is a key for.
pub const MOST: usize = 9;

/// The names of a new session. One without a name is called by its number.
pub const INITIAL: usize = 3;

/// A desktop after a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    /// Its place before, or nothing when it is new.
    pub was: Option<usize>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Add,
    Remove(usize),
    Move { from: usize, to: usize },
    Rename(usize, String),
}

/// The desktops with those names, without any change.
pub fn same(names: &[String]) -> Vec<Named> {
    let named = names.iter().enumerate().map(|(place, name)| Named {
        was: Some(place),
        name: name.clone(),
    });
    named.collect()
}

/// What a change does to the desktops with those names. There is always one, and never more than [`MOST`].
pub fn changed(names: &[String], change: &Change) -> Vec<Named> {
    let mut now = same(names);
    let count = now.len();
    match change {
        Change::Add if count < MOST => now.push(Named {
            was: None,
            name: String::new(),
        }),
        Change::Remove(place) if *place < count && count > 1 => drop(now.remove(*place)),
        Change::Move { from, to } if *from < count => {
            let moved = now.remove(*from);
            now.insert((*to).min(count - 1), moved);
        }
        Change::Rename(place, name) => {
            if let Some(desktop) = now.get_mut(*place) {
                desktop.name.clone_from(name);
            }
        }
        _ => {}
    }
    now
}

/// Where the windows of each one of the `count` desktops of before go. The ones of a desktop that is gone go to
/// the one before it, or to the one after it when it was the first.
pub fn destinations(count: usize, now: &[Named]) -> Vec<usize> {
    let of = |before: usize| now.iter().position(|desktop| desktop.was == Some(before));
    let places = (0..count).map(|place| {
        let before = (0..=place).rev().find_map(of);
        before
            .or_else(|| (place..count).find_map(of))
            .unwrap_or_default()
    });
    places.collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn after(names: &str, change: &Change) -> (String, Vec<usize>) {
        let names: Vec<String> = names.chars().map(String::from).collect();
        let now = changed(&names, change);
        let text = now.iter().map(|desktop| match desktop.name.as_str() {
            "" => "_",
            name => name,
        });
        (text.collect(), destinations(names.len(), &now))
    }

    #[test]
    fn the_windows_follow_their_desktop() {
        assert_eq!(after("abc", &Change::Add), ("abc_".into(), vec![0, 1, 2]));
        let moved = after("abc", &Change::Move { from: 0, to: 2 });
        assert_eq!(moved, ("bca".into(), vec![2, 0, 1]));
        let renamed = after("abc", &Change::Rename(1, "x".into()));
        assert_eq!(renamed, ("axc".into(), vec![0, 1, 2]));
    }

    #[test]
    fn the_windows_of_one_that_is_gone_go_to_the_one_before() {
        let removed = |place| after("abc", &Change::Remove(place));
        assert_eq!(removed(2), ("ab".into(), vec![0, 1, 1]));
        assert_eq!(removed(1), ("ac".into(), vec![0, 0, 1]));
        assert_eq!(removed(0), ("bc".into(), vec![0, 0, 1]));
    }

    #[test]
    fn there_is_always_one_and_never_too_many() {
        assert_eq!(after("a", &Change::Remove(0)).0, "a");
        assert_eq!(after("abcdefghi", &Change::Add).0, "abcdefghi");
        assert_eq!(after("ab", &Change::Move { from: 5, to: 0 }).0, "ab");
        assert_eq!(after("ab", &Change::Move { from: 0, to: 9 }).0, "ba");
    }
}
