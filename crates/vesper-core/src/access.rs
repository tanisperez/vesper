//! Help for who cannot press several keys at once, hold them still, use a mouse or see something small.

use serde::{Deserialize, Serialize};

use crate::fields::{Fields, Place, Value, put};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    /// Shift, Control, Alt and the key of the start menu can be pressed one after another.
    pub sticky: bool,
    /// A key only counts after it is down for a while.
    pub slow: bool,
    /// The numbers at the right move the pointer.
    pub mouse: bool,
    /// Two keys make the screen bigger and smaller.
    pub zoom: bool,
}

impl Access {
    /// How long a slow key has to be down, in milliseconds.
    pub const SLOW: u64 = 300;
}

impl Fields for Access {
    fn fields(&self) -> Vec<(Place, Value)> {
        vec![
            (("accessibility", "sticky_keys"), self.sticky.into()),
            (("accessibility", "slow_keys"), self.slow.into()),
            (("accessibility", "mouse_keys"), self.mouse.into()),
            (("accessibility", "zoom"), self.zoom.into()),
        ]
    }

    fn set(&mut self, (_, key): Place, value: &Value) {
        match key {
            "sticky_keys" => put(&mut self.sticky, value.switch()),
            "slow_keys" => put(&mut self.slow, value.switch()),
            "mouse_keys" => put(&mut self.mouse, value.switch()),
            "zoom" => put(&mut self.zoom, value.switch()),
            _ => {}
        }
    }
}

/// A key by its code, and whether it goes down.
pub type Move = (u32, bool);

/// What a key does besides writing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    /// It changes what the others do.
    Modifier,
    /// The one of the start menu. Twice alone it opens it, so it never stays for good.
    Super,
}

/// The modifiers that stay down after they are let go: until another key with one press, and for good with two.
#[derive(Debug, Default)]
pub struct Sticky {
    held: Vec<(u32, bool)>,
    /// The one that is down, and nothing else happened since.
    alone: Option<u32>,
    /// The ones whose release was already told, or is not told.
    silent: Vec<u32>,
}

impl Sticky {
    /// The keys that the programs see for a real one, in order.
    pub fn key(&mut self, code: u32, kind: Kind, down: bool) -> Vec<Move> {
        if kind == Kind::Plain {
            let mut moves = vec![(code, down)];
            if down {
                moves.extend(self.used());
            }
            return moves;
        }
        if !down {
            if let Some(place) = self.silent.iter().position(|silent| *silent == code) {
                self.silent.remove(place);
                return Vec::new();
            }
            if self.alone.take() == Some(code) {
                self.held.push((code, false));
                return Vec::new();
            }
            return vec![(code, false)];
        }
        let Some(place) = self.held.iter().position(|(held, _)| *held == code) else {
            self.alone = Some(code);
            return vec![(code, true)];
        };
        self.silent.push(code);
        let (_, locked) = &mut self.held[place];
        if *locked || kind == Kind::Super {
            self.held.remove(place);
            return vec![(code, false)];
        }
        *locked = true;
        Vec::new()
    }

    /// Another key or a button was pressed with them.
    pub fn used(&mut self) -> Vec<Move> {
        self.alone = None;
        let (stay, go): (Vec<_>, Vec<_>) = self.held.iter().partition(|(_, locked)| *locked);
        self.held = stay;
        go.into_iter().map(|(code, _)| (code, false)).collect()
    }

    /// None stays.
    pub fn end(&mut self) -> Vec<Move> {
        let held = std::mem::take(&mut self.held);
        *self = Self::default();
        held.into_iter().map(|(code, _)| (code, false)).collect()
    }
}

/// What a number at the right of the keyboard does with the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pad {
    /// To each side, from -1 to 1.
    Move(i32, i32),
    Click,
    RightClick,
    /// The button stays down, to drag something, until it is let go.
    Hold,
    LetGo,
}

impl Pad {
    /// By the code of the kernel.
    pub fn of(code: u32) -> Option<Self> {
        Some(match code {
            71 => Self::Move(-1, -1),
            72 => Self::Move(0, -1),
            73 => Self::Move(1, -1),
            75 => Self::Move(-1, 0),
            77 => Self::Move(1, 0),
            79 => Self::Move(-1, 1),
            80 => Self::Move(0, 1),
            81 => Self::Move(1, 1),
            76 => Self::Click,
            74 => Self::RightClick,
            82 => Self::Hold,
            83 => Self::LetGo,
            _ => return None,
        })
    }
}

/// How fast the pointer goes, in pixels for each second, when its keys are down for some seconds: slow at first, to
/// reach something small, and then across the screen.
pub fn speed(seconds: f64) -> f64 {
    const SLOW: f64 = 80.0;
    const FAST: f64 = 1200.0;
    const TIME: f64 = 1.5;
    let part = (seconds / TIME).clamp(0.0, 1.0);
    SLOW + (FAST - SLOW) * part * part
}

/// The screen is this many times bigger after a key. It ends where it started.
pub fn zoomed(times: f64, bigger: bool) -> f64 {
    const STEP: f64 = 1.25;
    const MOST: f64 = 8.0;
    let times = if bigger { times * STEP } else { times / STEP };
    // The divisions do not come back to one by themselves.
    if times < 1.01 { 1.0 } else { times.min(MOST) }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const SHIFT: u32 = 42;
    const CONTROL: u32 = 29;
    const SUPER: u32 = 125;
    const A: u32 = 30;

    fn press(sticky: &mut Sticky, code: u32, kind: Kind) -> Vec<Move> {
        let mut moves = sticky.key(code, kind, true);
        moves.extend(sticky.key(code, kind, false));
        moves
    }

    #[test]
    fn a_modifier_stays_until_the_next_key() {
        let mut sticky = Sticky::default();
        assert_eq!(
            press(&mut sticky, CONTROL, Kind::Modifier),
            [(CONTROL, true)]
        );
        assert_eq!(press(&mut sticky, SHIFT, Kind::Modifier), [(SHIFT, true)]);
        let expected = [(A, true), (CONTROL, false), (SHIFT, false), (A, false)];
        assert_eq!(press(&mut sticky, A, Kind::Plain), expected);
        assert_eq!(press(&mut sticky, A, Kind::Plain), [(A, true), (A, false)]);
    }

    #[test]
    fn with_two_presses_it_stays_until_the_third() {
        let mut sticky = Sticky::default();
        assert_eq!(press(&mut sticky, SHIFT, Kind::Modifier), [(SHIFT, true)]);
        assert_eq!(press(&mut sticky, SHIFT, Kind::Modifier), []);
        assert_eq!(press(&mut sticky, A, Kind::Plain), [(A, true), (A, false)]);
        assert_eq!(press(&mut sticky, SHIFT, Kind::Modifier), [(SHIFT, false)]);
    }

    #[test]
    fn a_modifier_that_is_held_works_as_always() {
        let mut sticky = Sticky::default();
        assert_eq!(sticky.key(SHIFT, Kind::Modifier, true), [(SHIFT, true)]);
        assert_eq!(press(&mut sticky, A, Kind::Plain), [(A, true), (A, false)]);
        assert_eq!(sticky.key(SHIFT, Kind::Modifier, false), [(SHIFT, false)]);
        assert_eq!(sticky.end(), []);
    }

    #[test]
    fn the_start_menu_opens_with_two_presses() {
        let mut sticky = Sticky::default();
        assert_eq!(press(&mut sticky, SUPER, Kind::Super), [(SUPER, true)]);
        assert_eq!(press(&mut sticky, SUPER, Kind::Super), [(SUPER, false)]);
        press(&mut sticky, SUPER, Kind::Super);
        assert_eq!(sticky.end(), [(SUPER, false)]);
    }

    #[test]
    fn the_pointer_starts_slow_and_the_screen_comes_back() {
        assert!(speed(0.0) < 100.0 && speed(0.5) < 300.0 && speed(5.0) == 1200.0);
        let twice = zoomed(zoomed(1.0, true), true);
        assert_eq!(twice, 1.5625);
        assert_eq!(zoomed(zoomed(twice, false), false), 1.0);
        assert_eq!(zoomed(1.0, false), 1.0);
        assert_eq!(zoomed(8.0, true), 8.0);
    }
}
