//! The menus of the bar, with the right button: a popup with a few actions.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::PaletteExt as _;
use vesper_core::bar::Position;

use super::panel::{self, Kind, Place};
use crate::theme::metrics;

pub struct Item {
    icon: IconName,
    name: String,
    /// The keys that do the same.
    hint: Option<String>,
    danger: bool,
    disabled: bool,
    action: Action,
}

type Act = dyn Fn(&mut Window, &mut App);
type Build = dyn Fn(&mut Window, &mut App) -> AnyView;

/// What an item does.
#[derive(Clone)]
enum Action {
    Do(Rc<Act>),
    /// Shows a panel in place of the menu, in the same window: a second one would not get the keyboard.
    Show(Rc<Build>),
}

pub enum Row {
    Item(Item),
    Line,
}

/// `action` gets the window of the bar.
pub fn item(
    icon: IconName,
    name: impl Into<String>,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> Item {
    Item {
        icon,
        name: name.into(),
        hint: None,
        danger: false,
        disabled: false,
        action: Action::Do(Rc::new(action)),
    }
}

/// One that changes the menu for a panel. The menu needs room for it.
pub fn shows<V: Render>(
    icon: IconName,
    name: impl Into<String>,
    build: impl Fn(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Item {
    Item {
        action: Action::Show(Rc::new(move |window, cx| build(window, cx).into())),
        ..item(icon, name, |_, _| {})
    }
}

impl Item {
    pub fn hint(mut self, hint: Option<String>) -> Self {
        self.hint = hint;
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl From<Item> for Row {
    fn from(item: Item) -> Self {
        Row::Item(item)
    }
}

/// Opens a menu with its left side at `left`, or as near as the bar lets. `room` is the size of the panel that one
/// of its items shows.
pub fn open(
    rows: Vec<Row>,
    left: Pixels,
    width: f32,
    room: Option<(f32, f32)>,
    place: Place,
    window: &Window,
    cx: &mut App,
) {
    let high = |row: &Row| match row {
        Row::Item(_) => metrics::MENU_ROW,
        Row::Line => metrics::MENU_LINE,
    };
    let height =
        rows.iter().map(high).sum::<f32>() + 2.0 * (metrics::MENU_PADDING + metrics::PANEL_BORDER);
    let room = room.unwrap_or((width, height));
    let all = size(px(room.0.max(width)), px(room.1.max(height)));
    let at = |width: Pixels| Place {
        button: Bounds::new(point(left, px(0.0)), size(width, px(height))),
        ..place
    };
    // At the end of the bar the panel has to start before the menu.
    let after = panel::left(&at(px(width)), px(width), window)
        - panel::left(&at(all.width), all.width, window);
    let (position, bar) = (place.position, window.window_handle());
    let options = at(all.width);
    panel::open(Kind::Menu, &options, all, window, cx, move |window, cx| {
        cx.new(|cx| Menu::new(rows, (after, px(width)), position, bar, window, cx))
    });
}

struct Menu {
    rows: Vec<Row>,
    /// Where it starts in its window, and its width.
    across: (Pixels, Pixels),
    /// The panel that took its place.
    shown: Option<AnyView>,
    position: Position,
    bar: AnyWindowHandle,
    selected: Option<usize>,
    focus: FocusHandle,
}

impl Menu {
    fn new(
        rows: Vec<Row>,
        across: (Pixels, Pixels),
        position: Position,
        bar: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            rows,
            across,
            shown: None,
            position,
            bar,
            selected: None,
            focus,
        }
    }

    fn can(&self, place: usize) -> bool {
        matches!(self.rows.get(place), Some(Row::Item(item)) if !item.disabled)
    }

    fn choose(&mut self, place: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Row::Item(item)) = self.rows.get(place).filter(|_| self.can(place)) else {
            return;
        };
        let action = match item.action.clone() {
            Action::Do(action) => action,
            Action::Show(build) => {
                self.shown = Some(build(window, cx));
                return cx.notify();
            }
        };
        let bar = self.bar;
        panel::close(cx);
        // After the menu is gone, so what opens takes its place.
        cx.defer(move |cx| {
            let done = bar.update(cx, |_, window, cx| action(window, cx));
            if let Err(error) = done {
                log::warn!("the bar of a menu is gone: {error}");
            }
        });
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.rows.len();
        let next = |from: usize, step: usize| {
            let places = (0..count).map(|turn| (from + step * (turn + 1)) % count);
            places.into_iter().find(|place| self.can(*place))
        };
        match event.keystroke.key.as_str() {
            "down" => self.selected = next(self.selected.unwrap_or(count - 1), 1),
            "up" => self.selected = next(self.selected.unwrap_or(0), count - 1),
            "enter" | "space" => {
                if let Some(selected) = self.selected {
                    self.choose(selected, window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn row(&self, place: usize, row: &Row, hovered: bool, cx: &Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let Row::Item(item) = row else {
            return div()
                .flex_none()
                .h(px(1.0))
                .my(px((metrics::MENU_LINE - 1.0) / 2.0))
                .bg(palette.border_strong)
                .into_any_element();
        };
        let color = if item.danger {
            palette.danger
        } else {
            palette.fg
        };
        h_flex()
            .id(("item", place))
            .role(Role::MenuItem)
            .aria_label(item.name.clone())
            .flex_none()
            .h(px(metrics::MENU_ROW))
            .px(px(10.0))
            .gap(px(8.0))
            .rounded(px(metrics::RADIUS_SM))
            .text_size(px(metrics::MENU_TEXT))
            .text_color(color)
            .child(
                Icon::new(item.icon)
                    .with_size(px(metrics::MENU_ICON))
                    .text_color(color),
            )
            .child(div().flex_1().min_w_0().truncate().child(item.name.clone()))
            .children(item.hint.clone().map(|hint| {
                div()
                    .flex_none()
                    .text_size(px(metrics::MENU_HINT))
                    .text_color(palette.fg_muted)
                    .child(hint)
            }))
            .map(|row| match item.disabled {
                true => row.opacity(metrics::MUTED_OPACITY),
                false => row
                    .when(self.selected == Some(place), |row| row.bg(palette.hover))
                    // A new window believes that the pointer is where it was in the bar.
                    .when(hovered, |row| row.hover(|style| style.bg(palette.hover)))
                    .active(|style| style.bg(palette.pressed))
                    .on_click(cx.listener(move |menu, _, window, cx| {
                        menu.choose(place, window, cx);
                    })),
            })
            .into_any_element()
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(shown) = &self.shown {
            return shown.clone().into_any_element();
        }
        let hovered = window.is_window_hovered();
        let rows = self.rows.iter().enumerate();
        let rows: Vec<_> = rows
            .map(|(place, row)| self.row(place, row, hovered, cx))
            .collect();
        let (after, width) = self.across;
        let content = panel::surface(cx)
            .id("menu")
            .role(Role::Menu)
            .ml(after)
            .w(width)
            .rounded(px(metrics::RADIUS_MD))
            .p(px(metrics::MENU_PADDING))
            .children(rows);
        panel::space(content, metrics::MENU_GAP, self.position, &self.focus, cx)
            .on_key_down(cx.listener(|menu, event, window, cx| menu.key(event, window, cx)))
            .into_any_element()
    }
}
