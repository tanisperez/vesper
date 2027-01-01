//! What shows when the pointer rests on an application: its name, or its windows when it has several, with
//! their pictures if the compositor gives them. It is a popup of the bar that never takes the keyboard.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use image::Frame;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::IconButton;
use vesper_core::bar::Position;
use vesper_system::pictures;

use super::panel::{self, Place};
use super::{Tasks, hinted};
use crate::screens;
use crate::theme::metrics;

/// How long the pointer rests before the first one opens. The next ones open at once.
const OPEN_AFTER: Duration = Duration::from_millis(400);
/// How long it stays when the pointer goes away, enough to reach it.
const CLOSE_AFTER: Duration = Duration::from_millis(180);

/// What the pointer rests on, by its place in the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    App(usize),
    Desktop(usize),
}

impl Target {
    fn name(self, tasks: &Tasks) -> Option<String> {
        match self {
            Target::App(index) => {
                let item = tasks.bar.items().nth(index)?;
                Some(item.shortcut.application.name.clone())
            }
            Target::Desktop(place) => {
                let desktop = tasks.desktops.get(place)?;
                Some(super::bar::desktop_name(place, desktop))
            }
        }
    }

    fn windows(self, tasks: &Tasks) -> Vec<(u64, bool)> {
        match self {
            Target::App(index) => tasks.bar.windows_at(index),
            Target::Desktop(_) => Vec::new(),
        }
    }
}

struct Open {
    target: Target,
    window: WindowHandle<Hint>,
}

/// The only one there is, of all the bars.
#[derive(Default)]
pub struct Hints {
    open: Option<Open>,
    /// The bar and what is under the pointer.
    wanted: Option<(WindowId, Target)>,
    /// What waits to open or to close it.
    waiting: Option<Task<()>>,
}

impl Global for Hints {}

/// The pointer arrived at an application or a desktop.
pub fn enter(target: Target, place: Place, tasks: Entity<Tasks>, window: &Window, cx: &mut App) {
    if panel::any_open(cx) {
        return;
    }
    let bar = window.window_handle();
    let hints = cx.default_global::<Hints>();
    hints.wanted = Some((bar.window_id(), target));
    let wait = match &hints.open {
        Some(open) if open.target == target => return hints.waiting = None,
        Some(_) => Duration::ZERO,
        None => OPEN_AFTER,
    };
    let waiting = cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        let wanted =
            |cx: &mut App| cx.default_global::<Hints>().wanted == Some((bar.window_id(), target));
        if !cx.update(wanted) {
            return;
        }
        // Before it opens, because its size depends on them.
        let asked = bar.update(cx, |_, window, cx| ask(target, tasks.read(cx), window, cx));
        let pictures = match asked {
            Ok(Some(pictures)) => pictures.await,
            _ => Vec::new(),
        };
        if cx.update(wanted) {
            let _ = bar.update(cx, |_, window, cx| {
                open(target, pictures, &place, tasks, window, cx);
            });
        }
    });
    cx.default_global::<Hints>().waiting = Some(waiting);
}

/// The pointer left one of them, maybe for another one that it already reached.
pub fn leave_it(target: Target, window: &Window, cx: &mut App) {
    let left = (window.window_handle().window_id(), target);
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

/// The picture of a window, `None` for the ones that have none.
type Picture = Option<Arc<RenderImage>>;

/// Asks for the pictures of the windows of an application. `None` when they are not going to show.
fn ask(target: Target, tasks: &Tasks, bar: &Window, cx: &App) -> Option<Task<Vec<Picture>>> {
    let windows = target.windows(tasks);
    let screen = bar
        .display(cx)
        .map(|screen| screens::area(&*screen, cx).size.width);
    let room = screen.unwrap_or(bar.viewport_size().width);
    if windows.len() < 2 || cards_size(windows.len()).width > room {
        return None;
    }
    let uuids: Option<Vec<_>> = windows.iter().map(|(id, _)| tasks.uuid(*id)).collect();
    let uuids = uuids?;
    let pixels = |side: f32| (side * bar.scale_factor()).round() as u32;
    let size = (pixels(metrics::PICTURE.0), pixels(metrics::PICTURE.1));
    Some(cx.background_executor().spawn(async move {
        let pictures = pictures::of(uuids, size).await.into_iter();
        let image = |picture| Arc::new(RenderImage::new(vec![Frame::new(picture)]));
        pictures.map(|picture| picture.map(image)).collect()
    }))
}

/// The size of the pictures of that many windows, side by side.
fn cards_size(count: usize) -> Size<Pixels> {
    let count = count as f32;
    let around = 2.0 * (metrics::PICTURE_PADDING + metrics::PANEL_BORDER);
    let gaps = (count - 1.0) * metrics::PICTURE_GAP;
    let (width, height) = metrics::PICTURE_CARD;
    size(px(count * width + gaps + around), px(height + around))
}

/// How wide a text of one line is.
pub fn text_width(text: String, text_size: f32, weight: FontWeight, window: &Window) -> Pixels {
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight,
            ..font(telaio_ui::Fonts::default().ui_family)
        },
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let system = window.text_system();
    let line = system.shape_line(text.into(), px(text_size), &[run], None);
    line.width()
}

fn open(
    target: Target,
    pictures: Vec<Picture>,
    place: &Place,
    tasks: Entity<Tasks>,
    bar: &mut Window,
    cx: &mut App,
) {
    let shown = tasks.read(cx);
    let Some(name) = target.name(shown) else {
        return;
    };
    let windows = target.windows(shown).len();
    // They may have changed meanwhile, and without any picture the list says more.
    let shows = pictures.len() == windows && pictures.iter().any(Option::is_some);
    let pictures = if shows { pictures } else { Vec::new() };
    let room = match windows {
        0 | 1 => {
            let text = text_width(name, metrics::HINT_TEXT, FontWeight::NORMAL, bar);
            let width = text + px(2.0 * (metrics::HINT_PADDING + 1.0));
            gpui_kit::size(width.ceil(), px(metrics::HINT_HEIGHT))
        }
        count if shows => cards_size(count),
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
        cx.new(|cx| Hint::new(target, pictures, room, position, tasks, cx))
    });
    let opening = cx.spawn(async move |cx| {
        let Ok(window) = opened.await else {
            return;
        };
        cx.update(|cx| {
            let hints = cx.default_global::<Hints>();
            hints.open = Some(Open { target, window });
            // The pointer may have left while it opened.
            if hints.wanted.is_none() {
                leave(cx);
            }
        });
    });
    opening.detach();
}

pub struct Hint {
    target: Target,
    /// Of its windows, in their order. Empty when there are none to show.
    pictures: Vec<Picture>,
    size: Size<Pixels>,
    position: Position,
    tasks: Entity<Tasks>,
}

impl Hint {
    fn new(
        target: Target,
        pictures: Vec<Picture>,
        size: Size<Pixels>,
        position: Position,
        tasks: Entity<Tasks>,
        cx: &mut Context<Self>,
    ) -> Self {
        // The windows and the applications may change under it.
        cx.observe(&tasks, |_, _, cx| cx.defer(close)).detach();
        Self {
            target,
            pictures,
            size,
            position,
            tasks,
        }
    }
}

/// A window with its picture.
fn card(
    tasks: &Entity<Tasks>,
    (id, active): (u64, bool),
    title: String,
    picture: Picture,
    hovered: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let palette = cx.palette();
    let group = SharedString::from(format!("window {id}"));
    let (shown, closed) = (tasks.clone(), tasks.clone());
    let close_label = rust_i18n::t!("bar.close_window").into_owned();
    let cross = IconButton::new("button", IconName::X)
        .box_size(metrics::PICTURE_TITLE + 4.0)
        .icon_size(14.0)
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            closed.read(cx).close(id);
        });
    let cross = hinted::button(("close", id as usize), cross, close_label);
    let picture = picture.map(|picture| {
        let size = picture.size(0);
        let (width, height) = (size.width.0 as f32, size.height.0 as f32);
        let scale = (metrics::PICTURE.0 / width).min(metrics::PICTURE.1 / height);
        img(picture)
            .w(px(width * scale))
            .h(px(height * scale))
            .rounded(px(metrics::RADIUS_SM))
            .border_1()
            .border_color(palette.border)
    });
    v_flex()
        .id(("window", id as usize))
        .group(group.clone())
        .role(Role::Button)
        .aria_label(title.clone())
        .flex_none()
        .w(px(metrics::PICTURE_CARD.0))
        .h(px(metrics::PICTURE_CARD.1))
        .p(px(metrics::PICTURE_PADDING))
        .gap(px(metrics::PICTURE_PADDING))
        .rounded(px(metrics::RADIUS_MD))
        .when(active, |card| {
            card.bg(palette.accent_subtle)
                .text_color(palette.accent_text)
        })
        .when(!active && hovered, |card| {
            card.hover(|style| style.bg(palette.hover))
        })
        .child(
            h_flex()
                .h(px(metrics::PICTURE_TITLE))
                .gap(px(metrics::PICTURE_PADDING))
                .child(div().flex_1().min_w_0().truncate().child(title))
                .child(
                    div()
                        .invisible()
                        .when(hovered, |cross| {
                            cross.group_hover(group, |style| style.visible())
                        })
                        .child(cross),
                ),
        )
        .child(
            h_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .children(picture),
        )
        .on_click(move |_, _, cx| {
            shown.read(cx).activate(id);
            close(cx);
        })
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
        let windows = self.target.windows(tasks);
        let name = self.target.name(tasks).unwrap_or_default();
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
        } else if self.pictures.len() == windows.len() {
            let cards = windows.into_iter().zip(&self.pictures);
            let cards = cards.map(|(window, picture)| {
                let title = Some(tasks.title(window.0)).filter(|title| !title.is_empty());
                let title = title.unwrap_or_else(|| name.clone());
                card(&self.tasks, window, title, picture.clone(), hovered, cx)
            });
            frame
                .flex_row()
                .rounded(px(metrics::RADIUS_LG))
                .p(px(metrics::PICTURE_PADDING))
                .gap(px(metrics::PICTURE_GAP))
                .children(cards)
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
