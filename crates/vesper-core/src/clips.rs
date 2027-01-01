//! What was copied lately: what each thing is, in which order, and what is forgotten.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How many things the user may ask to remember.
pub const COUNTS: [usize; 4] = [50, 100, 200, 500];
/// How much the pictures may take all together. The oldest ones go first.
const PICTURES: usize = 128 << 20;

/// What the user wants to be remembered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Remember {
    pub on: bool,
    pub pictures: bool,
    /// How many things, without the pinned ones.
    pub most: usize,
    /// Also when the session ends. What is pinned always is.
    pub after: bool,
}

impl Default for Remember {
    fn default() -> Self {
        Self {
            on: true,
            pictures: true,
            most: COUNTS[1],
            after: false,
        }
    }
}

/// What was copied, as the programs give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text {
        text: String,
        /// The same with its format, as HTML.
        html: Option<String>,
    },
    Picture {
        mime: String,
        bytes: Arc<[u8]>,
        size: (u32, u32),
    },
    Files(Vec<PathBuf>),
}

/// What it is for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Link,
    Color([u8; 3]),
    Picture,
    Files,
}

impl Content {
    pub fn kind(&self) -> Kind {
        match self {
            Content::Picture { .. } => Kind::Picture,
            Content::Files(_) => Kind::Files,
            Content::Text { text, .. } => {
                let text = text.trim();
                let link = ["https://", "http://", "mailto:"];
                if let Some(color) = color(text) {
                    Kind::Color(color)
                } else if link
                    .iter()
                    .any(|start| text.starts_with(start) && text != *start)
                    && !text.contains(char::is_whitespace)
                {
                    Kind::Link
                } else {
                    Kind::Text
                }
            }
        }
    }

    pub fn without_format(&self) -> Self {
        match self {
            Content::Text { text, .. } => Content::Text {
                text: text.clone(),
                html: None,
            },
            other => other.clone(),
        }
    }

    /// Whether somebody would say that it is the same thing. The format may be another.
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Content::Text { text, .. }, Content::Text { text: other, .. }) => text == other,
            (own, other) => own == other,
        }
    }
}

/// A color as in the web: `#5b63e6`, or with three digits.
fn color(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#')?;
    if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let number = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => {
            let [_, red, green, blue] = number.to_be_bytes();
            Some([red, green, blue])
        }
        3 => Some([8, 4, 0].map(|place| ((number >> place) & 0xf) as u8 * 0x11)),
        _ => None,
    }
}

/// The first line with something, in one piece, for the list.
pub fn first_line(text: &str) -> String {
    const MOST: usize = 200;
    let line = text.lines().find(|line| !line.trim().is_empty());
    let words = line.unwrap_or_default().split_whitespace();
    let line = words.collect::<Vec<_>>().join(" ");
    line.chars().take(MOST).collect()
}

/// The folder that some files share, when they do.
pub fn folder(files: &[PathBuf]) -> Option<&Path> {
    let folder = files.first()?.parent()?;
    files
        .iter()
        .all(|file| file.parent() == Some(folder))
        .then_some(folder)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    /// It does not change while the shell runs.
    pub id: u64,
    pub content: Content,
    /// The name of the application it comes from.
    pub from: Option<String>,
    /// In seconds since 1970.
    pub at: i64,
    pub pinned: bool,
}

/// The newest ones first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clips {
    clips: Vec<Clip>,
    last: u64,
}

impl Clips {
    /// The ones of another session, the newest ones first.
    pub fn new(clips: impl IntoIterator<Item = Clip>) -> Self {
        let mut all = Self::default();
        for mut clip in clips {
            all.last += 1;
            clip.id = all.last;
            all.clips.push(clip);
        }
        all
    }

    pub fn all(&self) -> &[Clip] {
        &self.clips
    }

    pub fn get(&self, id: u64) -> Option<&Clip> {
        self.clips.iter().find(|clip| clip.id == id)
    }

    /// Something was copied. When it was already there it goes up, and stays pinned.
    pub fn add(&mut self, content: Content, from: Option<String>, at: i64) {
        let known = self
            .clips
            .iter()
            .position(|clip| clip.content.same(&content));
        let clip = match known.map(|place| self.clips.remove(place)) {
            Some(old) => Clip {
                from: from.or(old.from),
                content,
                at,
                ..old
            },
            None => {
                self.last += 1;
                Clip {
                    id: self.last,
                    content,
                    from,
                    at,
                    pinned: false,
                }
            }
        };
        self.clips.insert(0, clip);
    }

    /// Forgets the oldest ones over `most`. What is pinned does not count.
    pub fn limit(&mut self, most: usize) {
        let (mut count, mut pictures) = (0, 0);
        self.clips.retain(|clip| {
            if clip.pinned {
                return true;
            }
            count += 1;
            if let Content::Picture { bytes, .. } = &clip.content {
                pictures += bytes.len();
                // The last one is always there, as big as it is.
                return count <= most && (pictures <= PICTURES || pictures == bytes.len());
            }
            count <= most
        });
    }

    pub fn toggle_pin(&mut self, id: u64) {
        if let Some(clip) = self.clips.iter_mut().find(|clip| clip.id == id) {
            clip.pinned = !clip.pinned;
        }
    }

    pub fn forget(&mut self, id: u64) {
        self.clips.retain(|clip| clip.id != id);
    }

    /// What is pinned stays.
    pub fn forget_all(&mut self) {
        self.clips.retain(|clip| clip.pinned);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Content {
        let (text, html) = (text.to_string(), None);
        Content::Text { text, html }
    }

    fn picture(bytes: usize) -> Content {
        Content::Picture {
            mime: "image/png".to_string(),
            bytes: vec![0; bytes].into(),
            size: (1, 1),
        }
    }

    fn texts(clips: &Clips) -> Vec<&str> {
        let clips = clips.all().iter();
        clips
            .filter_map(|clip| match &clip.content {
                Content::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_text_may_be_something_else() {
        let kind = |words: &str| text(words).kind();
        assert_eq!(kind("cargo test"), Kind::Text);
        assert_eq!(kind(" https://fardo.tanis.codes\n"), Kind::Link);
        assert_eq!(kind("https://"), Kind::Text);
        assert_eq!(kind("https://a.b and more"), Kind::Text);
        assert_eq!(kind("#5b63e6"), Kind::Color([0x5b, 0x63, 0xe6]));
        assert_eq!(kind("#fa0"), Kind::Color([0xff, 0xaa, 0]));
        assert_eq!(kind("#1234"), Kind::Text);
        assert_eq!(kind("#+12"), Kind::Text);
    }

    #[test]
    fn what_is_copied_again_goes_up() {
        let mut clips = Clips::default();
        clips.add(text("a"), Some("Ted".to_string()), 1);
        clips.add(text("b"), None, 2);
        let first = clips.all()[1].id;
        clips.toggle_pin(first);
        clips.add(text("a"), None, 3);
        assert_eq!(texts(&clips), ["a", "b"]);
        let clip = clips.get(first).cloned();
        let expected = Clip {
            id: first,
            content: text("a"),
            from: Some("Ted".to_string()),
            at: 3,
            pinned: true,
        };
        assert_eq!(clip, Some(expected));
    }

    #[test]
    fn only_the_oldest_ones_are_forgotten() {
        let mut clips = Clips::default();
        for (at, word) in ["a", "b", "c", "d"].into_iter().enumerate() {
            clips.add(text(word), None, at as i64);
        }
        clips.toggle_pin(clips.all()[3].id);
        clips.limit(2);
        assert_eq!(texts(&clips), ["d", "c", "a"], "the pinned one stays");
        clips.forget(clips.all()[0].id);
        assert_eq!(texts(&clips), ["c", "a"]);
        clips.forget_all();
        assert_eq!(texts(&clips), ["a"]);
    }

    #[test]
    fn the_pictures_do_not_fill_the_memory() {
        let mut clips = Clips::default();
        clips.add(picture(PICTURES), None, 1);
        clips.add(text("a"), None, 2);
        clips.add(picture(PICTURES + 1), None, 3);
        clips.limit(50);
        let kinds: Vec<Kind> = clips.all().iter().map(|clip| clip.content.kind()).collect();
        assert_eq!(kinds, [Kind::Picture, Kind::Text]);
    }

    #[test]
    fn the_list_has_one_line_of_each_text() {
        assert_eq!(first_line("\n   let  a = 1;\n b"), "let a = 1;");
        assert_eq!(first_line(" \n"), "");
        assert_eq!(first_line(&"ñ".repeat(900)).chars().count(), 200);
    }

    #[test]
    fn some_files_share_a_folder() {
        let files = |files: &[&str]| files.iter().map(PathBuf::from).collect::<Vec<_>>();
        let same = files(&["/a/b", "/a/c"]);
        assert_eq!(folder(&same), Some(Path::new("/a")));
        assert_eq!(folder(&files(&["/a/b", "/c/d"])), None);
    }
}
