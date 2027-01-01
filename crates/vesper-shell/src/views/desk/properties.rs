//! The properties of some files of the desktop, in a card over it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use chrono::{DateTime, Datelike as _, Local};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use horreo_core::{Entry, size};
use horreo_fs::Control;
use horreo_fs::details::{self, Details};
use rust_i18n::t;
use telaio_app::number::{format_decimal, format_integer};
use telaio_ui::PaletteExt as _;
use telaio_ui::components::PrimaryButton;

use super::icon::{FolderColors, file_icon};
use crate::state::{date, locale};
use crate::theme::metrics;
use crate::views::finder;

const NAMESPACE: &str = "vesper-desk";
const ICON: f32 = 48.0;

/// `4,2 MB`.
fn bytes(bytes: u64) -> String {
    let size = size::readable(bytes);
    let value = format_decimal(size.value, size.decimals);
    format!("{value} {}", size.unit)
}

fn full_date(time: SystemTime) -> String {
    let time: DateTime<Local> = time.into();
    let day = date::whole_date(&time, &rust_i18n::locale());
    format!("{day}, {}, {}", time.year(), date::time(&time))
}

pub fn open(entries: Vec<Arc<Entry>>, folder: FolderColors, cx: &mut App) {
    let build = move |window: &mut Window, cx: &mut Context<Properties>| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Properties::new(entries, folder, focus, cx)
    };
    finder::open(NAMESPACE, build, cx).detach();
}

struct Properties {
    entries: Vec<Arc<Entry>>,
    folder: FolderColors,
    details: Option<Details>,
    /// The bytes and the files in all of them, once they are counted.
    total: Option<(u64, u64)>,
    control: Arc<Control>,
    focus: FocusHandle,
}

impl Drop for Properties {
    fn drop(&mut self) {
        // Nobody waits for the count of a big folder.
        self.control.cancel();
    }
}

impl Properties {
    fn new(
        entries: Vec<Arc<Entry>>,
        folder: FolderColors,
        focus: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let control = Arc::new(Control::default());
        let paths: Vec<PathBuf> = entries.iter().map(|entry| entry.path.clone()).collect();
        let counting = control.clone();
        let read = cx.background_spawn(async move {
            let details = match paths.as_slice() {
                [path] => details::read(path).ok(),
                _ => None,
            };
            let total = paths.iter().fold((0, 0), |sum, path| {
                let (bytes, files) = details::total(path, &counting);
                (sum.0 + bytes, sum.1 + files)
            });
            (details, total)
        });
        cx.spawn(async move |this, cx| {
            let (details, total) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.details = details;
                this.total = Some(total);
                cx.notify();
            });
        })
        .detach();
        Self {
            entries,
            folder,
            details: None,
            total: None,
            control,
            focus,
        }
    }

    fn facts(&self) -> Vec<(String, String)> {
        let mut facts = Vec::new();
        let mut fact = |name: &str, value: String| facts.push((t!(name).into_owned(), value));
        let place = self.entries.first().and_then(|entry| entry.path.parent());
        if let Some(place) = place {
            fact("desk.location", place.display().to_string());
        }
        let size = match self.total {
            None => t!("desk.counting").into_owned(),
            Some((total, files)) => {
                let exact = t!("desk.bytes", count = format_integer(total));
                let size = format!("{} ({exact})", bytes(total));
                match self.entries.iter().any(|entry| entry.is_folder()) {
                    true => format!("{size}, {}", locale::plural("desk.files", files as usize)),
                    false => size,
                }
            }
        };
        fact("desk.size", size);
        let [entry] = self.entries.as_slice() else {
            return facts;
        };
        let created = self.details.as_ref().and_then(|details| details.created);
        if let Some(created) = created {
            fact("desk.created", full_date(created));
        }
        if let Some(modified) = entry.modified {
            fact("desk.modified", full_date(modified));
        }
        if let Some(details) = &self.details {
            let access = match details.writable {
                true => t!("desk.read_write"),
                false => t!("desk.read_only"),
            };
            let access = match &details.mode {
                Some(mode) => format!("{access} ({mode})"),
                None => access.into_owned(),
            };
            fact("desk.permissions", access);
        }
        facts
    }
}

impl Render for Properties {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let (name, kind) = match self.entries.as_slice() {
            [entry] if entry.is_folder() => (entry.name.clone(), t!("desk.folder").into_owned()),
            [entry] if entry.extension().is_empty() => {
                (entry.name.clone(), t!("desk.file").into_owned())
            }
            [entry] => {
                let extension = entry.extension().to_uppercase();
                let kind = t!("desk.file_of", kind = extension).into_owned();
                (entry.name.clone(), kind)
            }
            several => (locale::plural("desk.items", several.len()), String::new()),
        };
        let icon = self.entries.first();
        let icon = icon.map(|entry| file_icon(entry, None, self.folder, ICON));
        let facts = self.facts().into_iter().map(|(name, value)| {
            h_flex()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_none()
                        .w(px(metrics::DESK_FACT))
                        .text_color(palette.fg_muted)
                        .child(name),
                )
                .child(div().flex_1().min_w_0().child(value))
        });
        let card = v_flex()
            .id("properties")
            .w(px(metrics::DESK_PROPERTIES))
            .p(px(20.0))
            .gap(px(14.0))
            .rounded(px(metrics::RADIUS_LG))
            .bg(palette.overlay)
            .border(px(metrics::PANEL_BORDER))
            .border_color(palette.border_strong)
            .shadow(palette.shadow.to_vec())
            .text_size(px(metrics::MENU_TEXT))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                h_flex().gap(px(14.0)).children(icon).child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                        .child(div().text_color(palette.fg_muted).child(kind)),
                ),
            )
            .child(div().h(px(1.0)).bg(palette.border_strong))
            .child(v_flex().gap(px(6.0)).children(facts))
            .child(
                h_flex().justify_end().child(
                    PrimaryButton::new("close", t!("desk.close"))
                        .on_click(|_, window, _| window.remove_window()),
                ),
            );
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .font_family(telaio_ui::Fonts::default().ui_family)
            .text_color(palette.fg)
            .track_focus(&self.focus)
            .on_key_down(|event: &KeyDownEvent, window, _| {
                if matches!(event.keystroke.key.as_str(), "escape" | "enter") {
                    window.remove_window();
                }
            })
            .on_mouse_down(MouseButton::Left, |_, window, _| window.remove_window())
            .child(card)
    }
}
