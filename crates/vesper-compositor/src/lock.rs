//! The lock and the login: while one of them is on, only the program that draws it is seen and has the keyboard,
//! the pointer and the screens. The compositor starts that program, and knows it by its number.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use smithay::desktop::LayerSurface;
use smithay::input::pointer::CursorImageStatus;
use smithay::reexports::calloop::channel::{self, Event as Received};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_server::Resource as _;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::SERIAL_COUNTER;
use vesper_core::link::{Event, Request, UNLOCKED, Waiting};

use crate::link::Link;
use crate::state::Vesper;

/// Where the services of a session are.
const SERVICES_OF_USER: &str = "DBUS_SESSION_BUS_ADDRESS";
/// Before it starts again when it fails.
const AGAIN: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Lock,
    /// Nobody has entered yet, and the compositor ends when somebody does.
    Login,
}

#[derive(Default)]
pub struct Lock {
    on: bool,
    kind: Kind,
    /// The number of the program that draws it.
    program: Option<u32>,
    pub link: Link,
    /// The notices that wait, without what they say.
    waiting: Vec<Waiting>,
}

impl Lock {
    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn is_login(&self) -> bool {
        self.kind == Kind::Login
    }
}

impl Vesper {
    /// Shows the login in place of a session.
    pub fn log_in(&mut self) {
        self.lock.kind = Kind::Login;
        self.lock();
    }

    pub fn lock(&mut self) {
        if self.lock.on {
            return;
        }
        // Without its program nobody could enter again.
        if !shell().is_file() {
            return log::error!("the session cannot be locked without {}", shell().display());
        }
        log::info!("locked");
        self.lock.on = true;
        self.choosing = None;
        self.link.tell(Event::Choose(None));
        self.keys.alone = false;
        self.dragged = None;
        self.preview = None;
        self.cursor = CursorImageStatus::default_named();
        let (serial, time) = (SERIAL_COUNTER.next_serial(), self.clock.now().as_millis());
        let pointer = self.pointer.clone();
        pointer.unset_grab(self, serial, time);
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.unset_grab(self);
        }
        self.in_use();
        self.rest_when_locked();
        self.start_locker();
        self.link.tell(Event::Locked(true));
        self.focus_active();
        self.look_under_pointer();
    }

    pub fn unlock(&mut self) {
        if !self.lock.on || self.lock.kind == Kind::Login {
            return;
        }
        log::info!("unlocked");
        self.lock.on = false;
        self.lock.program = None;
        self.lock.link.close();
        self.in_use();
        self.link.tell(Event::Locked(false));
        self.focus_active();
        self.look_under_pointer();
    }

    /// What the lock says of the notices.
    pub fn waiting(&mut self, waiting: Vec<Waiting>) {
        self.lock.link.tell(Event::Waiting(waiting.clone()));
        self.lock.waiting = waiting;
    }

    /// Whether a bar or a menu can be seen and used now.
    pub fn is_seen(&self, layer: &LayerSurface) -> bool {
        !self.lock.on || self.is_of_lock(layer.wl_surface())
    }

    pub fn is_of_lock(&self, surface: &WlSurface) -> bool {
        let Some(program) = self.lock.program else {
            return false;
        };
        let who = surface
            .client()
            .and_then(|client| client.get_credentials(&self.display).ok());
        who.is_some_and(|who| u32::try_from(who.pid) == Ok(program))
    }

    fn start_locker(&mut self) {
        let mut command = Command::new(shell());
        command.arg(match self.lock.kind {
            Kind::Lock => "--lock",
            Kind::Login => "--login",
        });
        self.environment(&mut command);
        if self.lock.kind == Kind::Login {
            // gpui asks the portals for the colors, and they cannot start before somebody enters.
            command.env(SERVICES_OF_USER, "unix:path=/dev/null");
        }
        match self.open_link(|state| &mut state.lock.link) {
            Some(end) => drop(command.stdin(end)),
            None => return self.start_locker_later(),
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                log::error!("the lock could not start: {error}");
                return self.start_locker_later();
            }
        };
        let program = child.id();
        self.lock.program = Some(program);
        let keyboard = crate::devices::layout(&self.input.keyboard).layout;
        self.lock.link.tell(Event::Keyboard(keyboard));
        let waiting = self.lock.waiting.clone();
        self.lock.link.tell(Event::Waiting(waiting));
        let (sender, ended) = channel::channel();
        // A thread sleeps until it ends.
        std::thread::spawn(move || {
            let _ = sender.send(child.wait());
        });
        let following = self.handle.insert_source(ended, move |event, (), state| {
            let Received::Msg(status) = event else {
                return;
            };
            if state.lock.program != Some(program) {
                return;
            }
            // Any other ending is a failure, and nothing of the session is seen.
            let entered = status
                .as_ref()
                .is_ok_and(|status| status.code() == Some(UNLOCKED.into()));
            match (entered, state.lock.kind) {
                (true, Kind::Lock) => state.unlock(),
                (true, Kind::Login) => state.signal.stop(),
                (false, _) => {
                    log::error!("the lock ended with {status:?}, it starts again");
                    state.lock.program = None;
                    state.start_locker_later();
                }
            }
        });
        if let Err(error) = following {
            log::error!("the lock is not looked after: {error}");
        }
    }

    fn start_locker_later(&mut self) {
        let timer = Timer::from_duration(AGAIN);
        let later = self.handle.insert_source(timer, |_, (), state| {
            if state.lock.on && state.lock.program.is_none() {
                state.start_locker();
            }
            TimeoutAction::Drop
        });
        if let Err(error) = later {
            log::error!("the lock does not start again: {error}");
        }
    }

    pub fn requested_by_lock(&mut self, request: Request) {
        // It ends by itself when somebody enters. Nothing else that it says matters.
        log::debug!("the lock asked for {request:?}");
    }
}

/// The one that was installed with the compositor, and not any other of the same name.
pub fn shell() -> PathBuf {
    let own = std::env::current_exe().unwrap_or_default();
    own.with_file_name("vesper-shell")
}
