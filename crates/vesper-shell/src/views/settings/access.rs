//! The page of the accessibility: help with the screen, the keys and the pointer.

use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::LabeledRow;

use super::controls::switch;
use super::part;
use crate::state::settings::Settings;

/// What the search of the settings finds here.
pub const WORDS: [&str; 5] = [
    "access.zoom",
    "access.still",
    "access.sticky",
    "access.slow",
    "access.mouse",
];

/// A setting by the id of its texts.
fn row(id: &'static str, on: bool, set: fn(&mut Settings, bool), cx: &App) -> LabeledRow {
    let about = format!("{id}_about");
    LabeledRow::new(t!(id), switch(id, on, set, cx)).description(t!(&about))
}

pub fn page(settings: &Settings, cx: &App) -> Vec<AnyElement> {
    let access = settings.access;
    vec![
        part(
            t!("access.see"),
            [
                row("access.zoom", access.zoom, |to, on| to.access.zoom = on, cx),
                // It is the same switch as the one of its page.
                row(
                    "access.still",
                    !settings.motions.on,
                    |to, still| to.motions.on = !still,
                    cx,
                ),
            ],
            cx,
        ),
        part(
            t!("access.keyboard"),
            [
                row(
                    "access.sticky",
                    access.sticky,
                    |to, on| to.access.sticky = on,
                    cx,
                ),
                row("access.slow", access.slow, |to, on| to.access.slow = on, cx),
                row(
                    "access.mouse",
                    access.mouse,
                    |to, on| to.access.mouse = on,
                    cx,
                ),
            ],
            cx,
        ),
    ]
}
