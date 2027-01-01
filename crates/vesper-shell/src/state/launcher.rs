//! What the launcher shows: where each line is, and how the selection moves.

use std::ops::Range;

use vesper_core::search::{Place, find};
use vesper_system::recents::Recent;
use vesper_system::session::Request;

use super::start::{Marks, application};
use super::taskbar::Shortcut;
use crate::theme::metrics;

/// The applications before searching that go first.
const SUGGESTED: usize = 5;
/// The most of each kind that a search shows. Nobody reads further: they write another letter.
const FOUND: usize = 20;
const FILES_FOUND: usize = 8;

/// What a line opens. The numbers are places in the lists of [`Sources`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Application(usize),
    Window(usize),
    File(usize),
    /// A page of the settings.
    Page(usize),
    Action(Request),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Title {
    Suggestions,
    Applications,
    Windows,
    Files,
    Settings,
    Actions,
}

/// A name, and what goes with it.
pub type Named = (String, String);

/// Everything that can be opened.
pub struct Sources<'a> {
    /// By their name.
    pub applications: &'a [Shortcut],
    /// The ids of the ones that are suggested while there are not enough in use.
    pub pinned: &'a [String],
    /// How much an application is used, by its id.
    pub used: &'a dyn Fn(&str) -> f64,
    pub windows: &'a [Named],
    pub files: &'a [Recent],
    pub pages: &'a [Named],
    /// With the ones that show before searching first.
    pub actions: &'a [(Request, String)],
    /// How many of them that is.
    pub first_actions: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub item: Item,
    pub marks: Marks,
}

impl From<Item> for Line {
    fn from(item: Item) -> Self {
        let marks = Vec::new();
        Self { item, marks }
    }
}

/// What the list has, from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Title(Title),
    Line(Line),
}

impl Row {
    fn height(&self) -> f32 {
        match self {
            Row::Title(_) => metrics::LAUNCHER_TITLE,
            Row::Line(_) => metrics::LAUNCHER_LINE,
        }
    }
}

/// How well it answers, the best ones first: by its name before by what it is, and by where.
type Rank = (bool, Place);

#[derive(Debug, Default)]
pub struct List {
    rows: Vec<Row>,
    /// The row of each line.
    lines: Vec<usize>,
    /// Where each row starts, and the end of the last one.
    tops: Vec<f32>,
    pub selected: usize,
}

impl List {
    pub fn new(search: &str, sources: &Sources) -> Self {
        Self::with(match search.is_empty() {
            true => home(sources),
            false => results(search, sources),
        })
    }

    pub fn of_actions(actions: &[(Request, String)]) -> Self {
        let lines = actions
            .iter()
            .map(|(request, _)| Item::Action(*request).into());
        Self::with([(Title::Actions, lines.collect())])
    }

    fn with(sections: impl IntoIterator<Item = (Title, Vec<Line>)>) -> Self {
        let mut list = Self::default();
        for (title, lines) in sections {
            if !lines.is_empty() {
                list.rows.push(Row::Title(title));
            }
            for line in lines {
                list.lines.push(list.rows.len());
                list.rows.push(Row::Line(line));
            }
        }
        let mut top = 0.0;
        list.tops.push(top);
        for row in &list.rows {
            top += row.height();
            list.tops.push(top);
        }
        list
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn chosen(&self) -> Option<Item> {
        let row = self.lines.get(self.selected)?;
        match &self.rows[*row] {
            Row::Line(line) => Some(line.item),
            Row::Title(_) => None,
        }
    }

    /// The next line, or the one before. After the last one comes the first.
    pub fn step(&mut self, down: bool) {
        let count = self.lines.len().max(1);
        self.selected = match down {
            true => (self.selected + 1) % count,
            false => (self.selected + count - 1) % count,
        };
    }

    /// Selects the same thing as in another list, when it is still there.
    pub fn select(&mut self, item: Option<Item>) {
        let is =
            |row: &usize| matches!(&self.rows[*row], Row::Line(line) if Some(line.item) == item);
        self.selected = self.lines.iter().position(is).unwrap_or(0);
    }

    pub fn height(&self) -> f32 {
        self.tops.last().copied().unwrap_or_default()
    }

    /// Where the list has to start so the selected line is seen whole, in a place of that height. Nothing when it is.
    pub fn reveal(&self, from: f32, place: f32) -> Option<f32> {
        let row = *self.lines.get(self.selected)?;
        // The name of its part comes with the first one.
        let first = match row.checked_sub(1) {
            Some(before) if matches!(self.rows[before], Row::Title(_)) => before,
            _ => row,
        };
        let (top, end) = (self.tops[first], self.tops[row + 1]);
        if top < from {
            Some(top)
        } else if end > from + place {
            Some(end - place)
        } else {
            None
        }
    }

    /// The rows that are seen from there, each one with its place, and the line that it is.
    pub fn seen(&self, from: f32, place: f32) -> (Range<usize>, f32) {
        let first = self.tops.partition_point(|top| *top <= from);
        let first = first.saturating_sub(1).min(self.rows.len());
        let end = self.tops.partition_point(|top| *top < from + place);
        let end = end.clamp(first, self.rows.len());
        (first..end, self.tops[first])
    }

    pub fn row(&self, row: usize) -> &Row {
        &self.rows[row]
    }

    /// Which one of the lines is in a row.
    pub fn line_at(&self, row: usize) -> Option<usize> {
        self.lines.binary_search(&row).ok()
    }
}

/// Before searching: what is used most, and everything else under it.
fn home(sources: &Sources) -> Vec<(Title, Vec<Line>)> {
    let id = |place: usize| &sources.applications[place].application.id;
    let all = 0..sources.applications.len();
    let score = |place: usize| (sources.used)(id(place));
    let mut suggested: Vec<usize> = all.clone().filter(|place| score(*place) > 0.0).collect();
    suggested.sort_by(|a, b| score(*b).total_cmp(&score(*a)));
    let pinned = sources.pinned.iter();
    for place in pinned.filter_map(|pinned| all.clone().find(|place| id(*place) == pinned)) {
        if !suggested.contains(&place) {
            suggested.push(place);
        }
    }
    suggested.truncate(SUGGESTED);
    let rest = all.filter(|place| !suggested.contains(place));
    let line = |place: usize| Line::from(Item::Application(place));
    let rest = rest.map(line).collect();
    let actions = sources.actions.iter().take(sources.first_actions);
    let actions = actions.map(|(request, _)| Item::Action(*request).into());
    vec![
        (
            Title::Suggestions,
            suggested.iter().copied().map(line).collect(),
        ),
        (Title::Actions, actions.collect()),
        (Title::Applications, rest),
    ]
}

/// The part with the best answer goes first.
fn results(search: &str, sources: &Sources) -> Vec<(Title, Vec<Line>)> {
    let applications = sources.applications.iter().enumerate();
    let mut applications: Vec<(Rank, f64, Line)> = applications
        .filter_map(|(place, shortcut)| {
            let (rank, marks) = application(shortcut, search)?;
            let item = Item::Application(place);
            let used = (sources.used)(&shortcut.application.id);
            Some((rank, used, Line { item, marks }))
        })
        .collect();
    // They are by name already, and it keeps that order between equals.
    applications.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    let applications = applications.into_iter().map(|(rank, _, line)| (rank, line));
    let named = |list: &[Named], item: fn(usize) -> Item| {
        let found = list
            .iter()
            .enumerate()
            .filter_map(|(place, (name, about))| {
                let item = item(place);
                if let Some(found) = find(name, search) {
                    let marks = found.marks;
                    return Some(((false, found.place), Line { item, marks }));
                }
                let found = find(about, search)?;
                (found.place != Place::Inside).then(|| ((true, found.place), item.into()))
            });
        found.collect::<Vec<_>>()
    };
    let files = sources.files.iter().enumerate();
    let files = files.filter_map(|(place, file)| {
        let found = find(file.path.file_name()?.to_str()?, search)?;
        let (item, marks) = (Item::File(place), found.marks);
        Some(((false, found.place), Line { item, marks }))
    });
    let actions = sources.actions.iter().filter_map(|(request, name)| {
        let found = find(name, search)?;
        let (item, marks) = (Item::Action(*request), found.marks);
        Some(((false, found.place), Line { item, marks }))
    });
    let mut parts = [
        (Title::Applications, applications.collect(), FOUND),
        (Title::Windows, named(sources.windows, Item::Window), FOUND),
        (Title::Files, files.collect(), FILES_FOUND),
        (Title::Settings, named(sources.pages, Item::Page), FOUND),
        (Title::Actions, actions.collect::<Vec<_>>(), FOUND),
    ]
    .map(|(title, mut lines, most)| {
        lines.sort_by_key(|(rank, _)| *rank);
        lines.truncate(most);
        let best = lines.first().map(|(rank, _)| *rank);
        let lines: Vec<Line> = lines.into_iter().map(|(_, line)| line).collect();
        (best, title, lines)
    });
    parts.sort_by_key(|(best, _, _)| (best.is_none(), *best));
    let parts = parts.into_iter();
    parts.map(|(_, title, lines)| (title, lines)).collect()
}

#[cfg(test)]
mod tests {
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
        }
    }

    fn named(name: &str, about: &str) -> Named {
        (name.to_string(), about.to_string())
    }

    fn list(search: &str, used: &dyn Fn(&str) -> f64) -> List {
        let applications = ["Fardo", "Latexo", "Ollada", "Ted", "Vano", "Zed", "Zim"];
        let sources = Sources {
            applications: &applications.map(|name| shortcut(name, "Thing for work")),
            pinned: &["ted", "gone", "zim"].map(str::to_string),
            used,
            windows: &[named("Notes", "Ted"), named("Lake", "Ollada")],
            files: &[],
            pages: &[named("Power", "Lid and battery")],
            actions: &[
                (Request::Lock, "Lock the session".to_string()),
                (Request::Restart, "Restart".to_string()),
            ],
            first_actions: 1,
        };
        List::new(search, &sources)
    }

    fn rows(list: &List) -> Vec<Result<Title, Item>> {
        let rows = list.rows.iter().map(|row| match row {
            Row::Title(title) => Ok(*title),
            Row::Line(line) => Err(line.item),
        });
        rows.collect()
    }

    #[test]
    fn what_is_used_most_goes_first() {
        let list = list("", &|id| match id {
            "zed" => 3.0,
            "vano" => 1.0,
            _ => 0.0,
        });
        let application = |place| Err(Item::Application(place));
        let expected = [
            Ok(Title::Suggestions),
            application(5),
            application(4),
            application(3),
            application(6),
            Ok(Title::Actions),
            Err(Item::Action(Request::Lock)),
            Ok(Title::Applications),
            application(0),
            application(1),
            application(2),
        ];
        assert_eq!(rows(&list), expected);
        assert_eq!(list.chosen(), Some(Item::Application(5)));
    }

    #[test]
    fn the_best_answer_goes_first_of_any_kind() {
        let found = |search| rows(&list(search, &|id| f64::from(u8::from(id == "zim"))));
        let expected = [
            Ok(Title::Applications),
            Err(Item::Application(1)),
            Err(Item::Application(2)),
            Ok(Title::Windows),
            Err(Item::Window(1)),
        ];
        assert_eq!(found("la"), expected);
        assert_eq!(found("z")[1], Err(Item::Application(6)), "the one in use");
        assert_eq!(
            found("lid"),
            [Ok(Title::Settings), Err(Item::Page(0))],
            "by what it is"
        );
        assert_eq!(found("lock")[0], Ok(Title::Actions));
        assert_eq!(found("nothing"), []);
    }

    #[test]
    fn the_arrows_go_round() {
        let mut found = list("la", &|_| 0.0);
        found.step(false);
        assert_eq!(found.chosen(), Some(Item::Window(1)));
        found.step(true);
        assert_eq!(found.chosen(), Some(Item::Application(1)));
        found.select(Some(Item::Application(2)));
        assert_eq!(found.selected, 1);
        found.select(Some(Item::File(8)));
        assert_eq!(found.selected, 0);
        let mut nothing = list("nothing", &|_| 0.0);
        nothing.step(true);
        assert_eq!((nothing.chosen(), nothing.is_empty()), (None, true));
        assert_eq!(nothing.reveal(0.0, 10.0), None);
        assert_eq!(nothing.seen(0.0, 10.0), (0..0, 0.0));
    }

    #[test]
    fn only_what_is_seen_is_drawn() {
        let (title, line) = (metrics::LAUNCHER_TITLE, metrics::LAUNCHER_LINE);
        let mut list = list("", &|_| 0.0);
        // Two suggestions and an action, each part with its title.
        assert_eq!(list.seen(0.0, title + line), (0..2, 0.0));
        assert_eq!(list.seen(title, line), (1..2, title));
        assert_eq!(list.seen(title + 1.0, line), (1..3, title));
        assert_eq!(list.line_at(0), None);
        assert_eq!(list.line_at(2), Some(1));
        let place = title + line;
        assert_eq!(list.reveal(0.0, place), None);
        list.step(true);
        assert_eq!(list.reveal(0.0, place), Some(line));
        list.step(false);
        assert_eq!(list.reveal(line, place), Some(0.0), "with its title");
        list.step(false);
        let end = list.height();
        assert_eq!(list.reveal(0.0, place), Some(end - place));
        assert_eq!(list.seen(end - place, place).0.end, list.rows.len());
    }
}
