//! Vesper's look, on top of telaio.

pub mod metrics;

use gpui_kit::App;
use telaio_ui::ThemeFamily;

use crate::state::settings::Settings;

/// Loads the theme family. Call once, before opening any window.
pub fn install(cx: &mut App, settings: &Settings) {
    telaio_ui::install(cx, &family(settings));
}

/// Changes the colors of the open windows. The mode has to be applied after it.
pub fn change(cx: &mut App, settings: &Settings) {
    telaio_ui::theme::apply(cx, &family(settings));
}

fn family(settings: &Settings) -> ThemeFamily {
    ThemeFamily::new("Vesper").color_theme(settings.color_theme)
}
