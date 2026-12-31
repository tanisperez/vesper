//! The cards of the windows to choose from: how big their pictures are, so all of them fit.

/// The sizes of a card around its picture, and what separates two of them.
#[derive(Debug, Clone, Copy)]
pub struct Card {
    pub width: f32,
    pub height: f32,
    pub gap: f32,
}

/// The heights that a picture may have, and the last one that may take more than one row.
const HEIGHTS: [f32; 6] = [250.0, 200.0, 160.0, 120.0, 90.0, 60.0];
const ROWS_FROM: f32 = 160.0;
/// A window that is much wider than high does not take the room of the others.
const WIDEST: f32 = 1.8;

/// The width of the picture of a window of that size.
pub fn width((width, height): (i32, i32), tall: f32) -> f32 {
    let ratio = width.max(1) as f32 / height.max(1) as f32;
    (tall * ratio.clamp(0.4, WIDEST)).round()
}

/// The height for the pictures of those windows, `tallest` at most, in `room`.
pub fn height(windows: &[(i32, i32)], card: Card, room: (f32, f32), tallest: f32) -> f32 {
    let fits = |tall: &f32| {
        let mut rows = 1.0;
        let mut used = 0.0;
        for window in windows {
            let wide = width(*window, *tall) + card.width;
            if used > 0.0 && used + card.gap + wide > room.0 {
                rows += 1.0;
                used = wide;
            } else {
                used += wide + if used > 0.0 { card.gap } else { 0.0 };
            }
        }
        let high = rows * (tall + card.height) + (rows - 1.0) * card.gap;
        high <= room.1 && (rows == 1.0 || *tall <= ROWS_FROM)
    };
    let mut heights = HEIGHTS.iter().copied().filter(|tall| *tall <= tallest);
    heights.find(fits).unwrap_or(HEIGHTS[HEIGHTS.len() - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: Card = Card {
        width: 20.0,
        height: 52.0,
        gap: 6.0,
    };

    #[test]
    fn more_windows_have_smaller_pictures() {
        let of = |count, room| height(&vec![(1280, 800); count], CARD, room, 200.0);
        assert_eq!(of(3, (1200.0, 900.0)), 200.0);
        assert_eq!(of(4, (1200.0, 900.0)), 160.0);
        assert_eq!(of(8, (1200.0, 900.0)), 160.0, "in two rows");
        assert_eq!(of(20, (1200.0, 900.0)), 120.0);
        assert_eq!(of(500, (1200.0, 900.0)), 60.0);
    }

    #[test]
    fn a_very_wide_window_is_not_so_wide() {
        assert_eq!(width((1600, 1000), 200.0), 320.0);
        assert_eq!(width((3000, 100), 200.0), 360.0);
        assert_eq!(width((0, 0), 200.0), 200.0);
    }
}
