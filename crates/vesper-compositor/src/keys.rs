//! What the keys of the desktop do, and the layout of the keyboard.

use std::fs;
use std::time::Instant;

use smithay::input::keyboard::{Keysym, ModifiersState, keysyms, xkb};
use vesper_core::link::Press;
use vesper_core::shortcuts::{ABOVE_TAB, Command, Held, Shortcuts};

/// What a combination of keys asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Press(Press),
    /// Everything on the screen bigger, or smaller.
    Zoom(bool),
    /// Another session of the computer.
    Terminal(i32),
    /// The ones that the user can change, and which one of its keys it was.
    Command(Command, usize),
    /// Another window: the next one, or the one before with `back`. With `same`, the letter of the key, only the
    /// ones of the application in use. It ends when nothing of `held` is down.
    Switch {
        same: Option<char>,
        back: bool,
        held: Held,
    },
    /// While there are windows to choose from.
    Choose(Choose),
}

/// What the keys do with the windows to choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choose {
    Next,
    Previous,
    Take,
    Close,
    Cancel,
}

/// The key under Escape, whatever the layout writes with it.
pub const UNDER_ESCAPE: u32 = 41 + 8;

/// The codes of XKB, 8 over the ones of the kernel.
pub const FIRST: u32 = 9;
pub const LAST: u32 = 255;
pub const CONTROL: u32 = 29 + 8;
pub const SHIFT: u32 = 42 + 8;
/// Where it is in the usual layouts.
pub const V: u32 = 47 + 8;

/// What was chosen of what was copied, until it can be pasted.
#[derive(Debug, Clone, Copy)]
pub struct Paste {
    pub terminal: bool,
    /// Nobody expects it after a while.
    pub until: Instant,
}

/// `switching` is with Alt held. The other windows to choose from only take a few keys, and the rest goes on.
pub fn choose(shift: bool, code: u32, raw: Keysym, switching: bool) -> Option<Choose> {
    match raw {
        Keysym::Tab | Keysym::ISO_Left_Tab if shift => Some(Choose::Previous),
        Keysym::Tab | Keysym::Right | Keysym::Down => Some(Choose::Next),
        Keysym::Left | Keysym::Up => Some(Choose::Previous),
        Keysym::Return | Keysym::KP_Enter => Some(Choose::Take),
        Keysym::Escape => Some(Choose::Cancel),
        Keysym::q | Keysym::Q if switching => Some(Choose::Close),
        _ if switching && code == UNDER_ESCAPE && shift => Some(Choose::Previous),
        _ if switching && code == UNDER_ESCAPE => Some(Choose::Next),
        _ => None,
    }
}

/// The keys that are down and that no program was told of.
#[derive(Debug, Default)]
pub struct Keys {
    pub kept: Vec<u32>,
    /// The key of the start menu is down, and nothing else happened since.
    pub alone: bool,
    /// What the release of a key asks for.
    pub then: Option<Action>,
    pub shortcuts: Shortcuts,
    /// The next keys are for a shortcut of the settings.
    pub listening: bool,
    /// When the key of the start menu was pressed. The bar cannot ask for the keyboard before a first click on it,
    /// so its menu gets it without asking.
    pub menu: Option<Instant>,
    pub paste: Option<Paste>,
}

impl Action {
    pub fn while_locked(&self) -> bool {
        matches!(self, Action::Terminal(_) | Action::Press(_))
    }
}

pub fn held(modifiers: &ModifiersState) -> Held {
    Held {
        ctrl: modifiers.ctrl,
        logo: modifiers.logo,
        alt: modifiers.alt,
        shift: modifiers.shift,
    }
}

/// How the shortcuts call a key.
pub fn name(code: u32, raw: Keysym) -> String {
    match code {
        UNDER_ESCAPE => ABOVE_TAB.to_string(),
        _ => xkb::keysym_get_name(raw),
    }
}

/// What the keys do that nobody can change.
pub fn fixed(key: Keysym) -> Option<Action> {
    // The layouts have a key of their own for Ctrl+Alt+F1 and the next ones.
    let first = keysyms::KEY_XF86Switch_VT_1;
    if (first..first + 12).contains(&key.raw()) {
        return Some(Action::Terminal((key.raw() - first + 1) as i32));
    }
    press(key).map(Action::Press)
}

/// `raw` is what the key means without its modifiers, for the digits with Shift.
pub fn action(
    shortcuts: &Shortcuts,
    modifiers: &ModifiersState,
    code: u32,
    key: Keysym,
    raw: Keysym,
) -> Option<Action> {
    if let Some(fixed) = fixed(key) {
        return Some(fixed);
    }
    let held = held(modifiers);
    let (command, place) = shortcuts.find(held, &name(code, raw))?;
    let same = match command {
        Command::Switch => None,
        Command::SwitchSame => Some(raw.key_char().unwrap_or('`')),
        _ => return Some(Action::Command(command, place)),
    };
    Some(Action::Switch {
        same,
        back: held.shift,
        held: Held {
            shift: false,
            ..held
        },
    })
}

/// The keys with a drawing. They work with any other key down, and with the session locked.
fn press(key: Keysym) -> Option<Press> {
    Some(match key {
        Keysym::XF86_AudioRaiseVolume => Press::Louder,
        Keysym::XF86_AudioLowerVolume => Press::Quieter,
        Keysym::XF86_AudioMute => Press::Mute,
        Keysym::XF86_AudioMicMute => Press::MuteMicrophone,
        Keysym::XF86_MonBrightnessUp => Press::Brighter,
        Keysym::XF86_MonBrightnessDown => Press::Darker,
        Keysym::XF86_AudioPlay | Keysym::XF86_AudioPause => Press::Play,
        Keysym::XF86_AudioStop => Press::Stop,
        Keysym::XF86_AudioNext => Press::Next,
        Keysym::XF86_AudioPrev => Press::Previous,
        Keysym::XF86_PowerOff => Press::Power,
        _ => return None,
    })
}

/// The layout of the keyboard, in the words of XKB. Empty is the one by default.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub layout: String,
    pub variant: String,
    pub model: String,
    pub options: String,
}

/// The one of the environment, or the one of the whole computer.
pub fn layout() -> Layout {
    let set = |name: &str| std::env::var(name).unwrap_or_default();
    let own = set("XKB_DEFAULT_LAYOUT");
    if !own.is_empty() {
        return Layout {
            layout: own,
            variant: set("XKB_DEFAULT_VARIANT"),
            model: set("XKB_DEFAULT_MODEL"),
            options: set("XKB_DEFAULT_OPTIONS"),
        };
    }
    let read = |path| fs::read_to_string(path).unwrap_or_default();
    from_x11(&read("/etc/X11/xorg.conf.d/00-keyboard.conf"))
        .or_else(|| from_console(&read("/etc/vconsole.conf")))
        .unwrap_or_default()
}

/// What `localectl set-x11-keymap` writes: `Option "XkbLayout" "es"`.
fn from_x11(text: &str) -> Option<Layout> {
    let value = |name: &str| {
        let line = text.lines().find(|line| {
            let mut words = line.split('"');
            line.trim_start().starts_with("Option") && words.nth(1) == Some(name)
        })?;
        line.split('"').nth(3).map(str::to_string)
    };
    Some(Layout {
        layout: value("XkbLayout")?,
        variant: value("XkbVariant").unwrap_or_default(),
        model: value("XkbModel").unwrap_or_default(),
        options: value("XkbOptions").unwrap_or_default(),
    })
}

fn from_console(text: &str) -> Option<Layout> {
    let value = |name: &str| {
        let mut lines = text.lines().filter_map(|line| line.split_once('='));
        let (_, value) = lines.find(|(key, _)| key.trim() == name)?;
        Some(value.trim().trim_matches('"').to_string())
    };
    Some(Layout {
        layout: value("XKBLAYOUT")?,
        variant: value("XKBVARIANT").unwrap_or_default(),
        model: value("XKBMODEL").unwrap_or_default(),
        options: value("XKBOPTIONS").unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(held: &str) -> ModifiersState {
        ModifiersState {
            logo: held.contains('W'),
            ctrl: held.contains('C'),
            alt: held.contains('A'),
            shift: held.contains('S'),
            ..ModifiersState::default()
        }
    }

    fn asked(held: &str, code: u32, key: Keysym, raw: Keysym) -> Option<Action> {
        action(&Shortcuts::default(), &with(held), code, key, raw)
    }

    #[test]
    fn only_whole_combinations_count() {
        let plain = |held, key| asked(held, 0, key, key);
        let command = |command, place| Some(Action::Command(command, place));
        assert_eq!(plain("W", Keysym::Left), command(Command::Snap, 0));
        assert_eq!(plain("", Keysym::Left), None);
        assert_eq!(plain("CA", Keysym::Right), None);
        assert_eq!(plain("WC", Keysym::Right), command(Command::Beside, 1));
        assert_eq!(plain("A", Keysym::F4), command(Command::Close, 0));
        assert_eq!(plain("W", Keysym::q), command(Command::Close, 0));
        assert_eq!(plain("W", Keysym::c), command(Command::Center, 0));
        assert_eq!(plain("W", Keysym::_1), command(Command::App, 0));
        assert_eq!(plain("W", Keysym::_0), None);
        assert_eq!(plain("W", Keysym::l), command(Command::Lock, 0));
        // In a Spanish keyboard Shift+2 is a quotation mark.
        let another = asked("WS", 0, Keysym::quotedbl, Keysym::_2);
        assert_eq!(another, command(Command::Another, 1));
        let louder = Keysym::XF86_AudioRaiseVolume;
        assert_eq!(plain("S", louder), Some(Action::Press(Press::Louder)));
        assert_eq!(plain("", Keysym::Print), command(Command::Capture, 0));
        assert_eq!(
            plain("A", Keysym::Print),
            command(Command::CaptureWindow, 0)
        );
        let region = asked("WS", 0, Keysym::S, Keysym::s);
        assert_eq!(region, command(Command::CaptureRegion, 0));
        let terminal = Keysym::from(keysyms::KEY_XF86Switch_VT_3);
        assert_eq!(
            asked("CA", 0, terminal, Keysym::F3),
            Some(Action::Terminal(3))
        );
    }

    #[test]
    fn the_layout_of_the_computer_is_read() {
        let x11 = "Section \"InputClass\"\n  MatchIsKeyboard \"on\"\n  Option \"XkbLayout\" \"es,us\"\n  Option \"XkbOptions\" \"grp:alt_shift_toggle\"\nEndSection\n";
        let layout = from_x11(x11).unwrap_or_default();
        assert_eq!(
            (layout.layout.as_str(), layout.variant.as_str()),
            ("es,us", "")
        );
        assert_eq!(layout.options, "grp:alt_shift_toggle");
        assert_eq!(from_x11("# nothing"), None);
        let console =
            from_console("KEYMAP=es\nXKBLAYOUT=es\nXKBMODEL=\"pc105\"\n").unwrap_or_default();
        assert_eq!(
            (console.layout.as_str(), console.model.as_str()),
            ("es", "pc105")
        );
        assert_eq!(from_console("KEYMAP=es\n"), None);
    }

    #[test]
    fn the_windows_are_changed_with_any_layout() {
        let held = held(&with("A"));
        let under = asked("A", UNDER_ESCAPE, Keysym::masculine, Keysym::masculine);
        let (same, back) = (Some('º'), false);
        assert_eq!(under, Some(Action::Switch { same, back, held }));
        let tab = asked("AS", 23, Keysym::ISO_Left_Tab, Keysym::Tab);
        let (same, back) = (None, true);
        assert_eq!(tab, Some(Action::Switch { same, back, held }));
        let key = |raw, switching| choose(false, 0, raw, switching);
        assert_eq!(key(Keysym::q, true), Some(Choose::Close));
        assert_eq!(key(Keysym::q, false), None, "the window in use gets it");
        assert_eq!(choose(true, 0, Keysym::Tab, true), Some(Choose::Previous));
    }
}
