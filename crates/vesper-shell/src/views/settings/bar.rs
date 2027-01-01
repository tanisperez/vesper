//! What the bar shows, in its page of the settings: the desktops, the icons of the system and the clock.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::LabeledRow;
use telaio_ui::components::switch_halo::switch_halo;
use vesper_core::bar::{Pager, Part};

use super::{part, part_title};
use crate::state::settings::Settings;
use crate::theme::metrics;
use crate::views::{Shared, pager};
use crate::{desktop, live};

/// The icons of the system: their order, and the ones that show.
#[derive(Default)]
pub struct Parts {
    /// The one that is being moved.
    taken: Option<Part>,
}

/// An icon of the system while it is moved. Its row moves in the list, so nothing goes under the pointer.
struct Taken;

impl Render for Taken {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

fn name(part: Part) -> String {
    match part {
        Part::Keyboard => t!("settings.part_keyboard"),
        Part::Wifi => t!("settings.part_wifi"),
        Part::Bluetooth => t!("settings.part_bluetooth"),
        Part::Sound => t!("settings.part_sound"),
        Part::Battery => t!("settings.part_battery"),
        Part::Notices => t!("settings.part_notices"),
    }
    .into_owned()
}

fn icon(part: Part) -> IconName {
    match part {
        Part::Keyboard => IconName::Keyboard,
        Part::Wifi => IconName::Wifi,
        Part::Bluetooth => IconName::Bluetooth,
        Part::Sound => IconName::Volume2,
        Part::Battery => IconName::BatteryFull,
        Part::Notices => IconName::Bell,
    }
}

impl Parts {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe_global::<Settings>(|_, cx| cx.notify()).detach();
        Self::default()
    }

    /// The ones that this computer has, in their order.
    fn shown(cx: &App) -> Vec<Part> {
        let order = cx.global::<Settings>().parts.order().into_iter();
        match cx.try_global::<Shared>() {
            Some(shared) => order.filter(|part| shared.has(*part, cx)).collect(),
            None => order.collect(),
        }
    }

    /// Takes the one that is being moved to the row under the pointer.
    fn take(&mut self, part: Part, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.taken != Some(part) {
            self.taken = Some(part);
            cx.notify();
        }
        let shown = Self::shown(cx);
        let Some(other) = shown.get(row.min(shown.len().saturating_sub(1))).copied() else {
            return;
        };
        if other != part {
            live::try_out(window, cx, |settings| {
                let to = settings.parts.place(other);
                settings.parts.relocate(part, to);
            });
        }
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        if self.taken.take().is_some() {
            live::save(cx);
            cx.notify();
        }
    }

    fn row(&self, place: usize, part: Part, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let shown = cx.global::<Settings>().parts.shows(part);
        let taken = self.taken == Some(part) && cx.has_active_drag();
        let switch = Switch::new(("part", part as usize))
            .checked(shown)
            .on_click(move |on, window, cx| {
                let on = *on;
                live::change(window, cx, |settings| settings.parts.show(part, on));
            });
        let grip = div()
            .id(("grip", part as usize))
            .flex_none()
            .p(px(4.0))
            .rounded(px(metrics::RADIUS_SM))
            .cursor_grab()
            .text_color(palette.fg_muted)
            .hover(|style| style.bg(palette.hover))
            .active(|style| style.bg(palette.pressed))
            .child(Icon::new(IconName::GripVertical).with_size(px(16.0)))
            .on_drag(part, |_, _, _, cx| cx.new(|_| Taken));
        h_flex()
            .h(px(metrics::PART_ROW))
            .pl(px(16.0))
            .pr(px(12.0))
            .gap(px(14.0))
            .when(place > 0, |row| {
                row.border_t_1().border_color(palette.border)
            })
            .when(taken, |row| row.bg(palette.accent_subtle))
            .child(
                Icon::new(icon(part))
                    .with_size(px(metrics::SETTINGS_ICON))
                    .text_color(palette.fg_muted),
            )
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::MEDIUM)
                    .child(name(part)),
            )
            .child(switch_halo(("part-halo", part as usize), switch, &palette))
            .child(grip)
    }
}

impl Render for Parts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let rows = Self::shown(cx).into_iter().enumerate();
        let rows: Vec<_> = rows
            .map(|(place, part)| self.row(place, part, cx))
            .collect();
        let list = v_flex()
            .id("parts")
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .rounded(px(metrics::RADIUS_LG))
            .overflow_hidden()
            .children(rows)
            .on_drag_move(
                cx.listener(|page, event: &DragMoveEvent<Part>, window, cx| {
                    let part = *event.drag(cx);
                    let down = event.event.position.y - event.bounds.top();
                    let row = (f32::from(down) / metrics::PART_ROW).floor().max(0.0);
                    page.take(part, row as usize, window, cx);
                }),
            )
            .on_drop(cx.listener(|page, _: &Part, _, cx| page.leave(cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|page, _, _, cx| page.leave(cx)),
            );
        v_flex()
            .gap(px(6.0))
            .child(
                h_flex()
                    .justify_between()
                    .child(part_title(t!("settings.parts"), cx))
                    .child(
                        div()
                            .text_size(px(metrics::PANEL_SECTION_TEXT))
                            .text_color(palette.fg_muted)
                            .child(t!("settings.parts_about").into_owned()),
                    ),
            )
            .child(list)
    }
}

/// The ways to show the desktops, each one over its name.
pub fn pagers(settings: &Settings, window: &Window, cx: &App) -> AnyElement {
    // The others do not say where the windows are.
    let blind = !desktop::is_vesper(cx);
    let all = Pager::ALL.into_iter();
    let all = all.filter(|pager| !blind || pager.blind() == *pager);
    let current = if blind {
        settings.pager.blind()
    } else {
        settings.pager
    };
    let cards: Vec<_> = all
        .map(|pager| pager_card(pager, pager == current, window, cx))
        .collect();
    v_flex()
        .gap(px(6.0))
        .child(part_title(t!("settings.pager"), cx))
        .child(h_flex().gap(px(8.0)).children(cards))
        .into_any_element()
}

fn pager_card(
    choice: Pager,
    selected: bool,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let palette = cx.palette();
    let name = match choice {
        Pager::Pictures => t!("settings.pager_pictures"),
        Pager::Squares => t!("settings.pager_squares"),
        Pager::Numbers => t!("settings.pager_numbers"),
        Pager::Dots => t!("settings.pager_dots"),
        Pager::One => t!("settings.pager_one"),
    }
    .into_owned();
    let look = pager::Look {
        pager: choice,
        scale: 1.0,
    };
    let sample = look.draw(&pager::sample(), window, &palette, |_, cell| {
        cell.into_any_element()
    });
    // The thicker border takes its place from the padding, so nothing moves.
    let border = if selected { 2.0 } else { 1.0 };
    v_flex()
        .id(("pager", choice as usize))
        .role(Role::Button)
        .aria_label(name.clone())
        .aria_selected(selected)
        .flex_1()
        .min_w_0()
        .p(px(9.0 - border))
        .gap(px(8.0))
        .items_center()
        .rounded(px(metrics::RADIUS_LG))
        .bg(palette.raised)
        .border(px(border))
        .border_color(match selected {
            true => palette.accent,
            false => palette.border,
        })
        .when(!selected, |card| {
            card.hover(|style| style.border_color(palette.border_hover))
        })
        .child(
            h_flex()
                .w_full()
                .h(px(metrics::PAGER_SAMPLE))
                .justify_center()
                .rounded(px(metrics::RADIUS_SM))
                .bg(palette.surface)
                .child(sample),
        )
        .child(
            div()
                .w_full()
                .text_center()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(name),
        )
        .on_click(move |_, window, cx| {
            live::change(window, cx, |settings| settings.pager = choice);
        })
}

pub fn clock(settings: &Settings, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let switch = |id: &'static str, on: bool, set: fn(&mut Settings, bool)| {
        let switch = Switch::new(id).checked(on).on_click(move |on, window, cx| {
            let on = *on;
            live::change(window, cx, |settings| set(settings, on));
        });
        switch_halo(SharedString::from(format!("{id}-halo")), switch, &palette)
    };
    let date = switch("clock-date", settings.clock_date, |settings, on| {
        settings.clock_date = on;
    });
    let seconds = switch("clock-seconds", settings.clock_seconds, |settings, on| {
        settings.clock_seconds = on;
    });
    part(
        t!("settings.clock"),
        [
            LabeledRow::new(t!("settings.clock_date"), date),
            LabeledRow::new(t!("settings.clock_seconds"), seconds),
        ],
        cx,
    )
}
