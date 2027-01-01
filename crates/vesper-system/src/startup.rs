//! The applications that start with the session, from the folders that every desktop reads.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use crate::applications::{desktops, folders, main_group, shown_in};

const FOLDER: &str = "autostart";

/// One that may start with the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Starter {
    /// The name of its file without `.desktop`.
    pub id: String,
    pub name: String,
    pub on: bool,
    /// The user added it, so it may be taken away.
    pub own: bool,
}

/// The folder of the user, and the ones of the computer.
fn places() -> Option<(PathBuf, Vec<PathBuf>)> {
    let system = env::var("XDG_CONFIG_DIRS").unwrap_or_default();
    let system = match system.is_empty() {
        true => "/etc/xdg",
        false => &system,
    };
    let system = env::split_paths(system).map(|folder| folder.join(FOLDER));
    Some((dirs::config_dir()?.join(FOLDER), system.collect()))
}

/// By their names. It reads files.
pub fn all(language: &str) -> Vec<Starter> {
    let Some((own, system)) = places() else {
        return Vec::new();
    };
    all_in(&own, &system, language, &desktops())
}

fn all_in(own: &Path, system: &[PathBuf], language: &str, desktops: &str) -> Vec<Starter> {
    let folders = || [own].into_iter().chain(system.iter().map(PathBuf::as_path));
    let names: BTreeSet<String> = folders()
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flatten()
        .flatten()
        .filter_map(|file| file.file_name().into_string().ok())
        .filter(|name| name.ends_with(".desktop"))
        .collect();
    let mut all: Vec<Starter> = names
        .iter()
        .filter_map(|file| {
            let of_system = system.iter().any(|folder| folder.join(file).is_file());
            let text = folders().find_map(|folder| fs::read_to_string(folder.join(file)).ok())?;
            let entry = main_group(&text);
            let value = |key: &str| entry.get(key).copied();
            // One of the computer that the user turned off may have only that.
            let full = system
                .iter()
                .find_map(|folder| fs::read_to_string(folder.join(file)).ok());
            let full = full.as_deref().map(main_group).unwrap_or_default();
            let any = |key: &str| value(key).or_else(|| full.get(key).copied());
            let here = shown_in(any("OnlyShowIn"), any("NotShowIn"), desktops);
            // The parts of the computer itself, which are not for the user to choose.
            let hidden = any("NoDisplay") == Some("true");
            (here && !hidden && any("Exec").is_some()).then(|| {
                let name = any(&format!("Name[{language}]")).or_else(|| any("Name"));
                let id = file.trim_end_matches(".desktop").to_string();
                Starter {
                    name: name.unwrap_or(&id).to_string(),
                    on: value("Hidden") != Some("true")
                        && value("X-GNOME-Autostart-enabled") != Some("false"),
                    own: !of_system,
                    id,
                }
            })
        })
        .collect();
    all.sort_by_cached_key(|one| (one.name.to_lowercase(), one.id.clone()));
    all
}

/// An application of the menus starts with the session from now on.
pub fn add(id: &str) -> io::Result<()> {
    let (own, _) = places().ok_or(io::ErrorKind::NotFound)?;
    let name = file(id)?;
    let mut entries = folders().into_iter().map(|folder| folder.join(&name));
    let entry = entries.find(|entry| entry.is_file());
    let text = fs::read_to_string(entry.ok_or(io::ErrorKind::NotFound)?)?;
    fs::create_dir_all(&own)?;
    fs::write(own.join(name), text)
}

/// Turns one on or off.
pub fn turn(id: &str, on: bool) -> io::Result<()> {
    let (own, system) = places().ok_or(io::ErrorKind::NotFound)?;
    let name = file(id)?;
    let text = [own.as_path()]
        .into_iter()
        .chain(system.iter().map(PathBuf::as_path))
        .find_map(|folder| fs::read_to_string(folder.join(&name)).ok())
        .ok_or(io::ErrorKind::NotFound)?;
    fs::create_dir_all(&own)?;
    fs::write(own.join(name), turned(&text, on))
}

/// Takes away one that the user added.
pub fn remove(id: &str) -> io::Result<()> {
    let (own, _) = places().ok_or(io::ErrorKind::NotFound)?;
    fs::remove_file(own.join(file(id)?))
}

/// An id is a name, never a path out of the folders.
fn file(id: &str) -> io::Result<String> {
    match id.contains('/') {
        true => Err(io::ErrorKind::InvalidInput.into()),
        false => Ok(format!("{id}.desktop")),
    }
}

/// The same entry, which starts or not.
fn turned(text: &str, on: bool) -> String {
    const KEYS: [&str; 2] = ["Hidden", "X-GNOME-Autostart-enabled"];
    let mut lines = Vec::new();
    for line in text.lines() {
        let key = line.split_once('=').map(|(key, _)| key.trim());
        if key.is_some_and(|key| KEYS.contains(&key)) {
            continue;
        }
        lines.push(line);
        if line.trim() == "[Desktop Entry]" && !on {
            lines.push("Hidden=true");
        }
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn only_what_may_start_here_is_shown() {
        let own = tempfile::tempdir().expect("a folder");
        let system = tempfile::tempdir().expect("a folder");
        let write = |folder: &Path, name: &str, text: &str| {
            let text = format!("[Desktop Entry]\nExec=a\n{text}\n");
            fs::write(folder.join(name), text).expect("a file");
        };
        write(system.path(), "sync.desktop", "Name=Sync\nName[es]=Nube");
        write(system.path(), "kde.desktop", "Name=K\nOnlyShowIn=KDE;");
        write(system.path(), "part.desktop", "Name=P\nNoDisplay=true");
        write(own.path(), "chat.desktop", "Name=Chat");
        let text = "[Desktop Entry]\nHidden=true\n";
        fs::write(own.path().join("sync.desktop"), text).expect("a file");
        let all = all_in(own.path(), &[system.path().to_path_buf()], "es", "Vesper");
        let found: Vec<_> = all
            .iter()
            .map(|one| (one.name.as_str(), one.on, one.own))
            .collect();
        assert_eq!(found, [("Chat", true, true), ("Nube", false, false)]);
    }

    #[test]
    fn an_entry_is_turned_off_and_on_again() {
        let entry = "[Desktop Entry]\nName=A\nExec=a\n\n[Desktop Action b]\nName=B\n";
        let off = turned(entry, false);
        assert!(off.starts_with("[Desktop Entry]\nHidden=true\nName=A\n"));
        assert_eq!(turned(&off, false), off);
        assert_eq!(turned(&off, true), entry);
        let gnome = "[Desktop Entry]\nX-GNOME-Autostart-enabled=false\nName=A\n";
        assert_eq!(turned(gnome, true), "[Desktop Entry]\nName=A\n");
    }
}
