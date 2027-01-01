//! The menus of the desktop, with the right button. They are in a window over the whole screen, so they also go over
//! the other windows, and a click out of them closes them.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::PaletteExt as _;

use crate::theme::metrics;
use crate::views::finder;

const NAMESPACE: &str = "vesper-desk";

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
enum Does {
    Act(Act),
    /// Opens another menu at its side.
    More(Vec<Row>),
}

#[derive(Clone)]
pub struct Item {
    name: SharedString,
    hint: Option<SharedString>,
    danger: bool,
    disabled: bool,
    checked: bool,
    does: Does,
}

#[derive(Clone)]
pub enum Row {
    Item(Item),
    Line,
}

/// `act` gets the window of the desktop, once the menu is gone.
pub fn item(name: impl Into<SharedString>, act: impl Fn(&mut Window, &mut App) + 'static) -> Item {
    Item {
        name: name.into(),
        hint: None,
        danger: false,
        disabled: false,
        checked: false,
        does: Does::Act(Rc::new(act)),
    }
}

pub fn more(name: impl Into<SharedString>, rows: Vec<Row>) -> Item {
    Item {
        does: Does::More(rows),
        ..item(name, |_, _| {})
    }
}

impl Item {
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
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

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
}

impl From<Item> for Row {
    fn from(item: Item) -> Self {
        Row::Item(item)
    }
}

/// Opens it at that point of the screen. `desk` is the window of the desktop.
pub fn open(rows: Vec<Row>, at: Point<Pixels>, desk: AnyWindowHandle, cx: &mut App) -> Opening {
    let build = move |window: &mut Window, cx: &mut Context<Menu>| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Menu {
            rows,
            at,
            desk,
            selected: None,
            open: None,
            inside: None,
            focus,
        }
    };
    finder::open(NAMESPACE, build, cx)
}

pub type Opening = Task<Result<WindowHandle<Menu>>>;

pub struct Menu {
    rows: Vec<Row>,
    at: Point<Pixels>,
    desk: AnyWindowHandle,
    selected: Option<usize>,
    /// The row whose other menu is open, and the row that is selected in it, if the keys are there.
    open: Option<usize>,
    inside: Option<usize>,
    focus: FocusHandle,
}

fn height(rows: &[Row]) -> f32 {
    let high = |row: &Row| match row {
        Row::Item(_) => metrics::DESK_MENU_ROW,
        Row::Line => metrics::DESK_MENU_LINE,
    };
    rows.iter().map(high).sum::<f32>() + 2.0 * (metrics::DESK_MENU_PADDING + metrics::PANEL_BORDER)
}

/// Where a menu of that length starts, so it does not go out of the screen.
fn fitting(start: f32, length: f32, screen: f32) -> f32 {
    let most = screen - length - metrics::DESK_MENU_EDGE;
    start.min(most).max(metrics::DESK_MENU_EDGE)
}

/// The next row that can be chosen, `step` rows away, around the end.
fn next(rows: &[Row], from: Option<usize>, back: bool) -> Option<usize> {
    let count = rows.len();
    let can = |place: &usize| matches!(&rows[*place], Row::Item(item) if !item.disabled);
    let start = from.unwrap_or(if back { 0 } else { count.checked_sub(1)? });
    let places = (1..=count).map(|turn| match back {
        true => (start + count * 2 - turn) % count,
        false => (start + turn) % count,
    });
    places.into_iter().find(can)
}

impl Menu {
    /// Changes what is in the other menu of a row, which takes a while to know.
    pub fn fill(&mut self, place: usize, rows: Vec<Row>, cx: &mut Context<Self>) {
        if let Some(Row::Item(item)) = self.rows.get_mut(place) {
            item.disabled = rows.is_empty();
            item.does = Does::More(rows);
            cx.notify();
        }
    }

    fn inner(&self) -> Option<&Vec<Row>> {
        match self.rows.get(self.open?) {
            Some(Row::Item(Item {
                does: Does::More(rows),
                ..
            })) => Some(rows),
            _ => None,
        }
    }

    fn choose(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) {
        let Does::Act(act) = item.does.clone() else {
            return;
        };
        let desk = self.desk;
        window.remove_window();
        // After this window is gone, so what opens gets the keyboard.
        cx.defer(move |cx| {
            let done = desk.update(cx, |_, window, cx| act(window, cx));
            if let Err(error) = done {
                log::warn!("the desktop of a menu is gone: {error}");
            }
        });
    }

    fn enter(&mut self, place: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Row::Item(item)) = self.rows.get(place).cloned() else {
            return;
        };
        match &item.does {
            _ if item.disabled => {}
            Does::More(rows) => {
                self.inside = next(rows, None, false);
                self.open = Some(place);
                cx.notify();
            }
            Does::Act(_) => self.choose(&item, window, cx),
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let inner = self.inside.and(self.inner().cloned());
        match (event.keystroke.key.as_str(), inner) {
            ("escape" | "left", Some(_)) => (self.inside, self.open) = (None, None),
            ("escape", None) => window.remove_window(),
            (key @ ("up" | "down"), Some(rows)) => {
                self.inside = next(&rows, self.inside, key == "up");
            }
            (key @ ("up" | "down"), None) => {
                self.selected = next(&self.rows, self.selected, key == "up");
                self.open = None;
            }
            ("enter" | "space", Some(rows)) => {
                if let Some(Row::Item(item)) = self.inside.and_then(|place| rows.get(place)) {
                    self.choose(item, window, cx);
                }
            }
            (key @ ("enter" | "space" | "right"), None) => {
                let more = |place: &usize| {
                    matches!(
                        self.rows.get(*place),
                        Some(Row::Item(Item {
                            does: Does::More(_),
                            ..
                        }))
                    )
                };
                let place = self.selected.filter(|place| key != "right" || more(place));
                if let Some(place) = place {
                    self.enter(place, window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn row(&self, place: usize, row: &Row, inner: bool, cx: &Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let Row::Item(item) = row else {
            return div()
                .flex_none()
                .h(px(1.0))
                .my(px((metrics::DESK_MENU_LINE - 1.0) / 2.0))
                .bg(palette.border_strong)
                .into_any_element();
        };
        let more = matches!(item.does, Does::More(_));
        let opens = more && !item.disabled;
        let lit = match inner {
            true => self.inside == Some(place),
            false => self.open == Some(place) || self.selected == Some(place),
        };
        let mark = |icon| {
            Icon::new(icon)
                .with_size(px(metrics::MENU_ICON))
                .text_color(palette.fg_muted)
        };
        h_flex()
            .id((if inner { "inner" } else { "item" }, place))
            .role(Role::MenuItem)
            .aria_label(item.name.clone())
            .flex_none()
            .h(px(metrics::DESK_MENU_ROW))
            .px(px(10.0))
            .gap(px(12.0))
            .rounded(px(metrics::RADIUS_SM))
            .text_color(match item.danger {
                true => palette.danger,
                false => palette.fg,
            })
            .child(div().flex_1().min_w_0().truncate().child(item.name.clone()))
            .children(item.hint.clone().map(|hint| {
                div()
                    .flex_none()
                    .text_size(px(metrics::DESK_MENU_HINT))
                    .text_color(palette.fg_muted)
                    .child(hint)
            }))
            .children(item.checked.then(|| mark(IconName::Check)))
            .children(more.then(|| mark(IconName::ChevronRight)))
            .map(|row| match item.disabled {
                true => row.opacity(metrics::MUTED_OPACITY),
                false => row
                    .when(lit, |row| row.bg(palette.hover))
                    .hover(|style| style.bg(palette.hover))
                    .active(|style| style.bg(palette.pressed)),
            })
            .when(!inner, |row| {
                row.on_hover(cx.listener(move |menu, over, _, cx| {
                    if *over {
                        menu.selected = None;
                        menu.inside = None;
                        menu.open = opens.then_some(place);
                        cx.notify();
                    }
                }))
            })
            .when(!item.disabled && !more, |row| {
                let item = item.clone();
                row.on_click(cx.listener(move |menu, _, window, cx| {
                    menu.choose(&item, window, cx);
                }))
            })
            .into_any_element()
    }

    fn list(
        &self,
        rows: &[Row],
        inner: bool,
        at: Point<Pixels>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let rows = rows.iter().enumerate();
        v_flex()
            .id(if inner { "inner-menu" } else { "menu" })
            .role(Role::Menu)
            .absolute()
            .left(at.x)
            .top(at.y)
            .w(px(metrics::DESK_MENU))
            .p(px(metrics::DESK_MENU_PADDING))
            .rounded(px(metrics::RADIUS_LG))
            .bg(palette.overlay)
            .border(px(metrics::PANEL_BORDER))
            .border_color(palette.border_strong)
            .shadow(palette.shadow.to_vec())
            .text_size(px(metrics::MENU_TEXT))
            // Only what is out of it closes it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .children(rows.map(|(place, row)| self.row(place, row, inner, cx)))
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = window.viewport_size();
        let (wide, high) = (f32::from(screen.width), f32::from(screen.height));
        let at = point(
            px(fitting(self.at.x.into(), metrics::DESK_MENU, wide)),
            px(fitting(self.at.y.into(), height(&self.rows), high)),
        );
        let inner = self.open.zip(self.inner()).map(|(place, rows)| {
            let beside = f32::from(at.x) + metrics::DESK_MENU - metrics::DESK_MENU_OVER;
            let left = match beside + metrics::DESK_MENU + metrics::DESK_MENU_EDGE <= wide {
                true => beside,
                false => f32::from(at.x) - metrics::DESK_MENU + metrics::DESK_MENU_OVER,
            };
            // Its first row is beside the one that opens it.
            let over = height(&self.rows[..place]) - 2.0 * metrics::DESK_MENU_PADDING;
            let top = fitting(f32::from(at.y) + over, height(rows), high);
            self.list(rows, true, point(px(left), px(top)), cx)
        });
        div()
            .size_full()
            .font_family(telaio_ui::Fonts::default().ui_family)
            .text_color(cx.palette().fg)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|menu, event, window, cx| menu.key(event, window, cx)))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.remove_window())
            .on_mouse_down(MouseButton::Right, |_, window, _| window.remove_window())
            .child(self.list(&self.rows, false, at, cx))
            .children(inner)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::{Row, fitting, item, next};

    #[test]
    fn a_menu_stays_in_the_screen() {
        assert_eq!(fitting(100.0, 200.0, 1000.0), 100.0);
        assert_eq!(fitting(900.0, 200.0, 1000.0), 792.0);
        assert_eq!(fitting(2.0, 200.0, 1000.0), 8.0);
        assert_eq!(fitting(50.0, 200.0, 100.0), 8.0, "one that does not fit");
    }

    #[test]
    fn the_arrows_skip_what_cannot_be_chosen() {
        let plain = || Row::from(item("a", |_, _| {}));
        let off = Row::from(item("b", |_, _| {}).disabled(true));
        let rows = [plain(), Row::Line, off, plain()];
        assert_eq!(next(&rows, None, false), Some(0));
        assert_eq!(next(&rows, Some(0), false), Some(3));
        assert_eq!(next(&rows, Some(3), false), Some(0));
        assert_eq!(next(&rows, Some(0), true), Some(3));
        assert_eq!(next(&rows, None, true), Some(3));
        assert_eq!(next(&[], None, false), None);
    }
}
