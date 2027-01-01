//! What the window of the history shows: its parts, what a search finds, and the texts of each thing.

use chrono::{DateTime, Days, Local};
use rust_i18n::t;
use vesper_core::clips::{Clip, Clips, Content, Kind, first_line, folder};
use vesper_core::search::find;

use super::{date, finder};

/// How much of a long text is searched, so each letter that is typed is as quick.
const SEARCHED: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Title {
    Pinned,
    Today,
    Yesterday,
    Before,
}

/// Each line is the id of something that was copied.
pub type Line = finder::Line<u64>;
pub type List = finder::List<u64, Title>;

pub fn list(clips: &Clips, search: &str, now: &DateTime<Local>, locale: &str) -> List {
    let mut parts = [
        (Title::Pinned, Vec::new()),
        (Title::Today, Vec::new()),
        (Title::Yesterday, Vec::new()),
        (Title::Before, Vec::new()),
    ];
    let today = now.date_naive();
    for clip in clips.all() {
        let Some(marks) = found(clip, search, locale) else {
            continue;
        };
        let day = at(clip).date_naive();
        let part = if clip.pinned {
            0
        } else if day >= today {
            1
        } else if day + Days::new(1) == today {
            2
        } else {
            3
        };
        let item = clip.id;
        parts[part].1.push(Line { item, marks });
    }
    List::with(parts)
}

/// What to mark of its name, or nothing when it is not what is searched.
fn found(clip: &Clip, search: &str, locale: &str) -> Option<super::start::Marks> {
    if search.is_empty() {
        return Some(Vec::new());
    }
    if let Some(found) = find(&name(&clip.content, locale), search) {
        return Some(found.marks);
    }
    let inside = match &clip.content {
        Content::Text { text, .. } => {
            let end = text.char_indices().nth(SEARCHED);
            find(&text[..end.map_or(text.len(), |(end, _)| end)], search).is_some()
        }
        Content::Files(files) => files
            .iter()
            .any(|file| find(&file.to_string_lossy(), search).is_some()),
        Content::Picture { .. } => false,
    };
    let about = || {
        let from = clip.from.as_deref().unwrap_or_default();
        find(from, search).is_some() || find(&kind(clip.content.kind(), locale), search).is_some()
    };
    (inside || about()).then(Vec::new)
}

pub fn at(clip: &Clip) -> DateTime<Local> {
    let at = DateTime::from_timestamp(clip.at, 0).unwrap_or_default();
    at.with_timezone(&Local)
}

/// How the list calls it.
pub fn name(content: &Content, locale: &str) -> String {
    match content {
        Content::Text { text, .. } => first_line(text),
        Content::Picture {
            size: (width, height),
            ..
        } => t!(
            "clipboard.picture_of",
            locale = locale,
            width = width,
            height = height
        )
        .into_owned(),
        Content::Files(files) => match files.as_slice() {
            [file] => file_name(file),
            files => {
                let folder = folder(files).and_then(|folder| folder.file_name());
                let count = files.len();
                match folder {
                    Some(folder) => t!(
                        "clipboard.files_of",
                        locale = locale,
                        count = count,
                        folder = folder.to_string_lossy()
                    ),
                    None => t!("clipboard.files_count", locale = locale, count = count),
                }
                .into_owned()
            }
        },
    }
}

pub fn file_name(file: &std::path::Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}

pub fn kind(kind: Kind, locale: &str) -> String {
    match kind {
        Kind::Text => t!("clipboard.text", locale = locale),
        Kind::Link => t!("clipboard.link", locale = locale),
        Kind::Color(_) => t!("clipboard.color", locale = locale),
        Kind::Picture => t!("clipboard.picture", locale = locale),
        Kind::Files => t!("clipboard.files", locale = locale),
    }
    .into_owned()
}

/// `Hace 2 min`, or `Ayer, 21:14`.
pub fn when(clip: &Clip, now: &DateTime<Local>, locale: &str) -> String {
    let then = at(clip);
    let mut ago = date::ago(&then, now, locale);
    if then.date_naive() != now.date_naive() {
        ago = format!("{ago}, {}", date::time(&then));
    }
    let mut letters = ago.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// How much it is: `3 líneas, 92 caracteres`.
pub fn amount(content: &Content, locale: &str) -> String {
    match content {
        Content::Text { text, .. } => {
            let (lines, count) = (text.trim_end().lines().count(), text.chars().count());
            match (lines, count) {
                (0 | 1, 1) => t!("clipboard.letter", locale = locale),
                (0 | 1, _) => t!("clipboard.letters", locale = locale, count = count),
                _ => t!(
                    "clipboard.lines",
                    locale = locale,
                    lines = lines,
                    count = count
                ),
            }
            .into_owned()
        }
        Content::Picture {
            bytes,
            size: (width, height),
            ..
        } => format!("{width} x {height}, {}", size(bytes.len())),
        Content::Files(files) => match files.len() {
            1 => t!("clipboard.file", locale = locale).into_owned(),
            count => t!("clipboard.files_count", locale = locale, count = count).into_owned(),
        },
    }
}

fn size(bytes: usize) -> String {
    const MEGA: usize = 1_000_000;
    match bytes {
        0..MEGA => format!("{} KB", bytes.div_ceil(1000)),
        _ => format!("{} MB", (bytes + MEGA / 2) / MEGA),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use chrono::TimeZone as _;
    use pretty_assertions::assert_eq;

    use super::super::finder::Row;
    use super::*;

    fn text(text: &str) -> Content {
        let (text, html) = (text.to_string(), None);
        Content::Text { text, html }
    }

    fn now() -> DateTime<Local> {
        let now = Local.with_ymd_and_hms(2027, 1, 1, 18, 42, 0);
        now.single().expect("a date")
    }

    fn clips() -> Clips {
        let mut clips = Clips::default();
        let at = |hours: i64| now().timestamp() - hours * 3600;
        clips.add(text("Calle del Príncipe"), None, at(300));
        clips.add(text("old"), None, at(200));
        let files = vec![
            "/home/Documentos/casa.pdf".into(),
            "/home/Documentos/b".into(),
        ];
        clips.add(Content::Files(files), Some("Hórreo".to_string()), at(24));
        clips.add(text("one\ntwo"), Some("ted".to_string()), at(1));
        clips.toggle_pin(1);
        clips
    }

    fn rows(search: &str) -> Vec<Result<Title, u64>> {
        let list = list(&clips(), search, &now(), "es");
        let rows = list.rows.iter().map(|row| match row {
            Row::Title(title) => Ok(*title),
            Row::Line(line) => Err(line.item),
        });
        rows.collect()
    }

    #[test]
    fn each_day_has_its_part() {
        let expected = [
            Ok(Title::Pinned),
            Err(1),
            Ok(Title::Today),
            Err(4),
            Ok(Title::Yesterday),
            Err(3),
            Ok(Title::Before),
            Err(2),
        ];
        assert_eq!(rows(""), expected);
    }

    #[test]
    fn a_search_looks_inside() {
        assert_eq!(rows("principe"), [Ok(Title::Pinned), Err(1)]);
        assert_eq!(rows("two"), [Ok(Title::Today), Err(4)]);
        assert_eq!(rows("casa.pdf"), [Ok(Title::Yesterday), Err(3)]);
        assert_eq!(rows("horreo"), [Ok(Title::Yesterday), Err(3)]);
        assert_eq!(rows("nothing"), []);
    }

    #[test]
    fn each_thing_says_what_it_is() {
        let clips = clips();
        let said = |place: usize| {
            let clip = &clips.all()[place];
            let name = name(&clip.content, "es");
            (name, when(clip, &now(), "es"), amount(&clip.content, "es"))
        };
        let words = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(said(0), words("one", "Hace 1 h", "2 líneas, 7 caracteres"));
        let files = words("2 archivos de Documentos", "Ayer, 18:42", "2 archivos");
        assert_eq!(said(1), files);
        let picture = Content::Picture {
            mime: "image/png".to_string(),
            bytes: vec![0; 639_100].into(),
            size: (1920, 1080),
        };
        assert_eq!(name(&picture, "es"), "Imagen de 1920 x 1080");
        assert_eq!(amount(&picture, "es"), "1920 x 1080, 640 KB");
        assert_eq!(size(12_600_000), "13 MB");
    }
}
