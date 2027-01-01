//! The screens of the computer: what each one is, and how big everything is on it.

use serde::{Deserialize, Serialize};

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
    pub area: crate::layout::Area,
    /// The size of everything until the user chooses another.
    pub usual: u16,
    pub scale: u16,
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
