//! What the keys of the desktop do, and the layout of the keyboard.

use std::fs;

use smithay::input::keyboard::{Keysym, ModifiersState, keysyms};
use vesper_core::layout::Arrow;
use vesper_core::link::Press;

/// What a combination of keys asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Lock,
    Press(Press),
    /// A picture of the screen.
    Capture,
    /// Another session of the computer.
    Terminal(i32),
    Close,
    Snap(Arrow),
    FullScreen,
    Desktop(usize),
    MoveToDesktop(usize),
    /// The next one, or the one before.
    Beside(bool),
    /// Another window: the next one, or the one before with `back`. With `same`, the letter of the key, only the
    /// ones of the application in use.
    Switch {
        same: Option<char>,
        back: bool,
    },
    /// While there are windows to choose from.
    Choose(Choose),
    /// The key of the start menu, alone.
    Menu,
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
const UNDER_ESCAPE: u32 = 41 + 8;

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
}

impl Action {
    pub fn while_locked(&self) -> bool {
        matches!(self, Action::Terminal(_) | Action::Press(_))
    }
}

/// `raw` is what the key means without its modifiers, for the digits with Shift.
pub fn action(modifiers: ModifiersState, code: u32, key: Keysym, raw: Keysym) -> Option<Action> {
    let number = |first: u32, count: u32| {
        let place = raw.raw().checked_sub(first)?;
        (place < count).then_some(place as usize)
    };
    // The layouts have a key of their own for Ctrl+Alt+F1 and the next ones.
    let first = keysyms::KEY_XF86Switch_VT_1;
    if (first..first + 12).contains(&key.raw()) {
        return Some(Action::Terminal((key.raw() - first + 1) as i32));
    }
    if let Some(press) = press(key) {
        return Some(Action::Press(press));
    }
    let arrow = match raw {
        Keysym::Left => Some(Arrow::Left),
        Keysym::Right => Some(Arrow::Right),
        Keysym::Up => Some(Arrow::Up),
        Keysym::Down => Some(Arrow::Down),
        _ => None,
    };
    let ModifiersState {
        ctrl,
        alt,
        shift,
        logo,
        ..
    } = modifiers;
    match (logo, ctrl, alt, shift) {
        (false, false, false, false) if raw == Keysym::Print => Some(Action::Capture),
        (true, false, false, false) => arrow
            .map(Action::Snap)
            .or_else(|| number(keysyms::KEY_1, 9).map(Action::Desktop))
            .or_else(|| (raw == Keysym::l).then_some(Action::Lock))
            .or_else(|| (raw == Keysym::F11).then_some(Action::FullScreen)),
        (true, false, false, true) => number(keysyms::KEY_1, 9).map(Action::MoveToDesktop),
        (false, true, true, false) => match arrow {
            Some(Arrow::Left) => Some(Action::Beside(false)),
            Some(Arrow::Right) => Some(Action::Beside(true)),
            _ => None,
        },
        (false, false, true, false) if raw == Keysym::F4 => Some(Action::Close),
        (false, false, true, back) if matches!(raw, Keysym::Tab | Keysym::ISO_Left_Tab) => {
            Some(Action::Switch { same: None, back })
        }
        (false, false, true, back) if code == UNDER_ESCAPE => {
            let same = Some(raw.key_char().unwrap_or('`'));
            Some(Action::Switch { same, back })
        }
        _ => None,
    }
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
    if std::env::var_os("XKB_DEFAULT_LAYOUT").is_some() {
        return Layout::default();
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

    #[test]
    fn only_whole_combinations_count() {
        let plain = |held, key| action(with(held), 0, key, key);
        assert_eq!(plain("W", Keysym::Left), Some(Action::Snap(Arrow::Left)));
        assert_eq!(plain("", Keysym::Left), None);
        assert_eq!(plain("WC", Keysym::Left), None);
        assert_eq!(plain("CA", Keysym::Right), Some(Action::Beside(true)));
        assert_eq!(plain("A", Keysym::F4), Some(Action::Close));
        assert_eq!(plain("W", Keysym::_1), Some(Action::Desktop(0)));
        assert_eq!(plain("W", Keysym::_0), None);
        assert_eq!(plain("W", Keysym::l), Some(Action::Lock));
        // In a Spanish keyboard Shift+2 is a quotation mark.
        let moved = action(with("WS"), 0, Keysym::quotedbl, Keysym::_2);
        assert_eq!(moved, Some(Action::MoveToDesktop(1)));
        let louder = Keysym::XF86_AudioRaiseVolume;
        assert_eq!(plain("S", louder), Some(Action::Press(Press::Louder)));
        assert_eq!(plain("", Keysym::Print), Some(Action::Capture));
        let terminal = Keysym::from(keysyms::KEY_XF86Switch_VT_3);
        assert_eq!(
            action(with("CA"), 0, terminal, Keysym::F3),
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
        let under = |held: &str, raw| action(with(held), UNDER_ESCAPE, raw, raw);
        let (same, back) = (Some('º'), false);
        assert_eq!(
            under("A", Keysym::masculine),
            Some(Action::Switch { same, back })
        );
        let tab = action(with("AS"), 23, Keysym::ISO_Left_Tab, Keysym::Tab);
        assert_eq!(
            tab,
            Some(Action::Switch {
                same: None,
                back: true
            })
        );
        let key = |raw, switching| choose(false, 0, raw, switching);
        assert_eq!(key(Keysym::q, true), Some(Choose::Close));
        assert_eq!(key(Keysym::q, false), None, "the window in use gets it");
        assert_eq!(choose(true, 0, Keysym::Tab, true), Some(Choose::Previous));
    }
}
