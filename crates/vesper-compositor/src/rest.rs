//! What happens when nobody uses the computer: the screens go off, and the session is locked.

use std::time::{Duration, Instant};

use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::wayland::seat::WaylandFocus as _;

use crate::input::root;
use crate::state::Vesper;

/// The time that a locked screen is on. Nobody is working there.
const LOCKED: Duration = Duration::from_secs(60);
/// The same for the login, where somebody may be choosing who enters.
const LOGIN: Duration = Duration::from_secs(5 * 60);

pub struct Rest {
    /// The screens go off after this time. `None` is never, and until the settings are known.
    after: Option<Duration>,
    /// Whether the session is locked then.
    lock: bool,
    /// When somebody did something.
    last: Instant,
    off: bool,
    timer: Option<RegistrationToken>,
}

impl Default for Rest {
    fn default() -> Self {
        Self {
            after: None,
            lock: false,
            last: Instant::now(),
            off: false,
            timer: None,
        }
    }
}

impl Rest {
    pub fn is_off(&self) -> bool {
        self.off
    }

    fn limit(&self, locked: bool, login: bool) -> Option<Duration> {
        match (locked, login) {
            (true, true) => Some(LOGIN),
            (true, false) => self.after.map(|after| after.min(LOCKED)),
            (false, _) => self.after,
        }
    }
}

impl Vesper {
    pub fn set_rest(&mut self, after: Option<Duration>, lock: bool) {
        self.rest.after = after;
        self.rest.lock = lock;
        self.in_use();
    }

    /// Somebody did something. It is told for each move of the pointer, so the timer is left as it is and looks at
    /// the time when it ends. Whether the screens were off.
    pub fn used(&mut self) -> bool {
        self.rest.last = Instant::now();
        if !self.rest.off {
            return false;
        }
        self.in_use();
        true
    }

    /// Turns the screens on, and counts the time from now.
    pub fn in_use(&mut self) {
        self.rest.last = Instant::now();
        if std::mem::take(&mut self.rest.off) {
            log::info!("the screens are on");
            for screen in &mut self.screens {
                screen.waiting = false;
            }
            self.changed();
        }
        if let Some(timer) = self.rest.timer.take() {
            self.handle.remove(timer);
        }
        let Some(limit) = self.rest_limit() else {
            return;
        };
        let timer = Timer::from_duration(limit);
        let waiting = self
            .handle
            .insert_source(timer, |_, (), state| state.rest_or_wait());
        match waiting {
            Ok(timer) => self.rest.timer = Some(timer),
            Err(error) => log::error!("the screens stay on: {error}"),
        }
    }

    fn rest_limit(&self) -> Option<Duration> {
        self.rest.limit(self.lock.is_on(), self.lock.is_login())
    }

    fn rest_or_wait(&mut self) -> TimeoutAction {
        let Some(limit) = self.rest_limit() else {
            self.rest.timer = None;
            return TimeoutAction::Drop;
        };
        if self.is_kept_on() {
            self.rest.last = Instant::now();
        }
        let left = limit.saturating_sub(self.rest.last.elapsed());
        if !left.is_zero() {
            return TimeoutAction::ToDuration(left);
        }
        // It ends with this answer, so nobody has to take it away.
        self.rest.timer = None;
        if self.rest.lock {
            self.lock();
        }
        if let Some(timer) = self.rest.timer.take() {
            self.handle.remove(timer);
        }
        log::info!("the screens are off");
        self.rest.off = true;
        self.changed();
        if let Some(backend) = &mut self.backend {
            backend.turn_off();
        }
        TimeoutAction::Drop
    }

    /// Whether a program that is in sight asks for it, as a video does. The lock hides them all.
    pub fn is_kept_on(&self) -> bool {
        !self.lock.is_on() && self.awake.iter().any(|surface| self.is_in_sight(surface))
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

    #[test]
    fn a_locked_screen_goes_off_before() {
        let rest = |minutes: Option<u64>| Rest {
            after: minutes.map(|minutes| Duration::from_secs(60 * minutes)),
            ..Rest::default()
        };
        let ten = Duration::from_secs(600);
        assert_eq!(rest(Some(10)).limit(false, false), Some(ten));
        assert_eq!(rest(Some(10)).limit(true, false), Some(LOCKED));
        assert_eq!(rest(None).limit(true, false), None, "never is never");
        assert_eq!(rest(None).limit(true, true), Some(LOGIN));
    }
}
