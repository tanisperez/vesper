//! How the shortcuts are written for the user: `Ctrl`, `Win`, `3`.

use rust_i18n::t;
use vesper_core::shortcuts::{ABOVE_TAB, Command, Key, Keys, SUPER, Shortcuts};

/// The keys of a combination, in the order of a keyboard. `to` is between the first and the last of several.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cap {
    Key(String),
    To(String),
}

/// `above_tab` is what the key under Escape writes.
pub fn caps(keys: &Keys, above_tab: Option<char>) -> Vec<Cap> {
    let mut caps: Vec<Cap> = held(keys).map(Cap::Key).collect();
    let key = |name: &str| Cap::Key(name.to_string());
    match &keys.key {
        Key::One(name) => caps.push(Cap::Key(named(name, above_tab))),
        Key::Number => caps.extend([key("1"), Cap::To(t!("keys.to").into_owned()), key("9")]),
        Key::Sides => caps.extend(["←", "→"].map(key)),
        Key::Arrows => caps.extend(["←", "→", "↑", "↓"].map(key)),
    }
    caps
}

/// The first combination of a command as a line: `Win+Shift+3`. The `place` is for the ones of several keys, from 0.
pub fn hint(shortcuts: &Shortcuts, command: Command, place: usize) -> Option<String> {
    let keys = shortcuts.of(command).next()?;
    let last = match &keys.key {
        Key::One(name) => named(name, None),
        Key::Number if place < 9 => (place + 1).to_string(),
        _ => return None,
    };
    let all: Vec<String> = held(keys).chain([last]).collect();
    Some(all.join("+"))
}

fn held(keys: &Keys) -> impl Iterator<Item = String> + use<> {
    let held = keys.held;
    let names = [
        (held.ctrl, "Ctrl".to_string()),
        (held.logo, "Win".to_string()),
        (held.alt, "Alt".to_string()),
        (held.shift, t!("keys.shift").into_owned()),
    ];
    names
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| name)
}

fn named(name: &str, above_tab: Option<char>) -> String {
    let named = match name {
        SUPER => "Win",
        ABOVE_TAB => return above_tab.map_or("º".to_string(), String::from),
        "Left" => "←",
        "Right" => "→",
        "Up" => "↑",
        "Down" => "↓",
        "Escape" => "Esc",
        "Print" => return t!("keys.print").into_owned(),
        "space" => return t!("keys.space").into_owned(),
        "Return" => return t!("keys.enter").into_owned(),
        "Delete" => return t!("keys.delete").into_owned(),
        "BackSpace" => "⌫",
        "Prior" => return t!("keys.page_up").into_owned(),
        "Next" => return t!("keys.page_down").into_owned(),
        "Home" => return t!("keys.home").into_owned(),
        "End" => return t!("keys.end").into_owned(),
        "comma" => ",",
        "period" => ".",
        "minus" => "-",
        "plus" => "+",
        "less" => "<",
        "ntilde" => "ñ",
        name => name,
    };
    let mut letters = named.chars();
    match (letters.next(), letters.next()) {
        (Some(letter), None) => letter.to_uppercase().collect(),
        _ => named.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_keys_are_as_on_a_keyboard() {
        let line = |text: &str| {
            let caps = caps(&Keys::parse(text)?, Some('º')).into_iter();
            let caps = caps.map(|cap| match cap {
                Cap::Key(name) | Cap::To(name) => name,
            });
            Some(caps.collect::<Vec<_>>().join(" "))
        };
        for (text, expected) in [
            ("Super", "Win"),
            ("Super+Shift+c", "Win Shift C"),
            ("Alt+Above_Tab", "Alt º"),
            ("Ctrl+Super+Sides", "Ctrl Win ← →"),
            ("Super+Number", "Win 1 to 9"),
            ("F11", "F11"),
            ("Ctrl+ntilde", "Ctrl Ñ"),
        ] {
            assert_eq!(line(text).as_deref(), Some(expected), "{text}");
        }
    }

    #[test]
    fn a_menu_says_the_keys_of_its_application() {
        let initial = Shortcuts::default();
        let hint = |command, place| hint(&initial, command, place);
        assert_eq!(hint(Command::Another, 2).as_deref(), Some("Win+Shift+3"));
        assert_eq!(hint(Command::Another, 9), None);
        assert_eq!(hint(Command::Monitor, 0).as_deref(), Some("Ctrl+Shift+Esc"));
    }
}
