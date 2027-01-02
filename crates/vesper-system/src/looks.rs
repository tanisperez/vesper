//! Gives the other applications the looks of Vesper: themes with a name of their own for KDE and GTK 3, the light
//! or dark mode and the accent for GTK 4 and the browsers, and the font and the variant of the icons for all.
//!
//! It never changes a theme of the user, but the other desktops of the computer read the same settings. So what was
//! chosen before is kept, and comes back when the session ends or when it is turned off.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use std::{fs, io};

use async_channel::Receiver;
use vesper_core::kdeglobals;
use vesper_core::looks::{Look, gtk_font, icons_for};

use crate::applications::data_folders;
use crate::bus::Bus;

/// The mode of the system comes a moment after the start.
const SETTLE: Duration = Duration::from_millis(600);
const INTERFACE: &str = "org.gnome.desktop.interface";
/// What GNOME and the portals read.
const THEME: &str = "gtk-theme";
const MODE: &str = "color-scheme";
const ACCENT: &str = "accent-color";
const ICONS: &str = "icon-theme";
const FONT: &str = "font-name";
const CODE_FONT: &str = "monospace-font-name";
/// The buttons of the windows, which GTK and telaio read from here.
const WINDOWS: &str = "org.gnome.desktop.wm.preferences";
const BUTTONS: &str = "button-layout";
/// The one of GNOME, where nobody chose. It has no way to minimize nor to maximize.
const DEFAULT_LAYOUT: &str = "appmenu:close";
const OWN_LAYOUT: &str = "appmenu:minimize,maximize,close";
const KEYS: [&str; 6] = [THEME, MODE, ACCENT, ICONS, FONT, CODE_FONT];
/// The scheme and the icons of KDE when none were chosen.
const DEFAULT_SCHEME: &str = "BreezeLight";
const DEFAULT_ICONS: &str = "breeze";
/// What the names of all the own ones start with.
const OWN: &str = "Vesper";

/// The ones of the design, for the applications that do not carry them.
#[derive(Debug, Clone, Copy)]
pub struct Fonts {
    pub text: &'static str,
    pub code: &'static str,
    pub files: &'static [(&'static str, &'static [u8])],
}

/// Where the files go.
#[derive(Debug, Clone)]
struct Folders {
    data: PathBuf,
    config: PathBuf,
    /// What was chosen before: `kdeglobals`, `gsettings` and `buttons` in the session of Vesper, and `plasma` in KDE.
    before: PathBuf,
}

impl Folders {
    fn find() -> Option<Self> {
        Some(Self {
            data: dirs::data_dir()?,
            config: dirs::config_dir()?,
            before: dirs::state_dir()?.join("vesper/looks-before"),
        })
    }
}

/// Puts each look that comes, or what was before with `None`. In `kde` the desktop itself gives its colors to
/// GTK, and has its own font and icons. It ends when no more can come.
pub async fn run(looks: Receiver<Option<Look>>, fonts: Fonts, kde: bool) {
    let Some(folders) = Folders::find() else {
        return log::warn!("no folders for the looks of the applications");
    };
    if kde {
        // The session of Vesper did not end well.
        after_session(&folders).await;
    }
    while let Ok(mut look) = looks.recv().await {
        async_io::Timer::after(SETTLE).await;
        while let Ok(newer) = looks.try_recv() {
            look = newer;
        }
        let done = match &look {
            Some(look) if kde => put_in_plasma(look, &folders),
            Some(look) => match put(look, fonts, &folders) {
                Ok(true) => {
                    tell().await;
                    Ok(())
                }
                other => other.map(drop),
            },
            None => {
                after_session(&folders).await;
                restore_plasma(&folders)
            }
        };
        match (done, look) {
            (Ok(()), Some(look)) => log::info!("the applications look as {}", look.name()),
            (Ok(()), None) => {}
            (Err(error), _) => log::warn!("could not change how the applications look: {error}"),
        }
    }
}

/// Gives back what was before the session.
pub fn give_back() {
    if let Some(folders) = Folders::find() {
        async_io::block_on(after_session(&folders));
    }
}

async fn after_session(folders: &Folders) {
    match restore(folders) {
        Ok(true) => tell().await,
        Ok(false) => {}
        Err(error) => log::warn!("the applications do not look as before: {error}"),
    }
}

/// The files of the themes and of the fonts, which nobody uses until they are chosen. Whether the scheme changed.
fn write_themes(look: &Look, folders: &Folders) -> io::Result<bool> {
    let scheme = format!("color-schemes/{}.colors", look.id());
    write(&folders.data.join(scheme), look.kde())
}

/// Whether KDE has to know.
fn put(look: &Look, fonts: Fonts, folders: &Folders) -> io::Result<bool> {
    write_themes(look, folders)?;
    let theme = folders.data.join("themes").join(look.id());
    write(&theme.join("gtk-3.0/gtk.css"), look.gtk3())?;
    write(&theme.join("index.theme"), index(look))?;
    for (name, bytes) in fonts.files {
        write(&folders.data.join("fonts/vesper").join(name), bytes)?;
    }
    let changed = put_in_kdeglobals(look, fonts, folders)?;
    put_in_gsettings(look, fonts, folders)?;
    put_buttons(folders)?;
    Ok(changed)
}

fn put_in_kdeglobals(look: &Look, fonts: Fonts, folders: &Folders) -> io::Result<bool> {
    let file = folders.config.join("kdeglobals");
    let now = read(&file)?.unwrap_or_default();
    let font = kdeglobals::value(&now, "[General]", "font").unwrap_or_default();
    // With the scheme alone it was chosen from KDE, and that is what has to come back.
    if !(is_own_scheme(&now) && font.split(',').next() == Some(fonts.text)) {
        write(&folders.before.join("kdeglobals"), &now)?;
    }
    let icons = kdeglobals::value(&now, "[Icons]", "Theme").unwrap_or(DEFAULT_ICONS);
    let icons = installed(icons, look.dark).map(|icons| format!("[Icons]\nTheme={icons}\n"));
    let looks = [
        look.kde(),
        kdeglobals::fonts(&now, fonts.text, fonts.code),
        icons.unwrap_or_default(),
    ];
    write(&file, kdeglobals::with_looks(&now, &looks.concat()))
}

fn put_in_gsettings(look: &Look, fonts: Fonts, folders: &Folders) -> io::Result<()> {
    let mut chosen = BTreeMap::new();
    for key in KEYS {
        if let Some(value) = ask("gsettings", &["get", INTERFACE, key]) {
            chosen.insert(key, value.trim_matches('\'').to_string());
        }
    }
    let Some(theme) = chosen.get(THEME) else {
        return Ok(());
    };
    if !theme.contains(OWN) {
        let lines = chosen.iter().map(|(key, value)| format!("{key}={value}\n"));
        write(&folders.before.join("gsettings"), lines.collect::<String>())?;
    }
    let mode = if look.dark {
        "prefer-dark"
    } else {
        "prefer-light"
    };
    let now = |key| chosen.get(key).map_or("", String::as_str);
    let wanted = [
        (THEME, Some(look.id())),
        (MODE, Some(mode.to_string())),
        (ACCENT, Some(look.accent_name().to_string())),
        (ICONS, installed(now(ICONS), look.dark)),
        (FONT, Some(gtk_font(now(FONT), fonts.text))),
        (CODE_FONT, Some(gtk_font(now(CODE_FONT), fonts.code))),
    ];
    for (key, value) in wanted {
        if let Some(value) = value.filter(|value| chosen.get(key).is_some_and(|now| now != value)) {
            ask("gsettings", &["set", INTERFACE, key, &value]);
        }
    }
    Ok(())
}

/// Only over the layout by default: any other one was chosen by the user, or by another desktop. Once in each
/// session, so going back to the default meanwhile is a choice too.
fn put_buttons(folders: &Folders) -> io::Result<()> {
    let file = folders.before.join("buttons");
    if file.exists() || read_layout().as_deref() != Some(DEFAULT_LAYOUT) {
        return Ok(());
    }
    write(&file, DEFAULT_LAYOUT)?;
    ask("gsettings", &["set", WINDOWS, BUTTONS, OWN_LAYOUT]);
    Ok(())
}

fn restore_buttons(folders: &Folders) -> io::Result<()> {
    let file = folders.before.join("buttons");
    if !file.exists() {
        return Ok(());
    }
    if read_layout().as_deref() == Some(OWN_LAYOUT) {
        ask("gsettings", &["reset", WINDOWS, BUTTONS]);
    }
    fs::remove_file(&file)
}

fn read_layout() -> Option<String> {
    let layout = ask("gsettings", &["get", WINDOWS, BUTTONS])?;
    Some(layout.trim_matches('\'').to_string())
}

/// Goes back to what was before, except where the user chose another thing meanwhile. Whether KDE has to know.
fn restore(folders: &Folders) -> io::Result<bool> {
    let mut changed = false;
    let file = folders.before.join("kdeglobals");
    if let Some(before) = read(&file)? {
        let shared = folders.config.join("kdeglobals");
        let now = read(&shared)?.unwrap_or_default();
        if is_own_scheme(&now) {
            changed = write(&shared, kdeglobals::with_looks(&now, &before))?;
        }
        fs::remove_file(&file)?;
    }
    let file = folders.before.join("gsettings");
    if let Some(before) = read(&file)? {
        let now = ask("gsettings", &["get", INTERFACE, THEME]);
        if now.is_some_and(|theme| theme.contains(OWN)) {
            for (key, value) in before.lines().filter_map(|line| line.split_once('=')) {
                ask("gsettings", &["set", INTERFACE, key, value]);
            }
        }
        fs::remove_file(&file)?;
    }
    restore_buttons(folders)?;
    Ok(changed)
}

fn put_in_plasma(look: &Look, folders: &Folders) -> io::Result<()> {
    let changed = write_themes(look, folders)?;
    let Some(current) = read_scheme() else {
        return Ok(());
    };
    let id = look.id();
    if !current.contains(OWN) {
        write(&folders.before.join("plasma"), &current)?;
    }
    if current == id && !changed {
        return Ok(());
    }
    // The one in use is not read again, so another one goes in between.
    if current == id {
        ask("plasma-apply-colorscheme", &[DEFAULT_SCHEME]);
    }
    ask("plasma-apply-colorscheme", &[&id]);
    Ok(())
}

fn restore_plasma(folders: &Folders) -> io::Result<()> {
    let file = folders.before.join("plasma");
    let Some(before) = read(&file)? else {
        return Ok(());
    };
    if read_scheme().is_some_and(|scheme| scheme.contains(OWN)) {
        ask("plasma-apply-colorscheme", &[before.trim()]);
    }
    fs::remove_file(&file)
}

fn is_own_scheme(file: &str) -> bool {
    let scheme = kdeglobals::value(file, "[General]", "ColorScheme");
    scheme.is_some_and(|scheme| scheme.contains(OWN))
}

/// The variant of these icons that the computer has for that mode.
fn installed(icons: &str, dark: bool) -> Option<String> {
    let folders = data_folders();
    let is_there = |name: &String| {
        let index = Path::new("icons").join(name).join("index.theme");
        !name.is_empty() && folders.iter().any(|folder| folder.join(&index).exists())
    };
    icons_for(icons, dark).into_iter().find(is_there)
}

/// The KDE and Qt programs that are open read it again.
async fn tell() {
    let telling = async {
        let bus = Bus::session().await?;
        let (bus, all) = (bus.connection(), None::<&str>);
        // The colors, and the font.
        for kind in 0..2 {
            let (path, interface) = ("/KGlobalSettings", "org.kde.KGlobalSettings");
            let change = (kind, 0);
            bus.emit_signal(all, path, interface, "notifyChange", &change)
                .await?;
        }
        // Each size of icons.
        for group in 0..6 {
            let (path, interface) = ("/KIconLoader", "org.kde.KIconLoader");
            bus.emit_signal(all, path, interface, "iconChanged", &(group))
                .await?;
        }
        zbus::Result::Ok(())
    };
    if let Err(error) = telling.await {
        log::debug!("the open programs do not know of the looks: {error}");
    }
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

/// `None` when it is not there.
fn read(file: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether it was another. A program that reads it meanwhile finds the old one or the new one, never a half.
fn write(file: &Path, bytes: impl AsRef<[u8]>) -> io::Result<bool> {
    // The user may have it in another place, behind a link that has to stay.
    let file = fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    if fs::read(&file).is_ok_and(|old| old == bytes.as_ref()) {
        return Ok(false);
    }
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("new");
    fs::write(&new, bytes)?;
    if let Ok(old) = fs::metadata(&file) {
        fs::set_permissions(&new, old.permissions())?;
    }
    fs::rename(&new, &file)?;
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
    use vesper_core::looks::Color;

    use super::*;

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

    #[test]
    fn another_desktop_finds_its_looks_after_the_session() {
        let folder = tempfile::tempdir().expect("a folder");
        let folders = Folders {
            data: folder.path().join("data"),
            config: folder.path().join("config"),
            before: folder.path().join("before"),
        };
        let fonts = Fonts {
            text: "Geist",
            code: "Geist Mono",
            files: &[],
        };
        let color = Color(1, 2, 3);
        let mut look = Look {
            family: "Indigo".to_string(),
            dark: true,
            bg: color,
            surface: color,
            raised: color,
            overlay: color,
            border: color,
            border_strong: color,
            fg: color,
            fg_muted: color,
            accent: color,
            accent_fg: color,
            accent_text: color,
            accent_subtle: color,
            success: color,
            warning: color,
            danger: color,
        };
        let file = folders.config.join("kdeglobals");
        let mine = "[General]\nBrowserApplication=brave.desktop\n\n[KDE]\ncontrast=4\n";
        write(&file, mine).expect("written");
        let text = || fs::read_to_string(&file).expect("read");
        assert!(put_in_kdeglobals(&look, fonts, &folders).expect("put"));
        look.dark = false;
        assert!(put_in_kdeglobals(&look, fonts, &folders).expect("put again"));
        assert!(text().contains("ColorScheme=VesperIndigoLight\n"));
        assert!(restore(&folders).expect("restored"));
        assert_eq!(text(), mine);
        assert!(!restore(&folders).expect("nothing is left"));
        // What the user chose during the session stays.
        assert!(put_in_kdeglobals(&look, fonts, &folders).expect("put"));
        let other = text().replace("VesperIndigoLight", "Other");
        write(&file, &other).expect("written");
        assert!(!restore(&folders).expect("left"));
        assert_eq!(text(), other);
    }

    #[test]
    fn a_link_stays_a_link() {
        let folder = tempfile::tempdir().expect("a folder");
        let (real, link) = (folder.path().join("real"), folder.path().join("link"));
        fs::write(&real, "one").expect("written");
        std::os::unix::fs::symlink(&real, &link).expect("a link");
        assert!(write(&link, "two").expect("written"));
        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(&real).expect("read"), "two");
    }
}
