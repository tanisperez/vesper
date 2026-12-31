//! The settings, from `<OS config dir>/vesper/settings.toml`. They are read when the shell starts.

use std::fs;

use telaio_app::language::LanguageChoice;
use telaio_ui::{ColorTheme, ThemeChoice};
use vesper_core::bar::{Position, Shape};

use super::looks::LooksChoice;

pub use telaio_app::logging::LogLevel;

const SETTINGS_FILE: &str = "settings.toml";

/// The applications of a new bar, by the id of their desktop entry.
const PINNED: [&str; 8] = [
    "codes.tanis.horreo",
    "codes.tanis.ted",
    "codes.tanis.tterm",
    "codes.tanis.latexo",
    "codes.tanis.postino",
    "codes.tanis.nastro",
    "codes.tanis.ollada",
    "codes.tanis.fardo",
];

/// The ones of a new start menu, which has more room.
const PINNED_IN_START: [&str; 2] = ["codes.tanis.vano", "codes.tanis.hex"];

/// What the user can change.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub language: LanguageChoice,
    pub theme: ThemeChoice,
    pub color_theme: ColorTheme,
    /// Whether the other applications get the same colors.
    pub applications_theme: LooksChoice,
    pub log_level: LogLevel,
    pub position: Position,
    pub shape: Shape,
    /// The ids of the applications of the bar, in order.
    pub pinned: Vec<String>,
    /// The ones of the start menu, in order.
    pub start: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: LanguageChoice::default(),
            theme: ThemeChoice::System,
            color_theme: ColorTheme::Indigo,
            applications_theme: LooksChoice::default(),
            log_level: LogLevel::default(),
            position: Position::default(),
            shape: Shape::default(),
            pinned: PINNED.map(str::to_string).to_vec(),
            start: PINNED
                .iter()
                .chain(&PINNED_IN_START)
                .map(|id| id.to_string())
                .collect(),
        }
    }
}

/// Loads the settings, the defaults for what is missing or wrong.
pub fn load() -> Settings {
    telaio_app::paths::config_dir(&vesper_cli::IDENTITY)
        .and_then(|folder| fs::read_to_string(folder.join(SETTINGS_FILE)).ok())
        .map_or_else(Settings::default, |text| parse(&text))
}

/// Reads each field on its own: a wrong one falls back to its default instead of discarding the
/// whole file, and an unknown key is ignored.
fn parse(text: &str) -> Settings {
    let defaults = Settings::default();
    let Ok(table) = text.parse::<toml::Table>() else {
        return defaults;
    };
    let value = |key: &str| table.get(key).and_then(toml::Value::as_str);
    let bar = table.get("bar").and_then(toml::Value::as_table);
    let of_bar = |key: &str| bar.and_then(|bar| bar.get(key));
    let bar_text = |key: &str| of_bar(key).and_then(toml::Value::as_str);
    let ids = |value: Option<&toml::Value>| {
        let ids = value?.as_array()?.iter().filter_map(toml::Value::as_str);
        Some(ids.map(str::to_string).collect::<Vec<_>>())
    };
    let pinned = ids(of_bar("pinned"));
    let start = ids(table.get("start").and_then(|start| start.get("pinned")));
    Settings {
        language: value("language")
            .and_then(LanguageChoice::parse)
            .unwrap_or(defaults.language),
        theme: value("theme").and_then(theme).unwrap_or(defaults.theme),
        color_theme: value("color_theme")
            .and_then(ColorTheme::parse)
            .unwrap_or(defaults.color_theme),
        applications_theme: value("applications_theme")
            .and_then(LooksChoice::parse)
            .unwrap_or(defaults.applications_theme),
        log_level: value("log_level")
            .and_then(LogLevel::parse)
            .unwrap_or(defaults.log_level),
        position: bar_text("position")
            .and_then(Position::parse)
            .unwrap_or(defaults.position),
        shape: bar_text("shape")
            .and_then(Shape::parse)
            .unwrap_or(defaults.shape),
        pinned: pinned.unwrap_or(defaults.pinned),
        start: start.unwrap_or(defaults.start),
    }
}

fn theme(text: &str) -> Option<ThemeChoice> {
    match text.to_ascii_lowercase().as_str() {
        "system" => Some(ThemeChoice::System),
        "light" => Some(ThemeChoice::Light),
        "dark" => Some(ThemeChoice::Dark),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn an_empty_or_broken_file_is_the_defaults() {
        assert_eq!(parse(""), Settings::default());
        assert_eq!(parse("[bar"), Settings::default());
    }

    #[test]
    fn each_field_is_read_on_its_own() {
        let text = r#"
language = "gl"
theme = "dark"
color_theme = 3
[bar]
position = "bottom"
shape = "round"
pinned = ["a", 1, "b"]
[start]
pinned = ["c"]
"#;
        let expected = Settings {
            language: LanguageChoice::parse("gl").unwrap_or_default(),
            theme: ThemeChoice::Dark,
            position: Position::Bottom,
            pinned: vec!["a".to_string(), "b".to_string()],
            start: vec!["c".to_string()],
            ..Settings::default()
        };
        assert_eq!(parse(text), expected);
    }

    #[test]
    fn a_bar_can_have_no_applications() {
        assert!(parse("[bar]\npinned = []").pinned.is_empty());
    }
}
