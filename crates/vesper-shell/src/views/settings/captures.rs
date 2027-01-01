//! The page of the pictures of the screen: what is done with them, and what is in them.

use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::searchable_select::{
    SearchableSelect, SelectHandle, SelectOption, on_pick, pick, select_state, set_options,
};
use telaio_ui::components::switch_halo::switch_halo;
use telaio_ui::components::{KeyCap, LabeledRow, SecondaryButton};
use vesper_core::captures::{End, Wishes};
use vesper_core::shortcuts::Command;

use super::{note, part};
use crate::captures;
use crate::live;
use crate::state::keys::{Cap, caps};
use crate::state::settings::Settings;

pub struct Page {
    end: SelectHandle,
    _picking: Subscription,
}

fn options() -> Vec<SelectOption> {
    let option = |end: End| {
        let name = match end {
            End::Both => t!("captures.copy_and_save"),
            End::Copy => t!("captures.settings.only_copy"),
            End::Save => t!("captures.settings.only_save"),
        };
        SelectOption::new(end.key(), name.into_owned())
    };
    End::ALL.map(option).into()
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut language = cx.global::<Settings>().language;
        cx.observe_global_in::<Settings>(window, move |this, window, cx| {
            let settings = cx.global::<Settings>();
            let (now, key) = (settings.language, settings.captures.end.key());
            if std::mem::replace(&mut language, now) != now {
                set_options(&this.end, options(), false, window, cx);
            }
            pick(&this.end, key, window, cx);
            cx.notify();
        })
        .detach();
        let now = cx.global::<Settings>().captures.end.key();
        let end = select_state(options(), Some(now), false, window, cx);
        let picking = on_pick(&end, window, cx, |_, key, window, cx| {
            if let Some(end) = End::parse(key) {
                live::change(window, cx, |settings| settings.captures.end = end);
            }
        });
        Self {
            end,
            _picking: picking,
        }
    }

    fn choose_folder(window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |_, cx| {
            let folder = match asked.await {
                Ok(Ok(Some(folders))) => folders.into_iter().next(),
                Ok(Err(error)) => {
                    log::warn!("the folder cannot be chosen: {error}");
                    None
                }
                _ => None,
            };
            let Some(folder) = folder else {
                return;
            };
            let _ = cx.update(|window, cx| {
                let folder = folder.to_string_lossy().into_owned();
                live::change(window, cx, |settings| {
                    settings.captures.folder = Some(folder);
                });
            });
        })
        .detach();
    }
}

fn switch(
    key: &'static str,
    on: bool,
    set: fn(&mut Wishes, bool),
    cx: &App,
) -> impl IntoElement + use<> {
    let switch = Switch::new(key)
        .checked(on)
        .on_click(move |on, window, cx| {
            live::change(window, cx, |settings| set(&mut settings.captures, *on));
        });
    let halo = SharedString::from(format!("{key}-halo"));
    switch_halo(halo, switch, &cx.palette())
}

/// The folder as the user knows it: `~/Pictures`.
fn short(folder: &std::path::Path) -> String {
    let home = dirs::home_dir();
    let inside = home.and_then(|home| folder.strip_prefix(home).ok().map(ToOwned::to_owned));
    match inside {
        Some(inside) => format!("~/{}", inside.display()),
        None => folder.display().to_string(),
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = cx.global::<Settings>();
        let wishes = settings.captures.clone();
        let at_once = switch("at-once", wishes.at_once, |all, on| all.at_once = on, cx);
        let pointer = switch("pointer", wishes.pointer, |all, on| all.pointer = on, cx);
        let change = SecondaryButton::new("folder", t!("captures.settings.change"))
            .on_click(cx.listener(|_, _, window, cx| Self::choose_folder(window, cx)));
        let keys = [
            (Command::CaptureRegion, t!("captures.region")),
            (Command::CaptureWindow, t!("captures.window")),
            (Command::Capture, t!("captures.screen")),
        ];
        let keys = keys.map(|(command, name)| {
            let first = settings.shortcuts.of(command).next();
            let caps = first.map(|keys| caps(keys, None)).unwrap_or_default();
            let caps = caps.into_iter().map(|cap| match cap {
                Cap::Key(name) => KeyCap::new(name).into_any_element(),
                Cap::To(word) => div().child(word).into_any_element(),
            });
            LabeledRow::new(name, h_flex().gap(px(4.0)).children(caps))
        });
        let end = [
            LabeledRow::new(
                t!("captures.settings.enter"),
                SearchableSelect::new("end", &self.end),
            )
            .description(t!("captures.settings.enter_about")),
            LabeledRow::new(t!("captures.settings.at_once"), at_once)
                .description(t!("captures.settings.at_once_about")),
            LabeledRow::new(t!("captures.settings.folder"), change)
                .description(short(&captures::folder(cx))),
        ];
        let content = [LabeledRow::new(t!("captures.settings.pointer"), pointer)];
        v_flex()
            .gap(px(14.0))
            .child(part(t!("captures.settings.end"), end, cx))
            .child(part(t!("captures.settings.content"), content, cx))
            .child(part(t!("captures.settings.keys"), keys, cx))
            .child(note(t!("captures.settings.note"), cx))
    }
}
