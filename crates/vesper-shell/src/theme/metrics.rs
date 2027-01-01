//! The sizes of the bar, in logical pixels, from `docs/design-system.md`.

pub use telaio_ui::metrics::*;
use vesper_core::bar::{Position, Shape, Sizes};

/// The space between the parts of the bar.
pub const BAR_GAP: f32 = 2.0;
/// The border of the bar.
pub const BAR_BORDER: f32 = 1.0;
/// The icon of an application out of the bar, which has its own size.
pub const APP_ICON: f32 = 24.0;
/// The mark of each window under the icon, the one of the active application longer.
pub const DOT: f32 = 4.0;
pub const DOT_ACTIVE: f32 = 14.0;
pub const DOT_GAP: f32 = 3.0;
/// More windows show no more marks.
pub const DOTS_MAX: usize = 4;
/// How much higher than the center the icon is, to leave room for them.
pub const APP_ICON_LIFT: f32 = 4.0;
/// The space for the shadow of an icon that grew.
pub const ICON_SHADOW: f32 = 10.0;
/// What throws it: a line under the icon, as a part of its width.
pub const ICON_SHADOW_PART: f32 = 0.6;
pub const ICON_SHADOW_LINE: f32 = 4.0;
/// What takes the pointer between two that grew.
pub const ICON_GAP: f32 = 6.0;
/// What a floating bar has after its applications for the ones that grow.
pub const GROWTH_GAP: f32 = 24.0;
/// The shadow of a floating bar, at its sides and over it.
pub const DOCK_SHADOW: f32 = 24.0;
/// On each side of the desktops.
pub const PAGER_PADDING: f32 = 5.0;
/// On each side of the clock.
pub const CLOCK_PADDING: f32 = 10.0;
/// Between the date and the time, side by side or one over the other.
pub const CLOCK_GAP: f32 = 8.0;
pub const CLOCK_LINE_GAP: f32 = 1.0;
/// A bar with less height than this has the clock in one line.
pub const CLOCK_LINES: f32 = 50.0;
/// How much the mark of the bell goes out of its icon, over it and at its right.
pub const BELL_MARK_OUT: (f32, f32) = (2.5, 1.5);
/// The parts on the right, in a bar of the usual height.
pub const STATUS_ICON: f32 = 18.0;
pub const STATUS_TEXT: f32 = 12.0;
/// The lines that gpui counts for each step of a wheel, and what a touchpad moves for the same.
pub const WHEEL_LINES: f32 = 3.0;
pub const WHEEL_STEP: f32 = 20.0;

/// The windows to choose from.
pub const CHOICE_PADDING: f32 = 10.0;
pub const CHOICE_TITLE: f32 = 22.0;
pub const CHOICE_ICON: f32 = 20.0;
pub const CHOICE_GAP: f32 = 6.0;
pub const CHOICE_CROSS: f32 = 16.0;
/// Around all of them, and the line with the keys under them.
pub const CHOICES_PADDING: f32 = 14.0;
pub const CHOICES_KEYS: f32 = 36.0;
pub const CHOICES_MARGIN: f32 = 64.0;
pub const CHOICES_HIGHEST: f32 = 200.0;
/// The ones that may fill the other half of the screen.
pub const REST_HIGHEST: f32 = 250.0;
pub const REST_GAP: f32 = 20.0;
pub const REST_TITLE: f32 = 14.0;
pub const KEY: f32 = 18.0;
pub const KEY_TEXT: f32 = 11.0;
pub const KEYS_TEXT: f32 = 12.0;

/// The lock and the login. The heights are parts of the screen.
pub const GATE_TIME_TOP: f32 = 0.1185;
pub const GATE_MIDDLE: f32 = 0.41;
pub const GATE_DATE: f32 = 24.0;
pub const GATE_TIME: f32 = 152.0;
pub const GATE_TIME_LINE: f32 = 160.0;
pub const GATE_FACE: f32 = 104.0;
pub const GATE_OTHER_FACE: f32 = 72.0;
/// The letter of a user, from the size of its circle.
pub const GATE_INITIAL: f32 = 0.4;
pub const GATE_NAME: f32 = 20.0;
pub const GATE_FIELD: f32 = 320.0;
pub const GATE_FIELD_HEIGHT: f32 = 42.0;
pub const GATE_BUTTON: f32 = 32.0;
pub const GATE_CHECKING: f32 = 0.6;
pub const GATE_SAID: f32 = 480.0;
pub const GATE_NOTICES: f32 = 380.0;
pub const GATE_NOTICE: f32 = 52.0;
pub const GATE_CLUSTER: f32 = 44.0;
pub const GATE_SESSIONS: f32 = 260.0;
pub const GATE_SESSION: f32 = 46.0;
pub const GATE_EDGE: f32 = 24.0;
pub const GATE_BOTTOM: f32 = 32.0;

/// The level of the volume or the light, over the other windows.
pub const LEVEL: (f32, f32) = (280.0, 48.0);
pub const LEVEL_GAP: f32 = 12.0;
pub const LEVEL_TRACK: f32 = 6.0;
pub const LEVEL_NUMBER: f32 = 44.0;
/// The window of the settings, with the 20 px of its shadow on each side, and its parts.
pub const SETTINGS_WINDOW: (f32, f32) = (1000.0, 740.0);
pub const SETTINGS_WINDOW_MIN: (f32, f32) = (760.0, 480.0);
pub const SETTINGS_TITLE_BAR: f32 = 40.0;
pub const SETTINGS_ICON: f32 = 18.0;
pub const SETTINGS_PAGES: f32 = 216.0;
pub const SETTINGS_PAGE: f32 = 30.0;
pub const SETTINGS_ROW: f32 = 56.0;
/// The lists of the page of the energy.
pub const ENERGY_LIST: f32 = 190.0;
pub const ENERGY_PERCENT: f32 = 100.0;
/// The small screen of a shape of the bar.
pub const SETTINGS_SCREEN: f32 = 124.0;
/// An icon of the system in its list, and a sample of the desktops of the bar.
pub const PART_ROW: f32 = 43.0;
pub const PAGER_SAMPLE: f32 = 56.0;
/// The field for the password of a network.
pub const PASSWORD_FIELD: f32 = 34.0;
pub const BELL_MARK: f32 = 8.0;
/// The panel of the notices.
pub const NOTICES_PANEL: (f32, f32) = (372.0, 616.0);
pub const NOTICE_ICON: f32 = 28.0;
pub const NOTICE_TEXT: f32 = 12.5;
pub const NOTICE_LINES: usize = 3;
pub const NOTICE_LINK: f32 = 28.0;
/// A notice on the screen.
pub const TOAST_WIDTH: f32 = 372.0;
pub const TOAST_ICON: f32 = 36.0;
pub const TOAST_BUTTONS: usize = 3;
/// The most that a picture in it takes.
pub const TOAST_PICTURE: (f32, f32) = (342.0, 190.0);

/// The tools of a picture of the screen: what is drawn over it, and the height of both bars.
pub const CAPTURE_TOOLS: (f32, f32) = (800.0, 46.0);
/// What the button that only copies adds to them.
pub const CAPTURE_COPY: f32 = 148.0;
pub const CAPTURE_BUTTON: f32 = 34.0;
/// From the edge of the screen to what can be taken.
pub const CAPTURE_EDGE: f32 = 32.0;
pub const CAPTURE_LINE: f32 = 1.5;
pub const CAPTURE_HANDLE: f32 = 10.0;
/// What takes the pointer around a handle.
pub const CAPTURE_HANDLE_AREA: f32 = 20.0;
pub const CAPTURE_LABEL: f32 = 24.0;
pub const CAPTURE_INK: f32 = 16.0;
/// The height of their window until it knows what they need.
pub const TOAST_FIRST_HEIGHT: f32 = 140.0;
/// What shows over an application: its name, or its windows.
pub const HINT_TEXT: f32 = 12.5;
pub const HINT_PADDING: f32 = 10.0;
pub const HINT_HEIGHT: f32 = 28.0;
pub const HINT_WIDTH: f32 = 280.0;
pub const HINT_ROWS: usize = 10;
/// The picture of a window, and the space around it.
pub const PICTURE: (f32, f32) = (220.0, 131.0);
pub const PICTURE_PADDING: f32 = 8.0;
pub const PICTURE_TITLE: f32 = 16.0;
pub const PICTURE_GAP: f32 = 4.0;
/// The whole of it.
pub const PICTURE_CARD: (f32, f32) = (
    PICTURE.0 + 2.0 * PICTURE_PADDING,
    PICTURE.1 + PICTURE_TITLE + 3.0 * PICTURE_PADDING,
);
/// The number of a desktop in the settings.
pub const DESKTOP: f32 = 24.0;
/// On each side of its name, when it shows it.
pub const DESKTOP_PADDING: f32 = 8.0;
pub const DESKTOP_MAX: f32 = 140.0;
/// The start menu.
pub const START_PANEL: (f32, f32) = (620.0, 592.0);
pub const START_MAX_CONTENT: f32 = 450.0;
pub const START_PADDING: f32 = 18.0;
pub const START_FIELD: f32 = 40.0;
pub const START_FIELD_TEXT: f32 = 14.0;
pub const START_TITLE: f32 = 28.0;
pub const START_CELL: f32 = 88.0;
pub const START_ICON: f32 = 44.0;
pub const START_FILE: f32 = 48.0;
pub const START_BEST: f32 = 56.0;
pub const START_BEST_ICON: f32 = 36.0;
pub const START_LINE: f32 = 40.0;
pub const START_FOOTER: f32 = 50.0;
pub const START_HINTS: f32 = 34.0;

/// The launcher, and the part of the free height that is over it.
pub const LAUNCHER: (f32, f32) = (770.0, 500.0);
pub const LAUNCHER_TOP: f32 = 0.407;
pub const LAUNCHER_FIELD: f32 = 58.0;
pub const LAUNCHER_FIELD_TEXT: f32 = 16.0;
pub const LAUNCHER_FOOTER: f32 = 40.0;
/// What is left for the list, without the borders.
pub const LAUNCHER_LIST: f32 = LAUNCHER.1 - LAUNCHER_FIELD - LAUNCHER_FOOTER - 2.0 * PANEL_BORDER;
pub const LAUNCHER_TITLE: f32 = 30.0;
pub const LAUNCHER_LINE: f32 = 42.0;
pub const LAUNCHER_ICON: f32 = 28.0;
pub const LAUNCHER_SIGN: f32 = 19.0;
pub const LAUNCHER_SUM: f32 = 112.0;
pub const LAUNCHER_MENU: f32 = 320.0;
/// The list of what was copied, and at its side the selected thing.
pub const CLIPS_LIST: f32 = 432.0;
pub const CLIP_PICTURE: (f32, f32) = (304.0, 286.0);
pub const CLIP_COLOR: f32 = 22.0;
pub const CLIP_WHOLE_COLOR: f32 = 120.0;
pub const CLIP_DETAIL: f32 = 24.0;

/// What separates a panel from the bar, and from the end of a bar that reaches the edge.
pub const PANEL_GAP: f32 = 8.0;
/// The transparent space around a panel, for its shadow: at the sides and away from the bar.
pub const PANEL_SHADOW_SIDE: f32 = 32.0;
pub const PANEL_SHADOW_FAR: f32 = 44.0;
pub const PANEL_BORDER: f32 = 1.0;
pub const PANEL_HEADER: f32 = 44.0;
pub const PANEL_TEXT: f32 = 13.0;
/// The space around what is under the header.
pub const PANEL_PADDING: f32 = 8.0;
pub const PANEL_PADDING_BOTTOM: f32 = 10.0;
/// What a panel shows before it scrolls.
pub const PANEL_MAX_CONTENT: f32 = 560.0;
/// A line of a list, and one with a second line under its name.
pub const PANEL_ROW: f32 = 34.0;
pub const PANEL_ROW_TALL: f32 = 44.0;
pub const PANEL_ROW_GAP: f32 = 2.0;
pub const PANEL_ICON: f32 = 17.0;
pub const PANEL_DETAIL_TEXT: f32 = 11.5;
/// The icon of an application.
pub const PANEL_PICTURE: f32 = 20.0;
/// The picture of something silenced.
pub const MUTED_OPACITY: f32 = 0.45;
/// What a row says or shows at its end.
pub const PANEL_END_ICON: f32 = 14.0;
/// The waves that a signal does not reach.
pub const SIGNAL_REST_OPACITY: f32 = 0.28;
/// The panels of the Wi-Fi and the Bluetooth.
pub const LIST_PANEL: (f32, f32) = (320.0, 616.0);
/// The panel of the sound. The height is the most it may have, as in the others.
pub const SOUND_PANEL: (f32, f32) = (320.0, 616.0);
/// The name of a part of a panel.
pub const PANEL_SECTION_TEXT: f32 = 12.0;
/// A slider of a panel, with its icon and its number.
pub const PANEL_SLIDER_HEIGHT: f32 = 32.0;
pub const PANEL_SLIDER_NUMBER: f32 = 34.0;
/// The panel of the battery. The height is the most it may have.
pub const BATTERY_PANEL: (f32, f32) = (320.0, 560.0);
pub const CHARGE_HEIGHT: f32 = 6.0;
pub const CHARGE_TEXT: f32 = 26.0;
pub const CHARGE_TIME_LIFT: f32 = 7.0;
/// The menus of the bar.
pub const MENU_GAP: f32 = 6.0;
pub const MENU_PADDING: f32 = 4.0;
pub const MENU_ROW: f32 = 30.0;
pub const MENU_LINE: f32 = 9.0;
pub const MENU_TEXT: f32 = 12.5;
pub const MENU_HINT: f32 = 12.0;
pub const MENU_ICON: f32 = 14.0;
/// The menus of the desktop, which may open another one at their side, a little over them.
pub const DESK_MENU: f32 = 260.0;
pub const DESK_MENU_PADDING: f32 = 5.0;
pub const DESK_MENU_ROW: f32 = 28.0;
pub const DESK_MENU_LINE: f32 = 11.0;
pub const DESK_MENU_HINT: f32 = 11.5;
pub const DESK_MENU_EDGE: f32 = 8.0;
pub const DESK_MENU_OVER: f32 = 6.0;
/// The files of the desktop: a square is this much bigger than its icon.
pub const DESK_CELL_ROOM: f32 = 50.0;
pub const DESK_GAP: f32 = 6.0;
pub const DESK_EDGE: (f32, f32) = (12.0, 14.0);
pub const DESK_NAME: f32 = 12.5;
pub const DESK_FIELD: f32 = 24.0;
pub const DESK_PROPERTIES: f32 = 420.0;
pub const DESK_FACT: f32 = 110.0;
pub const APP_MENU: f32 = 256.0;
pub const BAR_MENU: f32 = 268.0;
pub const DESKTOP_MENU: f32 = 256.0;
pub const SEARCH_ICON: f32 = 15.0;
/// The page of the shortcuts.
pub const SHORTCUT_SEARCH: f32 = 32.0;
pub const SHORTCUT_ROW: f32 = 34.0;
pub const SHORTCUT_WAIT: f32 = 26.0;
pub const SHORTCUT_BUTTON: f32 = 28.0;
/// The title of a page of the settings, which may have a button.
pub const SETTINGS_HEADING: f32 = 30.0;
/// The sliders of the sizes of the bar, and their numbers.
pub const SIZE_SLIDER: f32 = 210.0;
pub const SIZE_NUMBER: f32 = 44.0;
pub const DIAL_NUMBER: f32 = 56.0;
/// A list and a field of a row of the settings.
pub const SETTINGS_LIST: f32 = 220.0;
/// The most that the small screens of its page take.
pub const SCREENS_TABLE: (f32, f32) = (680.0, 112.0);
pub const SETTINGS_FIELD: f32 = 32.0;
pub const SETTINGS_FACE: f32 = 40.0;
/// The longest text at the right of a row.
pub const ABOUT_VALUE: f32 = 420.0;
/// The search of the pages, and the title of each group.
pub const SETTINGS_SEARCH: f32 = 30.0;
pub const SETTINGS_GROUP_TEXT: f32 = 11.0;
/// The rows of the desktops in the settings.
pub const DESKTOP_ROW: f32 = 48.0;
pub const DESKTOP_NAME: (f32, f32) = (280.0, 30.0);
/// The applications to pin. The height is the most it may have.
pub const PICK_PANEL: (f32, f32) = (340.0, 466.0);
pub const PICK_LIST: f32 = 360.0;
pub const PICK_FIELD: f32 = 34.0;
pub const PICK_ICON: f32 = 26.0;
/// The panel of the calendar.
pub const CALENDAR_WIDTH: f32 = 300.0;
pub const CALENDAR_WEEKDAY_HEIGHT: f32 = 26.0;
pub const CALENDAR_DAY_HEIGHT: f32 = 34.0;
pub const CALENDAR_GAP: f32 = 2.0;

/// The height of the calendar panel with that many weeks.
pub fn calendar_height(weeks: usize) -> f32 {
    let weeks = weeks as f32 * (CALENDAR_GAP + CALENDAR_DAY_HEIGHT);
    2.0 * PANEL_BORDER + PANEL_HEADER + CALENDAR_WEEKDAY_HEIGHT + weeks + PANEL_PADDING_BOTTOM
}

/// Where the left side of a panel goes, in a bar of `bar` px: under the middle of its button, and never
/// closer than `inset` to the ends of the bar.
pub fn panel_left(bar: f32, button_center: f32, width: f32, inset: f32) -> f32 {
    let last = (bar - inset - width).max(inset);
    (button_center - width / 2.0).clamp(inset, last)
}

/// The sizes of the parts of a bar. They grow with it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    sizes: Sizes,
    pub shape: Shape,
    /// The space at both ends, and the corners of the bar.
    pub padding: f32,
    pub round: f32,
    /// The corners of its buttons.
    pub radius: f32,
    pub start: (f32, f32),
    pub star: f32,
    /// What separates its parts: how high it is, and the space at its sides.
    pub line: (f32, f32),
    /// The button of an application, and what is under the marks of its windows.
    pub app: (f32, f32),
    pub dot_bottom: f32,
    /// The button of an icon of the system.
    pub status: (f32, f32),
    pub icon: f32,
    pub battery: f32,
    pub text: f32,
    pub time: f32,
    pub date: f32,
    /// Whether the time is over the date.
    pub lines: bool,
    /// How many times bigger than in the usual bar the desktops are.
    pub pager: f32,
}

impl Look {
    pub fn new(sizes: Sizes, shape: Shape) -> Self {
        let (height, growth) = (f32::from(sizes.height()), sizes.growth(shape));
        // Nothing gets smaller than in a usual bar, or it could not be read.
        let text = growth.max(1.0);
        let icon = f32::from(sizes.icon());
        match shape {
            Shape::Full => Self {
                sizes,
                shape,
                padding: 6.0,
                round: 0.0,
                radius: RADIUS_MD,
                start: ((30.0 * text).round(), height - 10.0),
                star: (20.0 * text).round(),
                line: (20.0, 3.0),
                app: (icon + 12.0, height - 4.0),
                dot_bottom: 2.0,
                status: ((32.0 * text).round(), height - 10.0),
                icon: (17.0 * text).round(),
                battery: (66.0 * text).round(),
                text: (12.0 * text).round(),
                time: (13.0 * text).round(),
                date: (13.0 * text).round(),
                lines: false,
                pager: text,
            },
            Shape::Floating => {
                let part = growth.max(0.84);
                let lines = height >= CLOCK_LINES;
                Self {
                    sizes,
                    shape,
                    padding: 8.0,
                    round: 18.0,
                    radius: 12.0,
                    start: ((48.0 * part).round(), height - 14.0),
                    star: (30.0 * part).round(),
                    line: ((32.0 * growth).round(), 5.0),
                    app: (icon + 10.0, height - 6.0),
                    dot_bottom: 1.0,
                    status: ((38.0 * part).round(), height - 18.0),
                    icon: (19.0 * growth.max(0.9)).round(),
                    battery: (72.0 * growth.max(0.92)).round(),
                    text: (12.0 * text).round(),
                    time: (13.0 * text).round(),
                    date: if lines { 12.0 * text } else { 13.0 * text }.round(),
                    lines,
                    pager: (1.3 * growth).max(1.0),
                }
            }
        }
    }

    /// Between the bar and the edge of the screen, which is a part of its window.
    pub fn edge(&self) -> f32 {
        self.shape.margin()
    }

    /// What the window of the bar has at its sides, for the shadow.
    pub fn side(&self) -> f32 {
        match self.shape {
            Shape::Full => 0.0,
            Shape::Floating => DOCK_SHADOW,
        }
    }

    pub fn line_width(&self) -> f32 {
        1.0 + 2.0 * self.line.1
    }

    /// From an application to the next one.
    pub fn step(&self) -> f32 {
        self.app.0 + BAR_GAP
    }

    /// The middle of an icon of the bar that did not grow, from the top of its button.
    pub fn icon_middle(&self) -> f32 {
        (self.app.1 - APP_ICON_LIFT) / 2.0
    }

    /// How much an icon of that size sticks out of the bar. At the top its marks go under it, when it has them.
    pub fn icon_out(&self, icon: f32, position: Position, marks: bool) -> f32 {
        let (usual, height) = (f32::from(self.sizes.icon()), f32::from(self.sizes.height()));
        let space = (height - self.app.1) / 2.0;
        let more = (icon - usual).max(0.0);
        let out = match position {
            Position::Top if marks => more - self.dot_bottom - space,
            Position::Top => more - (height - space - self.icon_middle() - usual / 2.0),
            Position::Bottom => more - (space + self.icon_middle() - usual / 2.0),
        };
        out.max(0.0)
    }

    /// What the window of the bar has out of the bar, for its shadow and for the icons that grow up to that size.
    pub fn room(&self, icon: Option<f32>, position: Position) -> f32 {
        let icon = icon.filter(|icon| *icon > f32::from(self.sizes.icon()));
        let icon = icon.map_or(0.0, |icon| {
            (self.icon_out(icon, position, true) + ICON_SHADOW).ceil()
        });
        icon.max(self.side())
    }

    /// What is after the applications of a floating bar when their icons grow up to that size.
    pub fn growth_gap(&self, icon: Option<f32>) -> f32 {
        let more = icon.map_or(0.0, |icon| icon - f32::from(self.sizes.icon()));
        (1.2 * more).clamp(0.0, GROWTH_GAP).ceil()
    }

    /// The marks that fit under an icon.
    pub fn dots(&self) -> usize {
        let others = self.app.0 - DOT_ACTIVE;
        (1 + (others / (DOT_GAP + DOT)) as usize).min(DOTS_MAX)
    }

    /// How wide a bar with those parts side by side is.
    pub fn width(&self, parts: &[f32]) -> f32 {
        let gaps = parts.len().saturating_sub(1) as f32 * BAR_GAP;
        2.0 * self.padding + parts.iter().sum::<f32>() + gaps
    }
}

/// The side of an application while it moves, and the one of its icon.
pub fn moved(sizes: Sizes) -> (f32, f32) {
    let icon = f32::from(sizes.icon());
    (icon + 16.0, icon + 4.0)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn full() -> Look {
        Look::new(Sizes::default(), Shape::Full)
    }

    #[test]
    fn the_marks_fit_under_an_icon() {
        assert_eq!(full().dots(), DOTS_MAX);
        for icon in Sizes::ICONS {
            for shape in [Shape::Full, Shape::Floating] {
                let look = Look::new(Sizes::default().with_icon(icon), shape);
                let others = (look.dots() - 1) as f32 * (DOT_GAP + DOT);
                assert!(DOT_ACTIVE + others <= look.app.0);
            }
        }
    }

    #[test]
    fn only_the_icons_that_do_not_fit_stick_out() {
        let (usual, full) = (Sizes::default(), full());
        assert_eq!(full.icon_out(24.0, Position::Top, true), 0.0);
        assert_eq!(full.icon_out(48.0, Position::Top, true), 20.0);
        assert_eq!(full.icon_out(48.0, Position::Top, false), 12.0);
        assert_eq!(full.icon_out(48.0, Position::Bottom, true), 16.0);
        assert_eq!(full.room(Some(48.0), Position::Bottom), 26.0);
        assert_eq!(full.room(None, Position::Bottom), 0.0);
        let big = Look::new(usual.with_icon(56), Shape::Full);
        assert_eq!(big.room(Some(48.0), Position::Top), 0.0);
        let high = Look::new(usual.with_height(72), Shape::Full);
        assert_eq!(high.icon_out(40.0, Position::Bottom, false), 0.0);
    }

    #[test]
    fn everything_fits_in_any_bar() {
        for shape in [Shape::Full, Shape::Floating] {
            for height in Sizes::HEIGHTS {
                let look = Look::new(Sizes::usual(shape).with_height(height), shape);
                let height = f32::from(height);
                // Two desktops, one over the other.
                assert!(
                    2.0 * 14.0 * look.pager + BAR_GAP <= height - 2.0,
                    "{look:?}"
                );
                assert!(look.icon <= look.status.1, "{look:?}");
                assert!(look.star <= look.start.1 + 4.0, "{look:?}");
                // Each line of a text is a bit higher than its size.
                let clock = match look.lines {
                    true => 1.3 * (look.time + look.date) + CLOCK_LINE_GAP,
                    false => 1.3 * look.time,
                };
                assert!(clock <= height - 4.0, "{look:?}");
                assert!(look.app.1 <= height);
            }
        }
    }

    #[test]
    fn a_floating_bar_has_room_for_its_shadow() {
        let dock = Look::new(Sizes::usual(Shape::Floating), Shape::Floating);
        assert_eq!(dock.room(None, Position::Bottom), DOCK_SHADOW);
        assert_eq!((dock.edge(), dock.side()), (10.0, DOCK_SHADOW));
        assert_eq!(dock.growth_gap(None), 0.0);
        assert_eq!(dock.growth_gap(Some(48.0)), 8.0);
        assert_eq!(dock.growth_gap(Some(20.0)), 0.0);
    }

    #[test]
    fn a_bar_is_as_wide_as_its_parts() {
        assert_eq!(full().width(&[]), 12.0);
        assert_eq!(full().width(&[30.0, 7.0, 100.0]), 12.0 + 137.0 + 4.0);
    }

    #[test]
    fn a_panel_stays_inside_the_bar() {
        assert_eq!(panel_left(1600.0, 800.0, 300.0, 8.0), 650.0);
        assert_eq!(panel_left(1600.0, 1524.0, 300.0, 8.0), 1292.0);
        assert_eq!(panel_left(1600.0, 20.0, 300.0, 8.0), 8.0);
        assert_eq!(panel_left(200.0, 100.0, 300.0, 0.0), 0.0);
    }
}
