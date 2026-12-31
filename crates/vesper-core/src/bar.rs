//! Where the bar goes and how it looks.

/// The height of the bar in every shape, in logical pixels.
pub const HEIGHT: f32 = 44.0;
/// The space between a floating bar and the edge of the screen.
pub const FLOATING_MARGIN: f32 = 8.0;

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
