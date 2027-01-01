//! What the user does over the frozen screens: chooses a part of them and draws over it. In logical pixels, of all
//! the screens together.

use vesper_core::captures::{Handle, Ink, Mark, Marks, Part, Point, Take, Tool, Wishes};

/// How far from a handle it is still taken.
const REACH: f32 = 10.0;

/// What is being chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Region,
    Window,
    Screen,
    /// All the screens in one picture.
    All,
}

/// A window on the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub name: String,
    pub part: Part,
}

/// What comes after something that the user does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Stay,
    /// The user types the text of the mark in that place.
    Type(usize),
    /// The screens are frozen again after the wait.
    Wait,
    Finish,
}

#[derive(Debug, Clone, PartialEq)]
enum Drag {
    /// Another part, from a corner. The one before comes back when it was only a click.
    New(Point, Option<(Part, Marks)>),
    Move(Point, Part),
    Resize(Handle, Part),
    Mark,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Capture {
    screens: Vec<Part>,
    /// Each one is over the ones after it.
    windows: Vec<Shown>,
    pub mode: Mode,
    /// What was chosen, or is being dragged.
    part: Option<Part>,
    /// The part is chosen, and it can be drawn over.
    pub chosen: bool,
    pub tool: Option<Tool>,
    pub ink: Ink,
    pub marks: Marks,
    /// Whether the pointer of the mouse is in the picture.
    pub pointer: bool,
    /// The seconds to wait, once it is chosen.
    pub wait: u64,
    at_once: bool,
    drag: Option<Drag>,
    /// Where the mouse is.
    at: Option<Point>,
}

impl Capture {
    /// The first screen is the one in use.
    pub fn new(screens: Vec<Part>, windows: Vec<Shown>, take: Take, wishes: &Wishes) -> Self {
        let whole = screens.first().copied().filter(|_| take == Take::Screen);
        Self {
            screens,
            windows,
            mode: match take {
                Take::Screen => Mode::Screen,
                Take::Region => Mode::Region,
                Take::Window => Mode::Window,
            },
            part: whole,
            chosen: whole.is_some(),
            tool: None,
            ink: Ink::default(),
            marks: Marks::default(),
            pointer: wishes.pointer,
            wait: 0,
            at_once: wishes.at_once,
            drag: None,
            at: None,
        }
    }

    /// The same part, over the screens of after the wait. Nothing when the screens are not the same.
    pub fn again(mut self, screens: &[Part]) -> Option<(Self, Next)> {
        if self.screens != screens {
            return None;
        }
        self.wait = 0;
        let next = self.picked();
        Some((self, next))
    }

    pub fn modes(&self) -> impl Iterator<Item = Mode> + use<> {
        let several = self.screens.len() > 1;
        let modes = [Mode::Region, Mode::Window, Mode::Screen, Mode::All];
        modes
            .into_iter()
            .filter(move |mode| several || *mode != Mode::All)
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.part = None;
    }

    /// The same tool twice leaves it.
    pub fn take_tool(&mut self, tool: Tool) {
        self.marks.tidy();
        self.tool = (self.tool != Some(tool)).then_some(tool);
    }

    pub fn undo(&mut self) {
        self.marks.tidy();
        self.marks.0.pop();
    }

    pub fn write(&mut self, place: usize, text: String) {
        if let Some(mark) = self.marks.0.get_mut(place) {
            mark.text = text;
        }
    }

    /// The screen with the tools: the one of the mouse, or of the part once it is chosen.
    pub fn home(&self) -> usize {
        let of = |at: Point| self.screens.iter().position(|screen| screen.contains(at));
        let middle = |part: Part| (part.x + part.width / 2.0, part.y + part.height / 2.0);
        let part = self.part.filter(|_| self.mode != Mode::All);
        part.map(middle).or(self.at).and_then(of).unwrap_or(0)
    }

    fn all(&self) -> Option<Part> {
        let screens = self.screens.iter().copied();
        screens.reduce(|all, screen| all.with(&screen))
    }

    /// The part that is chosen, or the one that a click would choose, with the name of its window.
    pub fn seen(&self) -> Option<(Part, Option<&str>)> {
        if let Some(part) = self.part {
            return Some((part, None));
        }
        let at = self.at?;
        let screen = self.screens.iter().find(|screen| screen.contains(at))?;
        match self.mode {
            Mode::Region => None,
            Mode::Window => {
                let window = self
                    .windows
                    .iter()
                    .find(|window| window.part.contains(at))?;
                // What is out of the screen has no picture.
                let part = window.part.shared(screen)?;
                Some((part, Some(window.name.as_str())))
            }
            Mode::Screen => Some((*screen, None)),
            Mode::All => Some((self.all()?, None)),
        }
    }

    /// The lines that follow the mouse before a region.
    pub fn cross(&self) -> Option<Point> {
        let choosing = self.mode == Mode::Region && !self.chosen && self.drag.is_none();
        self.at.filter(|_| choosing)
    }

    /// Whether the user has the button down.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Whether the tools are there, which stay while something is drawn.
    pub fn has_tools(&self) -> bool {
        self.chosen && matches!(self.drag, None | Some(Drag::Mark))
    }

    /// Where the part can be resized. A whole screen has no place for it.
    pub fn handles(&self) -> Option<Part> {
        let free = self.chosen && matches!(self.drag, None | Some(Drag::Resize(..)));
        let part = self.part.filter(|_| free && self.mode != Mode::All)?;
        (!self.screens.contains(&part)).then_some(part)
    }

    fn handle(&self, at: Point) -> Option<Handle> {
        let part = self.handles()?;
        let near = |handle: &Handle| {
            let (x, y) = part.at(*handle);
            (x - at.0).abs() <= REACH && (y - at.1).abs() <= REACH
        };
        Handle::ALL.into_iter().find(near)
    }

    /// It is chosen now.
    fn picked(&mut self) -> Next {
        self.chosen = true;
        match self.wait {
            0 if self.at_once && self.mode == Mode::Region => Next::Finish,
            0 => Next::Stay,
            _ => Next::Wait,
        }
    }

    /// The button goes down, `twice` the second time in the same place.
    pub fn press(&mut self, at: Point, twice: bool) -> Next {
        self.at = Some(at);
        self.marks.tidy();
        if !self.chosen {
            if self.mode == Mode::Region {
                self.drag = Some(Drag::New(at, None));
                return Next::Stay;
            }
            let Some((part, _)) = self.seen() else {
                return Next::Stay;
            };
            self.part = Some(part);
            return self.picked();
        }
        if let Some((handle, part)) = self.handle(at).zip(self.part) {
            self.drag = Some(Drag::Resize(handle, part));
            return Next::Stay;
        }
        let Some(part) = self.part.filter(|part| part.contains(at)) else {
            let before = self.part.map(|part| (part, self.marks.clone()));
            self.drag = Some(Drag::New(at, before));
            return Next::Stay;
        };
        let Some(tool) = self.tool else {
            if twice {
                return Next::Finish;
            }
            if self.handles().is_some() {
                self.drag = Some(Drag::Move(at, part));
            }
            return Next::Stay;
        };
        self.marks.0.push(Mark::new(tool, self.ink, at));
        match tool {
            Tool::Text => return Next::Type(self.marks.0.len() - 1),
            Tool::Number => {}
            _ => self.drag = Some(Drag::Mark),
        }
        Next::Stay
    }

    /// The screen where a drag started, which it does not leave.
    fn screen(&self, at: Point) -> Part {
        let screen = self.screens.iter().find(|screen| screen.contains(at));
        screen.or(self.screens.first()).copied().unwrap_or_default()
    }

    /// The mouse is in another place.
    pub fn move_to(&mut self, at: Point) {
        self.at = Some(at);
        let inside = |screen: Part| {
            let x = at.0.clamp(screen.x, screen.right());
            (x, at.1.clamp(screen.y, screen.bottom()))
        };
        match self.drag.clone() {
            None => {}
            Some(Drag::New(from, _)) => {
                let part = Part::between(from, inside(self.screen(from)));
                if part.is_enough() && self.chosen {
                    self.chosen = false;
                    self.mode = Mode::Region;
                    self.tool = None;
                    self.marks = Marks::default();
                }
                if !self.chosen {
                    self.part = Some(part);
                }
            }
            Some(Drag::Move(from, part)) => {
                let screen = self.screen((part.x + part.width / 2.0, part.y + part.height / 2.0));
                let here = part.shifted(-screen.x, -screen.y);
                let size = (screen.width, screen.height);
                let moved = here.moved((at.0 - from.0, at.1 - from.1), size);
                self.part = Some(moved.shifted(screen.x, screen.y));
            }
            Some(Drag::Resize(handle, part)) => {
                let screen = self.screen((part.x + part.width / 2.0, part.y + part.height / 2.0));
                let resized = part.resized(handle, inside(screen));
                if resized.is_enough() {
                    self.part = Some(resized);
                }
            }
            Some(Drag::Mark) => {
                if let Some(mark) = self.marks.0.last_mut() {
                    mark.drag(at);
                }
            }
        }
    }

    /// The button goes up.
    pub fn release(&mut self) -> Next {
        match self.drag.take() {
            Some(Drag::New(_, before)) => {
                if self.chosen {
                    // It was only a click.
                    return Next::Stay;
                }
                if self.part.is_some_and(|part| part.is_enough()) {
                    return self.picked();
                }
                self.chosen = before.is_some();
                let (part, marks) = before.unzip();
                self.part = part;
                self.marks = marks.unwrap_or_default();
                Next::Stay
            }
            Some(Drag::Mark) => {
                self.marks.tidy();
                Next::Stay
            }
            _ => Next::Stay,
        }
    }

    /// Enter: what a click would choose, or the end.
    pub fn enter(&mut self) -> Next {
        self.marks.tidy();
        if self.chosen {
            return Next::Finish;
        }
        match (self.is_dragging(), self.seen()) {
            (false, Some((part, _))) => {
                self.part = Some(part);
                self.picked()
            }
            _ => Next::Stay,
        }
    }

    /// The part to take.
    pub fn part(&self) -> Option<Part> {
        self.part.filter(|_| self.chosen)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn screens() -> Vec<Part> {
        vec![
            Part::new(0.0, 0.0, 1600.0, 900.0),
            Part::new(1600.0, 0.0, 800.0, 600.0),
        ]
    }

    fn shown(name: &str, part: Part) -> Shown {
        let name = name.to_string();
        Shown { name, part }
    }

    fn start(take: Take) -> Capture {
        let windows = vec![
            shown("ted", Part::new(100.0, 100.0, 300.0, 200.0)),
            shown("tterm", Part::new(0.0, 0.0, 800.0, 600.0)),
            shown("wide", Part::new(1500.0, 50.0, 300.0, 300.0)),
        ];
        Capture::new(screens(), windows, take, &Wishes::default())
    }

    fn drag(capture: &mut Capture, from: Point, to: Point) -> Next {
        assert_eq!(capture.press(from, false), Next::Stay);
        capture.move_to(to);
        capture.release()
    }

    #[test]
    fn a_region_is_dragged() {
        let mut capture = start(Take::Region);
        capture.move_to((50.0, 60.0));
        assert_eq!(capture.cross(), Some((50.0, 60.0)));
        assert_eq!(drag(&mut capture, (50.0, 60.0), (52.0, 61.0)), Next::Stay);
        assert!(!capture.chosen && capture.seen().is_none(), "only a click");
        // It does not go to the other screen.
        drag(&mut capture, (1500.0, 100.0), (1700.0, 300.0));
        let part = Part::new(1500.0, 100.0, 100.0, 200.0);
        assert_eq!(capture.part(), Some(part));
        assert_eq!((capture.home(), capture.cross()), (0, None));
    }

    #[test]
    fn a_click_out_of_it_loses_nothing() {
        let mut capture = start(Take::Region);
        drag(&mut capture, (50.0, 60.0), (250.0, 260.0));
        capture.take_tool(Tool::Number);
        capture.press((100.0, 100.0), false);
        capture.release();
        let before = capture.clone();
        drag(&mut capture, (600.0, 600.0), (602.0, 600.0));
        assert_eq!(
            (capture.part(), &capture.marks),
            (before.part(), &before.marks)
        );
        drag(&mut capture, (600.0, 600.0), (700.0, 700.0));
        let part = Part::new(600.0, 600.0, 100.0, 100.0);
        assert_eq!(capture.part(), Some(part));
        assert!(capture.marks.0.is_empty() && capture.tool.is_none());
    }

    #[test]
    fn the_window_over_the_others_is_chosen() {
        let mut capture = start(Take::Window);
        let name = |capture: &Capture| capture.seen().and_then(|seen| seen.1).map(str::to_string);
        capture.move_to((150.0, 150.0));
        assert_eq!(name(&capture).as_deref(), Some("ted"));
        capture.move_to((50.0, 50.0));
        assert_eq!(name(&capture).as_deref(), Some("tterm"));
        capture.move_to((1000.0, 800.0));
        assert_eq!(capture.press((1000.0, 800.0), false), Next::Stay);
        assert!(!capture.chosen, "there is nothing there");
        capture.press((1650.0, 60.0), false);
        let part = Part::new(1600.0, 50.0, 200.0, 300.0);
        assert_eq!(capture.part(), Some(part), "what is on that screen");
        assert_eq!(capture.home(), 1);
    }

    #[test]
    fn the_whole_screens() {
        let capture = start(Take::Screen);
        assert_eq!(capture.part(), Some(screens()[0]));
        let mut capture = start(Take::Region);
        capture.set_mode(Mode::Screen);
        capture.press((1700.0, 10.0), false);
        assert_eq!(capture.part(), Some(screens()[1]));
        assert_eq!(capture.handles(), None);
        let mut capture = start(Take::Region);
        capture.set_mode(Mode::All);
        capture.press((1700.0, 10.0), false);
        assert_eq!(capture.part(), Some(Part::new(0.0, 0.0, 2400.0, 900.0)));
        assert_eq!((capture.home(), capture.handles()), (1, None));
        let one = Capture::new(
            screens()[..1].to_vec(),
            vec![],
            Take::Region,
            &Wishes::default(),
        );
        assert_eq!(one.modes().count(), 3);
    }

    #[test]
    fn it_moves_and_changes_of_size() {
        let mut capture = start(Take::Region);
        drag(&mut capture, (100.0, 100.0), (300.0, 200.0));
        drag(&mut capture, (200.0, 150.0), (210.0, 5000.0));
        assert_eq!(capture.part(), Some(Part::new(110.0, 800.0, 200.0, 100.0)));
        drag(&mut capture, (113.0, 797.0), (50.0, 700.0));
        assert_eq!(capture.part(), Some(Part::new(50.0, 700.0, 260.0, 200.0)));
    }

    #[test]
    fn two_clicks_or_enter_end_it() {
        let mut capture = start(Take::Region);
        assert_eq!(capture.enter(), Next::Stay);
        drag(&mut capture, (100.0, 100.0), (300.0, 200.0));
        assert_eq!(capture.press((200.0, 150.0), true), Next::Finish);
        capture.take_tool(Tool::Text);
        assert_eq!(capture.press((200.0, 150.0), true), Next::Type(0));
        capture.write(0, "one".to_string());
        assert_eq!(capture.press((200.0, 180.0), false), Next::Type(1));
        assert_eq!(capture.enter(), Next::Finish);
        assert_eq!(capture.marks.0.len(), 1, "the empty one is gone");
        capture.undo();
        assert!(capture.marks.0.is_empty());
    }

    #[test]
    fn it_can_end_by_itself() {
        let wishes = Wishes {
            at_once: true,
            ..Wishes::default()
        };
        let mut capture = Capture::new(screens(), Vec::new(), Take::Region, &wishes);
        assert_eq!(drag(&mut capture, (1.0, 1.0), (90.0, 90.0)), Next::Finish);
    }

    #[test]
    fn a_wait_keeps_the_part() {
        let mut capture = start(Take::Region);
        capture.wait = 3;
        assert_eq!(drag(&mut capture, (1.0, 1.0), (90.0, 90.0)), Next::Wait);
        let part = capture.part();
        assert_eq!(capture.clone().again(&screens()[..1]), None);
        let again = capture.again(&screens());
        let again = again.map(|(capture, next)| (capture.part(), capture.wait, next));
        assert_eq!(again, Some((part, 0, Next::Stay)));
    }
}
