//! What happens when nobody uses the computer: the screens lose light and go off, the session is locked, and the
//! shell hears that the computer may sleep.

use std::time::{Duration, Instant};

use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::wayland::seat::WaylandFocus as _;
use vesper_core::energy::Times;
use vesper_core::link::Event;

use crate::input::root;
use crate::state::Vesper;

/// The time that the login is on. Somebody may be choosing who enters.
const LOGIN: Duration = Duration::from_secs(5 * 60);
/// The least for a locked screen that somebody touched, to write the password.
const WRITING: Duration = Duration::from_secs(15);
/// How long a screen that goes off at once shows the lock.
const SHOWN: Duration = Duration::from_secs(1);
/// The shell may not let the computer sleep, as with music. It is told again after this time.
const AGAIN: Duration = Duration::from_secs(60);

pub struct Rest {
    /// Nothing happens until the settings are known.
    times: Times,
    /// The user asked to keep everything on.
    kept_on: bool,
    /// When somebody did something.
    last: Instant,
    dimmed: bool,
    off: bool,
    /// How long nobody had used the computer when the shell was last told that it may sleep.
    told: Option<Duration>,
    timer: Option<RegistrationToken>,
}

impl Default for Rest {
    fn default() -> Self {
        Self {
            times: Times::default(),
            kept_on: false,
            last: Instant::now(),
            dimmed: false,
            off: false,
            told: None,
            timer: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Dim,
    Lock,
    Off,
    Suspend,
}

impl Rest {
    pub fn is_off(&self) -> bool {
        self.off
    }

    /// What comes next, and after how long without use.
    fn next(&self, locked: bool, login: bool) -> Option<(Stage, Duration)> {
        let time = |seconds: u32| Duration::from_secs(seconds.into());
        let off = match (login, locked) {
            (true, _) => Some(LOGIN),
            (false, true) => Some(time(self.times.screen_off_locked).max(WRITING)),
            (false, false) => self.times.screen_off.map(time),
        };
        let dim = self.times.dim.filter(|_| !locked && !self.dimmed);
        let lock = self.times.lock_after.filter(|_| !locked && !login);
        let suspend = self.times.suspend.filter(|_| !login).map(time);
        let stages = [
            (Stage::Dim, dim.map(time).filter(|_| !self.off)),
            (Stage::Lock, lock.map(time)),
            (Stage::Off, off.filter(|_| !self.off)),
            (
                Stage::Suspend,
                suspend.map(|suspend| self.told.map_or(suspend, |told| told + AGAIN)),
            ),
        ];
        let stages = stages.into_iter();
        stages
            .filter_map(|(stage, at)| Some((stage, at?)))
            .min_by_key(|(_, at)| *at)
    }
}

impl Vesper {
    pub fn set_rest(&mut self, times: Times) {
        self.rest.times = times;
        self.wait_to_rest();
    }

    /// Until the user says another thing.
    pub fn keep_on(&mut self, on: bool) {
        self.rest.kept_on = on;
        self.in_use();
    }

    /// Somebody did something. It is told for each move of the pointer, so the timer is left as it is and looks at
    /// the time when it ends. Whether the screens were off.
    pub fn used(&mut self) -> bool {
        self.rest.last = Instant::now();
        let off = self.rest.off;
        if off || self.rest.dimmed || self.rest.told.is_some() {
            self.in_use();
        }
        off
    }

    /// Turns the screens on, and counts the time from now.
    pub fn in_use(&mut self) {
        self.rest.last = Instant::now();
        self.rest.told = None;
        if std::mem::take(&mut self.rest.off) {
            log::info!("the screens are on");
            for screen in &mut self.screens {
                screen.waiting = false;
            }
            self.changed();
        }
        if std::mem::take(&mut self.rest.dimmed) {
            self.link.tell(Event::Dim(false));
        }
        self.wait_to_rest();
    }

    /// A locked screen that goes off at once does it when the lock was seen.
    pub fn rest_when_locked(&mut self) {
        let before = WRITING - SHOWN;
        if self.rest.times.screen_off_locked == 0
            && let Some(last) = Instant::now().checked_sub(before)
        {
            self.rest.last = last;
            self.wait_to_rest();
        }
    }

    fn next_rest(&self) -> Option<(Stage, Duration)> {
        self.rest.next(self.lock.is_on(), self.lock.is_login())
    }

    fn wait_to_rest(&mut self) {
        if let Some(timer) = self.rest.timer.take() {
            self.handle.remove(timer);
        }
        let Some((_, at)) = self.next_rest() else {
            return;
        };
        let timer = Timer::from_duration(at.saturating_sub(self.rest.last.elapsed()));
        let waiting = self.handle.insert_source(timer, |_, (), state| {
            // It ends with this answer, so nobody has to take it away.
            state.rest.timer = None;
            state.rest_now();
            TimeoutAction::Drop
        });
        match waiting {
            Ok(timer) => self.rest.timer = Some(timer),
            Err(error) => log::error!("the screens stay on: {error}"),
        }
    }

    fn rest_now(&mut self) {
        if self.is_kept_on() {
            return self.in_use();
        }
        while let Some((stage, at)) = self.next_rest() {
            let idle = self.rest.last.elapsed();
            if idle < at {
                break;
            }
            match stage {
                Stage::Dim => {
                    self.rest.dimmed = true;
                    self.link.tell(Event::Dim(true));
                }
                Stage::Lock => self.lock_unused(),
                Stage::Off => self.turn_screens_off(),
                Stage::Suspend => {
                    log::info!("nobody uses the computer");
                    self.rest.told = Some(idle);
                    self.link.tell(Event::Unused);
                }
            }
        }
        self.wait_to_rest();
    }

    /// The lock counts as use, and nobody did anything.
    fn lock_unused(&mut self) {
        let (last, told, dimmed) = (self.rest.last, self.rest.told, self.rest.dimmed);
        self.rest.dimmed = false;
        self.lock();
        (self.rest.last, self.rest.told, self.rest.dimmed) = (last, told, dimmed);
    }

    /// Until somebody does something.
    pub fn turn_screens_off(&mut self) {
        if self.rest.times.lock {
            self.lock_unused();
        }
        log::info!("the screens are off");
        self.rest.off = true;
        self.changed();
        if let Some(backend) = &mut self.backend {
            backend.turn_off();
        }
        self.wait_to_rest();
    }

    /// Whether the user asked for it, or a program that is in sight, as a video does. The lock hides them all.
    pub fn is_kept_on(&self) -> bool {
        let asks = |surface| self.is_in_sight(surface);
        self.rest.kept_on || !self.lock.is_on() && self.awake.iter().any(asks)
    }

    fn is_in_sight(&self, surface: &WlSurface) -> bool {
        let root = root(surface);
        let mut windows = self.space.elements();
        windows.any(|window| window.wl_surface().as_deref() == Some(&root))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn rest() -> Rest {
        let times = Times {
            dim: Some(60),
            screen_off: Some(120),
            screen_off_locked: 90,
            suspend: Some(300),
            lock: true,
            lock_after: None,
        };
        Rest {
            times,
            ..Rest::default()
        }
    }

    #[test]
    fn each_thing_comes_after_the_one_before() {
        let mut rest = rest();
        assert_eq!(rest.next(false, false), Some((Stage::Dim, seconds(60))));
        rest.dimmed = true;
        assert_eq!(rest.next(false, false), Some((Stage::Off, seconds(120))));
        rest.off = true;
        let suspend = |at| Some((Stage::Suspend, seconds(at)));
        assert_eq!(rest.next(true, false), suspend(300));
        rest.told = Some(seconds(301));
        assert_eq!(
            rest.next(true, false),
            suspend(361),
            "the shell did not do it"
        );
    }

    #[test]
    fn a_locked_screen_has_its_own_time() {
        let mut rest = rest();
        assert_eq!(rest.next(true, false), Some((Stage::Off, seconds(90))));
        rest.times.screen_off_locked = 0;
        assert_eq!(rest.next(true, false), Some((Stage::Off, WRITING)));
        assert_eq!(rest.next(true, true), Some((Stage::Off, LOGIN)));
    }

    #[test]
    fn the_lock_may_come_before_the_screens_go_off() {
        let mut rest = rest();
        rest.dimmed = true;
        rest.times.lock_after = Some(100);
        assert_eq!(rest.next(false, false), Some((Stage::Lock, seconds(100))));
        assert_eq!(rest.next(true, false), Some((Stage::Off, seconds(90))));
        assert_eq!(rest.next(false, true), Some((Stage::Off, LOGIN)));
    }

    #[test]
    fn never_is_never() {
        let mut rest = Rest::default();
        assert_eq!(rest.next(false, false), None);
        rest.off = true;
        assert_eq!(rest.next(true, false), None);
        assert_eq!(rest.next(true, true), None);
    }
}
