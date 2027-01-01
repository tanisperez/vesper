//! How the windows move when they open, close or change of place: what the user chooses, and where everything is at
//! each moment.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::layout::Area;

/// The times that can be chosen, in milliseconds.
pub const LEAST: u32 = 50;
pub const MOST: u32 = 1000;
pub const STEP: u32 = 10;

/// How big a window is before it opens, and after it closes.
const APPEARS: f64 = 0.95;
/// The same over its icon.
const IN_ICON: f64 = 0.05;

/// What moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion {
    Open,
    Close,
    /// Also when it comes back.
    Minimize,
    /// To another place of the screen, with another size.
    Place,
    /// To another desktop.
    Desktop,
    /// The icons of the bar, which grow under the pointer.
    Icons,
}

impl Motion {
    pub const ALL: [Self; 6] = [
        Self::Open,
        Self::Close,
        Self::Minimize,
        Self::Place,
        Self::Desktop,
        Self::Icons,
    ];

    /// Its name in the settings.
    pub fn key(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Close => "close",
            Self::Minimize => "minimize",
            Self::Place => "place",
            Self::Desktop => "desktop",
            Self::Icons => "icons",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|motion| motion.key() == key)
    }
}

/// One of them, as the user wants it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timed {
    pub on: bool,
    /// In milliseconds. It stays while it is off.
    pub time: u32,
}

/// All of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Motions {
    /// Without it nothing moves, whatever each one says.
    pub on: bool,
    each: [Timed; Motion::ALL.len()],
}

impl Default for Motions {
    fn default() -> Self {
        Self {
            on: true,
            each: [180, 140, 220, 200, 350, 150].map(|time| Timed { on: true, time }),
        }
    }
}

impl Motions {
    pub fn of(&self, motion: Motion) -> Timed {
        self.each[motion as usize]
    }

    /// With a time that can be chosen.
    pub fn set(&mut self, motion: Motion, timed: Timed) {
        let time = timed.time.clamp(LEAST, MOST);
        self.each[motion as usize] = Timed { time, ..timed };
    }

    /// How long it takes, or nothing when it happens at once.
    pub fn time(&self, motion: Motion) -> Option<Duration> {
        let timed = self.of(motion);
        (self.on && timed.on).then(|| Duration::from_millis(u64::from(timed.time)))
    }
}

/// How much of the way is done at a part of the time: fast first, and slow at the end. It is the curve
/// `cubic-bezier(.2, .8, .2, 1)`.
pub fn ease(part: f64) -> f64 {
    if part <= 0.0 || part >= 1.0 {
        return part.clamp(0.0, 1.0);
    }
    let curve = |first: f64, second: f64, at: f64| {
        let rest = 1.0 - at;
        3.0 * rest * rest * at * first + 3.0 * rest * at * at * second + at * at * at
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..24 {
        let middle = f64::midpoint(low, high);
        if curve(0.2, 0.2, middle) < part {
            low = middle;
        } else {
            high = middle;
        }
    }
    curve(0.8, 1.0, low)
}

fn between(from: f64, to: f64, part: f64) -> f64 {
    from + (to - from) * part
}

/// How a window is seen at a moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// 0 is not seen at all.
    pub alpha: f64,
}

impl Look {
    /// As it is when nothing moves.
    pub fn still(area: Area) -> Self {
        Self {
            x: f64::from(area.x),
            y: f64::from(area.y),
            width: f64::from(area.width),
            height: f64::from(area.height),
            alpha: 1.0,
        }
    }

    /// Before it opens, and after it closes.
    pub fn gone(self) -> Self {
        let middle = (self.x + self.width / 2.0, self.y + self.height / 2.0);
        self.around(middle, APPEARS)
    }

    /// Inside of its icon, whose middle is that point.
    pub fn in_icon(self, icon: (f64, f64)) -> Self {
        self.around(icon, IN_ICON)
    }

    fn around(self, (x, y): (f64, f64), scale: f64) -> Self {
        let (width, height) = (self.width * scale, self.height * scale);
        Self {
            x: x - width / 2.0,
            y: y - height / 2.0,
            width,
            height,
            alpha: 0.0,
        }
    }

    /// On its way to another one.
    pub fn toward(self, to: Self, part: f64) -> Self {
        Self {
            x: between(self.x, to.x, part),
            y: between(self.y, to.y, part),
            width: between(self.width, to.width, part),
            height: between(self.height, to.height, part),
            alpha: between(self.alpha, to.alpha, part),
        }
    }
}

/// The desktops are one beside the other, and the screen shows the one at a position, or parts of two.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    /// Where the screen was when it started to move, in desktops.
    pub from: f64,
    /// A desktop that is seen in the place of another, so a far one is as near as the one beside: the place, and
    /// which one is there.
    pub instead: Option<(usize, usize)>,
}

impl Strip {
    /// From a desktop, or from the middle of a change, to another one.
    pub fn change(at: f64, was: usize, to: usize) -> Self {
        let far = to as f64 - at;
        if far.abs() < 2.0 {
            return Self {
                from: at,
                instead: None,
            };
        }
        let beside = if far > 0.0 { to - 1 } else { to + 1 };
        Self {
            from: beside as f64,
            instead: Some((beside, was)),
        }
    }

    /// The desktops that are seen from a position, and how far each one is, in screens.
    pub fn seen(&self, at: f64, count: usize) -> Vec<(usize, f64)> {
        let places = (0..count).map(|place| (place, place as f64 - at));
        let places = places.filter(|(_, far)| far.abs() < 1.0);
        let known = |place| match self.instead {
            Some((there, desktop)) if there == place => desktop,
            _ => place,
        };
        places.map(|(place, far)| (known(place), far)).collect()
    }
}

/// How much of its way is left at the end of the time of a [`Glide`]: `e` to the minus this. Less than a pixel.
const RESTS: f64 = 10.0;

/// Goes to a desktop from any place and at any speed, without a jump in any of them, and never goes past it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    from: f64,
    to: f64,
    /// Both in desktops and seconds.
    speed: f64,
    pull: f64,
}

impl Glide {
    /// `speed` is the one that it has already, in desktops for each second.
    pub fn new(from: f64, to: f64, speed: f64, time: Duration) -> Self {
        let left = to - from;
        let pull = RESTS / time.as_secs_f64();
        // One that comes fast arrives before, and does not brake at once.
        let pull = match speed * left > 0.0 {
            true => pull.max(speed / left),
            false => pull,
        };
        Self {
            from,
            to,
            speed,
            pull,
        }
    }

    /// Where it is after some seconds.
    pub fn at(&self, since: f64) -> f64 {
        let left = self.from - self.to;
        let push = self.speed + self.pull * left;
        self.to + (left + push * since) * (-self.pull * since).exp()
    }

    pub fn speed_at(&self, since: f64) -> f64 {
        let left = self.from - self.to;
        let push = self.speed + self.pull * left;
        (push - self.pull * (left + push * since)) * (-self.pull * since).exp()
    }
}

/// How far the fingers go to change of desktop, in the units of the touchpads without their acceleration. It is
/// about three centimeters.
const WIDTH: f64 = 400.0;
/// Before this the fingers are not going anywhere.
const DECIDES: f64 = 12.0;
/// A fast movement changes even if it is short, in units for each millisecond.
const FAST: f64 = 0.3;
/// The part of the way that is enough for a slow one.
const ENOUGH: f64 = 0.35;
/// The desktops go with the fingers until this part of the way. Then they go slower each time, and do not stop
/// against the next one.
const FREE: f64 = 0.6;
/// How much the first and the last desktop give.
const GIVES: f64 = 0.15;

/// Three fingers over the touchpad.
#[derive(Debug, Clone, Copy, Default)]
pub struct Swipe {
    moved: (f64, f64),
    /// To the right, in units for each millisecond.
    speed: f64,
    last: Option<u32>,
}

impl Swipe {
    pub fn moves(&mut self, (x, y): (f64, f64), time: u32) {
        self.moved = (self.moved.0 + x, self.moved.1 + y);
        let since = self.last.map_or(0, |last| time.saturating_sub(last));
        if since > 0 {
            self.speed = between(self.speed, x / f64::from(since), 0.5);
        }
        self.last = Some(time);
    }

    /// Whether they go sideways, once it is known.
    pub fn sideways(&self) -> Option<bool> {
        let (x, y) = (self.moved.0.abs(), self.moved.1.abs());
        (x.max(y) >= DECIDES).then_some(x > y)
    }

    /// Where the screen is while they move, from a desktop.
    pub fn at(&self, from: usize, count: usize) -> f64 {
        self.place(from, count).0
    }

    /// The same, and how many desktops it goes for each one of the fingers.
    fn place(&self, from: usize, count: usize) -> (f64, f64) {
        let far = -self.moved.0 / WIDTH;
        let past = (far.abs() - FREE).max(0.0) / (1.0 - FREE);
        let slower = (-past).exp();
        let soft = far.abs().min(FREE) + (1.0 - FREE) * (1.0 - slower);
        let last = count.saturating_sub(1) as f64;
        let at = from as f64 + soft * far.signum();
        let edge = at.clamp(0.0, last);
        match at == edge {
            true => (at, slower),
            false => (edge + (at - edge) * GIVES, slower * GIVES),
        }
    }

    /// The speed when they leave, which is none if they were still before.
    fn speed(&self, time: u32) -> f64 {
        let still = self.last.is_none_or(|last| time.saturating_sub(last) > 80);
        if still { 0.0 } else { self.speed }
    }

    /// How fast the screen goes when they leave, in desktops for each second.
    pub fn leaves(&self, from: usize, count: usize, time: u32) -> f64 {
        -self.speed(time) * 1000.0 / WIDTH * self.place(from, count).1
    }

    /// The desktop that they leave, at a time.
    pub fn end(&self, from: usize, count: usize, time: u32) -> usize {
        let far = -self.moved.0 / WIDTH;
        let goes = match self.speed(time) {
            speed if speed.abs() >= FAST => -speed.signum(),
            _ if far.abs() >= ENOUGH => far.signum(),
            _ => 0.0,
        };
        // A fast one that only comes back from the other side leaves the same desktop.
        let goes = if goes * far < 0.0 { 0.0 } else { goes };
        let last = count.saturating_sub(1);
        match goes {
            goes if goes > 0.0 => (from + 1).min(last),
            goes if goes < 0.0 => from.saturating_sub(1),
            _ => from,
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn it_is_fast_first() {
        assert_eq!((ease(0.0), ease(1.0), ease(7.0)), (0.0, 1.0, 1.0));
        let parts: Vec<f64> = (0..=20).map(|part| ease(f64::from(part) / 20.0)).collect();
        assert!(parts.is_sorted(), "{parts:?}");
        assert!((0.75..0.85).contains(&ease(0.3)), "{}", ease(0.3));
    }

    #[test]
    fn what_is_off_takes_no_time() {
        let mut motions = Motions::default();
        assert_eq!(motions.time(Motion::Open), Some(Duration::from_millis(180)));
        let off = Timed { on: false, time: 7 };
        motions.set(Motion::Open, off);
        assert_eq!(motions.of(Motion::Open).time, LEAST);
        assert_eq!(motions.time(Motion::Open), None);
        assert!(motions.time(Motion::Close).is_some());
        motions.on = false;
        assert_eq!(motions.time(Motion::Close), None);
    }

    #[test]
    fn a_window_opens_from_its_middle_and_goes_to_its_icon() {
        let still = Look::still(Area::new(100, 100, 200, 100));
        let gone = still.gone();
        assert_eq!((gone.x, gone.y, gone.alpha), (105.0, 102.5, 0.0));
        let icon = still.in_icon((20.0, 10.0));
        assert_eq!((icon.x, icon.y), (15.0, 7.5));
        assert_eq!(gone.toward(still, 1.0), still);
        assert_eq!(gone.toward(still, 0.5).alpha, 0.5);
    }

    #[test]
    fn a_far_desktop_is_as_near_as_the_one_beside() {
        let near = Strip::change(0.0, 0, 1);
        assert_eq!(near.seen(0.5, 4), [(0, -0.5), (1, 0.5)]);
        let far = Strip::change(0.0, 0, 3);
        assert_eq!(far.from, 2.0);
        assert_eq!(far.seen(2.5, 4), [(0, -0.5), (3, 0.5)]);
        let back = Strip::change(3.0, 3, 0);
        assert_eq!(back.seen(0.75, 4), [(0, -0.75), (3, 0.25)]);
        assert_eq!(far.seen(3.0, 4), [(3, 0.0)]);
        // A second one before the first ends goes on from there.
        assert_eq!(Strip::change(0.4, 1, 2).from, 0.4);
    }

    #[test]
    fn the_fingers_take_the_desktops_with_them() {
        let mut swipe = Swipe::default();
        swipe.moves((-6.0, 1.0), 0);
        assert_eq!(swipe.sideways(), None);
        swipe.moves((-94.0, 0.0), 1000);
        assert_eq!(swipe.sideways(), Some(true));
        assert_eq!(swipe.at(0, 3), 0.25);
        assert_eq!(swipe.end(0, 3, 1010), 0, "slow and short");
        swipe.moves((-60.0, 0.0), 2000);
        assert_eq!(swipe.end(0, 3, 2010), 1, "slow and long");
        assert_eq!(swipe.end(2, 3, 2010), 2, "there is no other");
        assert!(swipe.at(2, 3) < 2.1);
    }

    #[test]
    fn the_desktops_do_not_stop_against_the_next_one() {
        let mut swipe = Swipe::default();
        let mut steps = Vec::new();
        let mut before = swipe.at(1, 3);
        for turn in 0..20 {
            swipe.moves((-50.0, 0.0), turn * 10);
            let at = swipe.at(1, 3);
            steps.push(at - before);
            before = at;
        }
        assert!(before > 1.95 && before < 2.0, "{before}");
        assert!(steps.iter().all(|step| *step > 0.0), "{steps:?}");
        assert!(steps.is_sorted_by(|a, b| *b <= a + 1e-9), "{steps:?}");
        assert!(swipe.leaves(1, 3, 195) < 1.0, "almost there, almost still");
        assert_eq!(swipe.leaves(1, 3, 900), 0.0);
    }

    #[test]
    fn a_glide_goes_on_as_it_came() {
        let time = Duration::from_millis(350);
        for (from, speed) in [(0.0, 0.0), (0.3, 8.0), (0.3, 60.0), (0.9, 5.0), (0.4, -6.0)] {
            let glide = Glide::new(from, 1.0, speed, time);
            assert!((glide.at(0.0) - from).abs() < 1e-9);
            assert!((glide.speed_at(0.0) - speed).abs() < 1e-9);
            let places: Vec<f64> = (0..=35)
                .map(|turn| glide.at(f64::from(turn) / 100.0))
                .collect();
            assert!(places.iter().all(|at| *at <= 1.0), "{places:?}");
            assert!((1.0 - glide.at(0.35)).abs() < 0.001, "{places:?}");
            assert!(speed < 0.0 || places.is_sorted(), "{places:?}");
        }
    }

    #[test]
    fn a_fast_movement_is_enough() {
        let mut swipe = Swipe::default();
        for turn in 0..5 {
            swipe.moves((15.0, 0.0), turn * 10);
        }
        assert_eq!(swipe.end(1, 3, 45), 0);
        assert_eq!(swipe.end(1, 3, 500), 1, "they stopped before");
        assert_eq!(swipe.end(0, 3, 45), 0);
    }

    #[test]
    fn up_and_down_is_not_for_the_desktops() {
        let mut swipe = Swipe::default();
        swipe.moves((3.0, -30.0), 0);
        assert_eq!(swipe.sideways(), Some(false));
    }
}
