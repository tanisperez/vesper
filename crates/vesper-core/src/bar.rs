//! Where the bar goes and how it looks.

use std::ops::RangeInclusive;

/// The space between a floating bar and the edge of the screen.
pub const FLOATING_MARGIN: f32 = 10.0;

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

    /// The ones of a new bar. A floating one is a dock, with bigger icons.
    pub fn usual(shape: Shape) -> Self {
        match shape {
            Shape::Full => Sizes::default(),
            Shape::Floating => Sizes {
                height: 64,
                icon: 42,
            },
        }
    }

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

    /// How many times bigger than usual the rest of the bar is, for its `shape`.
    pub fn growth(self, shape: Shape) -> f32 {
        f32::from(self.height) / f32::from(Sizes::usual(shape).height)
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

/// How the bar shows the desktops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pager {
    /// Small screens with their windows, in two rows.
    #[default]
    Pictures,
    /// Squares in two rows, filled when they have windows.
    Squares,
    Numbers,
    Dots,
    /// Only the one in use, which opens the list of all.
    One,
}

impl Pager {
    pub const ALL: [Pager; 5] = [
        Pager::Pictures,
        Pager::Squares,
        Pager::Numbers,
        Pager::Dots,
        Pager::One,
    ];

    /// Reads the value of the settings file.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.to_ascii_lowercase();
        Self::ALL.into_iter().find(|pager| pager.key() == text)
    }

    /// Its value in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Pager::Pictures => "pictures",
            Pager::Squares => "squares",
            Pager::Numbers => "numbers",
            Pager::Dots => "dots",
            Pager::One => "one",
        }
    }

    /// Whether it says the number of a desktop, which may be its name.
    pub fn writes(self) -> bool {
        matches!(self, Pager::Numbers | Pager::One)
    }

    /// The one for a compositor that does not say where the windows are.
    pub fn blind(self) -> Self {
        match self {
            Pager::Pictures | Pager::Squares => Pager::Numbers,
            other => other,
        }
    }
}

/// An icon of the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Its layout, when there are several.
    Keyboard,
    Wifi,
    Bluetooth,
    Sound,
    Battery,
    Notices,
}

impl Part {
    pub const ALL: [Part; 6] = [
        Part::Keyboard,
        Part::Wifi,
        Part::Bluetooth,
        Part::Sound,
        Part::Battery,
        Part::Notices,
    ];

    /// Reads the value of the settings file.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.to_ascii_lowercase();
        Self::ALL.into_iter().find(|part| part.key() == text)
    }

    /// Its value in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Part::Keyboard => "keyboard",
            Part::Wifi => "wifi",
            Part::Bluetooth => "bluetooth",
            Part::Sound => "sound",
            Part::Battery => "battery",
            Part::Notices => "notices",
        }
    }
}

/// The icons of the system in the order of the user, who may hide some.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts {
    order: [Part; Part::ALL.len()],
    hidden: [bool; Part::ALL.len()],
}

impl Default for Parts {
    fn default() -> Self {
        Parts {
            order: Part::ALL,
            hidden: [false; Part::ALL.len()],
        }
    }
}

impl Parts {
    /// The ones that `order` does not name go after it.
    pub fn new(order: &[Part], hidden: &[Part]) -> Self {
        let mut parts = Parts::default();
        for (to, part) in order.iter().enumerate() {
            // One that is twice stays in its first place.
            if !order[..to].contains(part) {
                parts.relocate(*part, to);
            }
        }
        for part in hidden {
            parts.show(*part, false);
        }
        parts
    }

    pub fn order(&self) -> [Part; Part::ALL.len()] {
        self.order
    }

    pub fn shows(&self, part: Part) -> bool {
        !self.hidden[part as usize]
    }

    /// The ones to show, in their order.
    pub fn shown(&self) -> impl Iterator<Item = Part> {
        let parts = *self;
        self.order
            .into_iter()
            .filter(move |part| parts.shows(*part))
    }

    pub fn hidden(&self) -> impl Iterator<Item = Part> {
        let parts = *self;
        self.order
            .into_iter()
            .filter(move |part| !parts.shows(*part))
    }

    pub fn show(&mut self, part: Part, shown: bool) {
        self.hidden[part as usize] = !shown;
    }

    pub fn place(&self, part: Part) -> usize {
        let place = self.order.iter().position(|other| *other == part);
        place.unwrap_or_default()
    }

    /// Takes one to another place, and the ones between move one place.
    pub fn relocate(&mut self, part: Part, to: usize) {
        let (from, to) = (self.place(part), to.min(self.order.len() - 1));
        match from < to {
            true => self.order[from..=to].rotate_left(1),
            false => self.order[to..=from].rotate_right(1),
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
    fn each_shape_has_its_usual_sizes() {
        for shape in [Shape::Full, Shape::Floating] {
            let usual = Sizes::usual(shape);
            assert_eq!(usual.growth(shape), 1.0);
            assert_eq!(usual.with_icon(usual.icon()), usual, "they fit");
        }
        assert_eq!(Sizes::default().with_height(66).growth(Shape::Full), 1.5);
    }

    #[test]
    fn the_icons_of_the_system_change_of_place() {
        let mut parts = Parts::default();
        parts.relocate(Part::Wifi, 2);
        let order = |parts: &Parts| parts.order().map(Part::key).join(" ");
        assert_eq!(
            order(&parts),
            "keyboard bluetooth wifi sound battery notices"
        );
        parts.relocate(Part::Notices, 0);
        assert_eq!(
            order(&parts),
            "notices keyboard bluetooth wifi sound battery"
        );
        parts.relocate(Part::Sound, 99);
        assert_eq!(
            order(&parts),
            "notices keyboard bluetooth wifi battery sound"
        );
        parts.show(Part::Wifi, false);
        assert!(!parts.shows(Part::Wifi));
        assert_eq!(parts.shown().count(), 5);
    }

    #[test]
    fn the_icons_that_are_not_named_go_last() {
        let (bell, sound) = (Part::Notices, Part::Sound);
        let parts = Parts::new(&[bell, sound, bell], &[Part::Battery]);
        let (wifi, bluetooth) = (Part::Wifi, Part::Bluetooth);
        let order = [bell, sound, Part::Keyboard, wifi, bluetooth, Part::Battery];
        assert_eq!(parts.order(), order);
        assert_eq!(parts.hidden().collect::<Vec<_>>(), [Part::Battery]);
        let again = Parts::new(&parts.order(), &[Part::Battery]);
        assert_eq!(again, parts);
    }

    #[test]
    fn every_way_to_show_the_desktops_is_read_back() {
        for pager in Pager::ALL {
            assert_eq!(Pager::parse(pager.key()), Some(pager));
            assert!(!matches!(pager.blind(), Pager::Pictures | Pager::Squares));
        }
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
