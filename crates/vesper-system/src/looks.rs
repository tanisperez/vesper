//! Gives the other applications the colors of Vesper: themes with a name of their own for KDE and GTK 3, and
//! the light or dark mode and the accent for GTK 4 and the browsers.
//!
//! It never changes a theme of the user. What was chosen before is kept, and comes back when it is turned
//! off.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use std::{fs, io};

use async_channel::Receiver;
use vesper_core::looks::Look;

/// The mode of the system comes a moment after the start.
const SETTLE: Duration = Duration::from_millis(600);
const INTERFACE: &str = "org.gnome.desktop.interface";
/// What GNOME and the portals read.
const THEME: &str = "gtk-theme";
const MODE: &str = "color-scheme";
const ACCENT: &str = "accent-color";
/// How the scheme of KDE is called in the file of what was before.
const SCHEME: &str = "kde";
/// The scheme of KDE when none was chosen.
const DEFAULT_SCHEME: &str = "BreezeLight";
/// What the names of all the own ones start with.
const OWN: &str = "Vesper";

/// Where the files go.
#[derive(Debug, Clone)]
struct Folders {
    data: PathBuf,
    /// What was chosen before.
    before: PathBuf,
}

/// Puts each look that comes, or what was before with `None`. In `kde` the desktop itself gives its colors to
/// GTK. It ends when no more can come.
pub async fn run(looks: Receiver<Option<Look>>, kde: bool) {
    let folders = dirs::data_dir().zip(dirs::state_dir());
    let Some((data, state)) = folders else {
        return log::warn!("no folders for the colors of the applications");
    };
    let folders = Folders {
        data,
        before: state.join("vesper/looks-before"),
    };
    while let Ok(mut look) = looks.recv().await {
        async_io::Timer::after(SETTLE).await;
        while let Ok(newer) = looks.try_recv() {
            look = newer;
        }
        let done = match &look {
            Some(look) => put(look, &folders, kde),
            None => restore(&folders),
        };
        match (done, look) {
            (Ok(()), Some(look)) => log::info!("the applications look as {}", look.name()),
            (Ok(()), None) => {}
            (Err(error), _) => log::warn!("could not change how the applications look: {error}"),
        }
    }
}

fn put(look: &Look, folders: &Folders, kde: bool) -> io::Result<()> {
    let id = look.id();
    let scheme = folders.data.join(format!("color-schemes/{id}.colors"));
    let changed = write(&scheme, &look.kde())?;
    let mut chosen = BTreeMap::new();
    if let Some(current) = read_scheme() {
        chosen.insert(SCHEME, current);
    }
    if !kde {
        let theme = folders.data.join("themes").join(&id);
        write(&theme.join("gtk-3.0/gtk.css"), &look.gtk3())?;
        write(&theme.join("index.theme"), &index(look))?;
        for key in [THEME, MODE, ACCENT] {
            if let Some(value) = ask("gsettings", &["get", INTERFACE, key]) {
                chosen.insert(key, value.trim_matches('\'').to_string());
            }
        }
    }
    remember(&folders.before, &chosen)?;
    match chosen.get(SCHEME) {
        Some(current) if *current == id && !changed => {}
        Some(current) => {
            // The one in use is not read again, so another one goes in between.
            if *current == id {
                ask("plasma-apply-colorscheme", &[DEFAULT_SCHEME]);
            }
            ask("plasma-apply-colorscheme", &[&id]);
        }
        None => {}
    }
    if !kde {
        let mode = if look.dark {
            "prefer-dark"
        } else {
            "prefer-light"
        };
        let accent = look.accent_name();
        for (key, value) in [(THEME, id.as_str()), (MODE, mode), (ACCENT, accent)] {
            if chosen.get(key).is_some_and(|current| current != value) {
                ask("gsettings", &["set", INTERFACE, key, value]);
            }
        }
    }
    Ok(())
}

/// Goes back to what was before, except where the user chose another thing meanwhile.
fn restore(folders: &Folders) -> io::Result<()> {
    let text = match fs::read_to_string(&folders.before) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        text => text?,
    };
    let own = |name: Option<String>| name.is_some_and(|name| name.contains(OWN));
    let before: BTreeMap<_, _> = text
        .lines()
        .filter_map(|line| line.split_once('='))
        .collect();
    if let Some(scheme) = before.get(SCHEME).filter(|_| own(read_scheme())) {
        ask("plasma-apply-colorscheme", &[scheme]);
    }
    if own(ask("gsettings", &["get", INTERFACE, THEME])) {
        for key in [THEME, MODE, ACCENT] {
            if let Some(value) = before.get(key) {
                ask("gsettings", &["set", INTERFACE, key, value]);
            }
        }
    }
    fs::remove_file(&folders.before)
}

/// Writes what was chosen, only the first time: later it is already the own one.
fn remember(file: &Path, chosen: &BTreeMap<&str, String>) -> io::Result<()> {
    if file.exists() {
        return Ok(());
    }
    let lines = chosen
        .iter()
        .filter(|(_, value)| !value.contains(OWN))
        .map(|(key, value)| format!("{key}={value}\n"));
    write(file, &lines.collect::<String>()).map(drop)
}

/// `None` when there is no KDE to tell it to.
fn read_scheme() -> Option<String> {
    let arguments = [
        "--file",
        "kdeglobals",
        "--group",
        "General",
        "--key",
        "ColorScheme",
    ];
    let scheme = ask("kreadconfig6", &arguments)?;
    Some(if scheme.is_empty() {
        DEFAULT_SCHEME.to_string()
    } else {
        scheme
    })
}

fn index(look: &Look) -> String {
    let (id, name) = (look.id(), look.name());
    format!(
        "[Desktop Entry]\nType=X-GNOME-Metatheme\nName={name}\n\n[X-GNOME-Metatheme]\nGtkTheme={id}\n"
    )
}

/// Whether it was another. A program that reads it meanwhile finds the old one or the new one, never a half.
fn write(file: &Path, text: &str) -> io::Result<bool> {
    if fs::read_to_string(file).is_ok_and(|old| old == text) {
        return Ok(false);
    }
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(&new, file)?;
    Ok(true)
}

/// What a program answers. `None` when it is not installed or fails.
fn ask(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(program).args(arguments).output();
    match output {
        Ok(output) if output.status.success() => {
            Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
        }
        Ok(output) => {
            log::debug!(
                "{program} {arguments:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            None
        }
        Err(error) => {
            log::debug!("no {program}: {error}");
            None
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn what_was_before_is_only_kept_once() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("state/before");
        let chosen = |scheme: &str| BTreeMap::from([(SCHEME, scheme.to_string())]);
        remember(&file, &chosen("BreezeDark")).expect("written");
        remember(&file, &chosen("Other")).expect("left");
        assert_eq!(fs::read_to_string(&file).expect("read"), "kde=BreezeDark\n");
        fs::remove_file(&file).expect("gone");
        remember(&file, &chosen("VesperIndigoDark")).expect("written");
        assert_eq!(
            fs::read_to_string(&file).expect("read"),
            "",
            "never the own one"
        );
    }

    #[test]
    fn a_file_is_only_written_when_it_changes() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("a/b.colors");
        assert!(write(&file, "one").expect("written"));
        assert!(!write(&file, "one").expect("the same"));
        assert!(write(&file, "two").expect("written"));
        let files = fs::read_dir(folder.path().join("a")).expect("a folder");
        assert_eq!(files.count(), 1, "nothing is left behind");
    }
}
