//! The files on the desktop: how they are shown, and where each one is. They fill a column from the top, and then the
//! next one.

/// How big the icons are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl IconSize {
    pub const ALL: [IconSize; 3] = [IconSize::Small, IconSize::Medium, IconSize::Large];

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.key() == key)
    }

    pub fn key(self) -> &'static str {
        match self {
            IconSize::Small => "small",
            IconSize::Medium => "medium",
            IconSize::Large => "large",
        }
    }

    pub fn pixels(self) -> f32 {
        match self {
            IconSize::Small => 48.0,
            IconSize::Medium => 68.0,
            IconSize::Large => 96.0,
        }
    }
}

/// What they are sorted by. The folders always go first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Order {
    #[default]
    Name,
    /// The newest first.
    Modified,
    /// The biggest first.
    Size,
    Kind,
}

impl Order {
    pub const ALL: [Order; 4] = [Order::Name, Order::Modified, Order::Size, Order::Kind];

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|order| order.key() == key)
    }

    pub fn key(self) -> &'static str {
        match self {
            Order::Name => "name",
            Order::Modified => "modified",
            Order::Size => "size",
            Order::Kind => "kind",
        }
    }
}

/// How the files are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Desk {
    pub shown: bool,
    pub size: IconSize,
    pub order: Order,
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            shown: true,
            size: IconSize::default(),
            order: Order::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// Where the files are, each one in a square.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub corner: (f32, f32),
    pub side: f32,
    pub gap: f32,
    /// How many go in a column.
    pub rows: usize,
}

impl Grid {
    /// The one that fits in that height. There is always a row.
    pub fn new(corner: (f32, f32), side: f32, gap: f32, height: f32) -> Self {
        let rows = ((height + gap) / (side + gap)).floor().max(1.0) as usize;
        Self {
            corner,
            side,
            gap,
            rows,
        }
    }

    /// The left and the top of the file in that place.
    pub fn at(&self, place: usize) -> (f32, f32) {
        let step = self.side + self.gap;
        let (column, row) = (place / self.rows, place % self.rows);
        (
            self.corner.0 + step * column as f32,
            self.corner.1 + step * row as f32,
        )
    }

    /// The ones that a rectangle touches, in order.
    pub fn touched(&self, from: (f32, f32), to: (f32, f32), count: usize) -> Vec<usize> {
        let (left, right) = (from.0.min(to.0), from.0.max(to.0));
        let (top, bottom) = (from.1.min(to.1), from.1.max(to.1));
        let inside = |place: &usize| {
            let (x, y) = self.at(*place);
            x < right && x + self.side > left && y < bottom && y + self.side > top
        };
        (0..count).filter(inside).collect()
    }

    /// The next one that way, or the same one at the end.
    pub fn next(&self, place: usize, way: Way, count: usize) -> usize {
        let last = count.saturating_sub(1);
        match way {
            Way::Up => place.saturating_sub(1),
            Way::Down => (place + 1).min(last),
            Way::Left => place.checked_sub(self.rows).unwrap_or(place),
            // The last column may be shorter.
            Way::Right if place / self.rows == last / self.rows => place,
            Way::Right => (place + self.rows).min(last),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    /// Seven files in columns of three.
    const GRID: Grid = Grid {
        corner: (10.0, 20.0),
        side: 100.0,
        gap: 10.0,
        rows: 3,
    };

    #[test]
    fn a_column_fills_before_the_next_one() {
        assert_eq!(GRID.at(0), (10.0, 20.0));
        assert_eq!(GRID.at(2), (10.0, 240.0));
        assert_eq!(GRID.at(3), (120.0, 20.0));
    }

    #[test]
    fn as_many_as_fit_go_in_a_column() {
        let rows = |height| Grid::new((0.0, 0.0), 100.0, 10.0, height).rows;
        assert_eq!(rows(320.0), 3, "without a gap after the last one");
        assert_eq!(rows(319.0), 2);
        assert_eq!(rows(20.0), 1, "never none");
    }

    #[test]
    fn a_rectangle_touches_the_ones_it_crosses() {
        let touched = GRID.touched((60.0, 200.0), (130.0, 300.0), 7);
        assert_eq!(touched, [1, 2, 4, 5]);
        assert_eq!(GRID.touched((130.0, 300.0), (60.0, 200.0), 7), touched);
        assert_eq!(
            GRID.touched((112.0, 0.0), (118.0, 900.0), 7),
            [] as [usize; 0]
        );
        assert_eq!(GRID.touched((0.0, 0.0), (900.0, 900.0), 2), [0, 1]);
    }

    #[test]
    fn the_arrows_stay_inside() {
        let next = |place, way| GRID.next(place, way, 7);
        assert_eq!((next(0, Way::Up), next(0, Way::Left)), (0, 0));
        assert_eq!((next(2, Way::Down), next(4, Way::Left)), (3, 1));
        assert_eq!(next(1, Way::Right), 4);
        assert_eq!(next(5, Way::Right), 6, "the last column has only one");
        assert_eq!((next(6, Way::Right), next(6, Way::Down)), (6, 6));
    }
}
