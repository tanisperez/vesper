//! Where the windows go: a new one, one that is snapped, and one whose edge moves. In logical pixels.

/// A place on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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

impl Zone {
    /// Its place in `screen`, the part that the bars leave free. Two halves never leave a pixel between them.
    pub fn area(self, screen: Area) -> Area {
        let (left, top) = (screen.width / 2, screen.height / 2);
        let (x, width) = match self {
            Zone::Full => (0, screen.width),
            Zone::Left | Zone::TopLeft | Zone::BottomLeft => (0, left),
            Zone::Right | Zone::TopRight | Zone::BottomRight => (left, screen.width - left),
        };
        let (y, height) = match self {
            Zone::Full | Zone::Left | Zone::Right => (0, screen.height),
            Zone::TopLeft | Zone::TopRight => (0, top),
            Zone::BottomLeft | Zone::BottomRight => (top, screen.height - top),
        };
        Area::new(screen.x + x, screen.y + y, width, height)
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

    const SCREEN: Area = Area {
        x: 100,
        y: 44,
        width: 1921,
        height: 1037,
    };

    #[test]
    fn the_zones_fill_the_screen_without_gaps() {
        let (left, right) = (Zone::Left.area(SCREEN), Zone::Right.area(SCREEN));
        assert_eq!((left.x, left.right()), (100, right.x));
        assert_eq!((right.right(), right.height), (SCREEN.right(), 1037));
        let (top, bottom) = (Zone::TopRight.area(SCREEN), Zone::BottomRight.area(SCREEN));
        assert_eq!((top.y, top.bottom()), (44, bottom.y));
        assert_eq!(bottom.bottom(), SCREEN.bottom());
        assert_eq!(Zone::Full.area(SCREEN), SCREEN);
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
