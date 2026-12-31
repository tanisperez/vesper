//! What the keys of the desktop do, and the layout of the keyboard.

use std::fs;

use smithay::input::keyboard::{Keysym, ModifiersState, keysyms};
use vesper_core::layout::Arrow;

/// What a combination of keys asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Another session of the computer.
    Terminal(i32),
    Close,
    Snap(Arrow),
    FullScreen,
    Desktop(usize),
    MoveToDesktop(usize),
    /// The next one, or the one before.
    Beside(bool),
}

/// The keys that are down and that no program was told of.
#[derive(Debug, Default)]
pub struct Keys {
    pub kept: Vec<u32>,
}

/// `raw` is what the key means without its modifiers, for the digits with Shift.
pub fn action(modifiers: ModifiersState, key: Keysym, raw: Keysym) -> Option<Action> {
    let number = |first: u32, count: u32| {
        let place = raw.raw().checked_sub(first)?;
        (place < count).then_some(place as usize)
    };
    // The layouts have a key of their own for Ctrl+Alt+F1 and the next ones.
    let first = keysyms::KEY_XF86Switch_VT_1;
    if (first..first + 12).contains(&key.raw()) {
        return Some(Action::Terminal((key.raw() - first + 1) as i32));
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
        (true, false, false, false) => arrow
            .map(Action::Snap)
            .or_else(|| number(keysyms::KEY_1, 9).map(Action::Desktop))
            .or_else(|| (raw == Keysym::F11).then_some(Action::FullScreen)),
        (true, false, false, true) => number(keysyms::KEY_1, 9).map(Action::MoveToDesktop),
        (false, true, true, false) => match arrow {
            Some(Arrow::Left) => Some(Action::Beside(false)),
            Some(Arrow::Right) => Some(Action::Beside(true)),
            _ => None,
        },
        (false, false, true, false) if raw == Keysym::F4 => Some(Action::Close),
        _ => None,
    }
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
        let plain = |held, key| action(with(held), key, key);
        assert_eq!(plain("W", Keysym::Left), Some(Action::Snap(Arrow::Left)));
        assert_eq!(plain("", Keysym::Left), None);
        assert_eq!(plain("WC", Keysym::Left), None);
        assert_eq!(plain("CA", Keysym::Right), Some(Action::Beside(true)));
        assert_eq!(plain("A", Keysym::F4), Some(Action::Close));
        assert_eq!(plain("W", Keysym::_1), Some(Action::Desktop(0)));
        assert_eq!(plain("W", Keysym::_0), None);
        // In a Spanish keyboard Shift+2 is a quotation mark.
        let moved = action(with("WS"), Keysym::quotedbl, Keysym::_2);
        assert_eq!(moved, Some(Action::MoveToDesktop(1)));
        let terminal = Keysym::from(keysyms::KEY_XF86Switch_VT_3);
        assert_eq!(
            action(with("CA"), terminal, Keysym::F3),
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
}
