//! The installed applications: their desktop entries, and starting them.
//!
//! `telaio_app::program_icons` reads the same files, only to find the icon of a program.

use std::collections::HashMap;
use std::io;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs};

/// An application of the menus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Application {
    /// The name of its entry without `.desktop`: `codes.tanis.horreo`.
    pub id: String,
    /// In the language that was asked for.
    pub name: String,
    /// The program and its arguments.
    pub command: Vec<String>,
    /// What its windows call themselves, when it is not the id.
    pub window_class: Option<String>,
    /// What it is, in a few words: `Text editor`.
    pub about: Option<String>,
    /// Other words to find it.
    pub keywords: Vec<String>,
    /// Whether the menus show it.
    pub listed: bool,
    /// It is a terminal, where Ctrl+V is for the program inside.
    pub terminal: bool,
}

impl Application {
    /// One that is only known by its windows, without an entry in the menus. It cannot be started.
    pub fn unknown(app_id: &str) -> Self {
        Self {
            id: app_id.to_string(),
            name: app_id.to_string(),
            command: Vec::new(),
            window_class: None,
            about: None,
            keywords: Vec::new(),
            listed: false,
            terminal: false,
        }
    }

    /// Whether a window is of this application, by what the window calls itself.
    pub fn owns(&self, app_id: &str) -> bool {
        let is = |name: &str| name.eq_ignore_ascii_case(app_id);
        is(&self.id) || self.window_class.as_deref().is_some_and(is)
    }

    pub fn can_start(&self) -> bool {
        !self.command.is_empty()
    }

    /// The name of the file of its program.
    pub fn program(&self) -> &str {
        let program = self.command.first().map_or("", String::as_str);
        program.rsplit('/').next().unwrap_or(program)
    }

    /// The file of its program, looked for where the system does. It reads folders.
    pub fn path(&self) -> Option<PathBuf> {
        let program = Path::new(self.command.first()?);
        if program.is_absolute() {
            return Some(program.to_path_buf());
        }
        let folders = env::var_os("PATH")?;
        let mut files = env::split_paths(&folders).map(|folder| folder.join(program));
        files.find(|file| file.is_file())
    }

    /// Starts it on its own: it stays open when the shell closes.
    pub fn launch(&self) -> io::Result<()> {
        let Some((program, arguments)) = self.command.split_first() else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let mut command = Command::new(program);
        command
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        if let Some(home) = dirs::home_dir() {
            command.current_dir(home);
        }
        let mut child = command.spawn()?;
        // Somebody has to wait for it, or it stays as a zombie once it closes.
        std::thread::spawn(move || child.wait());
        Ok(())
    }
}

/// The applications with these ids, in the same order. The ones that are not installed are left
/// out. `language` is a code such as `es`.
pub fn find(ids: &[String], language: &str) -> Vec<Application> {
    let folders = folders();
    ids.iter()
        .filter_map(|id| {
            let found = find_in(&folders, id, language);
            if found.is_none() {
                log::info!("no application {id}");
            }
            found
        })
        .collect()
}

/// The application of a window, [`Application::unknown`] when no entry has it. It may read every entry,
/// so ask only once for each application.
pub fn of_window(app_id: &str, language: &str) -> Application {
    of_window_in(&folders(), app_id, language).unwrap_or_else(|| Application::unknown(app_id))
}

/// Every application of the menus, by its name. It reads every entry.
pub fn all(language: &str) -> Vec<Application> {
    all_in(&folders(), language)
}

fn all_in(folders: &[PathBuf], language: &str) -> Vec<Application> {
    let mut found: Vec<Application> = ids(folders)
        .filter_map(|id| find_in(folders, &id, language))
        .filter(|application| application.listed)
        .collect();
    found.sort_by_cached_key(|application| {
        (application.name.to_lowercase(), application.id.clone())
    });
    found.dedup_by(|a, b| a.id == b.id);
    found
}

/// The ids of every entry. One that is in several folders comes several times.
pub(crate) fn ids(folders: &[PathBuf]) -> impl Iterator<Item = String> {
    let files = folders
        .iter()
        .filter_map(|folder| fs::read_dir(folder).ok());
    files.flatten().flatten().filter_map(|file| {
        let name = file.file_name().into_string().ok()?;
        Some(name.strip_suffix(".desktop")?.to_string())
    })
}

fn of_window_in(folders: &[PathBuf], app_id: &str, language: &str) -> Option<Application> {
    find_in(folders, app_id, language).or_else(|| {
        // Through its id, so an entry of the user still hides the one of the system.
        ids(folders)
            .filter_map(|id| find_in(folders, &id, language))
            .find(|application| application.owns(app_id))
    })
}

/// Where the entries are, the ones of the user first.
pub(crate) fn folders() -> Vec<PathBuf> {
    let all = data_folders().into_iter();
    all.map(|folder| folder.join("applications")).collect()
}

/// Where the programs leave what they share, the folder of the user first.
pub(crate) fn data_folders() -> Vec<PathBuf> {
    let system = env::var("XDG_DATA_DIRS").unwrap_or_default();
    let system = match system.is_empty() {
        true => "/usr/local/share:/usr/share",
        false => &system,
    };
    dirs::data_dir()
        .into_iter()
        .chain(env::split_paths(system))
        .collect()
}

pub(crate) fn find_in(folders: &[PathBuf], id: &str, language: &str) -> Option<Application> {
    // An id is a name, never a path out of the folders.
    if id.contains('/') {
        return None;
    }
    let file = format!("{id}.desktop");
    // The entry of the user hides the one of the system, even to remove it.
    let path = folders
        .iter()
        .map(|folder| folder.join(&file))
        .find(|path| path.is_file())?;
    parse(id, &fs::read_to_string(&path).ok()?, language, &path)
}

fn parse(id: &str, text: &str, language: &str, path: &Path) -> Option<Application> {
    let values = main_group(text);
    let value = |key: &str| values.get(key).copied();
    if value("Hidden") == Some("true") || value("Terminal") == Some("true") {
        return None;
    }
    let local = |key: &str| value(&format!("{key}[{language}]")).or_else(|| value(key));
    let name = local("Name")?;
    let command = command(&unescape(value("Exec")?), name, path);
    (!command.is_empty()).then(|| Application {
        id: id.to_string(),
        name: name.to_string(),
        command,
        window_class: value("StartupWMClass")
            .filter(|class| !class.is_empty())
            .map(str::to_string),
        about: local("GenericName")
            .or_else(|| local("Comment"))
            .map(unescape),
        keywords: local("Keywords")
            .map(|words| words.split(';').filter(|word| !word.is_empty()))
            .into_iter()
            .flatten()
            .map(str::to_string)
            .collect(),
        listed: value("NoDisplay") != Some("true")
            && shown_in(value("OnlyShowIn"), value("NotShowIn"), &desktops()),
        terminal: value("Categories")
            .is_some_and(|all| all.split(';').any(|one| one == "TerminalEmulator")),
    })
}

/// The names of the desktop that is running, `KDE` or `Vesper`.
pub(crate) fn desktops() -> String {
    env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()
}

/// Whether an entry that is only for some desktops, or not for some, is for this one.
pub(crate) fn shown_in(only: Option<&str>, not: Option<&str>, desktops: &str) -> bool {
    let has = |list: &str| {
        let mut names = list.split(';').filter(|name| !name.is_empty());
        names.any(|name| desktops.split(':').any(|desktop| desktop == name))
    };
    only.is_none_or(has) && !not.is_some_and(has)
}

/// The keys of `[Desktop Entry]`, without the ones of its actions.
pub(crate) fn main_group(text: &str) -> HashMap<&str, &str> {
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect()
}

/// The escapes of any value of an entry, which come before the quotes of `Exec`.
pub(crate) fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            out.push(letter);
            continue;
        }
        match letters.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

/// The words of an `Exec`, without a shell. The codes for files go away, as nothing is opened.
pub(crate) fn command(exec: &str, name: &str, path: &Path) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut letters = exec.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '\\' if quoted => word.get_or_insert_default().extend(letters.next()),
            '%' => match letters.next() {
                Some('%') => word.get_or_insert_default().push('%'),
                Some('c') => word.get_or_insert_default().push_str(name),
                Some('k') => word
                    .get_or_insert_default()
                    .push_str(&path.to_string_lossy()),
                _ => {}
            },
            ' ' | '\t' if !quoted => words.extend(word.take()),
            _ => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    words
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const HORREO: &str = "# A comment
[Desktop Entry]
Type=Application
Name=Hórreo
Name[es]=Hórreo, archivos
Exec=/opt/horreo/horreo %U
[Desktop Action new]
Name=New window
Exec=horreo --new
";

    fn words(exec: &str) -> Vec<String> {
        command(&unescape(exec), "The name", Path::new("/a/b.desktop"))
    }

    #[test]
    fn an_entry_has_its_name_in_the_language() {
        let entry = |language| parse("h", HORREO, language, Path::new("")).expect("an entry");
        assert_eq!(entry("es").name, "Hórreo, archivos");
        assert_eq!(entry("it").name, "Hórreo");
        assert_eq!(entry("it").command, vec!["/opt/horreo/horreo"]);
        assert_eq!(entry("it").program(), "horreo");
    }

    #[test]
    fn what_cannot_start_from_the_bar_is_left_out() {
        for line in ["Hidden=true", "Terminal=true", "Exec="] {
            let text = format!("[Desktop Entry]\nName=A\nExec=a\n{line}\n");
            assert_eq!(parse("a", &text, "en", Path::new("")), None, "{line}");
        }
        assert_eq!(parse("a", "", "en", Path::new("")), None);
    }

    #[test]
    fn the_command_is_split_without_a_shell() {
        assert_eq!(words("a  -b %F"), vec!["a", "-b"]);
        assert_eq!(
            words(r#""/my apps/a" "" 100%%"#),
            ["/my apps/a", "", "100%"]
        );
        assert_eq!(words(r#"a "\\$HOME;\\"b""#), ["a", "$HOME;\"b"]);
        assert_eq!(
            words("a --name=%c %k %"),
            ["a", "--name=The name", "/a/b.desktop"]
        );
    }

    #[test]
    fn the_entry_of_the_user_goes_first() {
        let user = tempfile::tempdir().expect("a folder");
        let system = tempfile::tempdir().expect("a folder");
        let folders = [user.path().to_path_buf(), system.path().to_path_buf()];
        let write = |folder: &Path, text: &str| {
            fs::write(folder.join("h.desktop"), text).expect("a file");
        };
        write(system.path(), HORREO);
        assert!(find_in(&folders, "h", "en").is_some());
        assert_eq!(find_in(&folders, "../h", "en"), None);
        write(user.path(), "[Desktop Entry]\nHidden=true\n");
        assert_eq!(find_in(&folders, "h", "en"), None);
    }

    #[test]
    fn a_window_finds_its_application() {
        let folder = tempfile::tempdir().expect("a folder");
        let folders = [folder.path().to_path_buf()];
        let write = |name: &str, text: &str| {
            fs::write(folder.path().join(name), text).expect("a file");
        };
        write("codes.tanis.horreo.desktop", HORREO);
        write(
            "editor.desktop",
            "[Desktop Entry]\nName=Editor\nExec=ed\nStartupWMClass=Editor-Window\n",
        );
        let id = |app_id| of_window_in(&folders, app_id, "en").map(|found| found.id);
        assert_eq!(
            id("codes.tanis.horreo").as_deref(),
            Some("codes.tanis.horreo")
        );
        assert_eq!(id("editor-window").as_deref(), Some("editor"));
        assert_eq!(
            id("Codes.Tanis.Horreo").as_deref(),
            Some("codes.tanis.horreo")
        );
        assert_eq!(id("other"), None);
        let unknown = Application::unknown("other");
        assert!(unknown.owns("other") && !unknown.owns(""));
        assert!(unknown.launch().is_err());
    }

    #[test]
    fn the_menus_have_each_listed_entry_once() {
        let user = tempfile::tempdir().expect("a folder");
        let system = tempfile::tempdir().expect("a folder");
        let write = |folder: &Path, name: &str, text: &str| {
            let text = format!("[Desktop Entry]\nExec=a\n{text}\n");
            fs::write(folder.join(name), text).expect("a file");
        };
        write(
            system.path(),
            "z.desktop",
            "Name=alpha\nGenericName=First\nKeywords=one;two;",
        );
        write(
            user.path(),
            "z.desktop",
            "Name=Alpha\nComment=First\nKeywords[es]=uno;dos;\nKeywords=one;",
        );
        write(system.path(), "a.desktop", "Name=beta");
        write(system.path(), "hidden.desktop", "Name=c\nNoDisplay=true");
        write(system.path(), "notes.txt", "Name=d");
        let folders = [user.path().to_path_buf(), system.path().to_path_buf()];
        let all = all_in(&folders, "es");
        let names: Vec<_> = all.iter().map(|found| found.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "beta"]);
        assert_eq!(all[0].about.as_deref(), Some("First"));
        assert_eq!(all[0].keywords, ["uno", "dos"]);
    }

    #[test]
    fn an_entry_may_be_only_for_some_desktops() {
        assert!(shown_in(None, None, ""));
        assert!(shown_in(Some("GNOME;KDE;"), None, "Vesper:KDE"));
        assert!(!shown_in(Some("GNOME;"), None, "KDE"));
        assert!(!shown_in(None, Some("KDE;"), "KDE"));
        assert!(shown_in(None, Some(";"), ""));
    }

    #[test]
    fn an_application_starts() {
        let folder = tempfile::tempdir().expect("a folder");
        let made = folder.path().join("made");
        let mut application = Application {
            command: vec!["touch".to_string(), made.to_string_lossy().into_owned()],
            ..Application::unknown("")
        };
        application.launch().expect("touch starts");
        for _ in 0..200 {
            if made.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(made.exists());
        application.command = vec!["/missing/program".to_string()];
        assert!(application.launch().is_err());
    }
}
