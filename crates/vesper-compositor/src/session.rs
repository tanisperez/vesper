//! The programs of the session: the bar, which starts again if it closes by itself.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use smithay::reexports::calloop::channel::{self, Event};
use vesper_core::link::{Event as Told, INSIDE};

use crate::backend::Backend;
use crate::lock::shell;
use crate::state::Vesper;

/// One that closes sooner than this has a problem.
const SOON: Duration = Duration::from_secs(10);
/// How many times in a row it is started again.
const TRIES: u32 = 5;

/// The services of the session, in `packaging/session`.
const SERVICES: &str = "vesper-session.target";
/// Where the Qt programs take the colors, the font and the icons. Out of KDE they do not look for it.
const QT: (&str, &str) = ("QT_QPA_PLATFORMTHEME", "kde");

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
        if !qt_is_chosen() {
            command.env(QT.0, QT.1);
        }
        if !self.owns_screens() {
            command.env(INSIDE, "1");
        }
    }

    /// Not in a window of another desktop.
    fn owns_screens(&self) -> bool {
        matches!(self.backend, Some(Backend::Screens(_)))
    }

    /// Tells the services of the user where the session is, and starts the ones that go with it: the portals, the
    /// programs that open by themselves. Not from a window of another desktop, whose services they are.
    fn start_services(&self) {
        if !self.owns_screens() {
            return;
        }
        let mut names = vec!["WAYLAND_DISPLAY", "XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE"];
        if self.x11_display.is_some() {
            names.push("DISPLAY");
        }
        if !qt_is_chosen() {
            names.push(QT.0);
        }
        let mut tell = Command::new("dbus-update-activation-environment");
        tell.arg("--systemd").args(names);
        self.environment(&mut tell);
        let mut start = Command::new("systemctl");
        start.args(["--user", "--no-block", "start", SERVICES]);
        std::thread::spawn(move || {
            run(tell);
            run(start);
        });
    }

    pub fn start_session(&mut self, program: Vec<OsString>) {
        self.session.program = program;
        if !self.session.waiting {
            self.start_services();
            self.start_program();
        }
    }

    /// The X11 programs can start, or never will.
    pub fn x11_ready(&mut self) {
        if std::mem::take(&mut self.session.waiting) && !self.session.program.is_empty() {
            self.start_services();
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
        if shell && let Some(end) = self.open_link(|state| &mut state.link) {
            command.stdin(end);
            // The one before may have ended while it listened.
            self.keys.listening = false;
            self.tell_above_tab();
            self.link.tell(Told::Lid(self.lid));
            self.tell_screens(true);
            self.lists.lying = None;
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
        if self.owns_screens() && !self.session.program.is_empty() {
            // Another desktop reads the same settings.
            let mut looks = Command::new(shell());
            looks.arg("--restore-looks");
            run(looks);
            let mut stop = Command::new("systemctl");
            stop.args(["--user", "stop", SERVICES]);
            run(stop);
            let mut forget = Command::new("systemctl");
            forget.args(["--user", "unset-environment", "WAYLAND_DISPLAY", "DISPLAY"]);
            if !qt_is_chosen() {
                forget.arg(QT.0);
            }
            run(forget);
        }
    }
}

fn qt_is_chosen() -> bool {
    std::env::var_os(QT.0).is_some()
}

/// Waits for a small program. A computer without systemd does not have it, and the desktop works all the same.
fn run(mut command: Command) {
    let name = command.get_program().to_string_lossy().into_owned();
    match command.stdin(Stdio::null()).status() {
        Ok(status) if status.success() => {}
        Ok(status) => log::warn!("{name} ended with {status}"),
        Err(error) => log::warn!("{name} could not start: {error}"),
    }
}
