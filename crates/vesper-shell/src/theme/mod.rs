//! Vesper's look, on top of telaio.

pub mod metrics;

use gpui_kit::App;

use crate::state::settings::Settings;

/// Loads the theme family. Call once, before opening any window.
pub fn install(cx: &mut App, settings: &Settings) {
    let family = telaio_ui::ThemeFamily::new("Vesper").color_theme(settings.color_theme);
    telaio_ui::install(cx, &family);
}
