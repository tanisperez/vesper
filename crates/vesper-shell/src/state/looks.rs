//! When the other applications get the colors of Vesper, and which ones.

use telaio_ui::{ColorTheme, Tokens};
use vesper_core::looks::{Color, Look};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LooksChoice {
    /// Only in the session of Vesper: in another desktop the user chooses the colors there.
    #[default]
    Auto,
    On,
    Off,
}

impl LooksChoice {
    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "auto" => Some(LooksChoice::Auto),
            "on" => Some(LooksChoice::On),
            "off" => Some(LooksChoice::Off),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            LooksChoice::Auto => "auto",
            LooksChoice::On => "on",
            LooksChoice::Off => "off",
        }
    }

    /// `desktops` is what the session says that it is, with `:` between them.
    pub fn applies(self, desktops: &str) -> bool {
        match self {
            LooksChoice::Auto => is(desktops, "Vesper"),
            LooksChoice::On => true,
            LooksChoice::Off => false,
        }
    }
}

pub fn is(desktops: &str, desktop: &str) -> bool {
    desktops
        .split(':')
        .any(|one| one.eq_ignore_ascii_case(desktop))
}

/// `None` with a token that is not a color.
pub fn look(theme: ColorTheme, dark: bool) -> Option<Look> {
    let Tokens {
        bg,
        surface,
        raised,
        overlay,
        border,
        border_strong,
        fg,
        fg_muted,
        accent,
        accent_fg,
        accent_text,
        accent_subtle,
        success,
        warning,
        danger,
        ..
    } = theme.tokens(dark);
    Some(Look {
        family: theme.name().to_string(),
        dark,
        bg: Color::parse(bg)?,
        surface: Color::parse(surface)?,
        raised: Color::parse(raised)?,
        overlay: Color::parse(overlay)?,
        border: Color::parse(border)?,
        border_strong: Color::parse(border_strong)?,
        fg: Color::parse(fg)?,
        fg_muted: Color::parse(fg_muted)?,
        accent: Color::parse(accent)?,
        accent_fg: Color::parse(accent_fg)?,
        accent_text: Color::parse(accent_text)?,
        accent_subtle: Color::parse(accent_subtle)?,
        success: Color::parse(success)?,
        warning: Color::parse(warning)?,
        danger: Color::parse(danger)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_desktop_keeps_its_colors() {
        assert!(LooksChoice::Auto.applies("Vesper") && LooksChoice::Auto.applies("vesper:wlroots"));
        assert!(!LooksChoice::Auto.applies("KDE") && !LooksChoice::Auto.applies(""));
        assert!(LooksChoice::On.applies("KDE") && !LooksChoice::Off.applies("Vesper"));
        assert_eq!(LooksChoice::parse("ON"), Some(LooksChoice::On));
        assert_eq!(LooksChoice::parse("yes"), None);
    }

    #[test]
    fn every_theme_of_telaio_has_a_look() {
        for theme in [
            ColorTheme::Indigo,
            ColorTheme::BlueMoon,
            ColorTheme::Graphite,
        ] {
            assert!(look(theme, true).is_some() && look(theme, false).is_some());
        }
    }
}
