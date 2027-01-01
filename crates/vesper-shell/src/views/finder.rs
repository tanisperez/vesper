//! The pieces of a window where the user types and chooses with the arrows: the launcher, and what was copied.

use std::time::Instant;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{KeyCap, ScrollbarOverlay, edit_menu_area, no_input_menu};
use telaio_ui::{PaletteExt as _, ThemeChoice};

use super::{panel, start};
use crate::state::finder::{List, Row};
use crate::state::settings::Settings;
use crate::theme::metrics;

/// Opens it over the whole screen, so a click out of it is of this window too, and closes it.
pub fn open<V: Render>(
    namespace: &'static str,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
    cx: &mut App,
) -> Task<Result<WindowHandle<V>>> {
    let asked = Instant::now();
    panel::close(cx);
    let options = WindowOptions {
        titlebar: None,
        focus: true,
        window_bounds: Some(WindowBounds::Windowed(Bounds::default())),
        app_id: Some(vesper_cli::IDENTITY.app_id.to_string()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: namespace.to_string(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
            exclusive_zone: Some(px(-1.0)),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            ..Default::default()
        }),
        ..Default::default()
    };
    let choice = cx.global::<Settings>().theme;
    let opened = cx.open_window(options, move |window, cx| {
        choice.apply(Some(window), cx);
        telaio_app::window::follow_system_appearance(window, |cx| {
            cx.global::<Settings>().theme == ThemeChoice::System
        });
        window.on_next_frame(move |_, _| {
            log::debug!("{namespace} opened in {:?}", asked.elapsed());
        });
        cx.new(|cx| build(window, cx))
    });
    cx.spawn(async move |_| opened.await)
}

/// Where the user types.
pub fn field(input: &Entity<InputState>, icon: IconName, cx: &App) -> Div {
    let palette = cx.palette();
    h_flex()
        .flex_none()
        .h(px(metrics::LAUNCHER_FIELD))
        .px(px(18.0))
        .gap(px(12.0))
        .border_b_1()
        .border_color(palette.border)
        .child(
            Icon::new(icon)
                .with_size(px(19.0))
                .text_color(palette.fg_muted),
        )
        .child(
            edit_menu_area(input).flex_1().min_w_0().child(
                Input::new(input)
                    .context_menu(no_input_menu())
                    .appearance(false)
                    .text_size(px(metrics::LAUNCHER_FIELD_TEXT))
                    .p_0(),
            ),
        )
}

pub fn has_selection(input: &Entity<InputState>, window: &mut Window, cx: &mut App) -> bool {
    input.update(cx, |input, cx| {
        let selection = input.selected_text_range(true, window, cx);
        selection.is_some_and(|selection| !selection.range.is_empty())
    })
}

/// The name of a part of the list.
pub fn title(text: String, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(metrics::LAUNCHER_TITLE))
        .px(px(10.0))
        .text_size(px(metrics::PANEL_SECTION_TEXT))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.palette().fg_muted)
        .child(text)
}

/// A line of the list, without what it has. With `points` the one under the pointer is marked.
pub fn line(
    place: usize,
    name: impl Into<SharedString>,
    selected: bool,
    points: bool,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    h_flex()
        .id(("line", place))
        .role(Role::Button)
        .aria_label(name.into())
        .aria_selected(selected)
        .flex_none()
        .h(px(metrics::LAUNCHER_LINE))
        .px(px(10.0))
        .gap(px(12.0))
        .rounded(px(metrics::RADIUS_MD))
        .map(|row| match selected {
            true => row.bg(palette.accent_subtle),
            false if points => row
                .hover(|style| style.bg(palette.hover))
                .active(|style| style.bg(palette.pressed)),
            false => row,
        })
}

/// Only the rows that are seen, in the place that they have in the whole list.
pub fn rows<I: Copy + PartialEq, T>(
    list: &List<I, T>,
    scroll: &ScrollHandle,
    draw: impl Fn(usize, &Row<I, T>) -> AnyElement,
) -> Div {
    let from = -f32::from(scroll.offset().y);
    // The list may be shorter than before, and gpui moves it back after this.
    let last = (list.height() - metrics::LAUNCHER_LIST).max(0.0);
    let (rows, top) = list.seen(from.clamp(0.0, last), metrics::LAUNCHER_LIST);
    let rows = rows.map(|row| draw(list.line_at(row).unwrap_or_default(), list.row(row)));
    div()
        .relative()
        .h(px(list.height()))
        .child(v_flex().absolute().top(px(top)).w_full().children(rows))
}

/// Moves the list until the selected line is seen.
pub fn reveal<I: Copy + PartialEq, T>(list: &List<I, T>, scroll: &ScrollHandle) {
    let from = -f32::from(scroll.offset().y);
    if let Some(from) = list.reveal(from, metrics::LAUNCHER_LIST) {
        scroll.set_offset(point(px(0.0), px(-from)));
    }
}

/// The place of the list, with its scrollbar.
pub fn scrolled(content: impl IntoElement, scroll: &ScrollHandle) -> Div {
    div()
        .relative()
        .min_h_0()
        .child(
            div()
                .id("list")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(
                    div()
                        .pl(px(metrics::PANEL_PADDING))
                        .pr(px(metrics::SCROLLBAR_GUTTER))
                        .child(content),
                ),
        )
        .child(ScrollbarOverlay::new(scroll))
}

/// What the window says when the list is empty.
pub fn nothing(text: String, cx: &App) -> Div {
    h_flex()
        .h(px(metrics::LAUNCHER_LIST))
        .justify_center()
        .text_size(px(14.0))
        .text_color(cx.palette().fg_muted)
        .child(text)
}

/// What is selected, what Enter does with it, and the button of everything else.
pub fn footer(
    left: String,
    verb: Option<String>,
    more: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let verb = verb.map(|verb| {
        h_flex()
            .gap(px(8.0))
            .child(
                div()
                    .text_color(palette.fg)
                    .font_weight(FontWeight::MEDIUM)
                    .child(verb),
            )
            .child(KeyCap::new(t!("start.enter").into_owned()).small())
    });
    let more = more.map(|more| {
        h_flex()
            .gap(px(8.0))
            .child(div().w(px(1.0)).h(px(16.0)).bg(palette.border_strong))
            .child(
                h_flex()
                    .id("actions")
                    .role(Role::Button)
                    .px(px(6.0))
                    .h(px(26.0))
                    .gap(px(6.0))
                    .rounded(px(metrics::RADIUS_SM))
                    .hover(|style| style.bg(palette.hover))
                    .child(t!("launcher.actions").into_owned())
                    .child(KeyCap::new("Ctrl").small())
                    .child(KeyCap::new("K").small())
                    .on_click(more),
            )
    });
    h_flex()
        .flex_none()
        .h(px(metrics::LAUNCHER_FOOTER))
        .px(px(14.0))
        .gap(px(8.0))
        .bg(palette.surface)
        .border_t_1()
        .border_color(palette.border)
        .rounded_b(px(metrics::RADIUS_LG))
        .text_size(px(metrics::PANEL_SECTION_TEXT))
        .text_color(palette.fg_muted)
        .child(start::star(16.0, palette.accent_text))
        .child(div().flex_1().min_w_0().truncate().child(left))
        .children(verb)
        .children(more)
}

/// The menu of actions, over the end of the window.
pub fn menu(
    name: Option<String>,
    acts: impl IntoIterator<Item = AnyElement>,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let name = name.map(|name| {
        h_flex()
            .h(px(28.0))
            .px(px(10.0))
            .text_size(px(metrics::PANEL_SECTION_TEXT))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.fg_muted)
            .child(div().truncate().child(name))
    });
    v_flex()
        .id("menu")
        .role(Role::Menu)
        .occlude()
        .absolute()
        .right(px(10.0))
        .bottom(px(metrics::LAUNCHER_FOOTER + 10.0))
        .w(px(metrics::LAUNCHER_MENU))
        .p(px(6.0))
        .rounded(px(metrics::RADIUS_LG))
        .border_1()
        .border_color(palette.border_strong)
        .bg(palette.overlay)
        .shadow(palette.shadow.clone())
        .children(name)
        .children(acts)
}

pub fn act(
    place: usize,
    selected: bool,
    name: String,
    keys: Vec<String>,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let keys = keys.into_iter().map(|key| KeyCap::new(key).small());
    h_flex()
        .id(("act", place))
        .role(Role::MenuItem)
        .h(px(metrics::PANEL_ROW))
        .px(px(10.0))
        .justify_between()
        .rounded(px(metrics::RADIUS_SM))
        .map(|row| match selected {
            true => row.bg(palette.accent_subtle),
            false => row.hover(|style| style.bg(palette.hover)),
        })
        .child(name)
        .child(h_flex().gap(px(3.0)).children(keys))
}

/// The window itself: its parts go inside.
pub fn frame(id: &'static str, label: String, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let (width, height) = metrics::LAUNCHER;
    v_flex()
        .id(id)
        .role(Role::Dialog)
        .aria_label(label)
        .relative()
        .w(px(width))
        .h(px(height))
        .rounded(px(metrics::RADIUS_LG))
        .border_1()
        .border_color(palette.border_strong)
        .bg(palette.overlay)
        .shadow(palette.shadow.clone())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// A little over the middle of the screen, and whole in a low one.
pub fn placed(frame: impl IntoElement, window: &Window, cx: &App) -> Div {
    let free = f32::from(window.viewport_size().height) - metrics::LAUNCHER.1;
    div()
        .size_full()
        .flex()
        .justify_center()
        .items_start()
        .pt(px((free.max(0.0) * metrics::LAUNCHER_TOP).round()))
        .font_family(telaio_ui::Fonts::default().ui_family)
        .text_size(px(metrics::PANEL_TEXT))
        .text_color(cx.palette().fg)
        .child(frame)
}
