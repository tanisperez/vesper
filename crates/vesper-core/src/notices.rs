//! What the applications notify: the notices on the screen and the ones that wait in the panel.

use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, Local, Timelike as _};

use crate::fields::{Fields, Place, Value, choice, put};
use crate::link::Waiting;

/// The oldest ones go away when there are more.
const MAX: usize = 100;
/// The letters that are kept of a text. An application may send any amount.
const TEXT_MAX: usize = 600;
/// The most that a notice may ask for to stay on the screen.
const ON_SCREEN_MAX: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub key: String,
    pub name: String,
}

/// The action of a click on the notice itself.
pub const DEFAULT: &str = "default";

choice!(
    /// What the lock says of the ones that came.
    InLock {
        /// With the title of the last one.
        Whole => "whole",
        /// Only from which application they are.
        #[default]
        Names => "names",
        Nothing => "nothing",
    }
);

/// How the user wants to hear of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manners {
    /// Whether they stay off the screen between two hours of each day.
    pub by_hours: bool,
    pub from: u8,
    pub to: u8,
    /// And while a window has the whole screen.
    pub not_over_full: bool,
    /// How long one is on the screen when it does not say it, in seconds.
    pub seconds: u8,
    pub in_lock: InLock,
    /// The applications that cannot notify.
    pub off: Vec<String>,
}

impl Default for Manners {
    fn default() -> Self {
        Self {
            by_hours: false,
            from: 23,
            to: 8,
            not_over_full: true,
            seconds: 5,
            in_lock: InLock::default(),
            off: Vec::new(),
        }
    }
}

impl Manners {
    pub const SECONDS: [u8; 3] = [3, 5, 10];

    /// Whether it is one of the hours to be quiet. They may go past midnight.
    fn is_quiet(&self, hour: u8) -> bool {
        let (from, to) = (self.from, self.to);
        self.by_hours
            && match from <= to {
                true => (from..to).contains(&hour),
                false => hour >= from || hour < to,
            }
    }
}

impl Fields for Manners {
    fn fields(&self) -> Vec<(Place, Value)> {
        vec![
            (("notifications", "quiet_hours"), self.by_hours.into()),
            (("notifications", "quiet_from"), i64::from(self.from).into()),
            (("notifications", "quiet_to"), i64::from(self.to).into()),
            (
                ("notifications", "quiet_full_screen"),
                self.not_over_full.into(),
            ),
            (("notifications", "seconds"), i64::from(self.seconds).into()),
            (("notifications", "in_lock"), self.in_lock.key().into()),
            (("notifications", "off"), self.off.as_slice().into()),
        ]
    }

    fn set(&mut self, (_, key): Place, value: &Value) {
        let number = |from, to| {
            let number = value.number(from, to);
            number.and_then(|number| u8::try_from(number).ok())
        };
        match key {
            "quiet_hours" => put(&mut self.by_hours, value.switch()),
            "quiet_from" => put(&mut self.from, number(0, 23)),
            "quiet_to" => put(&mut self.to, number(0, 23)),
            "quiet_full_screen" => put(&mut self.not_over_full, value.switch()),
            "seconds" => put(&mut self.seconds, number(1, 60)),
            "in_lock" => put(&mut self.in_lock, value.text().and_then(InLock::parse)),
            "off" => put(&mut self.off, value.list().map(<[String]>::to_vec)),
            _ => {}
        }
    }
}

/// How long a notice is on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stay {
    For(Duration),
    /// What the user says.
    Usual,
    /// Until the user closes it.
    Always,
}

impl Stay {
    /// From the milliseconds of the protocol, negative for the usual ones and zero for no end.
    pub fn of(milliseconds: i32, urgent: bool) -> Self {
        match u64::try_from(milliseconds) {
            Ok(0) => Stay::Always,
            Ok(time) => Stay::For(Duration::from_millis(time).min(ON_SCREEN_MAX)),
            Err(_) if urgent => Stay::Always,
            Err(_) => Stay::Usual,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub id: u32,
    /// Another one each time that its application changes it.
    pub revision: u64,
    /// The name of the desktop entry of its application, or else of the application.
    pub application: String,
    pub title: String,
    pub body: String,
    pub actions: Vec<Action>,
    pub urgent: bool,
    /// It is not kept when it leaves the screen.
    pub transient: bool,
    /// It stays after one of its actions.
    pub resident: bool,
    /// The file of a picture that is shown whole.
    pub picture: Option<PathBuf>,
    pub stay: Stay,
    pub at: DateTime<Local>,
    pub on_screen: bool,
    pub seen: bool,
}

impl Notice {
    /// Whether a click on it does something.
    pub fn opens(&self) -> bool {
        self.actions.iter().any(|action| action.key == DEFAULT)
    }

    /// The ones with a button.
    pub fn buttons(&self) -> impl Iterator<Item = &Action> {
        let named = |action: &&Action| action.key != DEFAULT && !action.name.is_empty();
        self.actions.iter().filter(named)
    }
}

/// All of them, the newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notices {
    /// Whether they come to Vesper and not to another desktop.
    pub present: bool,
    /// Do not disturb: only the urgent ones go to the screen.
    pub silent: bool,
    pub manners: Manners,
    /// Whether a window has the whole screen.
    pub full_screen: bool,
    pub list: Vec<Notice>,
    last: u32,
    revision: u64,
}

impl Notices {
    /// Whether only the urgent ones go to the screen at that moment.
    pub fn is_quiet(&self, now: &DateTime<Local>) -> bool {
        let hour = u8::try_from(now.hour()).unwrap_or_default();
        self.silent
            || self.manners.is_quiet(hour)
            || (self.full_screen && self.manners.not_over_full)
    }

    /// Adds one, in place of the one with its id when there is one. Gives its id, and the ids of the ones
    /// that had to go.
    pub fn add(&mut self, mut notice: Notice) -> (u32, Vec<u32>) {
        let known = self.list.iter().position(|known| known.id == notice.id);
        match known {
            Some(place) => drop(self.list.remove(place)),
            None => {
                // Zero is not an id.
                self.last = self.last.checked_add(1).unwrap_or(1);
                notice.id = self.last;
            }
        }
        self.revision += 1;
        notice.revision = self.revision;
        notice.title = plain(&notice.title);
        notice.body = plain(&notice.body);
        notice.on_screen = !self.is_quiet(&notice.at) || notice.urgent;
        notice.seen = false;
        if notice.stay == Stay::Usual {
            let seconds = u64::from(self.manners.seconds);
            notice.stay = Stay::For(Duration::from_secs(seconds));
        }
        let id = notice.id;
        let off = self.manners.off.contains(&notice.application);
        if !off && (notice.on_screen || !notice.transient) {
            self.list.insert(0, notice);
        }
        let old = self.list.split_off(self.list.len().min(MAX));
        (id, old.into_iter().map(|notice| notice.id).collect())
    }

    /// Whether it was there.
    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.list.len();
        self.list.retain(|notice| notice.id != id);
        self.list.len() < before
    }

    /// Takes one off the screen. `true` when it goes away completely.
    pub fn hide(&mut self, id: u32) -> bool {
        let Some(notice) = self.list.iter_mut().find(|notice| notice.id == id) else {
            return false;
        };
        notice.on_screen = false;
        notice.transient && self.remove(id)
    }

    /// The user looked at all of them.
    pub fn see(&mut self) {
        for notice in &mut self.list {
            notice.seen = true;
        }
    }

    pub fn unseen(&self) -> usize {
        self.list.iter().filter(|notice| !notice.seen).count()
    }

    /// How many each application has that were not seen, the last one first. For the lock.
    pub fn waiting(&self) -> Vec<Waiting> {
        let mut all: Vec<Waiting> = Vec::new();
        let in_lock = self.manners.in_lock;
        if in_lock == InLock::Nothing {
            return all;
        }
        let kept = |notice: &&Notice| !notice.seen && !notice.transient;
        for notice in self.list.iter().filter(kept) {
            let known = all
                .iter_mut()
                .find(|waiting| waiting.application == notice.application);
            match known {
                Some(waiting) => waiting.count += 1,
                None => all.push(Waiting {
                    application: notice.application.clone(),
                    count: 1,
                    at: notice.at.timestamp(),
                    title: (in_lock == InLock::Whole).then(|| notice.title.clone()),
                }),
            }
        }
        all
    }

    pub fn on_screen(&self) -> impl Iterator<Item = &Notice> {
        self.list.iter().filter(|notice| notice.on_screen)
    }
}

/// A text without the marks of HTML that some applications send even when nobody asks for them.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['<', '&']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (known, length) = mark(rest).unwrap_or((&rest[..1], 1));
        out.push_str(known);
        rest = &rest[length..];
    }
    out.push_str(rest);
    let out = out.trim();
    match out.char_indices().nth(TEXT_MAX) {
        Some((end, _)) => format!("{}…", &out[..end]),
        None => out.to_string(),
    }
}

/// What a mark at the start of the text stands for, and its length.
fn mark(text: &str) -> Option<(&'static str, usize)> {
    const LETTERS: [(&str, &str); 7] = [
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&#39;", "'"),
        ("&nbsp;", " "),
    ];
    if let Some((name, letter)) = LETTERS.iter().find(|(name, _)| text.starts_with(name)) {
        return Some((letter, name.len()));
    }
    let inside = text.strip_prefix('<')?;
    let end = inside.find('>')?;
    let name = inside[..end].trim_start_matches('/');
    let name = name.split([' ', '/']).next()?.to_lowercase();
    match name.as_str() {
        "br" | "p" => Some(("\n", end + 2)),
        "b" | "i" | "u" | "a" | "img" | "span" | "strong" | "em" | "html" | "body" => {
            Some(("", end + 2))
        }
        // Something like `a < b`.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn notice(id: u32, title: &str) -> Notice {
        Notice {
            id,
            revision: 0,
            application: String::new(),
            title: title.to_string(),
            body: String::new(),
            actions: Vec::new(),
            urgent: false,
            transient: false,
            resident: false,
            picture: None,
            stay: Stay::Always,
            at: Local::now(),
            on_screen: false,
            seen: true,
        }
    }

    fn titles(notices: &Notices) -> Vec<&str> {
        let list = notices.list.iter();
        list.map(|notice| notice.title.as_str()).collect()
    }

    #[test]
    fn the_newest_goes_first_and_a_change_keeps_its_id() {
        let mut notices = Notices::default();
        assert_eq!(notices.add(notice(0, "a")), (1, vec![]));
        assert_eq!(notices.add(notice(0, "b")), (2, vec![]));
        notices.see();
        assert_eq!(notices.add(notice(1, "c")), (1, vec![]));
        assert_eq!(titles(&notices), ["c", "b"]);
        assert_eq!(notices.unseen(), 1);
        assert_eq!(notices.list[0].revision, 3);
        assert_eq!(notices.add(notice(40, "d")).0, 3, "one that is not there");
        assert!(notices.remove(1) && !notices.remove(1));
    }

    #[test]
    fn only_the_last_ones_are_kept() {
        let mut notices = Notices::default();
        for _ in 0..MAX {
            notices.add(notice(0, "a"));
        }
        assert_eq!(notices.add(notice(0, "b")).1, [1]);
        assert_eq!(notices.list.len(), MAX);
    }

    #[test]
    fn in_silence_only_the_urgent_ones_go_to_the_screen() {
        let mut notices = Notices {
            silent: true,
            ..Notices::default()
        };
        notices.add(notice(0, "a"));
        notices.add(Notice {
            transient: true,
            ..notice(0, "lost")
        });
        notices.add(Notice {
            urgent: true,
            ..notice(0, "b")
        });
        assert_eq!(titles(&notices), ["b", "a"]);
        assert_eq!(notices.on_screen().count(), 1);
    }

    #[test]
    fn the_quiet_hours_go_past_midnight() {
        let mut manners = Manners::default();
        assert!(!manners.is_quiet(23), "they are off");
        manners.by_hours = true;
        assert_eq!(
            [22, 23, 0, 7, 8].map(|hour| manners.is_quiet(hour)),
            [false, true, true, true, false]
        );
        (manners.from, manners.to) = (9, 12);
        assert_eq!(
            [8, 9, 11, 12].map(|hour| manners.is_quiet(hour)),
            [false, true, true, false]
        );
    }

    #[test]
    fn a_full_screen_and_the_ones_that_are_off_are_quiet() {
        let mut notices = Notices {
            full_screen: true,
            ..Notices::default()
        };
        notices.add(notice(0, "a"));
        assert_eq!(notices.on_screen().count(), 0);
        notices.manners.not_over_full = false;
        notices.add(notice(0, "b"));
        assert_eq!(notices.on_screen().count(), 1);
        notices.manners.off = vec!["ted".to_string()];
        let (id, _) = notices.add(Notice {
            application: "ted".to_string(),
            ..notice(0, "c")
        });
        assert_eq!((id, titles(&notices)), (3, vec!["b", "a"]));
    }

    #[test]
    fn the_manners_are_read_back() {
        let changed = Manners {
            by_hours: true,
            from: 1,
            to: 2,
            not_over_full: false,
            seconds: 10,
            in_lock: InLock::Whole,
            off: vec!["a".to_string()],
        };
        let mut read = Manners::default();
        for (place, value) in changed.fields() {
            read.set(place, &value);
        }
        assert_eq!(read, changed);
    }

    #[test]
    fn a_transient_one_goes_away_with_the_screen() {
        let mut notices = Notices::default();
        notices.add(notice(0, "a"));
        notices.add(Notice {
            transient: true,
            ..notice(0, "b")
        });
        assert!(!notices.hide(1) && notices.hide(2) && !notices.hide(3));
        assert_eq!(titles(&notices), ["a"]);
        assert_eq!(notices.on_screen().count(), 0);
    }

    #[test]
    fn the_lock_knows_who_notified_and_not_what() {
        let mut notices = Notices::default();
        let from = |application: &str, transient| Notice {
            application: application.to_string(),
            transient,
            ..notice(0, "secret")
        };
        for next in [from("ted", false), from("fardo", false), from("ted", false)] {
            notices.add(next);
        }
        notices.add(from("volume", true));
        let waiting = |notices: &Notices| -> Vec<_> {
            let waiting = notices.waiting().into_iter();
            waiting.map(|one| (one.application, one.count)).collect()
        };
        let expected = [("ted".to_string(), 2), ("fardo".to_string(), 1)];
        assert_eq!(waiting(&notices), expected);
        let title = |notices: &Notices| notices.waiting().first()?.title.clone();
        assert_eq!(title(&notices), None);
        notices.manners.in_lock = InLock::Whole;
        assert_eq!(title(&notices).as_deref(), Some("secret"));
        notices.manners.in_lock = InLock::Nothing;
        assert_eq!(waiting(&notices), []);
        notices.manners.in_lock = InLock::Names;
        notices.see();
        assert_eq!(waiting(&notices), []);
    }

    #[test]
    fn the_time_on_the_screen_has_a_limit() {
        assert_eq!(Stay::of(-1, false), Stay::Usual);
        assert_eq!(Stay::of(-1, true), Stay::Always);
        assert_eq!(Stay::of(0, false), Stay::Always);
        assert_eq!(Stay::of(1500, true), Stay::For(Duration::from_millis(1500)));
        assert_eq!(Stay::of(i32::MAX, false), Stay::For(ON_SCREEN_MAX));
    }

    #[test]
    fn a_text_loses_its_marks() {
        assert_eq!(
            plain("<b>Hi</b> <a href=\"x\">you</a><br/>&lt;b&gt; &amp;amp;"),
            "Hi you\n<b> &amp;"
        );
        assert_eq!(plain("a < b && c > d <3 é&"), "a < b && c > d <3 é&");
        assert_eq!(plain(&"é".repeat(TEXT_MAX + 1)), "é".repeat(TEXT_MAX) + "…");
    }

    #[test]
    fn the_default_action_has_no_button() {
        let action = |key: &str, name: &str| Action {
            key: key.to_string(),
            name: name.to_string(),
        };
        let mut with = notice(0, "a");
        assert!(!with.opens());
        with.actions = vec![
            action(DEFAULT, "Open"),
            action("x", "Folder"),
            action("y", ""),
        ];
        assert!(with.opens());
        let names: Vec<_> = with.buttons().map(|action| action.name.as_str()).collect();
        assert_eq!(names, ["Folder"]);
    }
}
