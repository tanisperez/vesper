//! The pictures of the screen: the part that the user chooses, what they draw over it, and what is done with it.
//! Everything is in logical pixels from the corner of its screen, until it is cut.

use std::fmt::Write as _;

/// A part smaller than this is a click, and not a choice.
const LEAST: f32 = 8.0;
/// What a mark has to move to be more than a click.
const LEAST_MARK: f32 = 3.0;
/// What separates the tools from the part, and both from the edge of the screen.
const APART: f32 = 12.0;
const EDGE: f32 = 8.0;
/// The label with the size, over the part, and its space.
const LABEL: f32 = 32.0;

/// How thick the lines are.
pub const STROKE: f32 = 3.0;
/// The side of the point of an arrow, and its angle with the line.
const POINT: f32 = 16.0;
const POINT_ANGLE: f32 = 0.5;
/// The circle of a number, and how big the number is.
pub const NUMBER: f32 = 28.0;
pub const NUMBER_TEXT: f32 = 14.0;
pub const TEXT: f32 = 20.0;
/// The line of a text, whose middle is where the user clicked.
pub const TEXT_LINE: f32 = 30.0;
/// From the middle of a line of text to where its letters stand, as a part of their size.
const BASELINE: f32 = 0.35;

pub type Point = (f32, f32);

/// What is asked for with the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Take {
    /// The screen in use, without asking anything.
    Screen,
    /// The user chooses a part of a screen.
    Region,
    /// The user chooses a window.
    Window,
}

/// What is done with a picture at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum End {
    #[default]
    Both,
    Copy,
    Save,
}

impl End {
    pub const ALL: [Self; 3] = [Self::Both, Self::Copy, Self::Save];

    /// Its value in the settings.
    pub fn key(self) -> &'static str {
        match self {
            Self::Both => "copy_and_save",
            Self::Copy => "copy",
            Self::Save => "save",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|end| end.key() == key)
    }

    pub fn copies(self) -> bool {
        self != Self::Save
    }

    pub fn saves(self) -> bool {
        self != Self::Copy
    }
}

/// What the user wants of all of them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wishes {
    pub end: End,
    /// A region ends when the button is released, without tools.
    pub at_once: bool,
    /// The folder, when it is not the usual one.
    pub folder: Option<String>,
    /// Whether the pointer is in the picture.
    pub pointer: bool,
}

/// The waits that can be chosen, in seconds.
const WAITS: [u64; 4] = [0, 3, 5, 10];

pub fn next_wait(wait: u64) -> u64 {
    let place = WAITS.iter().position(|known| *known == wait);
    place.map_or(0, |place| WAITS[(place + 1) % WAITS.len()])
}

/// A part of a screen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Part {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// An edge or a corner that the user drags: 0 is the left or the top, 1 the right or the bottom, and a half neither.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handle {
    pub x: f32,
    pub y: f32,
}

impl Handle {
    pub const ALL: [Self; 8] = [
        Self { x: 0.0, y: 0.0 },
        Self { x: 0.5, y: 0.0 },
        Self { x: 1.0, y: 0.0 },
        Self { x: 1.0, y: 0.5 },
        Self { x: 1.0, y: 1.0 },
        Self { x: 0.5, y: 1.0 },
        Self { x: 0.0, y: 1.0 },
        Self { x: 0.0, y: 0.5 },
    ];
}

impl Part {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn whole((width, height): (f32, f32)) -> Self {
        Self::new(0.0, 0.0, width, height)
    }

    /// The one with those opposite corners.
    pub fn between(one: Point, other: Point) -> Self {
        Self {
            x: one.0.min(other.0),
            y: one.1.min(other.1),
            width: (one.0 - other.0).abs(),
            height: (one.1 - other.1).abs(),
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn contains(&self, (x, y): Point) -> bool {
        (self.x..=self.right()).contains(&x) && (self.y..=self.bottom()).contains(&y)
    }

    /// The same from another corner.
    pub fn shifted(&self, x: f32, y: f32) -> Self {
        Self {
            x: self.x + x,
            y: self.y + y,
            ..*self
        }
    }

    /// The smallest one that has both.
    pub fn with(&self, other: &Self) -> Self {
        Self::between(
            (self.x.min(other.x), self.y.min(other.y)),
            (
                self.right().max(other.right()),
                self.bottom().max(other.bottom()),
            ),
        )
    }

    /// What both have.
    pub fn shared(&self, other: &Self) -> Option<Self> {
        let here = self.shifted(-other.x, -other.y);
        let here = here.on((other.width, other.height))?;
        Some(here.shifted(other.x, other.y))
    }

    /// Whether the user meant to choose it.
    pub fn is_enough(&self) -> bool {
        self.width >= LEAST && self.height >= LEAST
    }

    /// What of it is on the screen.
    pub fn on(&self, screen: (f32, f32)) -> Option<Self> {
        let (x, y) = (self.x.max(0.0), self.y.max(0.0));
        let (right, bottom) = (self.right().min(screen.0), self.bottom().min(screen.1));
        let seen = Self::new(x, y, right - x, bottom - y);
        (seen.width > 0.0 && seen.height > 0.0).then_some(seen)
    }

    /// The same in another place, and never out of the screen.
    pub fn moved(&self, (x, y): (f32, f32), screen: (f32, f32)) -> Self {
        Self {
            x: (self.x + x).clamp(0.0, (screen.0 - self.width).max(0.0)),
            y: (self.y + y).clamp(0.0, (screen.1 - self.height).max(0.0)),
            ..*self
        }
    }

    /// With an edge or a corner in another place, maybe past the opposite one.
    pub fn resized(&self, handle: Handle, to: Point) -> Self {
        let side = |place: f32, start: f32, end: f32, to: f32| match place {
            0.0 => (end, to),
            1.0 => (start, to),
            _ => (start, end),
        };
        let (left, right) = side(handle.x, self.x, self.right(), to.0);
        let (top, bottom) = side(handle.y, self.y, self.bottom(), to.1);
        Self::between((left, top), (right, bottom))
    }

    pub fn at(&self, handle: Handle) -> Point {
        (
            self.x + self.width * handle.x,
            self.y + self.height * handle.y,
        )
    }

    /// The pixels of a picture of that many, of a screen with that scale: the corner and the size.
    pub fn pixels(&self, scale: f32, (width, height): (u32, u32)) -> ((u32, u32), (u32, u32)) {
        let side = |start: f32, end: f32, most: u32| {
            let first = ((start * scale).round().max(0.0) as u32).min(most.saturating_sub(1));
            let last = ((end * scale).round().max(0.0) as u32).clamp(first + 1, most.max(1));
            (first, last - first)
        };
        let (x, width) = side(self.x, self.right(), width);
        let (y, height) = side(self.y, self.bottom(), height);
        ((x, y), (width, height))
    }

    /// Where the label with its size goes.
    pub fn label(&self) -> Point {
        let over = self.y - LABEL;
        (self.x, if over >= 2.0 { over } else { self.y + 10.0 })
    }

    /// Where tools of that size go: under it, over it, or inside when it takes the whole screen.
    pub fn tools(&self, (width, height): (f32, f32), screen: (f32, f32)) -> Point {
        let most = (screen.0 - width - APART).max(APART);
        let x = (self.x + (self.width - width) / 2.0).clamp(APART, most);
        let under = self.bottom() + APART;
        let over = self.y - LABEL - APART - height;
        let y = if under + height + EDGE <= screen.1 {
            under
        } else if over >= EDGE {
            over
        } else {
            self.bottom().min(screen.1) - height - 2.0 * EDGE
        };
        (x, y)
    }
}

/// What is drawn over a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Rectangle,
    Arrow,
    Pencil,
    Text,
    /// Each one is the next of the one before.
    Number,
    Blur,
}

impl Tool {
    pub const ALL: [Self; 6] = [
        Self::Rectangle,
        Self::Arrow,
        Self::Pencil,
        Self::Text,
        Self::Number,
        Self::Blur,
    ];

    /// Whether a click is enough, without moving.
    pub fn is_click(self) -> bool {
        matches!(self, Self::Text | Self::Number)
    }
}

/// The colors are the same with any theme, because they go in the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ink {
    #[default]
    Red,
    Yellow,
    Indigo,
    White,
}

impl Ink {
    pub const ALL: [Self; 4] = [Self::Red, Self::Yellow, Self::Indigo, Self::White];

    pub fn rgb(self) -> u32 {
        match self {
            Self::Red => 0xf0_4a4a,
            Self::Yellow => 0xff_c53d,
            Self::Indigo => 0x5b_63e6,
            Self::White => 0xff_ffff,
        }
    }

    /// What is read over it.
    pub fn over(self) -> u32 {
        match self {
            Self::Red | Self::Indigo => 0xff_ffff,
            Self::Yellow | Self::White => 0x1b_1c22,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub tool: Tool,
    pub ink: Ink,
    /// Where the pointer went. Only a pencil has more than two.
    pub points: Vec<Point>,
    pub text: String,
}

impl Mark {
    pub fn new(tool: Tool, ink: Ink, at: Point) -> Self {
        Self {
            tool,
            ink,
            points: vec![at],
            text: String::new(),
        }
    }

    pub fn first(&self) -> Point {
        self.points.first().copied().unwrap_or_default()
    }

    pub fn last(&self) -> Point {
        self.points.last().copied().unwrap_or_default()
    }

    /// The pointer moved with the button down.
    pub fn drag(&mut self, to: Point) {
        if self.tool != Tool::Pencil {
            self.points.truncate(1);
        }
        if self.last() != to || self.points.len() == 1 {
            self.points.push(to);
        }
    }

    pub fn part(&self) -> Part {
        Part::between(self.first(), self.last())
    }

    /// The lines of an arrow, a rectangle or a pencil, each one from point to point.
    pub fn lines(&self) -> Vec<Vec<Point>> {
        let (from, to) = (self.first(), self.last());
        match self.tool {
            Tool::Rectangle => vec![vec![from, (to.0, from.1), to, (from.0, to.1), from]],
            Tool::Pencil => vec![self.points.clone()],
            Tool::Arrow => {
                let angle = (to.1 - from.1).atan2(to.0 - from.0);
                let side = |turn: f32| {
                    let (x, y) = ((angle + turn).cos(), (angle + turn).sin());
                    (to.0 - POINT * x, to.1 - POINT * y)
                };
                vec![
                    vec![from, to],
                    vec![side(POINT_ANGLE), to, side(-POINT_ANGLE)],
                ]
            }
            _ => Vec::new(),
        }
    }

    /// Whether there is something to see.
    fn says(&self) -> bool {
        let far = |point: &Point| {
            let (x, y) = self.first();
            (point.0 - x).abs().max((point.1 - y).abs()) >= LEAST_MARK
        };
        match self.tool {
            Tool::Number => true,
            Tool::Text => !self.text.trim().is_empty(),
            _ => self.points.iter().any(far),
        }
    }
}

/// All that was drawn, in order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Marks(pub Vec<Mark>);

impl Marks {
    /// Takes the ones away that were only a click, or a text without letters.
    pub fn tidy(&mut self) {
        self.0.retain(Mark::says);
    }

    /// The number of the one in that place, from 1.
    pub fn number(&self, place: usize) -> usize {
        let before = self.0.iter().take(place + 1);
        before.filter(|mark| mark.tool == Tool::Number).count()
    }

    /// The parts that cannot be read.
    pub fn blurred(&self) -> impl Iterator<Item = Part> {
        let blurred = self.0.iter().filter(|mark| mark.tool == Tool::Blur);
        blurred.map(Mark::part)
    }

    /// The rest of them as an SVG of a part of the screen, with that many pixels. Nothing when there are none.
    pub fn svg(&self, part: Part, (width, height): (u32, u32), font: &str) -> Option<String> {
        let drawn = self.0.iter().enumerate();
        let drawn: Vec<_> = drawn
            .filter(|(_, mark)| mark.tool != Tool::Blur && mark.says())
            .collect();
        if drawn.is_empty() {
            return None;
        }
        let Part {
            x,
            y,
            width: wide,
            height: high,
        } = part;
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="{x} {y} {wide} {high}" preserveAspectRatio="none">"#
        );
        for (place, mark) in drawn {
            self.draw(&mut svg, place, mark, font);
        }
        svg.push_str("</svg>");
        Some(svg)
    }

    fn draw(&self, svg: &mut String, place: usize, mark: &Mark, font: &str) {
        let (ink, over) = (mark.ink.rgb(), mark.ink.over());
        let (x, y) = mark.first();
        let font = escaped(font);
        // Writing in a text does not fail.
        let _ = match mark.tool {
            Tool::Number => {
                let (radius, number) = (NUMBER / 2.0, self.number(place));
                let base = y + NUMBER_TEXT * BASELINE;
                write!(
                    svg,
                    r##"<circle cx="{x}" cy="{y}" r="{radius}" fill="#{ink:06x}"/><text x="{x}" y="{base}" text-anchor="middle" font-family="{font}" font-weight="600" font-size="{NUMBER_TEXT}" fill="#{over:06x}">{number}</text>"##
                )
            }
            Tool::Text => {
                let (base, text) = (y + TEXT * BASELINE, escaped(&mark.text));
                write!(
                    svg,
                    r##"<text x="{x}" y="{base}" xml:space="preserve" font-family="{font}" font-weight="600" font-size="{TEXT}" fill="#{ink:06x}">{text}</text>"##
                )
            }
            _ => mark.lines().iter().try_for_each(|line| {
                let mut points = String::new();
                for (x, y) in line {
                    write!(points, "{x},{y} ")?;
                }
                write!(
                    svg,
                    r##"<polyline points="{points}" fill="none" stroke="#{ink:06x}" stroke-width="{STROKE}" stroke-linecap="round" stroke-linejoin="round"/>"##
                )
            }),
        };
    }
}

/// A text inside of an SVG. The letters that it cannot have are left out.
fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars().filter(|letter| !letter.is_control()) {
        match letter {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            letter => escaped.push(letter),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const SCREEN: (f32, f32) = (1600.0, 900.0);

    #[test]
    fn a_part_is_the_same_from_any_corner() {
        let part = Part::new(10.0, 20.0, 30.0, 40.0);
        assert_eq!(Part::between((10.0, 20.0), (40.0, 60.0)), part);
        assert_eq!(Part::between((40.0, 20.0), (10.0, 60.0)), part);
        assert!(part.is_enough() && part.contains((40.0, 60.0)));
        assert!(!part.contains((41.0, 30.0)));
        assert!(!Part::between((5.0, 5.0), (300.0, 9.0)).is_enough());
    }

    #[test]
    fn a_part_does_not_leave_the_screen() {
        let part = Part::new(10.0, 20.0, 300.0, 400.0);
        let moved = part.moved((-50.0, 5000.0), SCREEN);
        assert_eq!(moved, Part::new(0.0, 500.0, 300.0, 400.0));
        let window = Part::new(-100.0, 800.0, 300.0, 400.0);
        let seen = Part::new(0.0, 800.0, 200.0, 100.0);
        assert_eq!(window.on(SCREEN), Some(seen));
        assert_eq!(Part::new(2000.0, 0.0, 9.0, 9.0).on(SCREEN), None);
        let beside = Part::new(1600.0, 100.0, 800.0, 600.0);
        let both = Part::new(1500.0, 50.0, 200.0, 100.0);
        let shared = Part::new(1600.0, 100.0, 100.0, 50.0);
        assert_eq!(both.shared(&beside), Some(shared));
        let all = Part::whole(SCREEN).with(&beside);
        assert_eq!(all, Part::new(0.0, 0.0, 2400.0, 900.0));
    }

    #[test]
    fn a_corner_can_go_past_the_other() {
        let part = Part::new(100.0, 100.0, 100.0, 100.0);
        let [corner, top, .., left] = Handle::ALL;
        let to = (250.0, 260.0);
        let past = Part::new(200.0, 200.0, 50.0, 60.0);
        assert_eq!(part.resized(corner, to), past);
        assert_eq!(
            part.resized(top, (7.0, 50.0)),
            Part::new(100.0, 50.0, 100.0, 150.0)
        );
        assert_eq!(
            part.resized(left, (50.0, 7.0)),
            Part::new(50.0, 100.0, 150.0, 100.0)
        );
        assert_eq!(part.at(top), (150.0, 100.0));
    }

    #[test]
    fn the_pixels_are_the_ones_of_the_picture() {
        let part = Part::new(10.0, 20.0, 30.0, 40.0);
        assert_eq!(part.pixels(1.0, (1600, 900)), ((10, 20), (30, 40)));
        assert_eq!(part.pixels(1.25, (2000, 1125)), ((13, 25), (37, 50)));
        let whole = Part::whole(SCREEN);
        assert_eq!(whole.pixels(1.25, (2000, 1125)), ((0, 0), (2000, 1125)));
        // The logical size of a screen is rounded.
        assert_eq!(whole.pixels(1.25, (1999, 1124)), ((0, 0), (1999, 1124)));
        let edge = Part::new(1600.0, 900.0, 0.0, 0.0);
        assert_eq!(edge.pixels(1.0, (1600, 900)), ((1599, 899), (1, 1)));
    }

    #[test]
    fn the_tools_are_where_they_are_seen() {
        let size = (800.0, 46.0);
        let part = Part::new(500.0, 200.0, 400.0, 300.0);
        assert_eq!(part.tools(size, SCREEN), (300.0, 512.0), "under it");
        let low = Part::new(0.0, 500.0, 400.0, 380.0);
        assert_eq!(low.tools(size, SCREEN), (12.0, 410.0), "over its label");
        let all = Part::whole(SCREEN);
        assert_eq!(all.tools(size, SCREEN), (400.0, 838.0), "inside");
        assert_eq!(part.label(), (500.0, 168.0));
        assert_eq!(all.label(), (0.0, 10.0));
    }

    #[test]
    fn a_click_is_not_a_mark() {
        let mut marks = Marks::default();
        for tool in Tool::ALL {
            let mut mark = Mark::new(tool, Ink::Red, (10.0, 10.0));
            mark.drag((11.0, 10.0));
            marks.0.push(mark);
        }
        marks.tidy();
        let left: Vec<Tool> = marks.0.iter().map(|mark| mark.tool).collect();
        assert_eq!(left, [Tool::Number]);
    }

    #[test]
    fn only_a_pencil_remembers_the_way() {
        let drag = |tool| {
            let mut mark = Mark::new(tool, Ink::Red, (0.0, 0.0));
            for at in [1.0, 2.0, 2.0, 30.0] {
                mark.drag((at, at));
            }
            mark.points.len()
        };
        assert_eq!((drag(Tool::Pencil), drag(Tool::Arrow)), (4, 2));
    }

    #[test]
    fn the_numbers_follow_each_other() {
        let mark = |tool| Mark::new(tool, Ink::Yellow, (5.0, 5.0));
        let mut marks = Marks(vec![
            mark(Tool::Number),
            mark(Tool::Arrow),
            mark(Tool::Number),
        ]);
        assert_eq!((marks.number(0), marks.number(2)), (1, 2));
        marks.0.remove(0);
        assert_eq!(marks.number(1), 1);
    }

    #[test]
    fn the_marks_are_drawn_over_the_part() {
        let part = Part::new(10.0, 20.0, 100.0, 50.0);
        let mut text = Mark::new(Tool::Text, Ink::Red, (12.0, 30.0));
        text.text = "a < \"b\" & c\u{7}".to_string();
        let mut blur = Mark::new(Tool::Blur, Ink::Red, (12.0, 30.0));
        blur.drag((40.0, 45.0));
        let hidden = Marks(vec![blur.clone()]);
        assert_eq!(hidden.svg(part, (200, 100), "Geist"), None);
        assert_eq!(
            hidden.blurred().collect::<Vec<_>>(),
            [Part::new(12.0, 30.0, 28.0, 15.0)]
        );
        let marks = Marks(vec![
            blur,
            text,
            Mark::new(Tool::Number, Ink::White, (5.0, 5.0)),
        ]);
        let svg = marks.svg(part, (200, 100), "Geist").unwrap_or_default();
        assert!(svg.contains(r#"width="200" height="100" viewBox="10 20 100 50""#));
        assert!(svg.contains("a &lt; &quot;b&quot; &amp; c</text>"), "{svg}");
        assert!(svg.contains(r##"fill="#1b1c22">1</text>"##), "{svg}");
    }

    #[test]
    fn the_waits_go_around() {
        assert_eq!([0, 3, 5, 10, 7].map(next_wait), [3, 5, 10, 0, 0]);
    }

    #[test]
    fn the_settings_are_read_back() {
        for end in End::ALL {
            assert_eq!(End::parse(end.key()), Some(end));
        }
        assert!(End::Both.copies() && End::Both.saves());
        assert!(!End::Copy.saves() && !End::Save.copies());
    }
}
