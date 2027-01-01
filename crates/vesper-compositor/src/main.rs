//! The compositor of Vesper: it owns the screens, the keyboard and the pointer, and shows the windows of
//! the programs. Without another desktop around it uses the screens of the computer. Inside of one it is a
//! window, to try it.

mod access;
mod arrangement;
mod backend;
mod capture;
mod choosing;
mod cursor;
mod devices;
mod fixes;
mod focus;
mod grabs;
mod handlers;
mod input;
mod keys;
mod link;
mod lists;
mod lock;
mod log;
mod motion;
mod render;
mod rest;
mod session;
mod state;
mod windows;
mod xwayland;

use std::ffi::OsString;
use std::process::ExitCode;

use calloop::signals::{Event, Signal, Signals};
use smithay::reexports::calloop::EventLoop;
use smithay::reexports::wayland_server::Display;

use state::Vesper;

const HELP: &str = "Usage: vesper [OPTIONS] [-- PROGRAM [ARGUMENTS]]
       vesper --login

The Vesper desktop. It uses the screens of the computer, or a window when it starts inside of another desktop.
PROGRAM starts in place of the bar.

Options:
      --login    Show the login screen, for greetd, and end when a session is chosen
  -h, --help     Print this help and exit
  -V, --version  Print the version and exit
";

pub type Failure = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let program: Option<Vec<OsString>> = match arguments.next() {
        None => Some(vec!["vesper-shell".into()]),
        Some(first) if first == "--" => Some(arguments.collect()),
        Some(first) if first == "--login" => None,
        Some(first) if first == "-h" || first == "--help" => {
            print!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Some(first) if first == "-V" || first == "--version" => {
            println!("Vesper {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some(other) => {
            eprintln!("error: unknown option {}\n\n{HELP}", other.display());
            return ExitCode::from(2);
        }
    };
    log::start();
    match run(program) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            ::log::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Turning the computer off, or ending the session from another place, sends one of these.
fn end_when_told(events: &EventLoop<'static, Vesper>) -> Result<(), Failure> {
    let signals = Signals::new(&[Signal::SIGTERM, Signal::SIGINT, Signal::SIGHUP])?;
    let told = |event: Event, _: &mut (), state: &mut Vesper| {
        ::log::info!("the session ends with {:?}", event.signal());
        state.signal.stop();
    };
    let inserted = events.handle().insert_source(signals, told);
    inserted.map(drop).map_err(|error| error.error.into())
}

/// Without a program it is the login.
fn run(program: Option<Vec<OsString>>) -> Result<(), Failure> {
    let mut events: EventLoop<'static, Vesper> = EventLoop::try_new()?;
    let display: Display<Vesper> = Display::new()?;
    // Before anything starts a thread, which would get them too.
    end_when_told(&events)?;
    let mut state = Vesper::new(&events, display)?;
    let inside = ["WAYLAND_DISPLAY", "DISPLAY"];
    if inside.iter().any(|name| std::env::var_os(name).is_some()) {
        backend::window::start(&mut state)?;
    } else {
        backend::screens::start(&mut state)?;
    }
    match program {
        Some(program) => {
            state.start_x11();
            state.start_session(program);
        }
        None => state.log_in(),
    }
    events.run(None, &mut state, Vesper::after_events)?;
    state.end_session();
    Ok(())
}
