//! The programs of the session: the bar, which starts again if it closes by itself.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

use smithay::reexports::calloop::channel::{self, Event};

use crate::state::Vesper;

/// One that closes sooner than this has a problem.
const SOON: Duration = Duration::from_secs(10);
/// How many times in a row it is started again.
const TRIES: u32 = 5;

#[derive(Default)]
pub struct Session {
    program: Vec<OsString>,
    failed: u32,
    ending: bool,
    /// It starts when the X11 programs can too, so it knows where they are.
    waiting: bool,
}

impl Session {
    pub fn wait_for_x11(&mut self) {
        self.waiting = true;
    }
}

impl Vesper {
    /// What the programs need to find the session.
    pub fn environment(&self, command: &mut Command) {
        command
            .env("WAYLAND_DISPLAY", &self.socket)
            .env("XDG_CURRENT_DESKTOP", "Vesper")
            .env("XDG_SESSION_TYPE", "wayland")
            .env_remove("DISPLAY");
        if let Some(display) = self.x11_display {
            command.env("DISPLAY", format!(":{display}"));
        }
    }

    pub fn start_session(&mut self, program: Vec<OsString>) {
        self.session.program = program;
        if !self.session.waiting {
            self.start_program();
        }
    }

    /// The X11 programs can start, or never will.
    pub fn x11_ready(&mut self) {
        if std::mem::take(&mut self.session.waiting) && !self.session.program.is_empty() {
            self.start_program();
        }
    }

    fn start_program(&mut self) {
        let program = self.session.program.clone();
        let Some((name, arguments)) = program.split_first() else {
            return;
        };
        let mut command = Command::new(name);
        command.args(arguments);
        self.environment(&mut command);
        let shell = Path::new(name).file_name() == Some(OsStr::new("vesper-shell"));
        if shell && let Some(end) = self.open_link() {
            command.stdin(end);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => return log::error!("could not start {}: {error}", name.display()),
        };
        let since = Instant::now();
        let (sender, ended) = channel::channel();
        // A thread sleeps until it ends.
        std::thread::spawn(move || {
            let _ = sender.send(child.wait());
        });
        let following = self.handle.insert_source(ended, move |event, (), state| {
            if let Event::Msg(status) = event {
                state.program_ended(status, since.elapsed() < SOON);
            }
        });
        if let Err(error) = following {
            log::error!("the bar is not looked after: {error}");
        }
    }

    fn program_ended(&mut self, status: io::Result<ExitStatus>, soon: bool) {
        self.session.failed = if soon { self.session.failed + 1 } else { 0 };
        match status {
            _ if self.session.ending => {}
            Err(error) => log::warn!("the bar is not known anymore: {error}"),
            Ok(status) if status.success() => log::info!("the bar ended"),
            Ok(status) if self.session.failed < TRIES => {
                log::warn!("the bar closed with {status}, it starts again");
                self.start_program();
            }
            Ok(status) => log::error!("the bar closes each time: {status}"),
        }
    }

    /// The programs close when their connection does.
    pub fn end_session(&mut self) {
        self.session.ending = true;
    }
}
