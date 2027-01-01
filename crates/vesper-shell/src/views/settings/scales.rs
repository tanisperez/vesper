//! How big everything is on each screen, in its page of the settings.

use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{LabeledRow, SegmentedControl, SegmentedItem};
use vesper_core::screens::{Screen, offered, room};

use super::{note, part};
use crate::live;
use crate::screens::{Known, known};

/// The one of the window goes first.
pub fn page(window: &Window, cx: &App) -> Vec<AnyElement> {
    let here = window.display(cx).and_then(|screen| known(&*screen, cx));
    let here = here.map(|screen| screen.plug.clone());
    let mut screens: Vec<&Screen> = cx
        .try_global::<Known>()
        .map(|known| known.0.iter().collect())
        .unwrap_or_default();
    screens.sort_by_key(|screen| Some(&screen.plug) != here.as_ref());
    let parts = screens.into_iter().enumerate().map(|(place, screen)| {
        let here = Some(&screen.plug) == here.as_ref();
        part(title(screen, here), [scale(place, screen)], cx)
    });
    parts.chain([note(t!("settings.scale_note"), cx)]).collect()
}

fn title(screen: &Screen, here: bool) -> String {
    let (width, height) = screen.pixels;
    let size = t!("settings.screen_size", width = width, height = height);
    let name = &screen.name;
    match (screen.own, here) {
        (true, _) => t!("settings.screen_own", size = size),
        (false, true) => t!("settings.screen_here", name = name, size = size),
        (false, false) => t!("settings.screen_other", name = name, size = size),
    }
    .into_owned()
}

fn scale(place: usize, screen: &Screen) -> LabeledRow {
    let (width, height) = room(screen.pixels, screen.scale);
    let size = t!("settings.screen_size", width = width, height = height);
    let sizes = SegmentedControl::new(("scale", place));
    let sizes = offered(screen.pixels).fold(sizes, |sizes, scale| {
        let key = screen.key.clone();
        sizes.item(
            SegmentedItem::new(t!("settings.percent", number = scale))
                .selected(scale == screen.scale)
                .on_click(move |window, cx| {
                    live::change(window, cx, |settings| {
                        settings.scales.insert(key.clone(), scale);
                    });
                }),
        )
    });
    LabeledRow::new(t!("settings.scale"), sizes)
        .description(t!("settings.scale_about", size = size))
}
