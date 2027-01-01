//! The page of the energy: what happens when nobody uses the computer, and with its lid, its button and its battery.

use gpui_kit::assets::IconName;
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
use telaio_ui::components::{LabeledRow, SecondaryButton};
use vesper_core::energy::{Energy, Field, Source, Value};
use vesper_system::power::Request;

use super::rows;
use crate::energy::Keeper;
use crate::live;
use crate::state::energy as words;
use crate::state::settings::Settings;
use crate::theme::metrics;

/// The percentages where the battery may stop charging.
const LIMITS: [u8; 4] = [60, 80, 90, 100];

pub struct Page {
    keeper: Entity<Keeper>,
    /// Whose settings are seen.
    source: Source,
    /// The list of each field that has one, and the values that it offers.
    lists: Vec<(Field, SelectHandle, Vec<Value>)>,
    limit: SelectHandle,
    language: String,
    _picking: Vec<Subscription>,
}

pub fn initial_button(cx: &App) -> SecondaryButton {
    let initial = cx.global::<Settings>().energy == Energy::default();
    SecondaryButton::new("initial-energy", t!("motions.initial"))
        .icon(gpui_kit::component::Icon::new(IconName::Undo2))
        .disabled(initial)
        .on_click(|_, window, cx| {
            live::change(window, cx, |settings| settings.energy = Energy::default());
        })
}

fn is_switch(field: Field) -> bool {
    matches!(field, Field::LidAlways | Field::Lock | Field::Pause)
}

/// The value may be one that is only in the file.
fn offered(field: Field, now: Value) -> Vec<Value> {
    let mut choices = field.choices();
    if !choices.contains(&now) {
        choices.push(now);
    }
    choices
}

fn options(field: Field, values: &[Value]) -> Vec<SelectOption> {
    let locale = rust_i18n::locale();
    let option = |value: &Value| {
        let label = words::value(field, *value, &locale);
        SelectOption::new(value.text(), label)
    };
    values.iter().map(option).collect()
}

fn limits() -> Vec<SelectOption> {
    let option = |limit: u8| {
        let label = t!("energy.percent", number = limit).into_owned();
        SelectOption::new(limit.to_string(), label)
    };
    LIMITS.map(option).to_vec()
}

impl Page {
    pub fn new(keeper: Entity<Keeper>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_global_in::<Settings>(window, Self::follow)
            .detach();
        cx.observe_in(&keeper, window, |this, _, window, cx| {
            this.follow(window, cx);
        })
        .detach();
        let source = keeper.read(cx).source();
        let energy = cx.global::<Settings>().energy.clone();
        let (mut lists, mut picking) = (Vec::new(), Vec::new());
        let fields = Field::OF_SOURCE.into_iter().chain(Field::ALWAYS);
        for field in fields.filter(|field| !is_switch(*field)) {
            let now = energy.get(source, field);
            let values = offered(field, now);
            let select = select_state(
                options(field, &values),
                Some(&now.text()),
                false,
                window,
                cx,
            );
            picking.push(on_pick(
                &select,
                window,
                cx,
                move |this, text, window, cx| {
                    if let Some(value) = field.parse(text) {
                        change(this.source, field, value, window, cx);
                    }
                },
            ));
            lists.push((field, select, values));
        }
        let limit = select_state(limits(), None, false, window, cx);
        picking.push(on_pick(&limit, window, cx, |this, text, window, cx| {
            if let Ok(percent) = text.parse() {
                let power = this.keeper.read(cx).power.clone();
                power.read(cx).ask(Request::Limit(percent));
            }
            // The administrator did not say yes yet.
            this.show_limit(window, cx);
        }));
        let mut page = Self {
            keeper,
            source,
            lists,
            limit,
            language: rust_i18n::locale().to_string(),
            _picking: picking,
        };
        page.follow(window, cx);
        page
    }

    /// The lists say what the settings say.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let language = rust_i18n::locale().to_string();
        let other = std::mem::replace(&mut self.language, language) != self.language;
        let energy = cx.global::<Settings>().energy.clone();
        for (field, select, values) in &mut self.lists {
            let now = energy.get(self.source, *field);
            let new = offered(*field, now);
            if other || new != *values {
                set_options(select, options(*field, &new), false, window, cx);
                *values = new;
            }
            pick(select, &now.text(), window, cx);
        }
        if other {
            set_options(&self.limit, limits(), false, window, cx);
        }
        self.show_limit(window, cx);
        cx.notify();
    }

    fn show_limit(&self, window: &mut Window, cx: &mut Context<Self>) {
        let limit = self.keeper.read(cx).power.read(cx).state.limit;
        if let Some(limit) = limit {
            pick(&self.limit, &limit.to_string(), window, cx);
        }
    }

    fn show(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        self.source = source;
        self.follow(window, cx);
    }

    fn tabs(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let now = self.keeper.read(cx).source();
        let tabs = Source::ALL.map(|source| {
            let selected = source == self.source;
            let name = match source {
                Source::Plugged => t!("energy.plugged"),
                Source::Battery => t!("energy.battery"),
                Source::Low => t!("energy.low"),
            };
            let now = (source == now).then(|| {
                div()
                    .px(px(6.0))
                    .rounded(px(5.0))
                    .bg(palette.accent_subtle)
                    .text_size(px(11.0))
                    .text_color(palette.accent_text)
                    .child(t!("energy.now").into_owned())
            });
            h_flex()
                .id(("source", source as usize))
                .role(Role::Tab)
                .aria_label(name.to_string())
                .aria_selected(selected)
                .flex_1()
                .h(px(metrics::SETTINGS_PAGE))
                .justify_center()
                .gap(px(8.0))
                .rounded(px(metrics::RADIUS_SM))
                .font_weight(FontWeight::MEDIUM)
                .map(|tab| match selected {
                    true => tab.bg(palette.raised),
                    false => tab
                        .text_color(palette.fg_muted)
                        .hover(|style| style.bg(palette.hover)),
                })
                .child(name.into_owned())
                .children(now)
                .on_click(cx.listener(move |this, _, window, cx| this.show(source, window, cx)))
        });
        h_flex()
            .p(px(2.0))
            .gap(px(2.0))
            .border_1()
            .border_color(palette.border)
            .rounded(px(metrics::RADIUS_MD))
            .bg(palette.surface)
            .children(tabs)
    }

    fn list(&self, field: Field, width: f32) -> Option<SearchableSelect> {
        let (_, select, _) = self.lists.iter().find(|(known, ..)| *known == field)?;
        Some(SearchableSelect::new(field.key(), select).width(width))
    }

    fn row(&self, field: Field, cx: &App) -> LabeledRow {
        let (name, about) = match field {
            Field::Dim => (t!("energy.dim"), Some(t!("energy.dim_about"))),
            Field::ScreenOff => (t!("energy.off"), None),
            Field::ScreenOffLocked => (t!("energy.off_locked"), None),
            Field::Light => (t!("energy.light"), None),
            Field::Suspend => (t!("energy.unused"), None),
            Field::Lid => (t!("energy.lid"), None),
            Field::LidAlways => (t!("energy.lid_always"), Some(t!("energy.lid_always_about"))),
            Field::Button => (t!("energy.button"), None),
            Field::Mode => (t!("battery.mode"), Some(t!("energy.mode_about"))),
            Field::Low => (t!("energy.low_level"), None),
            Field::Critical | Field::WhenCritical => (t!("energy.critical_level"), None),
            Field::Lock => (t!("start.lock"), Some(t!("energy.lock_about"))),
            Field::Pause => (t!("energy.pause"), None),
        };
        let control = match field {
            Field::Critical => h_flex()
                .gap(px(8.0))
                .children(self.list(Field::Critical, metrics::ENERGY_PERCENT))
                .children(self.list(Field::WhenCritical, metrics::ENERGY_LIST))
                .into_any_element(),
            field if is_switch(field) => self.switch(field, cx).into_any_element(),
            field => div()
                .children(self.list(field, metrics::ENERGY_LIST))
                .into_any_element(),
        };
        let row = LabeledRow::new(name, control);
        match about {
            Some(about) => row.description(about),
            None => row,
        }
    }

    fn switch(&self, field: Field, cx: &App) -> impl IntoElement + use<> {
        let source = self.source;
        let on = cx.global::<Settings>().energy.get(source, field) == Value::Switch(true);
        let switch = Switch::new(field.key())
            .checked(on)
            .on_click(move |on, window, cx| {
                change(source, field, Value::Switch(*on), window, cx);
            });
        let halo = SharedString::from(format!("{}-halo", field.key()));
        switch_halo(halo, switch, &cx.palette())
    }

    fn part(&self, title: impl Into<SharedString>, fields: &[Field], cx: &App) -> AnyElement {
        part(title, fields.iter().map(|field| self.row(*field, cx)), cx)
    }
}

fn change(source: Source, field: Field, value: Value, window: &mut Window, cx: &mut App) {
    live::change(window, cx, |settings| {
        settings.energy.set(source, field, value);
    });
}

fn part(
    title: impl Into<SharedString>,
    lines: impl IntoIterator<Item = LabeledRow>,
    cx: &App,
) -> AnyElement {
    v_flex()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(metrics::PANEL_SECTION_TEXT))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.palette().fg_muted)
                .child(title.into()),
        )
        .child(rows(lines, cx))
        .into_any_element()
}

impl Render for Page {
    /// Only what the computer has.
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let power = self.keeper.read(cx).power.read(cx).state.clone();
        let (has_battery, light, lid) = (power.battery.is_some(), power.light, power.lid);
        let shown = |fields: &[(Field, bool)]| -> Vec<Field> {
            let shown = fields.iter().filter(|(_, shown)| *shown);
            shown.map(|(field, _)| *field).collect()
        };
        let screen = shown(&[
            (Field::Dim, light),
            (Field::ScreenOff, true),
            (Field::ScreenOffLocked, true),
            (Field::Light, light),
        ]);
        let suspend = shown(&[
            (Field::Suspend, true),
            (Field::Lid, lid),
            (Field::LidAlways, lid),
            (Field::Button, true),
        ]);
        let battery = shown(&[(Field::Low, has_battery), (Field::Critical, has_battery)]);
        let limit = power.limit.map(|_| {
            let list = SearchableSelect::new("limit", &self.limit).width(metrics::ENERGY_PERCENT);
            LabeledRow::new(t!("energy.limit"), list).description(t!("energy.limit_about"))
        });
        let always = battery
            .iter()
            .map(|field| self.row(*field, cx))
            .chain(limit)
            .chain([self.row(Field::Lock, cx), self.row(Field::Pause, cx)]);
        v_flex()
            .gap(px(14.0))
            .children(has_battery.then(|| self.tabs(cx)))
            .child(self.part(t!("energy.screen"), &screen, cx))
            .child(self.part(t!("start.suspend"), &suspend, cx))
            .children(
                (!power.modes.is_empty())
                    .then(|| self.part(t!("battery.performance"), &[Field::Mode], cx)),
            )
            .child(part(t!("energy.always"), always, cx))
    }
}
