//! The help for who cannot use the keys, the mouse or the screen as they are. The real keys go through here before
//! the desktop and the programs see them.

use std::time::{Duration, Instant};

use smithay::backend::input::{ButtonState, KeyState};
use smithay::input::keyboard::{Keycode, Keysym, ModifiersState};
use smithay::output::Output;
use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::Point;
use vesper_core::access::{Access, Kind, Move, Pad, Sticky, speed, zoomed};

use crate::state::Vesper;

/// How often the pointer moves while its keys are down.
const FRAME: Duration = Duration::from_millis(8);
/// The buttons of a mouse, as the kernel calls them.
const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;
/// The codes of XKB are 8 over the ones of the kernel.
const OVER: u32 = 8;

pub struct Helped {
    access: Access,
    sticky: Sticky,
    /// The slow keys that are down and do not count yet.
    slow: Vec<(Keycode, RegistrationToken)>,
    /// The numbers that move the pointer, and since when.
    pads: Vec<(u32, Pad)>,
    since: Instant,
    last: Instant,
    /// The button stays down because of its number.
    holding: bool,
    /// How many times bigger the screen with the pointer is.
    zoom: f64,
}

impl Default for Helped {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            access: Access::default(),
            sticky: Sticky::default(),
            slow: Vec::new(),
            pads: Vec::new(),
            since: now,
            last: now,
            holding: false,
            zoom: 1.0,
        }
    }
}

fn kind(code: Keycode) -> Kind {
    match code.raw().saturating_sub(OVER) {
        // Both Control, both Shift, Alt and the one at the right.
        29 | 97 | 42 | 54 | 56 | 100 => Kind::Modifier,
        125 | 126 => Kind::Super,
        _ => Kind::Plain,
    }
}

impl Vesper {
    pub fn set_access(&mut self, access: Access) {
        let before = std::mem::replace(&mut self.helped.access, access);
        if before.sticky && !access.sticky {
            let moves = self.helped.sticky.end();
            self.tell_keys(moves, self.now(), false);
        }
        if before.mouse && !access.mouse {
            self.helped.pads.clear();
            self.let_button_go();
        }
        if !access.zoom {
            self.helped.zoom = 1.0;
        }
        self.changed();
    }

    /// Nobody knows which keys are down, because they are of another session.
    pub fn forget_keys(&mut self) {
        for (_, timer) in std::mem::take(&mut self.helped.slow) {
            self.handle.remove(timer);
        }
        self.helped.pads.clear();
        self.let_button_go();
        let moves = self.helped.sticky.end();
        self.tell_keys(moves, self.now(), false);
    }

    fn now(&self) -> u32 {
        self.clock.now().as_millis()
    }

    /// A key of the keyboard. What it does may come later, or never.
    pub fn real_key(&mut self, code: Keycode, state: KeyState, time: u32, woke: bool) {
        if !self.helped.access.slow {
            return self.quick_key(code, state, time, woke);
        }
        let waiting = &mut self.helped.slow;
        if let Some(place) = waiting.iter().position(|(slow, _)| *slow == code) {
            // It was not down for long enough, so it was a mistake.
            let (_, timer) = waiting.remove(place);
            self.handle.remove(timer);
            return;
        }
        if state == KeyState::Released {
            return self.quick_key(code, state, time, woke);
        }
        let timer = Timer::from_duration(Duration::from_millis(Access::SLOW));
        let timer = self.handle.insert_source(timer, move |_, (), state| {
            state.helped.slow.retain(|(slow, _)| *slow != code);
            let time = state.now();
            state.quick_key(code, KeyState::Pressed, time, woke);
            TimeoutAction::Drop
        });
        match timer {
            Ok(timer) => self.helped.slow.push((code, timer)),
            Err(error) => log::warn!("a slow key is lost: {error}"),
        }
    }

    fn quick_key(&mut self, code: Keycode, state: KeyState, time: u32, woke: bool) {
        // A password may have numbers.
        if self.helped.access.mouse && !self.lock.is_on() && self.pad(code, state, time) {
            return;
        }
        if !self.helped.access.sticky {
            return self.key(code, state, time, woke);
        }
        let down = state == KeyState::Pressed;
        let moves = self.helped.sticky.key(code.raw(), kind(code), down);
        self.tell_keys(moves, time, woke);
    }

    fn tell_keys(&mut self, moves: Vec<Move>, time: u32, woke: bool) {
        for (code, down) in moves {
            let state = match down {
                true => KeyState::Pressed,
                false => KeyState::Released,
            };
            self.key(code.into(), state, time, woke);
        }
    }

    /// The keys that stay are for one click too.
    pub fn end_sticky_click(&mut self, state: ButtonState, time: u32) {
        if self.helped.access.sticky && state == ButtonState::Released {
            let moves = self.helped.sticky.used();
            self.tell_keys(moves, time, false);
        }
    }

    /// Whether a key is one of the numbers that move the pointer.
    fn pad(&mut self, code: Keycode, state: KeyState, time: u32) -> bool {
        let Some(pad) = Pad::of(code.raw().saturating_sub(OVER)) else {
            return false;
        };
        let pressed = state == KeyState::Pressed;
        match pad {
            Pad::Move(..) => self.move_with(code.raw(), pad, pressed),
            Pad::Click | Pad::RightClick => {
                let button = if pad == Pad::Click { LEFT } else { RIGHT };
                let state = match pressed {
                    true => ButtonState::Pressed,
                    false => ButtonState::Released,
                };
                self.button(button, state, time);
                self.end_sticky_click(state, time);
            }
            Pad::Hold if pressed && !self.helped.holding => {
                self.helped.holding = true;
                self.button(LEFT, ButtonState::Pressed, time);
            }
            Pad::LetGo if pressed => self.let_button_go(),
            Pad::Hold | Pad::LetGo => {}
        }
        true
    }

    fn let_button_go(&mut self) {
        if std::mem::take(&mut self.helped.holding) {
            let time = self.now();
            self.button(LEFT, ButtonState::Released, time);
            self.end_sticky_click(ButtonState::Released, time);
        }
    }

    fn move_with(&mut self, code: u32, pad: Pad, pressed: bool) {
        let was = self.helped.pads.is_empty();
        self.helped.pads.retain(|(other, _)| *other != code);
        if !pressed {
            return;
        }
        self.helped.pads.push((code, pad));
        if !was {
            return;
        }
        let now = Instant::now();
        self.helped.since = now;
        // The first press already moves it a little.
        self.helped.last = now - FRAME;
        let timer = self
            .handle
            .insert_source(Timer::immediate(), |_, (), state| state.keep_moving());
        if let Err(error) = timer {
            log::warn!("the pointer does not move with the keys: {error}");
        }
    }

    fn keep_moving(&mut self) -> TimeoutAction {
        let (mut x, mut y) = (0, 0);
        for (_, pad) in &self.helped.pads {
            if let Pad::Move(right, down) = pad {
                (x, y) = (x + right, y + down);
            }
        }
        if self.helped.pads.is_empty() {
            return TimeoutAction::Drop;
        }
        let now = Instant::now();
        let passed = (now - self.helped.last).as_secs_f64();
        self.helped.last = now;
        let far = speed((now - self.helped.since).as_secs_f64()) * passed;
        let (x, y) = (f64::from(x.signum()), f64::from(y.signum()));
        // As fast to a corner as to a side.
        let far = far / x.hypot(y).max(1.0);
        let to = self.pointer.current_location() + Point::from((x * far, y * far));
        let to = self.inside(to);
        self.used();
        self.changed();
        let time = self.now();
        self.pointer_to(to, time);
        TimeoutAction::ToDuration(FRAME)
    }

    /// Whether a key makes the screen bigger, with the one of the start menu held.
    pub fn zooms(&self, modifiers: &ModifiersState, key: Keysym) -> Option<bool> {
        if !self.helped.access.zoom || !modifiers.logo || modifiers.ctrl || modifiers.alt {
            return None;
        }
        match key {
            Keysym::plus | Keysym::equal | Keysym::KP_Add => Some(true),
            Keysym::minus | Keysym::KP_Subtract => Some(false),
            _ => None,
        }
    }

    pub fn zoom(&mut self, bigger: bool) {
        self.helped.zoom = zoomed(self.helped.zoom, bigger);
        self.changed();
    }

    /// How many times bigger a screen is, when it is.
    pub fn zoom_of(&self, output: &Output) -> Option<f64> {
        let here = self.output_in_use().as_ref() == Some(output);
        Some(self.helped.zoom).filter(|zoom| here && *zoom > 1.0)
    }
}
