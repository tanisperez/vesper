//! Where the windows go: a new one, one that is snapped, and one whose edge moves. In logical pixels.

use serde::{Deserialize, Serialize};

/// A place on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(self) -> i32 {
        self.x + self.width
    }

    pub fn bottom(self) -> i32 {
        self.y + self.height
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    /// The part of `whole` that it takes: from its left, from its top, its width and its height, from 0 to 1. `None`
    /// out of it.
    pub fn part_of(self, whole: Area) -> Option<(f32, f32, f32, f32)> {
        let (left, top) = (self.x.max(whole.x), self.y.max(whole.y));
        let width = self.right().min(whole.right()) - left;
        let height = self.bottom().min(whole.bottom()) - top;
        let part = |length: i32, all: i32| length as f32 / all as f32;
        (width > 0 && height > 0).then(|| {
            (
                part(left - whole.x, whole.width),
                part(top - whole.y, whole.height),
                part(width, whole.width),
                part(height, whole.height),
            )
        })
    }
}

/// The part of the screen that a window fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Full,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// An arrow of the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Left,
    Right,
    Up,
    Down,
}

/// How near the edge the pointer has to be, and how much of the edge is of its corners.
const EDGE: i32 = 2;
const CORNER: i32 = 4;

/// What is left free around the windows that share a screen.
pub const GAP: i32 = 8;
/// Neither of the two parts gets smaller than this.
const LEAST: f32 = 0.2;

/// How the windows that are side by side share the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Split {
    pub across: f32,
    pub down: f32,
}

impl Default for Split {
    fn default() -> Self {
        Self {
            across: 0.5,
            down: 0.5,
        }
    }
}

impl Split {
    /// After the gap moved that much, in the directions of `shares`.
    pub fn moved(self, screen: Area, moved: (i32, i32), shares: (bool, bool)) -> Self {
        let part = |now: f32, moved: i32, length: i32, moves: bool| {
            let room = (length - 3 * GAP).max(1) as f32;
            if moves {
                (now + moved as f32 / room).clamp(LEAST, 1.0 - LEAST)
            } else {
                now
            }
        };
        Self {
            across: part(self.across, moved.0, screen.width, shares.0),
            down: part(self.down, moved.1, screen.height, shares.1),
        }
    }
}

impl Zone {
    /// Its place in `screen`, the part that the bars leave free. A full window touches the edges. The others have
    /// a gap around, and `split` says how much of the screen is at the left and at the top.
    pub fn area(self, screen: Area, split: Split) -> Area {
        if self == Zone::Full {
            return screen;
        }
        let part = |start: i32, length: i32, first: bool, last: bool, split: f32| {
            let room = length - 3 * GAP;
            let before = (room as f32 * split).round() as i32;
            match (first, last) {
                (true, false) => (start + GAP, before),
                (false, true) => (start + 2 * GAP + before, room - before),
                _ => (start + GAP, length - 2 * GAP),
            }
        };
        let left = matches!(self, Zone::Left | Zone::TopLeft | Zone::BottomLeft);
        let top = matches!(self, Zone::TopLeft | Zone::TopRight);
        let bottom = matches!(self, Zone::BottomLeft | Zone::BottomRight);
        let (x, width) = part(screen.x, screen.width, left, !left, split.across);
        let (y, height) = part(screen.y, screen.height, top, bottom, split.down);
        Area::new(x, y, width, height)
    }

    /// Whether those edges are of the gap in the middle of the screen: the one between left and right, and the one
    /// between top and bottom.
    pub fn shares(self, edges: Edges) -> (bool, bool) {
        let left = matches!(self, Zone::Left | Zone::TopLeft | Zone::BottomLeft);
        let right = matches!(self, Zone::Right | Zone::TopRight | Zone::BottomRight);
        let top = matches!(self, Zone::TopLeft | Zone::TopRight);
        let bottom = matches!(self, Zone::BottomLeft | Zone::BottomRight);
        (
            (left && edges.right) || (right && edges.left),
            (top && edges.bottom) || (bottom && edges.top),
        )
    }

    /// Whether two of them take a part of the same place.
    pub fn overlaps(self, other: Self) -> bool {
        let quarters = |zone: Zone| match zone {
            Zone::Full => 0b1111,
            Zone::Left => 0b0101,
            Zone::Right => 0b1010,
            Zone::TopLeft => 0b0001,
            Zone::TopRight => 0b0010,
            Zone::BottomLeft => 0b0100,
            Zone::BottomRight => 0b1000,
        };
        quarters(self) & quarters(other) != 0
    }

    /// The one for a window dragged to an edge of the whole `screen`.
    pub fn at_edge(screen: Area, x: i32, y: i32) -> Option<Self> {
        let left = x < screen.x + EDGE;
        let right = x >= screen.right() - EDGE;
        if !left && !right {
            return (y < screen.y + EDGE).then_some(Zone::Full);
        }
        let corner = screen.height / CORNER;
        Some(match (y - screen.y, left) {
            (y, true) if y < corner => Zone::TopLeft,
            (y, false) if y < corner => Zone::TopRight,
            (y, true) if y >= screen.height - corner => Zone::BottomLeft,
            (y, false) if y >= screen.height - corner => Zone::BottomRight,
            (_, true) => Zone::Left,
            (_, false) => Zone::Right,
        })
    }

    /// Where an arrow takes a window that is in `from`. `None` is where it was before it was snapped.
    pub fn step(from: Option<Self>, arrow: Arrow) -> Option<Self> {
        use Arrow::{Down, Left, Right, Up};
        match (from, arrow) {
            (None | Some(Zone::Full), Left) => Some(Zone::Left),
            (None | Some(Zone::Full), Right) => Some(Zone::Right),
            (None | Some(Zone::Full), Up) => Some(Zone::Full),
            (None | Some(Zone::Full), Down) => None,
            (Some(Zone::Left), Left) => Some(Zone::Left),
            (Some(Zone::Right), Right) => Some(Zone::Right),
            (Some(Zone::Left), Right) | (Some(Zone::Right), Left) => None,
            (Some(Zone::Left), Up) => Some(Zone::TopLeft),
            (Some(Zone::Left), Down) => Some(Zone::BottomLeft),
            (Some(Zone::Right), Up) => Some(Zone::TopRight),
            (Some(Zone::Right), Down) => Some(Zone::BottomRight),
            (Some(Zone::TopLeft | Zone::TopRight), Up) => Some(Zone::Full),
            (Some(Zone::BottomLeft | Zone::BottomRight), Down) => None,
            (Some(Zone::TopLeft), Down) | (Some(Zone::BottomLeft), Up) => Some(Zone::Left),
            (Some(Zone::TopRight), Down) | (Some(Zone::BottomRight), Up) => Some(Zone::Right),
            (Some(Zone::TopLeft), Right) => Some(Zone::TopRight),
            (Some(Zone::TopRight), Left) => Some(Zone::TopLeft),
            (Some(Zone::BottomLeft), Right) => Some(Zone::BottomRight),
            (Some(Zone::BottomRight), Left) => Some(Zone::BottomLeft),
            (zone, _) => zone,
        }
    }

    /// The other half, for a second window. A quarter has none.
    pub fn other(self) -> Option<Self> {
        match self {
            Zone::Left => Some(Zone::Right),
            Zone::Right => Some(Zone::Left),
            _ => None,
        }
    }
}

/// How far each new window is from the last one.
const CASCADE: i32 = 32;

/// Where a new window of that size goes: in the middle, and a bit further down when `taken` has one there. One
/// that does not fit starts at the corner, so its title bar can always be reached.
pub fn place(screen: Area, width: i32, height: i32, taken: &[(i32, i32)]) -> (i32, i32) {
    let middle = |start: i32, all: i32, own: i32| start + ((all - own) / 2).max(0);
    let first = (
        middle(screen.x, screen.width, width),
        middle(screen.y, screen.height, height),
    );
    let (mut x, mut y) = first;
    while taken.contains(&(x, y)) {
        (x, y) = (x + CASCADE, y + CASCADE);
        if x + width > screen.right() || y + height > screen.bottom() {
            return first;
        }
    }
    (x, y)
}

/// Where a window goes when what is free of the screen is another, so its title bar of `title` pixels can be
/// reached. It moves up or down as little as it can, and one that is out of the screen starts again.
pub fn reachable(free: Area, window: Area, title: i32) -> (i32, i32) {
    let beside = window.x < free.right() - title && window.right() > free.x + title;
    let over = window.y < free.bottom() && window.bottom() > free.y;
    if !beside || !over {
        return place(free, window.width, window.height, &[]);
    }
    let last = (free.bottom() - title - 1).max(free.y);
    (window.x, window.y.clamp(free.y, last))
}

/// The edges that move while a window changes its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

/// How much of the border takes two edges at once.
const REACH: i32 = 16;

impl Edges {
    /// The edges of `window` under a point that is in a border of `border` pixels around it.
    pub fn at(window: Area, border: i32, x: i32, y: i32) -> Option<Self> {
        let outer = Area::new(
            window.x - border,
            window.y - border,
            window.width + 2 * border,
            window.height + 2 * border,
        );
        if !outer.contains(x, y) || window.contains(x, y) {
            return None;
        }
        Some(Self {
            left: x < window.x + REACH,
            right: x >= window.right() - REACH,
            top: y < window.y + REACH,
            bottom: y >= window.bottom() - REACH,
        })
    }

    /// The nearest corner, to change the size from anywhere inside.
    pub fn nearest(window: Area, x: i32, y: i32) -> Self {
        let left = x < window.x + window.width / 2;
        let top = y < window.y + window.height / 2;
        Self {
            left,
            right: !left,
            top,
            bottom: !top,
        }
    }

    /// The size after the pointer moved that much, within what the program accepts. Zero is no limit.
    pub fn resize(
        self,
        from: Area,
        moved: (i32, i32),
        least: (i32, i32),
        most: (i32, i32),
    ) -> (i32, i32) {
        let along = |before: i32, less: bool, more: bool, moved: i32, least: i32, most: i32| {
            let size = match (less, more) {
                (true, _) => before - moved,
                (_, true) => before + moved,
                _ => return before,
            };
            let most = if most > 0 { most } else { i32::MAX };
            size.min(most).max(least.max(1))
        };
        (
            along(from.width, self.left, self.right, moved.0, least.0, most.0),
            along(from.height, self.top, self.bottom, moved.1, least.1, most.1),
        )
    }

    /// Where the window goes when it ends up with that size: the edges that do not move stay.
    pub fn anchor(self, from: Area, width: i32, height: i32) -> (i32, i32) {
        (
            if self.left {
                from.right() - width
            } else {
                from.x
            },
            if self.top {
                from.bottom() - height
            } else {
                from.y
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_a_part_of_its_screen() {
        let screen = Area::new(1000, 0, 1000, 500);
        let part = |x, y, width, height| Area::new(x, y, width, height).part_of(screen);
        assert_eq!(part(1500, 250, 250, 125), Some((0.5, 0.5, 0.25, 0.25)));
        assert_eq!(part(900, -100, 600, 350), Some((0.0, 0.0, 0.5, 0.5)));
        assert_eq!(part(0, 0, 1000, 500), None, "it is in the one beside");
    }

    const SCREEN: Area = Area {
        x: 100,
        y: 44,
        width: 1921,
        height: 1037,
    };

    #[test]
    fn a_window_moves_as_little_as_it_can_to_be_reached() {
        let after = |x, y| reachable(SCREEN, Area::new(x, y, 800, 600), 40);
        assert_eq!(after(300, 200), (300, 200));
        assert_eq!(after(300, 30), (300, 44), "the bar grew over its title");
        assert_eq!(after(300, 1060), (300, 1040), "the bar below grew");
        let middle = place(SCREEN, 800, 600, &[]);
        assert_eq!(after(5000, 200), middle, "its screen is gone");
        assert_eq!(after(300, -3000), middle);
    }

    #[test]
    fn the_zones_fill_the_screen_with_the_same_gap() {
        let half = Split::default();
        let area = |zone: Zone| zone.area(SCREEN, half);
        let (left, right) = (area(Zone::Left), area(Zone::Right));
        assert_eq!((left.x, left.right() + GAP), (108, right.x));
        assert_eq!((right.right() + GAP, right.height), (SCREEN.right(), 1021));
        let (top, bottom) = (area(Zone::TopRight), area(Zone::BottomRight));
        assert_eq!((top.y, top.bottom() + GAP), (52, bottom.y));
        assert_eq!(bottom.bottom() + GAP, SCREEN.bottom());
        assert_eq!(area(Zone::Full), SCREEN);
    }

    #[test]
    fn two_windows_share_the_edge_between_them() {
        let screen = Area::new(0, 0, 1024, 800);
        let inner = Edges {
            right: true,
            ..Edges::default()
        };
        assert_eq!(Zone::Left.shares(inner), (true, false));
        assert_eq!(
            Zone::Right.shares(inner),
            (false, false),
            "the edge of the screen"
        );
        let split = Split::default().moved(screen, (100, 50), (true, false));
        assert_eq!(
            split,
            Split {
                across: 0.6,
                down: 0.5
            }
        );
        let (left, right) = (
            Zone::Left.area(screen, split),
            Zone::Right.area(screen, split),
        );
        assert_eq!((left.width, right.x, right.width), (600, 616, 400));
        assert_eq!(split.moved(screen, (5000, 0), (true, false)).across, 0.8);
        assert!(Zone::Left.overlaps(Zone::BottomLeft) && !Zone::Left.overlaps(Zone::TopRight));
    }

    #[test]
    fn the_edges_of_the_screen_snap() {
        let screen = Area::new(0, 0, 1000, 800);
        let at = |x, y| Zone::at_edge(screen, x, y);
        assert_eq!(at(500, 400), None);
        assert_eq!(at(500, 0), Some(Zone::Full));
        assert_eq!(at(500, 799), None, "the bottom does nothing");
        assert_eq!(at(0, 400), Some(Zone::Left));
        assert_eq!(at(999, 400), Some(Zone::Right));
        assert_eq!(at(0, 10), Some(Zone::TopLeft));
        assert_eq!(at(999, 790), Some(Zone::BottomRight));
    }

    #[test]
    fn the_arrows_go_and_come_back() {
        use Arrow::*;
        let walk = |arrows: &[Arrow]| {
            arrows
                .iter()
                .fold(None, |zone, arrow| Zone::step(zone, *arrow))
        };
        assert_eq!(walk(&[Left]), Some(Zone::Left));
        assert_eq!(walk(&[Left, Right]), None);
        assert_eq!(walk(&[Left, Up]), Some(Zone::TopLeft));
        assert_eq!(walk(&[Left, Up, Down]), Some(Zone::Left));
        assert_eq!(walk(&[Right, Down, Left]), Some(Zone::BottomLeft));
        assert_eq!(walk(&[Up]), Some(Zone::Full));
        assert_eq!(walk(&[Up, Down]), None);
        assert_eq!(walk(&[Right, Down, Down]), None);
    }

    #[test]
    fn a_new_window_does_not_cover_another() {
        let screen = Area::new(0, 44, 1000, 756);
        let first = place(screen, 600, 500, &[]);
        assert_eq!(first, (200, 172));
        assert_eq!(place(screen, 600, 500, &[first]), (232, 204));
        let many: Vec<_> = (0..20).map(|n| (200 + 32 * n, 172 + 32 * n)).collect();
        assert_eq!(place(screen, 600, 500, &many), first);
        assert_eq!(place(screen, 4000, 4000, &[]), (0, 44));
    }

    #[test]
    fn a_border_moves_its_edges() {
        let window = Area::new(100, 100, 400, 300);
        assert_eq!(Edges::at(window, 8, 300, 200), None, "inside");
        assert_eq!(Edges::at(window, 8, 80, 200), None, "too far");
        let left = Edges::at(window, 8, 95, 200);
        assert_eq!(
            left.map(|edges| (edges.left, edges.top)),
            Some((true, false))
        );
        let corner = Edges::at(window, 8, 505, 395);
        assert_eq!(
            corner.map(|edges| (edges.right, edges.bottom)),
            Some((true, true))
        );
    }

    #[test]
    fn the_other_edge_stays() {
        let window = Area::new(100, 100, 400, 300);
        let edges = Edges {
            left: true,
            bottom: true,
            ..Edges::default()
        };
        let (width, height) = edges.resize(window, (50, 20), (0, 0), (0, 0));
        assert_eq!((width, height), (350, 320));
        assert_eq!(edges.anchor(window, width, height), (150, 100));
        let least = edges.resize(window, (390, 0), (200, 0), (0, 0));
        assert_eq!(least, (200, 300));
        assert_eq!(edges.anchor(window, 200, 300), (300, 100));
        assert_eq!(edges.resize(window, (-900, 0), (0, 0), (800, 0)).0, 800);
        assert_eq!(edges.resize(window, (900, 0), (0, 0), (0, 0)).0, 1);
    }
}
