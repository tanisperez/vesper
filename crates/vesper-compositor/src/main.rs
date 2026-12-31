//! The compositor of Vesper: it owns the screens, the keyboard and the pointer, and shows the windows of
//! the programs. Without another desktop around it uses the screens of the computer. Inside of one it is a
//! window, to try it.

mod backend;
mod choosing;
mod cursor;
mod focus;
mod grabs;
mod handlers;
mod input;
mod keys;
mod link;
mod lists;
mod log;
mod render;
mod session;
mod state;
mod windows;
mod xwayland;

use std::ffi::OsString;
use std::process::ExitCode;

use smithay::reexports::calloop::EventLoop;
use smithay::reexports::wayland_server::Display;

use state::Vesper;

const HELP: &str = "Usage: vesper [OPTIONS] [-- PROGRAM [ARGUMENTS]]

The Vesper desktop. It uses the screens of the computer, or a window when it starts inside of another desktop.
PROGRAM starts in place of the bar.

Options:
  -h, --help     Print this help and exit
  -V, --version  Print the version and exit
";

pub type Failure = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let program: Vec<OsString> = match arguments.next() {
        None => vec!["vesper-shell".into()],
        Some(first) if first == "--" => arguments.collect(),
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

fn run(program: Vec<OsString>) -> Result<(), Failure> {
    let mut events: EventLoop<'static, Vesper> = EventLoop::try_new()?;
    let display: Display<Vesper> = Display::new()?;
    let mut state = Vesper::new(&events, display)?;
    let inside = ["WAYLAND_DISPLAY", "DISPLAY"];
    if inside.iter().any(|name| std::env::var_os(name).is_some()) {
        backend::window::start(&mut state)?;
    } else {
        backend::screens::start(&mut state)?;
    }
    state.start_x11();
    state.start_session(program);
    events.run(None, &mut state, Vesper::after_events)?;
    state.end_session();
    Ok(())
}
