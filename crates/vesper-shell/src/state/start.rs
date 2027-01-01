//! What the start menu shows, and how the arrows move over it.

use std::ops::Range;

use vesper_core::search::{Found, Place, find};
use vesper_system::recents::Recent;
use vesper_system::session::Request;

use super::taskbar::Shortcut;

/// The applications of each row of a grid, and the files.
const GRID: usize = 6;
const FILES: usize = 2;
/// The recent files before searching.
const FILES_AT_HOME: usize = 4;
/// What a search shows of each kind.
const APPLICATIONS_FOUND: usize = 5;
const FILES_FOUND: usize = 5;

/// Something that can be opened. The numbers are places in the lists of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Application(usize),
    File(usize),
    Action(Request),
    /// The window of the settings.
    Settings,
}

/// The name of a section, and how its entries look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Title {
    Pinned,
    All,
    Recent,
    Best,
    Applications,
    Files,
    Actions,
}

impl Title {
    /// The entries of each row.
    pub fn columns(self) -> usize {
        match self {
            Title::Pinned | Title::All => GRID,
            Title::Recent => FILES,
            Title::Best | Title::Applications | Title::Files | Title::Actions => 1,
        }
    }
}

/// The bytes of a name that were searched.
pub type Marks = Vec<Range<usize>>;
/// The first ones are better. `true` is found by something else than the name.
pub type Rank = (bool, Place);

/// An entry with the bytes of its name that were searched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub entry: Entry,
    pub marks: Marks,
}

impl From<Entry> for Line {
    fn from(entry: Entry) -> Self {
        Line {
            entry,
            marks: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: Title,
    /// Never empty.
    pub lines: Vec<Line>,
}

fn section(title: Title, lines: Vec<Line>) -> Option<Section> {
    (!lines.is_empty()).then_some(Section { title, lines })
}

/// Before searching.
pub fn home(applications: &[Shortcut], pinned: &[String], files: usize) -> Vec<Section> {
    let place = |id: &String| {
        let place = applications
            .iter()
            .position(|known| &known.application.id == id);
        place.map(|place| Entry::Application(place).into())
    };
    let pinned = pinned.iter().filter_map(place).collect();
    let files = (0..files.min(FILES_AT_HOME)).map(|file| Entry::File(file).into());
    [
        section(Title::Pinned, pinned),
        section(Title::Recent, files.collect()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub fn all(applications: &[Shortcut]) -> Vec<Section> {
    let lines = (0..applications.len()).map(|place| Entry::Application(place).into());
    section(Title::All, lines.collect()).into_iter().collect()
}

/// The places of the applications that a search finds, the better ones first. Without one, all of them.
pub fn search(search: &str, applications: &[Shortcut]) -> Vec<usize> {
    if search.is_empty() {
        return (0..applications.len()).collect();
    }
    let found = applications.iter().enumerate();
    let mut found: Vec<_> = found
        .filter_map(|(place, shortcut)| Some((application(shortcut, search)?.0, place)))
        .collect();
    found.sort();
    found.into_iter().map(|(_, place)| place).collect()
}

/// What a search finds. `actions` have their names in the language of now.
pub fn results(
    search: &str,
    applications: &[Shortcut],
    files: &[Recent],
    actions: &[(Entry, String)],
) -> Vec<Section> {
    let mut applications: Vec<_> = applications
        .iter()
        .enumerate()
        .filter_map(|(place, shortcut)| {
            let (rank, marks) = application(shortcut, search)?;
            let entry = Entry::Application(place);
            Some((rank, Line { entry, marks }))
        })
        .collect();
    // They are by name already, and it keeps that order between equals.
    applications.sort_by_key(|(rank, _)| *rank);
    let mut applications: Vec<Line> = applications
        .into_iter()
        .map(|(_, line)| line)
        .take(APPLICATIONS_FOUND + 1)
        .collect();
    let files = files.iter().enumerate().filter_map(|(place, file)| {
        let found = find(file.path.file_name()?.to_str()?, search)?;
        Some(Line {
            entry: Entry::File(place),
            marks: found.marks,
        })
    });
    let actions = actions.iter().filter_map(|(entry, name)| {
        Some(Line {
            entry: *entry,
            marks: find(name, search)?.marks,
        })
    });
    let best = applications.drain(..applications.len().min(1)).collect();
    [
        section(Title::Best, best),
        section(Title::Applications, applications),
        section(Title::Files, files.take(FILES_FOUND).collect()),
        section(Title::Actions, actions.collect()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// How well an application answers a search: by its name before by what it is.
pub fn application(shortcut: &Shortcut, search: &str) -> Option<(Rank, Marks)> {
    let application = &shortcut.application;
    if let Some(Found { place, marks }) = find(&application.name, search) {
        return Some(((false, place), marks));
    }
    let others = application.keywords.iter().chain(&application.about);
    let others = others
        .map(String::as_str)
        .chain([application.program()])
        .filter_map(|text| find(text, search));
    let place = others.map(|found| found.place).min()?;
    // In the middle of a word that is not seen, it would look like an error.
    (place != Place::Inside).then(|| ((true, place), Vec::new()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    Left,
    Right,
}

/// The entry at a place, counting all the sections together.
pub fn entry(sections: &[Section], place: usize) -> Option<Entry> {
    let mut lines = sections.iter().flat_map(|section| &section.lines);
    lines.nth(place).map(|line| line.entry)
}

/// Where the selection goes with an arrow. It stays at the ends.
pub fn step(sections: &[Section], from: Option<usize>, step: Step) -> Option<usize> {
    let total: usize = sections.iter().map(|section| section.lines.len()).sum();
    let Some(from) = from.filter(|from| *from < total) else {
        return (total > 0).then_some(0);
    };
    match step {
        Step::Left => return Some(from.saturating_sub(1)),
        Step::Right => return Some((from + 1).min(total - 1)),
        Step::Up | Step::Down => {}
    }
    // The rows of all the sections, as the places that each one has.
    let mut rows: Vec<Range<usize>> = Vec::new();
    let mut first = 0;
    for section in sections {
        let end = first + section.lines.len();
        while first < end {
            let next = (first + section.title.columns()).min(end);
            rows.push(first..next);
            first = next;
        }
    }
    let row = rows.iter().position(|row| row.contains(&from))?;
    let other = match step {
        Step::Up => row.checked_sub(1),
        _ => Some(row + 1),
    };
    let Some(other) = other.and_then(|other| rows.get(other)) else {
        return Some(from);
    };
    Some((other.start + from - rows[row].start).min(other.end - 1))
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use chrono::Local;
    use pretty_assertions::assert_eq;
    use vesper_system::applications::Application;

    use super::*;

    fn shortcut(name: &str, about: &str) -> Shortcut {
        Shortcut {
            application: Application {
                name: name.to_string(),
                about: Some(about.to_string()),
                ..Application::unknown(&name.to_lowercase())
            },
            icon: None,
            big: None,
        }
    }

    fn applications() -> Vec<Shortcut> {
        vec![
            shortcut("Fardo", "Archive manager"),
            shortcut("Latexo", "System monitor"),
            shortcut("Ollada", "Image viewer"),
        ]
    }

    fn file(path: &str) -> Recent {
        Recent {
            path: path.into(),
            at: Local::now(),
        }
    }

    fn shown(sections: &[Section]) -> Vec<(Title, Vec<Entry>)> {
        let entries = |section: &Section| section.lines.iter().map(|line| line.entry).collect();
        sections
            .iter()
            .map(|section| (section.title, entries(section)))
            .collect()
    }

    #[test]
    fn the_pinned_ones_keep_their_order() {
        let pinned = ["ollada", "missing", "fardo"].map(str::to_string);
        let expected = [
            (
                Title::Pinned,
                vec![Entry::Application(2), Entry::Application(0)],
            ),
            (Title::Recent, vec![Entry::File(0)]),
        ];
        assert_eq!(shown(&home(&applications(), &pinned, 1)), expected);
        assert_eq!(home(&applications(), &[], 0), Vec::new());
        assert_eq!(home(&[], &pinned, 9)[0].lines.len(), FILES_AT_HOME);
    }

    #[test]
    fn a_search_has_the_best_application_first() {
        let files = [file("/a/plain.txt"), file("/la/b.txt")];
        let actions = [(Entry::Action(Request::Lock), "Lock the screen".to_string())];
        let found = results("la", &applications(), &files, &actions);
        let expected = [
            (Title::Best, vec![Entry::Application(1)]),
            (Title::Applications, vec![Entry::Application(2)]),
            (Title::Files, vec![Entry::File(0)]),
        ];
        assert_eq!(shown(&found), expected);
        assert_eq!(found[0].lines[0].marks, [0..2]);
        let found = results("lock", &applications(), &files, &actions);
        assert_eq!(
            shown(&found),
            [(Title::Actions, vec![Entry::Action(Request::Lock)])]
        );
    }

    #[test]
    fn an_application_is_found_by_what_it_is() {
        let found = |search| shown(&results(search, &applications(), &[], &[]));
        assert_eq!(
            found("viewer"),
            [(Title::Best, vec![Entry::Application(2)])]
        );
        assert_eq!(found("iewer"), []);
    }

    #[test]
    fn the_arrows_move_over_the_sections() {
        let lines = |count| (0..count).map(|file| Entry::File(file).into()).collect();
        let sections = [
            Section {
                title: Title::Pinned,
                lines: lines(8),
            },
            Section {
                title: Title::Recent,
                lines: lines(3),
            },
        ];
        let go = |from, to| step(&sections, from, to);
        assert_eq!(go(None, Step::Down), Some(0));
        assert_eq!(go(Some(1), Step::Down), Some(7));
        assert_eq!(go(Some(4), Step::Down), Some(7), "a shorter row");
        assert_eq!(go(Some(7), Step::Down), Some(9));
        assert_eq!(go(Some(9), Step::Down), Some(10));
        assert_eq!(go(Some(10), Step::Down), Some(10));
        assert_eq!(go(Some(8), Step::Up), Some(6));
        assert_eq!(go(Some(2), Step::Up), Some(2));
        assert_eq!(go(Some(0), Step::Left), Some(0));
        assert_eq!(go(Some(10), Step::Right), Some(10));
        assert_eq!(go(Some(40), Step::Up), Some(0));
        assert_eq!(step(&[], None, Step::Down), None);
        assert_eq!(entry(&sections, 8), Some(Entry::File(0)));
        assert_eq!(entry(&sections, 11), None);
    }
}
