//! The pictures of the desktop and of the lock.

use gpui_kit::assets::IconName;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{IconButton, LabeledRow, SecondaryButton};

use crate::live;
use crate::state::settings::Settings;
use crate::theme::metrics;
use crate::views::hinted;

/// Asks for a picture, and gives it to `done`.
pub fn choose(
    done: impl FnOnce(std::path::PathBuf, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let asked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: None,
    });
    window
        .spawn(cx, async move |cx| {
            let file = match asked.await {
                Ok(Ok(Some(files))) => files.into_iter().next(),
                Ok(Err(error)) => {
                    log::warn!("the picture cannot be chosen: {error}");
                    None
                }
                _ => None,
            };
            if let Some(file) = file {
                let _ = cx.update(|window, cx| done(file, window, cx));
            }
        })
        .detach();
}

/// The name of the file without its folder.
fn short(file: &str) -> String {
    let name = std::path::Path::new(file).file_name();
    name.map_or_else(|| file.to_string(), |name| name.to_string_lossy().into())
}

/// The one of the desktop, or of the lock. `usual` is what there is without a picture.
pub fn row(
    id: &'static str,
    name: impl Into<SharedString>,
    usual: String,
    field: fn(&mut Settings) -> &mut String,
    cx: &App,
) -> LabeledRow {
    let mut settings = cx.global::<Settings>().clone();
    let now = std::mem::take(field(&mut settings));
    let choose =
        SecondaryButton::new(id, t!("background.choose")).on_click(move |_, window, cx| {
            let done = move |file: std::path::PathBuf, window: &mut Window, cx: &mut App| {
                live::change(window, cx, |settings| {
                    *field(settings) = file.to_string_lossy().into_owned();
                });
            };
            choose(done, window, cx);
        });
    let clear = (!now.is_empty()).then(|| {
        let button = IconButton::new("button", IconName::Undo2).on_click(move |_, window, cx| {
            live::change(window, cx, |settings| field(settings).clear());
        });
        hinted::button((id, 1_usize), button, usual.clone())
    });
    let text = match now.is_empty() {
        true => usual,
        false => short(&now),
    };
    let control = h_flex()
        .gap(px(10.0))
        .child(
            div()
                .max_w(px(metrics::ABOUT_VALUE))
                .truncate()
                .text_color(cx.palette().fg_muted)
                .child(text),
        )
        .children(clear)
        .child(choose);
    LabeledRow::new(name, control)
}
