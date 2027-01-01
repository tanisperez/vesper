//! What the panels of the bar share: each one is a popup window next to its button, with only one open
//! at a time. The compositor closes it with a click on any other program.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{Slider, SliderState, switch_halo};
use vesper_core::bar::{Position, Shape};

use crate::theme::metrics;

/// The panels there are, in the order of their buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Start,
    Wifi,
    Bluetooth,
    Sound,
    Battery,
    Calendar,
    /// Not a panel: its button changes the layout.
    Keyboard,
    Notices,
    /// The ones of the right button, which have no button of their own.
    Menu,
}

impl Kind {
    /// The ones with a button.
    pub const COUNT: usize = Kind::Notices as usize + 1;
}

struct Open {
    kind: Kind,
    /// The bar it belongs to.
    bar: WindowId,
    /// `None` until its window exists.
    window: Option<AnyWindowHandle>,
    _opening: Task<()>,
}

/// The open panel, of all the bars.
#[derive(Default)]
pub struct Panels(Option<Open>);

impl Global for Panels {}

/// Where a panel goes.
#[derive(Clone, Copy)]
pub struct Place {
    pub button: Bounds<Pixels>,
    pub position: Position,
    pub shape: Shape,
    /// How high the bar is, which is not all of its window when its icons grow.
    pub height: Pixels,
    /// What sticks out of the bar there.
    pub out: Pixels,
    /// What the window of the bar has between the bar and the edge of the screen, and at its sides.
    pub edge: Pixels,
    pub side: Pixels,
}

/// Whether the bar of `window` has that panel open.
pub fn is_open(kind: Kind, window: &Window, cx: &App) -> bool {
    let open = cx
        .try_global::<Panels>()
        .and_then(|panels| panels.0.as_ref());
    open.is_some_and(|open| open.kind == kind && open.bar == window.window_handle().window_id())
}

/// Whether any bar has a panel open.
pub fn any_open(cx: &App) -> bool {
    let panels = cx.try_global::<Panels>();
    panels.is_some_and(|panels| panels.0.is_some())
}

/// Whether any bar has that panel open.
pub fn shows(kind: Kind, cx: &App) -> bool {
    let panels = cx.try_global::<Panels>();
    let open = panels.and_then(|panels| panels.0.as_ref());
    open.is_some_and(|open| open.kind == kind)
}

/// Closes the open panel.
pub fn close(cx: &mut App) {
    let open = cx.default_global::<Panels>().0.take();
    if let Some(window) = open.and_then(|open| open.window) {
        // Later, because a window cannot be reached while it answers its own key or click.
        cx.defer(move |cx| {
            // It fails when the compositor closed it before.
            let _ = window.update(cx, |_, window, _| window.remove_window());
        });
    }
}

/// Closes that panel, or opens it in place of the open one. `size` has the width of the panel and the most
/// height that it may take.
pub fn toggle<V: Render>(
    kind: Kind,
    place: &Place,
    size: Size<Pixels>,
    window: &Window,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    let was_open = is_open(kind, window, cx);
    close(cx);
    if !was_open {
        open(kind, place, size, window, cx, build);
    }
}

/// Opens a panel in place of the open one.
pub fn open<V: Render>(
    kind: Kind,
    place: &Place,
    size: Size<Pixels>,
    window: &Window,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    close(cx);
    let bar = window.window_handle();
    let opened = cx.open_window(options(place, size, window, true), move |window, cx| {
        let view = build(window, cx);
        let own = window.window_handle();
        if let Some(open) = &mut cx.default_global::<Panels>().0 {
            open.window = Some(own);
        }
        cx.observe_release(&view, move |_, cx| {
            let open = cx.default_global::<Panels>().0.as_ref();
            if open.is_some_and(|open| open.window == Some(own)) {
                cx.global_mut::<Panels>().0 = None;
            }
        })
        .detach();
        view
    });
    let opening = cx.spawn(async move |cx| {
        if let Err(error) = opened.await {
            log::warn!("could not open the panel: {error}");
            cx.update(close);
        }
    });
    cx.default_global::<Panels>().0 = Some(Open {
        kind,
        bar: bar.window_id(),
        window: None,
        _opening: opening,
    });
}

/// Where a panel of that width starts in the bar.
pub fn left(place: &Place, width: Pixels, bar: &Window) -> Pixels {
    // The ends of a floating bar are already away from the edge.
    let inset = match place.shape {
        Shape::Full => metrics::PANEL_GAP,
        Shape::Floating => place.side.into(),
    };
    let bar = bar.viewport_size().width.into();
    let center = place.button.center().x.into();
    px(metrics::panel_left(bar, center, width.into(), inset))
}

/// The popup of a bar. With `grab` it takes the keyboard, and a click out of it closes it.
pub fn options(place: &Place, panel: Size<Pixels>, bar: &Window, grab: bool) -> WindowOptions {
    let left = left(place, panel.width, bar);
    let taken = place.height + place.out;
    let top = match place.position {
        Position::Top => place.edge,
        Position::Bottom => bar.viewport_size().height - place.edge - taken,
    };
    let (anchor, gravity) = match place.position {
        Position::Top => (PopupAnchor::BottomLeft, PopupGravity::BottomRight),
        Position::Bottom => (PopupAnchor::TopLeft, PopupGravity::TopRight),
    };
    let window = size(
        panel.width + px(2.0 * metrics::PANEL_SHADOW_SIDE),
        panel.height + px(metrics::PANEL_GAP + metrics::PANEL_SHADOW_FAR),
    );
    WindowOptions {
        titlebar: None,
        focus: grab,
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            Point::default(),
            window,
        ))),
        app_id: Some(vesper_cli::IDENTITY.app_id.to_string()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::AnchoredPopup(PopupOptions {
            parent: bar.window_handle(),
            anchor_rect: Bounds::new(point(left, top), size(px(1.0), taken)),
            anchor,
            gravity,
            // The shadow may leave the screen; the panel never does.
            constraint_adjustment: PopupConstraintAdjustment::empty(),
            offset: point(px(-metrics::PANEL_SHADOW_SIDE), px(0.0)),
            grab,
        }),
        ..Default::default()
    }
}

/// The window of a panel: `content` under its title, next to the bar. What the panel does not fill is
/// transparent, and a click there closes it, as Escape does.
pub fn frame(
    title: String,
    actions: impl IntoElement,
    content: impl IntoElement,
    position: Position,
    focus: &FocusHandle,
    cx: &App,
) -> Div {
    let content = v_flex()
        .child(
            h_flex()
                .flex_none()
                .h(px(metrics::PANEL_HEADER))
                .pl(px(2.0 * metrics::PANEL_PADDING))
                .pr(px(14.0))
                .justify_between()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(actions),
        )
        .child(
            div()
                .id("content")
                .max_h(px(metrics::PANEL_MAX_CONTENT))
                .overflow_y_scroll()
                .px(px(metrics::PANEL_PADDING))
                .pb(px(metrics::PANEL_PADDING_BOTTOM))
                .child(content),
        );
    window(content, position, focus, cx)
}

/// The window of a panel that has no title.
pub fn window(content: impl IntoElement, position: Position, focus: &FocusHandle, cx: &App) -> Div {
    let panel = surface(cx).rounded(px(metrics::RADIUS_LG)).child(content);
    space(panel, metrics::PANEL_GAP, position, focus, cx)
}

/// What a panel or a menu is drawn on.
pub fn surface(cx: &App) -> Div {
    let palette = cx.palette();
    v_flex()
        .w_full()
        .bg(palette.overlay)
        .border(px(metrics::PANEL_BORDER))
        .border_color(palette.border_strong)
        .shadow(palette.shadow.clone())
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// The window around it, `gap` away from the bar.
pub fn space(
    content: impl IntoElement,
    gap: f32,
    position: Position,
    focus: &FocusHandle,
    cx: &App,
) -> Div {
    let fonts = telaio_ui::Fonts::default();
    let (near, far) = (px(gap), px(metrics::PANEL_SHADOW_FAR));
    v_flex()
        .track_focus(focus)
        .size_full()
        .px(px(metrics::PANEL_SHADOW_SIDE))
        .map(|space| match position {
            Position::Top => space.pt(near).pb(far).justify_start(),
            Position::Bottom => space.pt(far).pb(near).justify_end(),
        })
        .font_family(fonts.ui_family)
        .text_size(px(metrics::PANEL_TEXT))
        .text_color(cx.palette().fg)
        .on_mouse_down(MouseButton::Left, |_, _, cx| close(cx))
        .on_key_down(|event, _, cx| {
            if event.keystroke.key == "escape" {
                close(cx);
            }
        })
        .child(content)
}

/// The name of a part of a panel.
pub fn section(name: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px(px(metrics::PANEL_PADDING))
        .pt(px(8.0))
        .pb(px(4.0))
        .text_size(px(metrics::PANEL_SECTION_TEXT))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.palette().fg_muted)
        .child(name.into())
}

/// What a row says at its end.
pub fn end(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_none()
        .text_size(px(metrics::PANEL_SECTION_TEXT))
        .text_color(cx.palette().fg_muted)
        .child(text.into())
}

/// What a panel says when it has nothing to show.
pub fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px(px(metrics::PANEL_PADDING))
        .py(px(4.0))
        .text_color(cx.palette().fg_muted)
        .child(text.into())
}

/// The switch of the header.
pub fn switch(
    label: String,
    on: bool,
    disabled: bool,
    cx: &App,
    change: impl Fn(bool, &mut App) + 'static,
) -> Stateful<Div> {
    let switch = Switch::new("switch")
        .checked(on)
        .disabled(disabled)
        .on_click(move |on, _, cx| change(*on, cx));
    switch_halo("switch-halo", switch, &cx.palette()).aria_label(label)
}

/// A line of a list. The one in use is marked.
pub fn row(
    id: impl Into<ElementId>,
    icon: impl IntoElement,
    name: &str,
    detail: Option<String>,
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let color = if selected {
        palette.accent_text
    } else {
        palette.fg_muted
    };
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(name.to_string())
        .aria_selected(selected)
        .flex_none()
        .h(px(match detail {
            Some(_) => metrics::PANEL_ROW_TALL,
            None => metrics::PANEL_ROW,
        }))
        .px(px(metrics::PANEL_PADDING))
        .gap(px(10.0))
        .rounded(px(metrics::RADIUS_SM))
        .when(selected, |row| row.bg(palette.accent_subtle))
        .when(!selected, |row| row.hover(|style| style.bg(palette.hover)))
        .child(div().flex_none().text_color(color).child(icon))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(name.to_string()))
                .children(detail.map(|detail| {
                    div()
                        .truncate()
                        .text_size(px(metrics::PANEL_DETAIL_TEXT))
                        .text_color(palette.fg_muted)
                        .child(detail)
                })),
        )
        .when(selected, |row| {
            row.child(
                Icon::new(IconName::Check)
                    .with_size(px(16.0))
                    .text_color(palette.accent_text),
            )
        })
}

/// A line of a list without an icon. The one in use is marked.
pub fn choice(id: impl Into<ElementId>, name: String, selected: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(name.clone())
        .aria_selected(selected)
        .flex_none()
        .h(px(metrics::PANEL_ROW))
        .px(px(metrics::PANEL_PADDING))
        .justify_between()
        .rounded(px(metrics::RADIUS_SM))
        .when(selected, |row| row.bg(palette.accent_subtle))
        .when(!selected, |row| row.hover(|style| style.bg(palette.hover)))
        .child(div().truncate().child(name))
        .when(selected, |row| {
            row.child(
                Icon::new(IconName::Check)
                    .with_size(px(16.0))
                    .text_color(palette.accent_text),
            )
        })
}

/// A slider from 0 to 100, after its icon and with its number.
pub fn slider(
    icon: impl IntoElement,
    label: impl Into<SharedString>,
    state: &Entity<SliderState>,
    cx: &App,
) -> Div {
    let percent = state.read(cx).value().end().round();
    h_flex()
        .flex_none()
        .h(px(metrics::PANEL_SLIDER_HEIGHT))
        .px(px(metrics::PANEL_PADDING))
        .gap(px(12.0))
        .text_color(cx.palette().fg_muted)
        .child(icon)
        .child(
            div()
                .flex_1()
                .child(Slider::new(state).accessibility_label(label)),
        )
        .child(
            div()
                .flex_none()
                .w(px(metrics::PANEL_SLIDER_NUMBER))
                .text_size(px(metrics::PANEL_SECTION_TEXT))
                .text_right()
                .child(t!("bar.percent", percent = percent).into_owned()),
        )
}
