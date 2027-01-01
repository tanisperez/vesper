//! The page of the clipboard: what is remembered of what is copied.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::searchable_select::{
    SearchableSelect, SelectHandle, SelectOption, on_pick, pick, select_state, set_options,
};
use telaio_ui::components::switch_halo::switch_halo;
use telaio_ui::components::{LabeledRow, SecondaryButton};
use vesper_core::clips::{COUNTS, Clips, Remember};
use vesper_core::shortcuts::Command;

use super::{note, part};
use crate::clipboard;
use crate::live;
use crate::state::keys::hint;
use crate::state::settings::Settings;
use crate::theme::metrics;

pub struct Page {
    most: SelectHandle,
    /// The numbers of the list, which has the one of the settings file too.
    counts: Vec<usize>,
    _picking: Subscription,
}

fn offered(now: usize) -> Vec<usize> {
    let mut counts = COUNTS.to_vec();
    if !counts.contains(&now) {
        counts.push(now);
        counts.sort_unstable();
    }
    counts
}

fn options(counts: &[usize]) -> Vec<SelectOption> {
    let option = |count: &usize| SelectOption::new(count.to_string(), count.to_string());
    counts.iter().map(option).collect()
}

fn most(cx: &App) -> usize {
    cx.global::<Settings>().clipboard.most
}

/// What is pinned stays.
pub fn clear_button(cx: &App) -> SecondaryButton {
    let history = clipboard::history(cx);
    let any = history.as_ref().is_some_and(|history| {
        let clips = history.read(cx).clips.all();
        clips.iter().any(|clip| !clip.pinned)
    });
    SecondaryButton::new("clear-history", t!("clipboard.settings.clear"))
        .icon(Icon::new(IconName::Trash))
        .disabled(!any)
        .on_click(move |_, _, cx| {
            if let Some(history) = &history {
                history.update(cx, |history, cx| history.change(Clips::forget_all, cx));
            }
        })
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_global_in::<Settings>(window, |this, window, cx| {
            let now = most(cx);
            let counts = offered(now);
            if counts != this.counts {
                set_options(&this.most, options(&counts), false, window, cx);
                this.counts = counts;
            }
            pick(&this.most, &now.to_string(), window, cx);
            cx.notify();
        })
        .detach();
        let now = most(cx);
        let counts = offered(now);
        let list = select_state(options(&counts), Some(&now.to_string()), false, window, cx);
        let picking = on_pick(&list, window, cx, |_, text, window, cx| {
            if let Ok(most) = text.parse() {
                live::change(window, cx, |settings| settings.clipboard.most = most);
            }
        });
        Self {
            most: list,
            counts,
            _picking: picking,
        }
    }
}

fn switch(
    key: &'static str,
    on: bool,
    set: fn(&mut Remember, bool),
    cx: &App,
) -> impl IntoElement + use<> {
    let switch = Switch::new(key)
        .checked(on)
        .on_click(move |on, window, cx| {
            live::change(window, cx, |settings| set(&mut settings.clipboard, *on));
        });
    let halo = SharedString::from(format!("{key}-halo"));
    switch_halo(halo, switch, &cx.palette())
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = cx.global::<Settings>();
        let remember = settings.clipboard;
        let keys = hint(&settings.shortcuts, Command::Clipboard, 0);
        let on = switch("remember", remember.on, |all, on| all.on = on, cx);
        let on = LabeledRow::new(t!("clipboard.settings.remember"), on);
        let on = match keys {
            Some(keys) => on.description(t!("clipboard.settings.remember_about", keys = keys)),
            None => on,
        };
        let pictures = switch(
            "pictures",
            remember.pictures,
            |all, on| all.pictures = on,
            cx,
        );
        let after = switch("after", remember.after, |all, on| all.after = on, cx);
        let most = SearchableSelect::new("most", &self.most).width(metrics::ENERGY_PERCENT);
        let rows = [
            on,
            LabeledRow::new(t!("clipboard.settings.pictures"), pictures),
            LabeledRow::new(t!("clipboard.settings.most"), most)
                .description(t!("clipboard.settings.most_about")),
            LabeledRow::new(t!("clipboard.settings.after"), after)
                .description(t!("clipboard.settings.after_about")),
        ];
        v_flex()
            .gap(px(14.0))
            .child(part(t!("clipboard.settings.history"), rows, cx))
            .child(note(t!("clipboard.settings.note"), cx))
    }
}
