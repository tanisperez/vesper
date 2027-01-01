//! The sizes of the bar, in logical pixels, from `docs/design-system.md`.

pub use telaio_ui::metrics::*;
use vesper_core::bar::{Position, Sizes};

/// The space at both ends of the bar.
pub const BAR_PADDING: f32 = 6.0;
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
pub const DOT_BOTTOM: f32 = 2.0;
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
/// The parts on the right, in a bar of the usual height.
pub const STATUS_ICON: f32 = 18.0;
pub const STATUS_TEXT: f32 = 12.0;
pub const BATTERY_WIDTH: f32 = 76.0;
/// The lines that gpui counts for each step of a wheel, and what a touchpad moves for the same.
pub const WHEEL_LINES: f32 = 3.0;
pub const WHEEL_STEP: f32 = 20.0;
/// The button of the parts that only have an icon.
pub const STATUS_BUTTON: f32 = 34.0;
/// Fixed, so nothing moves when the hour changes. The longest date of the four languages fits.
pub const CLOCK_WIDTH: f32 = 140.0;
/// What separates the applications from the rest in a floating bar.
pub const FLOATING_GAP: f32 = 24.0;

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
/// The field for the password of a network.
pub const PASSWORD_FIELD: f32 = 34.0;
/// The bell, and the mark of what was not seen yet.
pub const BELL: f32 = 36.0;
pub const BELL_ICON: f32 = 17.0;
pub const BELL_MARK: f32 = 8.0;
pub const BELL_MARK_INSET: f32 = 6.0;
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
/// The button of a desktop, and the space at both sides of all of them.
pub const DESKTOP: f32 = 24.0;
pub const DESKTOPS_PADDING: f32 = 4.0;
/// On each side of its name, when it shows it.
pub const DESKTOP_PADDING: f32 = 8.0;
pub const DESKTOP_MAX: f32 = 140.0;
/// The button of the start menu and the line after it.
pub const START_BUTTON: f32 = 40.0;
pub const START_STAR: f32 = 18.0;
pub const START_LINE_SPACE: f32 = 13.0;
pub const START_LINE_HEIGHT: f32 = 20.0;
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

/// The width and the height of the button of an application.
pub fn app_button(sizes: Sizes) -> (f32, f32) {
    (
        f32::from(sizes.icon()) + 12.0,
        f32::from(sizes.height()) - 4.0,
    )
}

/// The middle of an icon of the bar that did not grow, from the top of its button.
pub fn icon_middle(sizes: Sizes) -> f32 {
    (app_button(sizes).1 - APP_ICON_LIFT) / 2.0
}

/// How much an icon of that size sticks out of the bar. At the top its marks go under it, when it has them.
pub fn icon_out(sizes: Sizes, icon: f32, position: Position, marks: bool) -> f32 {
    let (usual, height) = (f32::from(sizes.icon()), f32::from(sizes.height()));
    let space = (height - app_button(sizes).1) / 2.0;
    let more = (icon - usual).max(0.0);
    let out = match position {
        Position::Top if marks => more - DOT_BOTTOM - space,
        Position::Top => more - (height - space - icon_middle(sizes) - usual / 2.0),
        Position::Bottom => more - (space + icon_middle(sizes) - usual / 2.0),
    };
    out.max(0.0)
}

/// What the window of the bar has out of the bar for the icons that grow up to that size.
pub fn icon_room(sizes: Sizes, icon: f32, position: Position) -> f32 {
    match icon > f32::from(sizes.icon()) {
        true => (icon_out(sizes, icon, position, true) + ICON_SHADOW).ceil(),
        false => 0.0,
    }
}

/// The marks that fit under an icon.
pub fn dots(sizes: Sizes) -> usize {
    let others = app_button(sizes).0 - DOT_ACTIVE;
    (1 + (others / (DOT_GAP + DOT)) as usize).min(DOTS_MAX)
}

/// The side of an application while it moves, and the one of its icon.
pub fn moved(sizes: Sizes) -> (f32, f32) {
    let icon = f32::from(sizes.icon());
    (icon + 16.0, icon + 4.0)
}

/// The height of the other buttons of the bar.
pub fn status_height(sizes: Sizes) -> f32 {
    f32::from(sizes.height()) - 8.0
}

/// A length of those buttons, which grow with the bar.
pub fn grown(sizes: Sizes, length: f32) -> f32 {
    (length * sizes.growth()).round()
}

/// How wide a floating bar has to be to show everything. `status` is the width of what is between the
/// applications and the clock.
pub fn floating_width(sizes: Sizes, apps: usize, status: f32) -> f32 {
    let apps = apps as f32 * (app_button(sizes).0 + BAR_GAP);
    let start = grown(sizes, START_BUTTON) + START_LINE_SPACE + 2.0 * BAR_GAP;
    let clock = grown(sizes, CLOCK_WIDTH);
    2.0 * (BAR_PADDING + BAR_BORDER) + start + apps + FLOATING_GAP + BAR_GAP + status + clock
}

/// The width of the desktops, with the line after them. Each one has the width of its button.
pub fn desktops_width(buttons: &[f32]) -> f32 {
    match buttons.len() {
        0 => 0.0,
        count => {
            let buttons = buttons.iter().sum::<f32>() + (count - 1) as f32 * BAR_GAP;
            buttons + 2.0 * DESKTOPS_PADDING + START_LINE_SPACE + 2.0 * BAR_GAP
        }
    }
}

/// The width of what is between the applications and the clock.
pub fn status_width(sizes: Sizes, icons: usize, battery: bool) -> f32 {
    let battery = if battery {
        grown(sizes, BATTERY_WIDTH) + BAR_GAP
    } else {
        0.0
    };
    icons as f32 * (grown(sizes, STATUS_BUTTON) + BAR_GAP) + battery
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_marks_fit_under_an_icon() {
        assert_eq!(dots(Sizes::default()), DOTS_MAX);
        for icon in Sizes::ICONS {
            let sizes = Sizes::default().with_icon(icon);
            let others = (dots(sizes) - 1) as f32 * (DOT_GAP + DOT);
            assert!(DOT_ACTIVE + others <= app_button(sizes).0);
        }
    }

    #[test]
    fn only_the_icons_that_do_not_fit_stick_out() {
        let usual = Sizes::default();
        assert_eq!(icon_out(usual, 24.0, Position::Top, true), 0.0);
        assert_eq!(icon_out(usual, 48.0, Position::Top, true), 20.0);
        assert_eq!(icon_out(usual, 48.0, Position::Top, false), 12.0);
        assert_eq!(icon_out(usual, 48.0, Position::Bottom, true), 16.0);
        assert_eq!(icon_room(usual, 48.0, Position::Bottom), 26.0);
        assert_eq!(icon_room(usual.with_icon(56), 48.0, Position::Top), 0.0);
        let high = usual.with_height(72);
        assert_eq!(icon_out(high, 40.0, Position::Bottom, false), 0.0);
    }

    #[test]
    fn a_panel_stays_inside_the_bar() {
        assert_eq!(panel_left(1600.0, 800.0, 300.0, 8.0), 650.0);
        assert_eq!(panel_left(1600.0, 1524.0, 300.0, 8.0), 1292.0);
        assert_eq!(panel_left(1600.0, 20.0, 300.0, 8.0), 8.0);
        assert_eq!(panel_left(200.0, 100.0, 300.0, 0.0), 0.0);
    }

    #[test]
    fn the_desktops_only_take_room_when_they_are_there() {
        assert_eq!(desktops_width(&[]), 0.0);
        assert_eq!(
            desktops_width(&[DESKTOP; 3]),
            3.0 * 24.0 + 2.0 * 2.0 + 8.0 + 13.0 + 4.0
        );
    }

    #[test]
    fn a_floating_bar_grows_with_what_it_shows() {
        let usual = Sizes::default();
        let width = |sizes, apps, icons, battery| {
            floating_width(sizes, apps, status_width(sizes, icons, battery))
        };
        assert_eq!(width(usual, 0, 0, false), 237.0);
        assert_eq!(width(usual, 8, 2, true), 237.0 + 8.0 * 38.0 + 78.0 + 72.0);
        let big = usual.with_icon(50);
        assert_eq!(width(big, 1, 0, false), 237.0 + 20.0 + 70.0 + 64.0);
    }
}
