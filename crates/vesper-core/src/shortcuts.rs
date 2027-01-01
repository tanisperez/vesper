//! The keys of the desktop: what each combination does, which ones can be taken, and how they are written in the
//! settings. The names of the keys are the ones of XKB, without their modifiers: `l`, `Left`, `F4`.

use std::fmt;

use serde::{Deserialize, Serialize};

/// What the user can ask for with the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    /// The start menu.
    Menu,
    /// The launcher.
    Launcher,
    /// An application of the bar, by its place.
    App,
    /// Another window of an application of the bar.
    Another,
    Monitor,
    /// The file explorer.
    Files,
    /// What was copied lately.
    Clipboard,
    /// The desktop at one side.
    Beside,
    Desktop,
    MoveBeside,
    MoveToDesktop,
    /// Alt+Tab. With Shift it goes back.
    Switch,
    /// The same, only for the windows of the application in use.
    SwitchSame,
    Snap,
    Center,
    FullScreen,
    Close,
    Lock,
    /// The next layout of the keyboard.
    Layout,
    /// A picture of a part of the screen, that the user chooses.
    CaptureRegion,
    CaptureWindow,
    /// A picture of the whole screen, without asking.
    Capture,
}

/// The part of the page of the settings where a command is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Bar,
    Desktops,
    Windows,
    Session,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Bar, Group::Desktops, Group::Windows, Group::Session];
}

impl Command {
    /// In the order of the settings.
    pub const ALL: [Command; 22] = [
        Command::Menu,
        Command::Launcher,
        Command::App,
        Command::Another,
        Command::Monitor,
        Command::Files,
        Command::Clipboard,
        Command::Beside,
        Command::Desktop,
        Command::MoveBeside,
        Command::MoveToDesktop,
        Command::Switch,
        Command::SwitchSame,
        Command::Snap,
        Command::Center,
        Command::FullScreen,
        Command::Close,
        Command::Lock,
        Command::Layout,
        Command::CaptureRegion,
        Command::CaptureWindow,
        Command::Capture,
    ];

    /// How the settings and the texts call it.
    pub fn key(self) -> &'static str {
        match self {
            Command::Menu => "menu",
            Command::Launcher => "launcher",
            Command::App => "application",
            Command::Another => "another_window",
            Command::Monitor => "monitor",
            Command::Files => "files",
            Command::Clipboard => "clipboard",
            Command::Beside => "desktop_beside",
            Command::Desktop => "desktop",
            Command::MoveBeside => "move_beside",
            Command::MoveToDesktop => "move_to_desktop",
            Command::Switch => "switch",
            Command::SwitchSame => "switch_same",
            Command::Snap => "snap",
            Command::Center => "center",
            Command::FullScreen => "full_screen",
            Command::Close => "close",
            Command::Lock => "lock",
            Command::Layout => "keyboard_layout",
            Command::CaptureRegion => "capture_region",
            Command::CaptureWindow => "capture_window",
            Command::Capture => "capture",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.key() == key)
    }

    pub fn group(self) -> Group {
        match self {
            Command::Menu
            | Command::Launcher
            | Command::App
            | Command::Another
            | Command::Monitor
            | Command::Files
            | Command::Clipboard => Group::Bar,
            Command::Beside | Command::Desktop | Command::MoveBeside | Command::MoveToDesktop => {
                Group::Desktops
            }
            Command::Switch
            | Command::SwitchSame
            | Command::Snap
            | Command::Center
            | Command::FullScreen
            | Command::Close => Group::Windows,
            Command::Lock
            | Command::Layout
            | Command::CaptureRegion
            | Command::CaptureWindow
            | Command::Capture => Group::Session,
        }
    }

    /// The keys that a command of several takes together.
    fn family(self) -> Option<Key> {
        match self {
            Command::App | Command::Another | Command::Desktop | Command::MoveToDesktop => {
                Some(Key::Number)
            }
            Command::Beside | Command::MoveBeside => Some(Key::Sides),
            Command::Snap => Some(Key::Arrows),
            _ => None,
        }
    }

    /// Shift goes back, so it is not a part of its keys.
    fn goes_back(self) -> bool {
        matches!(self, Command::Switch | Command::SwitchSame)
    }

    fn defaults(self) -> &'static [&'static str] {
        match self {
            Command::Menu => &["Super"],
            Command::Launcher => &["Alt+space"],
            Command::App => &["Super+Number"],
            Command::Another => &["Super+Shift+Number"],
            Command::Monitor => &["Ctrl+Shift+Escape"],
            Command::Files => &["Super+e"],
            Command::Clipboard => &["Super+v"],
            Command::Beside => &["Ctrl+Super+Sides"],
            Command::Desktop => &["Ctrl+Super+Number"],
            Command::MoveBeside => &["Ctrl+Super+Shift+Sides"],
            Command::MoveToDesktop => &["Ctrl+Super+Shift+Number"],
            Command::Switch => &["Alt+Tab"],
            Command::SwitchSame => &["Alt+Above_Tab"],
            Command::Snap => &["Super+Arrows"],
            Command::Center => &["Super+c"],
            Command::FullScreen => &["Super+F11"],
            Command::Close => &["Super+q", "Alt+F4"],
            Command::Lock => &["Super+l"],
            Command::Layout => &["Super+space"],
            Command::CaptureRegion => &["Super+Shift+s"],
            Command::CaptureWindow => &["Alt+Print"],
            Command::Capture => &["Print"],
        }
    }
}

/// The key under Escape, whatever the layout writes with it.
pub const ABOVE_TAB: &str = "Above_Tab";
/// The key of the start menu, which also counts alone.
pub const SUPER: &str = "Super";

/// The last key of a combination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Key {
    One(String),
    /// From 1 to 9.
    Number,
    /// The left and the right arrows.
    Sides,
    /// The four arrows.
    Arrows,
}

impl Key {
    /// Which one of its keys that is, from 0. The arrows are in the order left, right, up and down.
    fn place(&self, name: &str) -> Option<usize> {
        const ARROWS: [&str; 4] = ["Left", "Right", "Up", "Down"];
        let arrow = || ARROWS.iter().position(|arrow| *arrow == name);
        match self {
            Key::One(own) => (own == name).then_some(0),
            Key::Number => match name.as_bytes() {
                [digit @ b'1'..=b'9'] => Some(usize::from(digit - b'1')),
                _ => None,
            },
            Key::Sides => arrow().filter(|place| *place < 2),
            Key::Arrows => arrow(),
        }
    }

    fn meets(&self, other: &Key) -> bool {
        match (self, other) {
            (Key::One(name), key) | (key, Key::One(name)) => key.place(name).is_some(),
            (Key::Number, key) | (key, Key::Number) => *key == Key::Number,
            _ => true,
        }
    }
}

/// The keys that are held while another one is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Held {
    pub ctrl: bool,
    pub logo: bool,
    pub alt: bool,
    pub shift: bool,
}

/// A combination of keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    pub held: Held,
    pub key: Key,
}

impl Keys {
    /// The key `name` with those held.
    pub fn new(held: Held, name: &str) -> Self {
        Self {
            held,
            key: Key::One(name.to_string()),
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut held = Held::default();
        let mut parts = text.split('+').map(str::trim);
        let last = parts.next_back().filter(|last| !last.is_empty())?;
        for part in parts {
            let which = match part.to_ascii_lowercase().as_str() {
                "ctrl" => &mut held.ctrl,
                "super" => &mut held.logo,
                "alt" => &mut held.alt,
                "shift" => &mut held.shift,
                _ => return None,
            };
            *which = true;
        }
        let key = match last {
            "Number" => Key::Number,
            "Sides" => Key::Sides,
            "Arrows" => Key::Arrows,
            name => Key::One(name.to_string()),
        };
        Some(Self { held, key })
    }

    /// The same combination for a command, that may take several keys together. `None` when it cannot have it: the
    /// key is not one of them, or it would not let the user write.
    pub fn fitting(mut self, command: Command) -> Option<Self> {
        let writes = !(self.held.ctrl || self.held.logo || self.held.alt);
        let Key::One(name) = &self.key else {
            let own = command.family().as_ref() == Some(&self.key);
            return (own && !writes).then_some(self);
        };
        let special = name == SUPER
            || name == "Print"
            || name == "Pause"
            || name.starts_with("XF86")
            || name
                .strip_prefix('F')
                .is_some_and(|number| number.parse::<u8>().is_ok());
        if writes && !special {
            return None;
        }
        // They end when what is held is not anymore.
        if command.goes_back() {
            self.held.shift = false;
            if writes {
                return None;
            }
        }
        if let Some(family) = command.family() {
            family.place(name)?;
            self.key = family;
        }
        Some(self)
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let held = [
            (self.held.ctrl, "Ctrl"),
            (self.held.logo, SUPER),
            (self.held.alt, "Alt"),
            (self.held.shift, "Shift"),
        ];
        for (_, name) in held.iter().filter(|(on, _)| *on) {
            write!(f, "{name}+")?;
        }
        f.write_str(match &self.key {
            Key::One(name) => name,
            Key::Number => "Number",
            Key::Sides => "Sides",
            Key::Arrows => "Arrows",
        })
    }
}

/// The combinations of every command. One may have several, or none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcuts(Vec<(Command, Keys)>);

impl Default for Shortcuts {
    fn default() -> Self {
        let mut all = Self(Vec::new());
        for command in Command::ALL {
            all.set(command, Self::initial(command));
        }
        all
    }
}

impl Shortcuts {
    fn initial(command: Command) -> Vec<Keys> {
        let keys = command.defaults().iter();
        keys.filter_map(|text| Keys::parse(text)).collect()
    }

    /// The ones that the user chose, and the initial ones of the other commands, without the keys that are taken.
    pub fn with(chosen: Vec<(Command, Vec<Keys>)>) -> Self {
        let mut all = Self::default();
        for (command, _) in &chosen {
            all.set(*command, Vec::new());
        }
        for (command, keys) in chosen {
            for (slot, keys) in keys.into_iter().enumerate() {
                all.change(command, slot, keys);
            }
        }
        all
    }

    /// What those keys ask for, and which one of the keys of the command it is.
    pub fn find(&self, held: Held, name: &str) -> Option<(Command, usize)> {
        self.0.iter().find_map(|(command, keys)| {
            let mut held = held;
            if command.goes_back() {
                held.shift = false;
            }
            let place = (keys.held == held).then(|| keys.key.place(name))??;
            Some((*command, place))
        })
    }

    pub fn of(&self, command: Command) -> impl Iterator<Item = &Keys> {
        let own = self.0.iter().filter(move |(other, _)| *other == command);
        own.map(|(_, keys)| keys)
    }

    pub fn set(&mut self, command: Command, keys: Vec<Keys>) {
        self.0.retain(|(other, _)| *other != command);
        self.0.extend(keys.into_iter().map(|keys| (command, keys)));
        // Always in the same order, so two equal ones are equal.
        self.0.sort_by_key(|(command, _)| *command as usize);
    }

    /// The commands that would lose some keys if `command` took these.
    pub fn taken(&self, command: Command, keys: &Keys) -> Vec<Command> {
        let mut taken: Vec<Command> = Vec::new();
        for (other, own) in &self.0 {
            if *other != command && meet((command, keys), (*other, own)) && !taken.contains(other) {
                taken.push(*other);
            }
        }
        taken
    }

    /// Gives some keys to a command, in place of its combination number `slot`, and takes them from the others.
    pub fn change(&mut self, command: Command, slot: usize, keys: Keys) {
        let rest = self.of(command).enumerate();
        // The same one twice says nothing.
        let rest = rest.filter(|(place, old)| *place != slot && **old != keys);
        let mut own: Vec<Keys> = rest.map(|(_, old)| old.clone()).collect();
        self.0
            .retain(|(other, old)| !meet((command, &keys), (*other, old)));
        own.insert(slot.min(own.len()), keys);
        self.set(command, own);
    }
}

/// Whether there is something to press that would ask for both.
fn meet((command, keys): (Command, &Keys), (other, own): (Command, &Keys)) -> bool {
    let (mut first, mut second) = (keys.held, own.held);
    if command.goes_back() || other.goes_back() {
        (first.shift, second.shift) = (false, false);
    }
    first == second && keys.key.meets(&own.key)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn keys(text: &str) -> Keys {
        Keys::parse(text).unwrap_or(Keys::new(Held::default(), "nothing"))
    }

    fn found(all: &Shortcuts, text: &str) -> Option<(Command, usize)> {
        let keys = keys(text);
        match &keys.key {
            Key::One(name) => all.find(keys.held, name),
            _ => None,
        }
    }

    #[test]
    fn a_new_desktop_has_its_keys() {
        let all = Shortcuts::default();
        for (text, expected) in [
            ("Super", Some((Command::Menu, 0))),
            ("Super+3", Some((Command::App, 2))),
            ("Super+0", None),
            ("Super+Shift+9", Some((Command::Another, 8))),
            ("Ctrl+Super+Right", Some((Command::Beside, 1))),
            ("Ctrl+Super+Up", None),
            ("Ctrl+Super+Shift+1", Some((Command::MoveToDesktop, 0))),
            ("Super+Up", Some((Command::Snap, 2))),
            ("Alt+Shift+Tab", Some((Command::Switch, 0))),
            ("Super+c", Some((Command::Center, 0))),
            ("Super+q", Some((Command::Close, 0))),
            ("Alt+F4", Some((Command::Close, 0))),
            ("Ctrl+Shift+Escape", Some((Command::Monitor, 0))),
            ("Super+e", Some((Command::Files, 0))),
            ("Super+v", Some((Command::Clipboard, 0))),
            ("Super+Shift+s", Some((Command::CaptureRegion, 0))),
            ("Escape", None),
        ] {
            assert_eq!(found(&all, text), expected, "{text}");
        }
    }

    #[test]
    fn no_two_commands_start_with_the_same_keys() {
        let all = Shortcuts::default();
        for command in Command::ALL {
            assert!(all.of(command).next().is_some(), "{command:?}");
            for keys in all.of(command) {
                assert_eq!(all.taken(command, keys), [], "{command:?}");
                assert_eq!(Keys::parse(&keys.to_string()).as_ref(), Some(keys));
            }
        }
    }

    #[test]
    fn what_is_taken_is_lost_by_the_other() {
        let mut all = Shortcuts::default();
        let new = keys("Ctrl+Shift+Escape");
        assert_eq!(all.taken(Command::Lock, &new), [Command::Monitor]);
        all.change(Command::Lock, 0, new);
        assert_eq!(found(&all, "Ctrl+Shift+Escape"), Some((Command::Lock, 0)));
        assert_eq!(all.of(Command::Monitor).count(), 0);
        assert_eq!(found(&all, "Super+l"), None);
        // One of the nine is enough.
        assert_eq!(all.taken(Command::Lock, &keys("Super+4")), [Command::App]);
        assert_eq!(
            all.taken(Command::Lock, &keys("Alt+Shift+Tab")),
            [Command::Switch]
        );
    }

    #[test]
    fn what_the_user_chose_goes_first() {
        let all = Shortcuts::with(vec![
            (Command::Lock, vec![keys("Super+q")]),
            (Command::Monitor, Vec::new()),
        ]);
        assert_eq!(found(&all, "Super+q"), Some((Command::Lock, 0)));
        assert_eq!(found(&all, "Alt+F4"), Some((Command::Close, 0)));
        assert_eq!(found(&all, "Ctrl+Shift+Escape"), None);
        assert_eq!(found(&all, "Super+2"), Some((Command::App, 1)));
    }

    #[test]
    fn a_command_keeps_its_other_keys() {
        let mut all = Shortcuts::default();
        let of = |all: &Shortcuts| {
            all.of(Command::Close)
                .map(Keys::to_string)
                .collect::<Vec<_>>()
        };
        all.change(Command::Close, 0, keys("Super+w"));
        assert_eq!(of(&all), ["Super+w", "Alt+F4"]);
        all.change(Command::Close, 0, keys("Alt+F4"));
        assert_eq!(of(&all), ["Alt+F4"]);
    }

    #[test]
    fn only_what_fits_is_taken() {
        let fitting = |text, command| {
            let keys = keys(text).fitting(command);
            keys.map(|keys| keys.to_string())
        };
        let text = |text: &str| Some(text.to_string());
        assert_eq!(fitting("a", Command::Lock), None, "nobody could write it");
        assert_eq!(fitting("Shift+a", Command::Lock), None);
        assert_eq!(fitting("F9", Command::Lock), text("F9"));
        assert_eq!(fitting("Alt+3", Command::App), text("Alt+Number"));
        assert_eq!(fitting("Alt+x", Command::App), None);
        assert_eq!(fitting("Alt+Up", Command::Beside), None);
        assert_eq!(fitting("Alt+Left", Command::Beside), text("Alt+Sides"));
        assert_eq!(
            fitting("Super+Shift+Tab", Command::Switch),
            text("Super+Tab")
        );
        assert_eq!(fitting("F9", Command::Switch), None);
        let several = "Ctrl+Number";
        assert_eq!(fitting(several, Command::App), text(several));
        assert_eq!(fitting(several, Command::Lock), None);
        assert_eq!(fitting("Number", Command::App), None);
    }

    #[test]
    fn a_wrong_text_is_nothing() {
        for text in ["", "Super+", "Hyper+a", "+"] {
            assert_eq!(Keys::parse(text), None, "{text}");
        }
        assert_eq!(keys("super + SHIFT + a").to_string(), "Super+Shift+a");
    }
}
