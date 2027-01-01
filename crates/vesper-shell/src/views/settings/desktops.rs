//! The page of the desktops: how many there are, their names and their order.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::switch_halo::switch_halo;
use telaio_ui::components::{IconButton, LabeledRow, SecondaryButton, text_field};
use vesper_core::desktops::{Change, MOST};

use super::{note, rows, segments};
use crate::state::settings::Settings;
use crate::theme::metrics;
use crate::views::tasks::InUse;
use crate::{desktop, live};

pub struct Desktops {
    /// The field of each name.
    names: Vec<(Entity<InputState>, Subscription)>,
    /// The one that is being moved, and the place where it would go.
    moving: Option<(usize, usize)>,
}

/// A desktop while it is moved.
#[derive(Clone)]
struct Moved {
    place: usize,
    name: String,
}

impl Render for Moved {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        h_flex()
            .h(px(metrics::PICK_FIELD))
            .px(px(12.0))
            .rounded(px(metrics::RADIUS_MD))
            .bg(palette.overlay)
            .shadow(palette.shadow.clone())
            .text_size(px(metrics::PANEL_TEXT))
            .text_color(palette.fg)
            .child(self.name.clone())
    }
}

fn by_number(place: usize) -> String {
    t!("bar.desktop", number = place + 1).into_owned()
}

pub fn add_button(cx: &App) -> SecondaryButton {
    let count = cx.global::<Settings>().desktops.len();
    SecondaryButton::new("add-desktop", t!("menu.add_desktop"))
        .icon(Icon::new(IconName::Plus))
        .disabled(count >= MOST)
        .on_click(|_, window, cx| desktop::change(&Change::Add, window, cx))
}

impl Desktops {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_global_in::<Settings>(window, Self::follow)
            .detach();
        cx.observe_global::<InUse>(|_, cx| cx.notify()).detach();
        let mut page = Self {
            names: Vec::new(),
            moving: None,
        };
        page.follow(window, cx);
        page
    }

    /// The fields say what the settings say, which the bar also changes.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let names = cx.global::<Settings>().desktops.clone();
        self.names.truncate(names.len());
        for (place, name) in names.iter().enumerate() {
            if let Some((input, _)) = self.names.get(place) {
                input.update(cx, |input, cx| {
                    input.set_placeholder(by_number(place), window, cx);
                    if input.value() != *name {
                        input.set_value(name.clone(), window, cx);
                    }
                });
                continue;
            }
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(by_number(place))
                    .default_value(name.clone())
            });
            let typing = cx.subscribe_in(&input, window, move |_, input, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let name = input.read(cx).value().to_string();
                    desktop::change(&Change::Rename(place, name), window, cx);
                }
            });
            self.names.push((input, typing));
        }
        cx.notify();
    }

    /// Puts the keyboard in the name of a desktop.
    pub fn edit(&self, place: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((input, _)) = self.names.get(place) {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    fn end_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((from, to)) = self.moving.take() {
            // The field with the keyboard would be the one of another desktop.
            window.blur(cx);
            desktop::change(&Change::Move { from, to }, window, cx);
            cx.notify();
        }
    }

    fn row(&self, place: usize, count: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let palette = cx.palette();
        let (input, _) = self.names.get(place)?;
        let typed = input.read(cx).value().to_string();
        let name = match typed.trim() {
            "" => by_number(place),
            name => name.to_string(),
        };
        let in_use = cx
            .try_global::<InUse>()
            .is_some_and(|InUse(now)| *now == Some(place));
        let moving = self.moving.filter(|_| cx.has_active_drag());
        let target = moving.filter(|(from, to)| from != to && *to == place);
        let moved = Moved {
            place,
            name: name.clone(),
        };
        let grip = div()
            .id(("grip", place))
            .flex_none()
            .p(px(4.0))
            .rounded(px(metrics::RADIUS_SM))
            .cursor_grab()
            .text_color(palette.fg_muted)
            .hover(|style| style.bg(palette.hover))
            .active(|style| style.bg(palette.pressed))
            .child(Icon::new(IconName::GripVertical).with_size(px(16.0)))
            .on_drag(moved, |moved, _, _, cx| cx.new(|_| moved.clone()));
        let (width, height) = metrics::DESKTOP_NAME;
        let remove = IconButton::new(("remove", place), IconName::Trash)
            .box_size(30.0)
            .icon_size(15.0)
            .disabled(count < 2)
            .tooltip(t!("settings.remove_desktop", name = name).into_owned())
            .on_click(move |_, window, cx| {
                window.blur(cx);
                desktop::change(&Change::Remove(place), window, cx);
            });
        let row = h_flex()
            .relative()
            .h(px(metrics::DESKTOP_ROW))
            .px(px(8.0))
            .gap(px(12.0))
            .when(place > 0, |row| {
                row.border_t_1().border_color(palette.border)
            })
            .when(moving.is_some_and(|(from, _)| from == place), |row| {
                row.opacity(metrics::MUTED_OPACITY)
            })
            .child(grip)
            .child(
                h_flex()
                    .flex_none()
                    .size(px(metrics::DESKTOP))
                    .justify_center()
                    .rounded(px(metrics::RADIUS_SM))
                    .text_size(px(metrics::STATUS_TEXT))
                    .font_weight(FontWeight::MEDIUM)
                    .map(|number| match in_use {
                        true => number
                            .bg(palette.accent_subtle)
                            .text_color(palette.accent_text),
                        false => number.text_color(palette.fg_muted),
                    })
                    .child((place + 1).to_string()),
            )
            .child(text_field(input, cx).w(px(width)).h(px(height)))
            .child(div().flex_1())
            .child(remove)
            // Where the one that is moved would go.
            .children(target.map(|(from, to)| {
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .h(px(2.0))
                    .bg(palette.accent)
                    .map(|line| match from < to {
                        true => line.bottom_0(),
                        false => line.top(px(-1.0)),
                    })
            }));
        Some(row.into_any_element())
    }
}

impl Render for Desktops {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let settings = cx.global::<Settings>();
        let count = settings.desktops.len();
        // The others have no place for a name.
        let writes = settings.pager.writes();
        let shows = segments(
            "desktop-names",
            [
                (false, t!("settings.numbers")),
                (true, t!("settings.names")),
            ],
            settings.desktop_names,
            |settings, names| settings.desktop_names = names,
        );
        let gesture =
            Switch::new("gesture")
                .checked(settings.gesture)
                .on_click(|on, window, cx| {
                    let on = *on;
                    live::change(window, cx, |settings| settings.gesture = on);
                });
        let list: Vec<_> = (0..count)
            .filter_map(|place| self.row(place, count, cx))
            .collect();
        let list = v_flex()
            .id("desktops")
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .rounded(px(metrics::RADIUS_LG))
            .children(list)
            .on_drag_move(
                cx.listener(move |page, event: &DragMoveEvent<Moved>, _, cx| {
                    let from = event.drag(cx).place;
                    let down = event.event.position.y - event.bounds.top();
                    let to = (f32::from(down) / metrics::DESKTOP_ROW).floor().max(0.0);
                    let to = (to as usize).min(count - 1);
                    if page.moving != Some((from, to)) {
                        page.moving = Some((from, to));
                        cx.notify();
                    }
                }),
            )
            .on_drop(cx.listener(|page, _: &Moved, window, cx| page.end_move(window, cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|page, _, window, cx| page.end_move(window, cx)),
            );
        v_flex()
            .gap(px(18.0))
            .child(list)
            .child(note(t!("settings.desktops_about"), cx))
            .child(rows(
                writes
                    .then(|| {
                        LabeledRow::new(t!("settings.in_the_bar"), shows)
                            .description(t!("settings.in_the_bar_about"))
                    })
                    .into_iter()
                    .chain([LabeledRow::new(
                        t!("settings.gesture"),
                        switch_halo("gesture-halo", gesture, &palette),
                    )
                    .description(t!("settings.gesture_about"))]),
                cx,
            ))
    }
}
