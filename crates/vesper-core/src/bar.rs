//! Where the bar goes and how it looks.

use std::ops::RangeInclusive;

/// The space between a floating bar and the edge of the screen.
pub const FLOATING_MARGIN: f32 = 8.0;

/// How high the bar is and how big the icons of its applications are, in logical pixels. The icons always
/// fit in the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sizes {
    height: u16,
    icon: u16,
}

impl Default for Sizes {
    fn default() -> Self {
        Sizes {
            height: 44,
            icon: 24,
        }
    }
}

impl Sizes {
    pub const HEIGHTS: RangeInclusive<u16> = 36..=72;
    pub const ICONS: RangeInclusive<u16> = 16..=56;
    /// What an icon needs over and under it, with the marks of its windows.
    const AROUND: u16 = 16;

    /// The bar takes another height. Icons that do not fit get smaller.
    pub fn with_height(self, height: u16) -> Self {
        let height = height.clamp(*Self::HEIGHTS.start(), *Self::HEIGHTS.end());
        Sizes {
            height,
            icon: self.icon.min(height - Self::AROUND),
        }
    }

    /// The icons take another size. A bar where they do not fit grows.
    pub fn with_icon(self, icon: u16) -> Self {
        let icon = icon.clamp(*Self::ICONS.start(), *Self::ICONS.end());
        Sizes {
            height: self.height.max(icon + Self::AROUND),
            icon,
        }
    }

    pub fn height(self) -> u16 {
        self.height
    }

    pub fn icon(self) -> u16 {
        self.icon
    }

    /// How many times bigger than usual the rest of the bar is. It never gets smaller, or its texts could not
    /// be read.
    pub fn growth(self) -> f32 {
        let usual = Sizes::default().height;
        f32::from(self.height.max(usual)) / f32::from(usual)
    }
}

/// The edge of the screen the bar is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Position {
    #[default]
    Top,
    Bottom,
}

impl Position {
    /// Reads the value of the settings file.
    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "top" => Some(Position::Top),
            "bottom" => Some(Position::Bottom),
            _ => None,
        }
    }

    /// Its value in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Position::Top => "top",
            Position::Bottom => "bottom",
        }
    }
}

/// How much of the edge the bar takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    /// From side to side, against the edge.
    #[default]
    Full,
    /// As wide as what it shows, away from the edge.
    Floating,
}

impl Shape {
    /// Reads the value of the settings file.
    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "full" => Some(Shape::Full),
            "floating" => Some(Shape::Floating),
            _ => None,
        }
    }

    /// Its value in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Shape::Full => "full",
            Shape::Floating => "floating",
        }
    }

    /// The space between the bar and its edge.
    pub fn margin(self) -> f32 {
        match self {
            Shape::Full => 0.0,
            Shape::Floating => FLOATING_MARGIN,
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_icons_always_fit_in_the_bar() {
        let sizes = Sizes::default().with_icon(40);
        assert_eq!((sizes.height(), sizes.icon()), (56, 40));
        let sizes = sizes.with_height(40);
        assert_eq!((sizes.height(), sizes.icon()), (40, 24));
        let sizes = sizes.with_height(500).with_icon(500);
        assert_eq!((sizes.height(), sizes.icon()), (72, 56));
        let sizes = sizes.with_height(0).with_icon(0);
        assert_eq!((sizes.height(), sizes.icon()), (36, 16));
    }

    #[test]
    fn the_rest_of_a_low_bar_can_be_read() {
        assert_eq!(Sizes::default().growth(), 1.0);
        assert_eq!(Sizes::default().with_height(36).growth(), 1.0);
        assert_eq!(Sizes::default().with_height(66).growth(), 1.5);
    }

    #[test]
    fn the_bar_is_full_and_at_the_top_by_default() {
        assert_eq!(Position::default(), Position::Top);
        assert_eq!(Shape::default(), Shape::Full);
        assert_eq!(Shape::default().margin(), 0.0);
    }

    #[test]
    fn the_settings_are_read_in_any_case() {
        assert_eq!(Position::parse("Bottom"), Some(Position::Bottom));
        assert_eq!(Position::parse("left"), None);
        assert_eq!(Shape::parse("FLOATING"), Some(Shape::Floating));
        assert_eq!(Shape::parse(""), None);
    }
}
