//! The log: `~/.local/state/vesper/compositor.log`, and the terminal. The one of before is kept as `.old`.

use std::fs::{self, File};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use log::{LevelFilter, Log, Metadata, Record};

struct Lines {
    file: Option<Mutex<File>>,
    start: Instant,
}

/// The libraries only speak of what goes wrong.
fn wanted(target: &str, level: log::Level, most: LevelFilter) -> bool {
    if target.starts_with("vesper") {
        level <= most
    } else {
        level <= LevelFilter::Warn
    }
}

impl Log for Lines {
    fn enabled(&self, about: &Metadata<'_>) -> bool {
        wanted(about.target(), about.level(), log::max_level())
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{:9.3} {:5} {}: {}\n",
            self.start.elapsed().as_secs_f64(),
            record.level(),
            record.target(),
            record.args()
        );
        eprint!("{line}");
        if let Some(file) = &self.file {
            let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = file.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {}
}

fn folder() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))?;
    Some(state.join("vesper"))
}

/// `VESPER_LOG` sets the level, as in the bar.
pub fn start() {
    let level = std::env::var("VESPER_LOG").ok();
    let level = level.and_then(|level| level.parse().ok());
    let file = folder().and_then(|folder| {
        fs::create_dir_all(&folder).ok()?;
        let path = folder.join("compositor.log");
        let _ = fs::rename(&path, folder.join("compositor.log.old"));
        File::create(path).ok().map(Mutex::new)
    });
    let lines = Lines {
        file,
        start: Instant::now(),
    };
    // It lives as long as the program.
    if log::set_logger(Box::leak(Box::new(lines))).is_ok() {
        log::set_max_level(level.unwrap_or(LevelFilter::Info));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_libraries_are_quiet() {
        use log::Level;
        assert!(wanted("vesper::state", Level::Debug, LevelFilter::Debug));
        assert!(!wanted("vesper::state", Level::Debug, LevelFilter::Info));
        assert!(!wanted("smithay::wayland", Level::Info, LevelFilter::Trace));
        assert!(wanted("smithay::wayland", Level::Warn, LevelFilter::Info));
    }
}
