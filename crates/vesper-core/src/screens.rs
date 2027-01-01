//! The screens of the computer: what each one is, what the user chose of it, and where they are.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::fields::choice;
use crate::layout::Area;

/// The sizes to choose from, as a percentage.
pub const SCALES: [u16; 5] = [100, 125, 150, 175, 200];
/// The least that has to fit in a screen for a size to be offered.
const ROOM: (i32, i32) = (1024, 600);
/// From this many pixels in each inch, everything is twice as big.
const DENSE: f64 = 170.0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    /// Where it is plugged in, as `DP-1`.
    pub plug: String,
    /// What tells it from any other, also in another plug.
    pub key: String,
    /// How its maker calls it, or else its plug.
    pub name: String,
    /// Whether it is the one of a laptop.
    pub own: bool,
    /// Its pixels.
    pub pixels: (i32, i32),
    /// Its corner and its size among the others, in what the programs count as pixels.
    pub area: Area,
    /// The size of everything until the user chooses another.
    pub usual: u16,
    pub scale: u16,
    /// What it can show, the best first.
    pub modes: Vec<Mode>,
    pub mode: Mode,
    pub turn: Turn,
    pub shows: Shows,
    /// Whether its colors can be warmer.
    pub warms: bool,
}

/// What is on a screen that is plugged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Shows {
    /// A part of the desktop that no other one has.
    #[default]
    Own,
    /// The same as the main one.
    Same,
    Nothing,
}

/// How many pixels a screen shows, and how often, in thousandths of a hertz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Mode {
    pub width: i32,
    pub height: i32,
    pub refresh: i32,
}

impl Mode {
    /// As the file of the settings has it: `1920x1200@59.951`.
    pub fn key(self) -> String {
        let refresh = f64::from(self.refresh) / 1000.0;
        format!("{}x{}@{refresh:.3}", self.width, self.height)
    }

    pub fn parse(key: &str) -> Option<Self> {
        let (size, refresh) = key.split_once('@')?;
        let (width, height) = size.split_once('x')?;
        let refresh: f64 = refresh.parse().ok()?;
        let mode = Self {
            width: width.parse().ok()?,
            height: height.parse().ok()?,
            refresh: (refresh * 1000.0).round() as i32,
        };
        (mode.width > 0 && mode.height > 0 && mode.refresh > 0).then_some(mode)
    }

    pub fn size(self) -> (i32, i32) {
        (self.width, self.height)
    }
}

choice! {
    /// How much a screen is turned on the table, to the right.
    Turn {
        #[default]
        None => "0",
        Right => "90",
        Over => "180",
        Left => "270",
    }
}

/// What the user chose of a screen. What is missing is as the screen says.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    /// How big everything is, as a percentage.
    pub scale: Option<u16>,
    pub mode: Option<Mode>,
    pub turn: Turn,
    /// Its corner among the others.
    pub place: Option<(i32, i32)>,
}

/// What several screens do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Together {
    #[default]
    Extend,
    Mirror,
    /// Only the one with that key is on.
    Only(String),
}

/// What the user chose of the screens, by their keys.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wanted {
    pub each: BTreeMap<String, Chosen>,
    pub main: Option<String>,
    pub together: Together,
}

impl Wanted {
    pub fn of(&self, key: &str) -> Chosen {
        self.each.get(key).cloned().unwrap_or_default()
    }

    pub fn change(&mut self, key: &str, change: impl FnOnce(&mut Chosen)) {
        change(self.each.entry(key.to_string()).or_default());
    }

    /// What a screen shows when the ones with `keys` are plugged in. There is always one that shows something.
    pub fn shows(&self, key: &str, keys: &[&str]) -> Shows {
        match &self.together {
            Together::Extend => Shows::Own,
            Together::Only(only) if !keys.contains(&only.as_str()) || only == key => Shows::Own,
            Together::Only(_) => Shows::Nothing,
            Together::Mirror => {
                let main = self.main.as_deref().filter(|main| keys.contains(main));
                match main.or(keys.first().copied()) == Some(key) {
                    true => Shows::Own,
                    false => Shows::Same,
                }
            }
        }
    }
}

/// The screen with the icons of the system and the files: the chosen one, or the first that came. It does not change
/// when the user only moves them.
pub fn main<'a>(screens: &'a [Screen], chosen: Option<&str>) -> Option<&'a Screen> {
    let on = || {
        let screens = screens.iter();
        screens.filter(|screen| screen.shows == Shows::Own)
    };
    let chosen = on().find(|screen| Some(screen.key.as_str()) == chosen);
    chosen.or_else(|| on().next())
}

/// Where a screen was wanted, if somebody said it, and its size.
pub type Asked = (Option<(i32, i32)>, (i32, i32));

/// Puts screens together, each one with its size and where it was wanted. Every one touches another and none is over
/// another, so the pointer can go everywhere. The ones before have it first. Without a place, it goes to the right.
pub fn arrange(screens: &[Asked]) -> Vec<(i32, i32)> {
    let mut placed: Vec<Area> = Vec::new();
    let wanted = screens.iter().filter_map(|(place, (width, height))| {
        place.map(|(x, y)| Area::new(x, y, *width, *height))
    });
    let wanted: Vec<Area> = wanted.collect();
    if wanted.len() == screens.len() && are_together(&wanted) {
        placed = wanted;
    } else {
        for (wanted, (width, height)) in screens {
            let end = placed.iter().map(|area| area.x + area.width).max();
            let (x, y) = wanted.unwrap_or((end.unwrap_or_default(), 0));
            placed.push(attach(Area::new(x, y, *width, *height), &placed));
        }
    }
    let left = placed.iter().map(|area| area.x).min().unwrap_or_default();
    let top = placed.iter().map(|area| area.y).min().unwrap_or_default();
    let corners = placed.iter().map(|area| (area.x - left, area.y - top));
    corners.collect()
}

fn are_over(a: &Area, b: &Area) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// Whether the pointer can go from each one to all of the others, and none is over another.
fn are_together(screens: &[Area]) -> bool {
    let touch = |a: &Area, b: &Area| {
        let beside = a.x + a.width == b.x || b.x + b.width == a.x;
        let above = a.y + a.height == b.y || b.y + b.height == a.y;
        let (wide, high) = (
            (a.x + a.width).min(b.x + b.width) - a.x.max(b.x),
            (a.y + a.height).min(b.y + b.height) - a.y.max(b.y),
        );
        (beside && high > 0) || (above && wide > 0)
    };
    let pairs = screens.iter().enumerate();
    let mut pairs = pairs.flat_map(|(place, a)| screens[place + 1..].iter().map(move |b| (a, b)));
    if pairs.any(|(a, b)| are_over(a, b)) {
        return false;
    }
    let mut left = screens.to_vec();
    let mut reached: Vec<Area> = left.pop().into_iter().collect();
    let mut next = 0;
    while let Some(from) = reached.get(next).copied() {
        let (near, far): (Vec<_>, Vec<_>) = left.into_iter().partition(|other| touch(&from, other));
        reached.extend(near);
        left = far;
        next += 1;
    }
    left.is_empty()
}

/// The nearest place where a screen touches one of the others.
fn attach(screen: Area, others: &[Area]) -> Area {
    let over = |area: &Area| others.iter().any(|other| are_over(area, other));
    let beside = others.iter().flat_map(|other| {
        // They share at least this much of their sides.
        let (wide, high) = (
            screen.width.min(other.width) / 4,
            screen.height.min(other.height) / 4,
        );
        let x = screen
            .x
            .clamp(other.x - screen.width + wide, other.x + other.width - wide);
        let y = screen.y.clamp(
            other.y - screen.height + high,
            other.y + other.height - high,
        );
        [
            (other.x + other.width, y),
            (other.x - screen.width, y),
            (x, other.y + other.height),
            (x, other.y - screen.height),
        ]
    });
    let beside = beside.map(|(x, y)| Area { x, y, ..screen });
    let far = |area: &Area| {
        let (x, y) = (i64::from(area.x - screen.x), i64::from(area.y - screen.y));
        x * x + y * y
    };
    beside
        .filter(|area| !over(area))
        .min_by_key(far)
        .unwrap_or(screen)
}

/// The sizes that leave enough room on a screen of those pixels.
pub fn offered(pixels: (i32, i32)) -> impl Iterator<Item = u16> {
    SCALES.into_iter().filter(move |scale| {
        let (width, height) = room(pixels, *scale);
        *scale == SCALES[0] || (width >= ROOM.0 && height >= ROOM.1)
    })
}

/// What fits in a screen with a size.
pub fn room(pixels: (i32, i32), scale: u16) -> (i32, i32) {
    let side = |pixels: i32| (f64::from(pixels) * 100.0 / f64::from(scale.max(1))).round() as i32;
    (side(pixels.0), side(pixels.1))
}

/// The offered size that is closest to another from below.
pub fn closest(pixels: (i32, i32), scale: u16) -> u16 {
    let below = offered(pixels).filter(|offered| *offered <= scale);
    below.last().unwrap_or(SCALES[0])
}

/// The size for a screen that is that many millimeters wide. The projectors and some televisions say any number.
pub fn usual(pixels: (i32, i32), millimeters: u32) -> u16 {
    if !(100..3000).contains(&millimeters) {
        return SCALES[0];
    }
    let density = f64::from(pixels.0) * 25.4 / f64::from(millimeters);
    closest(pixels, if density >= DENSE { 200 } else { 100 })
}

/// What a screen says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub key: String,
    /// Not all of them have one.
    pub name: Option<String>,
}

/// Reads the EDID of a screen, or nothing when it is broken.
pub fn identity(edid: &[u8]) -> Option<Identity> {
    let edid = edid.get(..128)?;
    let sum = edid.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    if !edid.starts_with(&[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]) || sum != 0 {
        return None;
    }
    // Three letters of five bits each.
    let maker = u16::from_be_bytes([edid[8], edid[9]]);
    let letter = |place: u16| char::from(b'@' + ((maker >> place) & 0x1f) as u8);
    let maker: String = [10, 5, 0].map(letter).iter().collect();
    let text = |kind: u8| {
        let parts = (54..126).step_by(18).map(|start| &edid[start..start + 18]);
        let mut parts = parts.filter(|part| part[..3] == [0; 3] && part[3] == kind);
        let text = parts.next()?[5..].split(|byte| *byte == b'\n').next()?;
        let text = text.iter().filter(|byte| (b' '..=b'~').contains(byte));
        let text: String = text.copied().map(char::from).collect();
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_string())
    };
    let name = text(0xfc);
    let model = name.clone().or_else(|| text(0xfe)).unwrap_or_else(|| {
        let model = u16::from_le_bytes([edid[10], edid[11]]);
        format!("{model:04x}")
    });
    let serial = text(0xff).or_else(|| {
        let serial = u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]);
        (serial != 0).then(|| serial.to_string())
    });
    let key = [Some(maker), Some(model), serial];
    let key: Vec<String> = key.into_iter().flatten().collect();
    Some(Identity {
        key: key.join(" "),
        name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_screen_has_fewer_sizes() {
        let of = |pixels| offered(pixels).collect::<Vec<_>>();
        assert_eq!(of((2880, 1800)), SCALES);
        assert_eq!(of((1920, 1080)), [100, 125, 150, 175]);
        assert_eq!(of((1280, 800)), [100, 125]);
        assert_eq!(of((800, 600)), [100]);
    }

    #[test]
    fn what_fits_is_said_in_whole_pixels() {
        assert_eq!(room((1920, 1080), 125), (1536, 864));
        assert_eq!(room((1920, 1080), 175), (1097, 617));
    }

    #[test]
    fn a_size_that_does_not_fit_is_the_closest_one() {
        assert_eq!(closest((1920, 1080), 150), 150);
        assert_eq!(closest((1920, 1080), 200), 175);
        assert_eq!(closest((1920, 1080), 130), 125);
        assert_eq!(closest((1920, 1080), 0), 100);
    }

    #[test]
    fn only_a_dense_screen_is_bigger() {
        assert_eq!(usual((1920, 1080), 344), 100);
        assert_eq!(usual((2880, 1800), 302), 200);
        assert_eq!(usual((1920, 1200), 280), 175);
        assert_eq!(usual((3840, 2160), 700), 100);
        assert_eq!(usual((1920, 1080), 0), 100);
        let television = usual((1920, 1080), 16);
        assert_eq!(television, 100, "one that says its shape");
    }

    fn screen(key: &str, x: i32, shows: Shows) -> Screen {
        Screen {
            plug: key.to_string(),
            key: key.to_string(),
            name: key.to_string(),
            own: false,
            pixels: (1920, 1080),
            area: Area::new(x, 0, 1920, 1080),
            usual: 100,
            scale: 100,
            modes: Vec::new(),
            mode: Mode::default(),
            turn: Turn::None,
            shows,
            warms: false,
        }
    }

    #[test]
    fn a_mode_is_read_as_it_is_written() {
        let mode = Mode {
            width: 1920,
            height: 1200,
            refresh: 59_951,
        };
        assert_eq!(mode.key(), "1920x1200@59.951");
        assert_eq!(Mode::parse(&mode.key()), Some(mode));
        for wrong in ["", "1920x1200", "x@60", "1920x-5@60", "1920x1200@0"] {
            assert_eq!(Mode::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn there_is_always_a_screen_with_something() {
        let shows = |together: &Together, main: Option<&str>, keys: &[&str]| {
            let wanted = Wanted {
                main: main.map(str::to_string),
                together: together.clone(),
                ..Wanted::default()
            };
            let each = keys.iter().map(|key| wanted.shows(key, keys));
            each.collect::<Vec<_>>()
        };
        let (own, same, nothing) = (Shows::Own, Shows::Same, Shows::Nothing);
        assert_eq!(shows(&Together::Extend, None, &["a", "b"]), [own, own]);
        assert_eq!(shows(&Together::Mirror, None, &["a", "b"]), [own, same]);
        assert_eq!(
            shows(&Together::Mirror, Some("b"), &["a", "b"]),
            [same, own]
        );
        assert_eq!(
            shows(&Together::Mirror, Some("c"), &["a", "b"]),
            [own, same]
        );
        let only = Together::Only("b".to_string());
        assert_eq!(shows(&only, None, &["a", "b"]), [nothing, own]);
        assert_eq!(shows(&only, None, &["a"]), [own], "the other one is gone");
    }

    #[test]
    fn the_main_screen_is_the_chosen_one_while_it_is_on() {
        let screens = [
            screen("c", 0, Shows::Same),
            screen("b", 1920, Shows::Own),
            screen("a", 0, Shows::Own),
        ];
        let of = |chosen| main(&screens, chosen).map(|screen| screen.key.as_str());
        assert_eq!(of(None), Some("b"));
        assert_eq!(of(Some("a")), Some("a"));
        assert_eq!(of(Some("c")), Some("b"));
        assert_eq!(main(&[], None), None);
    }

    #[test]
    fn the_screens_touch_and_none_is_over_another() {
        let size = (1000, 800);
        let of = |places: &[Option<(i32, i32)>]| {
            let screens: Vec<_> = places.iter().map(|place| (*place, size)).collect();
            arrange(&screens)
        };
        assert_eq!(of(&[None, None, None]), [(0, 0), (1000, 0), (2000, 0)]);
        assert_eq!(
            of(&[Some((0, 0)), Some((1000, 300))]),
            [(0, 0), (1000, 300)]
        );
        // One with a hole between them, and one over the other.
        assert_eq!(
            of(&[Some((0, 0)), Some((1400, 100))]),
            [(0, 0), (1000, 100)]
        );
        assert_eq!(of(&[Some((0, 0)), Some((700, 50))]), [(0, 0), (1000, 50)]);
        // At the left and above, the corner is still the first point.
        assert_eq!(of(&[Some((0, 0)), Some((-1000, 0))]), [(1000, 0), (0, 0)]);
        assert_eq!(of(&[Some((0, 0)), Some((0, -900))]), [(0, 800), (0, 0)]);
        // The first one only touches the last, and that is enough.
        let row = [Some((0, 0)), Some((2000, 0)), Some((1000, 0))];
        assert_eq!(of(&row), [(0, 0), (2000, 0), (1000, 0)]);
        // In the place of the second one, the third goes beside it.
        let three = of(&[Some((0, 0)), Some((1000, 0)), Some((1100, 10))]);
        assert_eq!(three[..2], [(0, 0), (1000, 0)]);
        assert!([(2000, 10), (1100, 800)].contains(&three[2]), "{three:?}");
    }

    fn edid(parts: [(u8, &[u8]); 3], serial: u8) -> Vec<u8> {
        let mut edid = vec![0; 128];
        edid[1..7].fill(0xff);
        // DEL
        edid[8..13].copy_from_slice(&[0x10, 0xac, 0x34, 0x12, serial]);
        for (place, (kind, text)) in parts.into_iter().enumerate() {
            let start = 72 + 18 * place;
            edid[start + 3] = kind;
            edid[start + 5..start + 5 + text.len()].copy_from_slice(text);
        }
        edid[127] = edid.iter().fold(0u8, |sum, byte| sum.wrapping_sub(*byte));
        edid
    }

    #[test]
    fn a_screen_says_who_it_is() {
        let whole = edid([(0xfc, b"DELL U2723\n  "), (0xff, b"ABC\n"), (0, b"")], 7);
        let expected = Identity {
            key: "DEL DELL U2723 ABC".to_string(),
            name: Some("DELL U2723".to_string()),
        };
        assert_eq!(identity(&whole), Some(expected));
        let key = |edid: &[u8]| identity(edid).map(|identity| identity.key);
        let panel = edid([(0xfe, b"N140HCA\n"), (0, b""), (0, b"")], 0);
        assert_eq!(key(&panel).as_deref(), Some("DEL N140HCA"));
        let bare = edid([(0, b""), (0, b""), (0, b"")], 7);
        assert_eq!(key(&bare).as_deref(), Some("DEL 1234 7"));
    }

    #[test]
    fn a_broken_one_says_nothing() {
        let mut broken = edid([(0xfc, b"DELL\n"), (0, b""), (0, b"")], 7);
        broken[20] = 1;
        assert_eq!(identity(&broken), None);
        assert_eq!(identity(&[]), None);
        assert_eq!(identity(&[0; 128]), None);
    }
}
