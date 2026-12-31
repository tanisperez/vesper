//! What shows when the pointer rests on an application: its name, or its windows when it has several. It
//! is a popup of the bar that never takes the keyboard.

use std::time::Duration;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::PaletteExt as _;
use vesper_core::bar::Position;

use super::Tasks;
use super::panel::{self, Place};
use crate::theme::metrics;

/// How long the pointer rests before the first one opens. The next ones open at once.
const OPEN_AFTER: Duration = Duration::from_millis(400);
/// How long it stays when the pointer goes away, enough to reach it.
const CLOSE_AFTER: Duration = Duration::from_millis(180);

struct Open {
    /// The application, by its place in the bar.
    index: usize,
    window: WindowHandle<Hint>,
}

/// The only one there is, of all the bars.
#[derive(Default)]
pub struct Hints {
    open: Option<Open>,
    /// The bar and the application under the pointer.
    wanted: Option<(WindowId, usize)>,
    /// What waits to open or to close it.
    waiting: Option<Task<()>>,
}

impl Global for Hints {}

/// The pointer arrived at an application.
pub fn enter(index: usize, place: Place, tasks: Entity<Tasks>, window: &Window, cx: &mut App) {
    if panel::any_open(cx) {
        return;
    }
    let bar = window.window_handle();
    let hints = cx.default_global::<Hints>();
    hints.wanted = Some((bar.window_id(), index));
    let wait = match &hints.open {
        Some(open) if open.index == index => return hints.waiting = None,
        Some(_) => Duration::ZERO,
        None => OPEN_AFTER,
    };
    let waiting = cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(|cx| {
            let wanted = cx.default_global::<Hints>().wanted;
            if wanted == Some((bar.window_id(), index)) {
                let _ = bar.update(cx, |_, window, cx| open(index, &place, tasks, window, cx));
            }
        });
    });
    cx.default_global::<Hints>().waiting = Some(waiting);
}

/// The pointer is not over that bar. gpui does not tell it to the application that had it.
pub fn left_bar(window: &Window, cx: &mut App) {
    let bar = window.window_handle().window_id();
    let hints = cx.try_global::<Hints>();
    if hints.is_some_and(|hints| hints.wanted.is_some_and(|(wanted, _)| wanted == bar)) {
        cx.defer(leave);
    }
}

/// The pointer left an application, maybe for another one that it already reached.
pub fn leave_app(index: usize, window: &Window, cx: &mut App) {
    let left = (window.window_handle().window_id(), index);
    if cx.default_global::<Hints>().wanted == Some(left) {
        leave(cx);
    }
}

/// The pointer is not over the bar nor over an application.
fn leave(cx: &mut App) {
    let hints = cx.default_global::<Hints>();
    hints.wanted = None;
    if hints.open.is_none() {
        hints.waiting = None;
        return;
    }
    let waiting = cx.spawn(async move |cx| {
        cx.background_executor().timer(CLOSE_AFTER).await;
        cx.update(|cx| {
            let open = cx.default_global::<Hints>().open.as_ref();
            let Some(window) = open.map(|open| open.window) else {
                return;
            };
            let inside = window.update(cx, |_, window, _| window.is_window_hovered());
            if !inside.unwrap_or_default() {
                close(cx);
            }
        });
    });
    cx.default_global::<Hints>().waiting = Some(waiting);
}

/// Closes it, until the pointer arrives at an application again.
pub fn close(cx: &mut App) {
    let hints = cx.default_global::<Hints>();
    hints.wanted = None;
    let open = hints.open.take();
    if let Some(open) = open {
        // Later, because a window cannot be reached while it answers its own click.
        cx.defer(move |cx| {
            let _ = open
                .window
                .update(cx, |_, window, _| window.remove_window());
        });
    }
}

fn open(index: usize, place: &Place, tasks: Entity<Tasks>, bar: &mut Window, cx: &mut App) {
    let shown = tasks.read(cx);
    let Some(name) = shown
        .bar
        .items()
        .nth(index)
        .map(|item| item.shortcut.application.name.clone())
    else {
        return;
    };
    let windows = shown.bar.windows_at(index).len();
    let room = match windows {
        0 | 1 => {
            let run = TextRun {
                len: name.len(),
                font: font(telaio_ui::Fonts::default().ui_family),
                color: Hsla::default(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let size = px(metrics::HINT_TEXT);
            let line = bar
                .text_system()
                .shape_line(name.into(), size, &[run], None);
            let width = line.width() + px(2.0 * (metrics::HINT_PADDING + 1.0));
            gpui_kit::size(width.ceil(), px(metrics::HINT_HEIGHT))
        }
        count => {
            let rows = count.min(metrics::HINT_ROWS) as f32 * metrics::PANEL_ROW;
            let height = rows + 2.0 * (metrics::PANEL_PADDING / 2.0 + metrics::PANEL_BORDER);
            gpui_kit::size(px(metrics::HINT_WIDTH), px(height))
        }
    };
    if let Some(old) = cx.default_global::<Hints>().open.take() {
        cx.defer(move |cx| {
            let _ = old.window.update(cx, |_, window, _| window.remove_window());
        });
    }
    let position = place.position;
    let options = panel::options(place, room, bar, false);
    let opened = cx.open_window(options, move |_, cx| {
        cx.new(|cx| Hint::new(index, room, position, tasks, cx))
    });
    let opening = cx.spawn(async move |cx| {
        let Ok(window) = opened.await else {
            return;
        };
        cx.update(|cx| {
            let hints = cx.default_global::<Hints>();
            hints.open = Some(Open { index, window });
            // The pointer may have left while it opened.
            if hints.wanted.is_none() {
                leave(cx);
            }
        });
    });
    opening.detach();
}

pub struct Hint {
    index: usize,
    size: Size<Pixels>,
    position: Position,
    tasks: Entity<Tasks>,
}

impl Hint {
    fn new(
        index: usize,
        size: Size<Pixels>,
        position: Position,
        tasks: Entity<Tasks>,
        cx: &mut Context<Self>,
    ) -> Self {
        // The windows and the applications may change under it.
        cx.observe(&tasks, |_, _, cx| cx.defer(close)).detach();
        Self {
            index,
            size,
            position,
            tasks,
        }
    }
}

impl Render for Hint {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let hovered = window.is_window_hovered();
        if !hovered {
            // It draws again when the pointer leaves it.
            let wanted = cx.default_global::<Hints>().wanted;
            if wanted.is_none() {
                cx.defer(leave);
            }
        }
        let tasks = self.tasks.read(cx);
        let windows = tasks.bar.windows_at(self.index);
        let name = tasks.bar.items().nth(self.index);
        let name = name.map(|item| item.shortcut.application.name.clone());
        let name = name.unwrap_or_default();
        let frame = v_flex()
            .size_full()
            .bg(palette.overlay)
            .border(px(metrics::PANEL_BORDER))
            .border_color(palette.border_strong)
            .shadow(palette.shadow.clone());
        let content = if windows.len() < 2 {
            frame
                .rounded(px(metrics::RADIUS_SM))
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .child(name)
                .into_any_element()
        } else {
            let rows = windows.into_iter().map(|(id, active)| {
                let title = tasks.title(id);
                let title = if title.is_empty() {
                    name.clone()
                } else {
                    title
                };
                let all = self.tasks.clone();
                h_flex()
                    .id(("window", id as usize))
                    .role(Role::Button)
                    .aria_label(title.clone())
                    .flex_none()
                    .h(px(metrics::PANEL_ROW))
                    .px(px(metrics::PANEL_PADDING))
                    .rounded(px(metrics::RADIUS_SM))
                    .when(active, |row| {
                        row.bg(palette.accent_subtle)
                            .text_color(palette.accent_text)
                    })
                    .when(!active && hovered, |row| {
                        row.hover(|style| style.bg(palette.hover))
                    })
                    .child(div().truncate().child(title))
                    .on_click(move |_, _, cx| {
                        all.read(cx).activate(id);
                        close(cx);
                    })
            });
            frame
                .id("windows")
                .rounded(px(metrics::RADIUS_LG))
                .p(px(metrics::PANEL_PADDING / 2.0))
                .overflow_y_scroll()
                .children(rows)
                .into_any_element()
        };
        let near = px(metrics::PANEL_GAP);
        let space = div()
            .size_full()
            .px(px(metrics::PANEL_SHADOW_SIDE))
            .font_family(telaio_ui::Fonts::default().ui_family)
            .text_size(px(metrics::HINT_TEXT))
            .text_color(palette.fg);
        let content = div().w(self.size.width).h(self.size.height).child(content);
        match self.position {
            Position::Top => space.pt(near).child(content),
            Position::Bottom => space
                .flex()
                .flex_col()
                .justify_end()
                .pb(near)
                .child(content),
        }
    }
}
