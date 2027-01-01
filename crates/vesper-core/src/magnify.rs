//! The icons of the bar grow under the pointer, and the ones beside them a little less.

use std::f32::consts::PI;
use std::ops::RangeInclusive;

/// What separates two icons that grew.
const GAP: f32 = 6.0;
/// What a bar with room to spare adds to it, so the ones that hardly grow do not look pressed together.
const LOOSE: f32 = 5.0;
/// How much the first icon and the last one may come out of their own places.
const ENDS: f32 = 4.0;

/// How the user wants it. Whether it happens, and how long it takes, is a [`Motion`](crate::motion::Motion).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Magnify {
    size: u16,
    reach: u8,
}

impl Default for Magnify {
    fn default() -> Self {
        Self { size: 48, reach: 2 }
    }
}

/// The icons of a bar when nothing grows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub count: usize,
    /// The side of an icon.
    pub icon: f32,
    /// From the middle of one to the middle of the next one.
    pub step: f32,
    /// What is free after the place of the last one.
    pub room: f32,
    /// Whether the bar is only as wide as what it shows.
    pub tight: bool,
}

/// Where an icon is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    /// Its middle, from the middle of the first one when nothing grows.
    pub middle: f32,
    pub size: f32,
    /// From 0, as always, to 1, the biggest.
    pub grown: f32,
}

impl Magnify {
    pub const SIZES: RangeInclusive<u16> = 28..=64;
    pub const REACHES: RangeInclusive<u8> = 1..=3;

    pub fn with_size(self, size: u16) -> Self {
        let size = size.clamp(*Self::SIZES.start(), *Self::SIZES.end());
        Self { size, ..self }
    }

    pub fn with_reach(self, reach: u8) -> Self {
        let reach = reach.clamp(*Self::REACHES.start(), *Self::REACHES.end());
        Self { reach, ..self }
    }

    /// The side of the icon under the pointer.
    pub fn size(self) -> u16 {
        self.size
    }

    /// How many grow with it on each side.
    pub fn reach(self) -> u8 {
        self.reach
    }

    /// How much an icon at that distance from the pointer grows.
    fn wave(self, far: f32, step: f32) -> f32 {
        let part = far.abs() / ((f32::from(self.reach) + 1.0) * step);
        match part >= 1.0 {
            true => 0.0,
            false => f32::midpoint(1.0, (PI * part).cos()),
        }
    }

    /// Whether any icon grows with the pointer there, from the middle of the first one.
    pub fn reaches(self, row: &Row, pointer: f32) -> bool {
        let last = row.count.saturating_sub(1) as f32 * row.step;
        let out = pointer - pointer.clamp(0.0, last);
        row.count > 0 && self.wave(out, row.step) > 0.0
    }

    /// Where the icons are with the pointer there, and a part of the whole growth. They never change of order, never
    /// go over each other, and none jumps when the pointer goes from one to the next.
    pub fn seats(self, row: &Row, pointer: f32, part: f32) -> Vec<Seat> {
        let rest = |place: usize| place as f32 * row.step;
        let biggest = f32::from(self.size).max(row.icon);
        let mut seats: Vec<Seat> = (0..row.count)
            .map(|place| {
                let grown = self.wave(pointer - rest(place), row.step) * part;
                Seat {
                    middle: rest(place),
                    size: row.icon + (biggest - row.icon) * grown,
                    grown,
                }
            })
            .collect();
        let Some(last) = row.count.checked_sub(1).filter(|last| *last > 0) else {
            return seats;
        };
        // From the middle of an icon to the one of the next.
        let sizes: Vec<f32> = seats.iter().map(|seat| seat.size).collect();
        let apart = |place: usize| {
            let side = (rest(place) + row.step / 2.0 - pointer) / row.step + 0.5;
            let loose = if row.tight { 0.0 } else { LOOSE };
            f32::midpoint(sizes[place], sizes[place + 1]) + GAP + loose * side.clamp(0.0, 1.0)
        };
        // The pointer is over the same part of the way between two icons as when nothing grows.
        let near = ((pointer / row.step).floor().max(0.0) as usize).min(last - 1);
        let way = ((pointer - rest(near)) / row.step).clamp(0.0, 1.0);
        let (at, between) = (rest(near) + way * row.step, row.step.max(apart(near)));
        seats[near].middle = at - way * between;
        seats[near + 1].middle = at + (1.0 - way) * between;
        for place in (0..near).rev() {
            let beside = seats[place + 1].middle - apart(place);
            seats[place].middle = rest(place).min(beside);
        }
        for place in near + 2..=last {
            let beside = seats[place - 1].middle + apart(place - 1);
            seats[place].middle = rest(place).max(beside);
        }
        // Neither over what comes after them nor, which matters more, over the start button.
        let end = rest(last) + row.room + ENDS - (sizes[last] - row.icon) / 2.0;
        seats[last].middle = seats[last].middle.min(end.max(rest(last)));
        for place in (0..last).rev() {
            let most = seats[place + 1].middle - apart(place);
            seats[place].middle = seats[place].middle.min(most);
        }
        let start = (sizes[0] - row.icon) / 2.0 - ENDS;
        seats[0].middle = seats[0].middle.max(start);
        for place in 1..=last {
            let least = seats[place - 1].middle + apart(place - 1);
            seats[place].middle = seats[place].middle.max(least);
        }
        seats
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn row(count: usize, tight: bool) -> Row {
        Row {
            count,
            icon: 24.0,
            step: 38.0,
            room: if tight { 24.0 } else { 600.0 },
            tight,
        }
    }

    /// From before the first icon to after the last one.
    fn pointers() -> impl Iterator<Item = f32> {
        (-120..460).map(|at| at as f32)
    }

    #[test]
    fn nothing_moves_until_it_starts() {
        for pointer in pointers() {
            for (place, seat) in Magnify::default()
                .seats(&row(8, false), pointer, 0.0)
                .into_iter()
                .enumerate()
            {
                assert_eq!((seat.size, seat.grown), (24.0, 0.0));
                assert!((seat.middle - place as f32 * 38.0).abs() < 0.01);
            }
        }
    }

    #[test]
    fn the_one_under_the_pointer_is_the_biggest() {
        let seats = Magnify::default().seats(&row(9, false), 4.0 * 38.0, 1.0);
        assert_eq!((seats[4].size, seats[4].middle), (48.0, 152.0));
        let sizes: Vec<f32> = seats.iter().map(|seat| seat.size).collect();
        assert!(sizes[..5].is_sorted(), "{sizes:?}");
        assert_eq!((sizes[1], sizes[7]), (24.0, 24.0), "they are too far");
        assert!(sizes[2] > 24.0 && sizes[3] > sizes[2]);
        let one = Magnify::default().with_reach(1);
        let seats = one.seats(&row(9, false), 4.0 * 38.0, 1.0);
        assert!((seats[2].size - 24.0).abs() < 0.01);
    }

    #[test]
    fn no_icon_goes_over_another() {
        for (size, reach, tight, count) in [
            (48, 2, false, 8),
            (64, 3, false, 8),
            (64, 3, true, 8),
            (64, 3, true, 2),
            (28, 1, true, 3),
        ] {
            let magnify = Magnify::default().with_size(size).with_reach(reach);
            for pointer in pointers() {
                let seats = magnify.seats(&row(count, tight), pointer, 1.0);
                for pair in seats.windows(2) {
                    let apart = pair[1].middle - pair[0].middle;
                    let least = f32::midpoint(pair[0].size, pair[1].size);
                    assert!(apart >= least + GAP - 0.01, "{size} {pointer}: {seats:?}");
                }
                let start = seats[0].middle - seats[0].size / 2.0;
                assert!(start >= -12.0 - ENDS - 0.01, "{size} {pointer}: {seats:?}");
            }
        }
    }

    #[test]
    fn nothing_jumps_while_the_pointer_moves() {
        for (tight, size) in [(false, 48), (true, 48), (false, 64), (true, 64)] {
            let magnify = Magnify::default().with_size(size);
            let mut before: Option<Vec<Seat>> = None;
            for pointer in pointers() {
                let seats = magnify.seats(&row(8, tight), pointer, 1.0);
                for (was, now) in before.iter().flatten().zip(&seats) {
                    assert!((was.size - now.size).abs() < 2.0, "{pointer}");
                    assert!((was.middle - now.middle).abs() < 4.0, "{pointer}");
                }
                before = Some(seats);
            }
        }
    }

    #[test]
    fn the_icons_stay_before_what_follows_them() {
        for pointer in pointers() {
            let seats = Magnify::default().seats(&row(8, true), pointer, 1.0);
            let last = seats[7].middle + seats[7].size / 2.0;
            assert!(last <= 7.0 * 38.0 + 12.0 + 24.0 + ENDS + 0.01, "{last}");
        }
    }

    #[test]
    fn a_far_pointer_does_nothing() {
        let (magnify, row) = (Magnify::default(), row(8, false));
        assert!(magnify.reaches(&row, 100.0));
        assert!(magnify.reaches(&row, -50.0));
        assert!(!magnify.reaches(&row, 900.0));
        let none = Row { count: 0, ..row };
        assert!(!magnify.reaches(&none, 0.0));
        assert_eq!(magnify.seats(&none, 0.0, 1.0), []);
        let one = Row { count: 1, ..row };
        assert_eq!(magnify.seats(&one, 0.0, 1.0)[0].size, 48.0);
    }

    #[test]
    fn a_big_icon_does_not_get_smaller() {
        let row = Row {
            icon: 56.0,
            step: 70.0,
            ..row(4, false)
        };
        for seat in Magnify::default().seats(&row, 70.0, 1.0) {
            assert_eq!(seat.size, 56.0);
        }
    }
}
