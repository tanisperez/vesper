//! Which application opens each kind of file, from the lists that every desktop reads (`mimeapps.list`).

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::{env, fs, io};

use crate::applications::{data_folders, find_in, folders, ids, main_group};

const LIST: &str = "mimeapps.list";
const DEFAULTS: &str = "[Default Applications]";

/// What the user calls a kind of file, with the types of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Folders,
    Text,
    Pictures,
    Music,
    Archives,
    Web,
    Mail,
    Videos,
    Pdf,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Folders,
        Kind::Text,
        Kind::Pictures,
        Kind::Music,
        Kind::Archives,
        Kind::Web,
        Kind::Mail,
        Kind::Videos,
        Kind::Pdf,
    ];

    /// The type that says which applications are for it.
    fn main_type(self) -> &'static str {
        match self {
            Kind::Folders => "inode/directory",
            Kind::Text => "text/plain",
            Kind::Pictures => "image/png",
            Kind::Music => "audio/mpeg",
            Kind::Archives => "application/zip",
            Kind::Web => "x-scheme-handler/https",
            Kind::Mail => "x-scheme-handler/mailto",
            Kind::Videos => "video/mp4",
            Kind::Pdf => "application/pdf",
        }
    }

    fn has(self, mime: &str) -> bool {
        const TEXTS: [&str; 5] = [
            "application/json",
            "application/toml",
            "application/xml",
            "application/x-yaml",
            "application/x-shellscript",
        ];
        const ARCHIVES: [&str; 12] = [
            "application/gzip",
            "application/vnd.rar",
            "application/x-7z-compressed",
            "application/x-bzip",
            "application/x-bzip-compressed-tar",
            "application/x-compressed-tar",
            "application/x-rar",
            "application/x-tar",
            "application/x-xz",
            "application/x-xz-compressed-tar",
            "application/x-zstd-compressed-tar",
            "application/zstd",
        ];
        const WEB: [&str; 3] = [
            "x-scheme-handler/http",
            "text/html",
            "application/xhtml+xml",
        ];
        const NOT_TEXT: [&str; 3] = ["text/html", "text/calendar", "text/vcard"];
        mime == self.main_type()
            || match self {
                Kind::Text => {
                    (mime.starts_with("text/") && !NOT_TEXT.contains(&mime))
                        || TEXTS.contains(&mime)
                }
                Kind::Pictures => mime.starts_with("image/"),
                Kind::Music => mime.starts_with("audio/"),
                Kind::Videos => mime.starts_with("video/"),
                Kind::Archives => ARCHIVES.contains(&mime),
                Kind::Web => WEB.contains(&mime),
                Kind::Folders | Kind::Mail | Kind::Pdf => false,
            }
    }
}

/// An application that opens some kind of file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Opener {
    id: String,
    name: String,
    /// Whether the menus show it. Some have an entry more for each kind of file.
    listed: bool,
    types: HashSet<String>,
}

/// What opens a kind of file, and what could.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Default {
    pub kind: Kind,
    /// The id of an application.
    pub now: Option<String>,
    /// The id and the name of each one.
    pub offered: Vec<(String, String)>,
}

/// What opens each kind. It reads every entry, so it is not for the thread of the windows.
pub fn all(language: &str) -> Vec<Default> {
    let (openers, lists) = (openers(&folders(), language), lists());
    let of = |kind: Kind| {
        let now = chosen(&lists, &openers, kind.main_type()).or_else(|| ask(kind.main_type()));
        Default {
            kind,
            offered: offered(&openers, kind.main_type(), now.as_deref()),
            now,
        }
    };
    Kind::ALL.map(of).to_vec()
}

/// The types of a kind that opened with the same application as the main one, or with none, open with `id` now. The
/// ones that the user gave to another application stay with it.
pub fn set(kind: Kind, id: &str) -> io::Result<()> {
    let (openers, lists) = (openers(&folders(), ""), lists());
    let types = types_to_change(kind, id, &openers, &lists);
    let folder = dirs::config_dir().ok_or(io::ErrorKind::NotFound)?;
    let file = folder.join(LIST);
    let old = match fs::read_to_string(&file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        text => text?,
    };
    fs::create_dir_all(&folder)?;
    // In place and not with another file, because it may be a link to the one of the user.
    fs::write(&file, with(&old, &types, &format!("{id}.desktop")))
}

/// What opens a type that no list has, which is for the programs of the system to choose.
fn ask(mime: &str) -> Option<String> {
    let mut asking = Command::new("xdg-mime");
    let answer = asking.args(["query", "default", mime]).output().ok()?;
    let answer = String::from_utf8(answer.stdout).ok()?;
    Some(answer.trim().strip_suffix(".desktop")?.to_string())
}

/// The ids and the names of the ones for a type, each name once. The one of now is always there.
fn offered(openers: &[Opener], mime: &str, now: Option<&str>) -> Vec<(String, String)> {
    let is_now = |opener: &Opener| Some(opener.id.as_str()) == now;
    let current = openers.iter().find(|opener| is_now(opener));
    let able = openers.iter().filter(|opener| {
        let other = opener.listed && opener.types.contains(mime);
        let same = current.is_some_and(|current| current.name == opener.name);
        is_now(opener) || (other && !same)
    });
    let mut offered: Vec<_> = able
        .map(|opener| (opener.id.clone(), opener.name.clone()))
        .collect();
    offered.dedup_by(|a, b| a.1 == b.1);
    offered
}

fn types_to_change(kind: Kind, id: &str, openers: &[Opener], lists: &[String]) -> Vec<String> {
    let before = chosen(lists, openers, kind.main_type());
    let opener = openers.iter().find(|opener| opener.id == id);
    let types = opener.into_iter().flat_map(|opener| &opener.types);
    let mut types: Vec<String> = types
        .filter(|mime| kind.has(mime))
        .filter(|mime| {
            let now = chosen(lists, openers, mime);
            now.is_none() || now == before || *mime == kind.main_type()
        })
        .cloned()
        .collect();
    types.sort();
    types
}

fn openers(folders: &[PathBuf], language: &str) -> Vec<Opener> {
    let mut seen = HashSet::new();
    let mut openers: Vec<Opener> = ids(folders)
        .filter(|id| seen.insert(id.clone()))
        .filter_map(|id| {
            let application = find_in(folders, &id, language)?;
            let file = format!("{id}.desktop");
            let mut files = folders.iter().map(|folder| folder.join(&file));
            let text = fs::read_to_string(files.find(|file| file.is_file())?).ok()?;
            let group = main_group(&text);
            let types = group.get("MimeType")?.split(';');
            Some(Opener {
                name: application.name,
                listed: application.listed,
                types: types
                    .map(str::trim)
                    .filter(|mime| !mime.is_empty())
                    .map(str::to_string)
                    .collect(),
                id,
            })
        })
        .collect();
    openers.sort_by_cached_key(|opener| (opener.name.to_lowercase(), opener.id.clone()));
    openers
}

/// The lists in the order of the specification: the ones of the desktop before the others of the same folder.
fn lists() -> Vec<String> {
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktops = desktops.split(':').filter(|name| !name.is_empty());
    let names: Vec<String> = desktops
        .map(|name| format!("{}-{LIST}", name.to_lowercase()))
        .chain([LIST.to_string()])
        .collect();
    let system = env::var("XDG_CONFIG_DIRS").unwrap_or_default();
    let system = match system.is_empty() {
        true => "/etc/xdg",
        false => &system,
    };
    let data = data_folders().into_iter();
    dirs::config_dir()
        .into_iter()
        .chain(env::split_paths(system))
        .chain(data.map(|folder| folder.join("applications")))
        .flat_map(|folder| names.iter().map(move |name| folder.join(name)))
        .filter_map(|file: PathBuf| fs::read_to_string(file).ok())
        .collect()
}

/// The applications that a list has for a type.
fn handlers<'a>(list: &'a str, mime: &str) -> impl Iterator<Item = &'a str> + use<'a> {
    let inside = list
        .lines()
        .skip_while(|line| line.trim() != DEFAULTS)
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['));
    let mut lines = inside.filter_map(|line| line.split_once('='));
    let found = lines.find(|(key, _)| key.trim() == mime);
    let ids = found.map_or("", |(_, ids)| ids).split(';').map(str::trim);
    ids.filter_map(|id| id.strip_suffix(".desktop"))
}

/// The one of the lists that is installed.
fn chosen(lists: &[String], openers: &[Opener], mime: &str) -> Option<String> {
    let ids = lists.iter().flat_map(|list| handlers(list, mime));
    let mut installed = ids.filter(|id| openers.iter().any(|opener| opener.id == *id));
    installed.next().map(str::to_string)
}

/// A list where those types open first with `file`. The rest of it stays.
fn with(list: &str, types: &[String], file: &str) -> String {
    let mut left: Vec<&String> = types.iter().collect();
    let mut lines: Vec<String> = Vec::new();
    let (mut inside, mut end) = (false, None);
    for line in list.lines() {
        if line.trim_start().starts_with('[') {
            inside = line.trim() == DEFAULTS;
        }
        let key = line.split_once('=').map(|(key, _)| key.trim());
        let place = left.iter().position(|mime| Some(mime.as_str()) == key);
        match place.filter(|_| inside) {
            Some(place) => {
                let others = handlers(&format!("{DEFAULTS}\n{line}"), left[place])
                    .map(|id| format!("{id}.desktop"))
                    .filter(|other| other != file)
                    .map(|other| format!("{other};"))
                    .collect::<String>();
                lines.push(format!("{}={file};{others}", left.remove(place)));
            }
            None => lines.push(line.to_string()),
        }
        if inside && !line.trim().is_empty() {
            end = Some(lines.len());
        }
    }
    let end = end.unwrap_or_else(|| {
        if lines.last().is_some_and(|line| !line.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push(DEFAULTS.to_string());
        lines.len()
    });
    let new = left.into_iter().map(|mime| format!("{mime}={file};"));
    lines.splice(end..end, new);
    lines.join("\n") + "\n"
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn opener(id: &str, types: &[&str]) -> Opener {
        Opener {
            id: id.to_string(),
            name: id.to_string(),
            listed: true,
            types: types.iter().map(|mime| mime.to_string()).collect(),
        }
    }

    const LISTED: &str = "[Added Associations]\nimage/png=c.desktop;\n\n[Default Applications]\n\
        image/png=gone.desktop;a.desktop;\nimage/svg+xml=draw.desktop\n\n[Other]\nx=y\n";

    #[test]
    fn the_first_installed_one_of_the_lists_opens_a_type() {
        let openers = [opener("a", &["image/png"]), opener("b", &["text/plain"])];
        let lists = [LISTED.to_string()];
        assert_eq!(chosen(&lists, &openers, "image/png").as_deref(), Some("a"));
        assert_eq!(chosen(&lists, &openers, "text/plain"), None);
    }

    #[test]
    fn each_application_is_offered_once() {
        let hidden = |id: &str| Opener {
            listed: false,
            name: "View".to_string(),
            ..opener(id, &["image/png"])
        };
        let shown = Opener {
            listed: true,
            ..hidden("view")
        };
        let openers = [hidden("view-png"), shown, opener("z", &["image/png"])];
        let ids = |now| {
            let offered = offered(&openers, "image/png", now);
            offered.into_iter().map(|(id, _)| id).collect::<Vec<_>>()
        };
        assert_eq!(ids(None), ["view", "z"]);
        assert_eq!(ids(Some("view-png")), ["view-png", "z"]);
    }

    #[test]
    fn what_the_user_gave_to_another_application_stays() {
        let openers = [
            opener("a", &["image/png", "image/jpeg"]),
            opener("draw", &["image/svg+xml"]),
            opener(
                "new",
                &["image/png", "image/svg+xml", "image/webp", "text/plain"],
            ),
        ];
        let lists = [LISTED.to_string()];
        let types = types_to_change(Kind::Pictures, "new", &openers, &lists);
        assert_eq!(types, ["image/png", "image/webp"]);
    }

    #[test]
    fn a_list_keeps_the_rest_of_it() {
        let types = ["image/png", "image/webp"].map(str::to_string);
        let new = with(LISTED, &types, "new.desktop");
        let expected = "[Added Associations]\nimage/png=c.desktop;\n\n[Default Applications]\n\
            image/png=new.desktop;gone.desktop;a.desktop;\nimage/svg+xml=draw.desktop\n\
            image/webp=new.desktop;\n\n[Other]\nx=y\n";
        assert_eq!(new, expected);
        assert_eq!(with(&new, &types, "new.desktop"), new, "nothing twice");
        assert_eq!(
            with("", &types[..1], "new.desktop"),
            "[Default Applications]\nimage/png=new.desktop;\n"
        );
    }

    #[test]
    fn an_entry_says_what_it_opens() {
        let folder = tempfile::tempdir().expect("a folder");
        let entry =
            "[Desktop Entry]\nName=View\nName[es]=Ver\nExec=view\nMimeType=image/png;;a/b;\n";
        let write = |name: &str, text: &str| {
            fs::write(folder.path().join(name), text).expect("a file");
        };
        write("view.desktop", entry);
        write("no.desktop", "[Desktop Entry]\nName=N\nExec=n\n");
        let found = openers(&[folder.path().to_path_buf()], "es");
        let mut expected = opener("view", &["image/png", "a/b"]);
        expected.name = "Ver".to_string();
        assert_eq!(found, [expected]);
    }
}
