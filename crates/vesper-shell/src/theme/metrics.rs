//! The sizes of the bar, in logical pixels, from `docs/design-system.md`.

pub use telaio_ui::metrics::*;

/// The space at both ends of the bar.
pub const BAR_PADDING: f32 = 6.0;
/// The space between the parts of the bar.
pub const BAR_GAP: f32 = 2.0;
/// The border of the bar.
pub const BAR_BORDER: f32 = 1.0;
/// The button of an application.
pub const APP_BUTTON_WIDTH: f32 = 36.0;
pub const APP_BUTTON_HEIGHT: f32 = 40.0;
pub const APP_ICON: f32 = 24.0;
/// The mark of each window under the icon, the one of the active application longer.
pub const DOT: f32 = 4.0;
pub const DOT_ACTIVE: f32 = 14.0;
pub const DOT_GAP: f32 = 3.0;
pub const DOT_BOTTOM: f32 = 2.0;
/// The ones that fit under an icon. More windows show no more marks.
pub const DOTS_MAX: usize = 4;
/// How much higher than the center the icon is, to leave room for them.
pub const APP_ICON_LIFT: f32 = 4.0;
/// The parts on the right.
pub const STATUS_HEIGHT: f32 = 36.0;
pub const STATUS_ICON: f32 = 18.0;
pub const STATUS_TEXT: f32 = 12.0;
pub const BATTERY_WIDTH: f32 = 76.0;
/// Fixed, so nothing moves when the hour changes. The longest date of the four languages fits.
pub const CLOCK_WIDTH: f32 = 140.0;
/// What separates the applications from the rest in a floating bar.
pub const FLOATING_GAP: f32 = 24.0;

/// How wide a floating bar has to be to show everything.
pub fn floating_width(apps: usize, battery: bool) -> f32 {
    let apps = apps as f32 * (APP_BUTTON_WIDTH + BAR_GAP);
    let battery = if battery {
        BATTERY_WIDTH + BAR_GAP
    } else {
        0.0
    };
    2.0 * (BAR_PADDING + BAR_BORDER) + apps + FLOATING_GAP + BAR_GAP + battery + CLOCK_WIDTH
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_marks_fit_under_an_icon() {
        let others = (DOTS_MAX - 1) as f32 * (DOT_GAP + DOT);
        assert!(DOT_ACTIVE + others <= APP_BUTTON_WIDTH);
    }

    #[test]
    fn a_floating_bar_grows_with_what_it_shows() {
        assert_eq!(floating_width(0, false), 180.0);
        assert_eq!(floating_width(8, true), 180.0 + 8.0 * 38.0 + 78.0);
    }
}
