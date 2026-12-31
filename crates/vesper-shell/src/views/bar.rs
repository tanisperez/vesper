//! The bar: the applications, the battery and the clock.

use std::cell::Cell;
use std::rc::Rc;

use chrono::{DateTime, Local, Timelike as _};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, h_flex};
use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use vesper_core::bar::{HEIGHT, Position, Shape};
use vesper_core::battery::{Battery, Level};
use vesper_core::calendar::MAX_WEEKS;
use vesper_core::clock;
use vesper_system::power;

use super::Tasks;
use super::calendar::Calendar;
use super::panel::{self, Kind, Panels};
use crate::state::settings::Settings;
use crate::state::taskbar::Item;
use crate::state::{date, locale};
use crate::theme::metrics;

/// The name the compositor sees, for its own rules.
const NAMESPACE: &str = "vesper-bar";

/// The window of the bar on a screen. The compositor keeps the other windows out of its place.
pub fn window_options(
    settings: &Settings,
    display: Option<DisplayId>,
    apps: usize,
    battery: bool,
) -> WindowOptions {
    let edge = match settings.position {
        Position::Top => Anchor::TOP,
        Position::Bottom => Anchor::BOTTOM,
    };
    // Without a width of its own, the compositor stretches it between both sides.
    let (anchor, width) = match settings.shape {
        Shape::Full => (edge | Anchor::LEFT | Anchor::RIGHT, 0.0),
        Shape::Floating => (edge, metrics::floating_width(apps, battery)),
    };
    let margin = px(settings.shape.margin());
    WindowOptions {
        titlebar: None,
        focus: false,
        display_id: display,
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(width), px(HEIGHT)),
        ))),
        app_id: Some(vesper_cli::IDENTITY.app_id.to_string()),
        window_background: match settings.shape {
            Shape::Full => WindowBackgroundAppearance::Opaque,
            Shape::Floating => WindowBackgroundAppearance::Transparent,
        },
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: NAMESPACE.to_string(),
            layer: Layer::Top,
            anchor,
            exclusive_zone: Some(px(HEIGHT)),
            margin: Some((margin, margin, margin, margin)),
            // A click on the bar never takes the keyboard from the window in use.
            keyboard_interactivity: KeyboardInteractivity::None,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The view of the bar.
pub struct Bar {
    position: Position,
    shape: Shape,
    tasks: Entity<Tasks>,
    battery: Option<Battery>,
    now: DateTime<Local>,
    /// Where the clock was drawn, for its panel.
    clock: Rc<Cell<Bounds<Pixels>>>,
    _minutes: Task<()>,
}

impl Bar {
    pub fn new(
        settings: &Settings,
        tasks: Entity<Tasks>,
        battery: Option<Battery>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&tasks, window, |bar, _, window, cx| {
            bar.fit(window, cx);
            cx.notify();
        })
        .detach();
        // The button of the open panel stays lit.
        cx.observe_global::<Panels>(|_, cx| cx.notify()).detach();
        Self {
            position: settings.position,
            shape: settings.shape,
            tasks,
            battery,
            now: Local::now(),
            clock: Rc::default(),
            _minutes: every_minute(cx),
        }
    }

    /// Gives a floating bar the width of what it shows. The compositor decides the one of a full bar.
    fn fit(&self, window: &mut Window, cx: &App) {
        if self.shape == Shape::Full {
            return;
        }
        let apps = self.tasks.read(cx).bar.len();
        let width = px(metrics::floating_width(apps, self.battery.is_some()));
        if window.viewport_size().width != width {
            window.resize(size(width, px(HEIGHT)));
        }
    }

    fn app(&self, index: usize, item: &Item, hovered: bool, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let picture = match &item.shortcut.icon {
            Some(icon) => img(icon.clone())
                .size(px(metrics::APP_ICON))
                .into_any_element(),
            None => Icon::new(IconName::AppWindow)
                .with_size(px(metrics::APP_ICON))
                .text_color(palette.fg_muted)
                .into_any_element(),
        };
        let name = &item.shortcut.application.name;
        let label = match item.windows {
            0 => name.clone(),
            count => format!("{name}, {}", locale::plural("bar.windows", count)),
        };
        let (click, another) = (self.tasks.clone(), self.tasks.clone());
        div()
            .id(("app", index))
            .role(Role::Button)
            .aria_label(label)
            .relative()
            .flex_none()
            .w(px(metrics::APP_BUTTON_WIDTH))
            .h(px(metrics::APP_BUTTON_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(metrics::RADIUS_MD))
            .when(item.active, |button| button.bg(palette.pressed))
            .when(hovered && !item.active, |button| {
                button.hover(|style| style.bg(palette.hover))
            })
            .active(|style| style.bg(palette.pressed))
            .child(div().mb(px(metrics::APP_ICON_LIFT)).child(picture))
            .children((item.windows > 0).then(|| marks(item, cx)))
            .on_click(move |_, _, cx| click.read(cx).click(index, cx))
            .on_aux_click(move |event, _, cx| {
                if event.is_middle_click() {
                    another.read(cx).start_another(index, cx);
                }
            })
    }

    fn toggle_calendar(&self, window: &Window, cx: &mut App) {
        let place = panel::Place {
            button: self.clock.get(),
            position: self.position,
            shape: self.shape,
        };
        let size = size(
            px(metrics::CALENDAR_WIDTH),
            px(metrics::calendar_height(MAX_WEEKS)),
        );
        let position = self.position;
        panel::toggle(
            Kind::Calendar,
            &place,
            size,
            window,
            cx,
            move |window, cx| cx.new(|cx| Calendar::new(position, window, cx)),
        );
    }

    fn battery(&self, battery: Battery, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let (icon, color) = match battery.level() {
            Level::Plugged => (IconName::BatteryCharging, palette.fg),
            Level::Full => (IconName::BatteryFull, palette.fg),
            Level::Medium => (IconName::BatteryMedium, palette.fg),
            Level::Low => (IconName::BatteryLow, palette.warning),
            Level::Critical => (IconName::BatteryWarning, palette.danger),
        };
        h_flex()
            .id("battery")
            .aria_label(t!("bar.battery", percent = battery.percent).into_owned())
            .flex_none()
            .w(px(metrics::BATTERY_WIDTH))
            .h(px(metrics::STATUS_HEIGHT))
            .justify_center()
            .gap(px(6.0))
            .text_size(px(metrics::STATUS_TEXT))
            .child(
                Icon::new(icon)
                    .with_size(px(metrics::STATUS_ICON))
                    .text_color(color),
            )
            .child(t!("bar.percent", percent = battery.percent).into_owned())
    }

    fn clock(
        &self,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let open = panel::is_open(Kind::Calendar, window, cx);
        let bounds = self.clock.clone();
        h_flex()
            .id("clock")
            .role(Role::Button)
            .aria_label(
                t!(
                    "calendar.open",
                    date = date::date(&self.now, &rust_i18n::locale())
                )
                .into_owned(),
            )
            .relative()
            .flex_none()
            .rounded(px(metrics::RADIUS_MD))
            .when(open, |button| button.bg(palette.pressed))
            .when(hovered && !open, |button| {
                button.hover(|style| style.bg(palette.hover))
            })
            .child(
                canvas(move |at, _, _| bounds.set(at), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            // With the press and not the click: the compositor wants it to give the panel the keyboard.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|bar, _, window, cx| {
                    cx.stop_propagation();
                    bar.toggle_calendar(window, cx);
                }),
            )
            .w(px(metrics::CLOCK_WIDTH))
            .h(px(metrics::STATUS_HEIGHT))
            .justify_center()
            .gap(px(8.0))
            .whitespace_nowrap()
            .child(
                div()
                    .text_color(cx.palette().fg_muted)
                    .child(date::date(&self.now, &rust_i18n::locale())),
            )
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(date::time(&self.now)),
            )
    }
}

impl Render for Bar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        log::trace!("render of the bar");
        let palette = cx.palette();
        let fonts = telaio_ui::Fonts::default();
        let border = px(metrics::BAR_BORDER);
        // gpui keeps the last place of the pointer when it leaves a window, and what was under it would
        // stay lit.
        let hovered = window.is_window_hovered();
        let tasks = self.tasks.read(cx);
        let apps = tasks.bar.items().enumerate();
        h_flex()
            .size_full()
            .px(px(metrics::BAR_PADDING))
            .gap(px(metrics::BAR_GAP))
            .font_family(fonts.ui_family)
            .text_size(px(fonts.ui_size))
            .text_color(palette.fg)
            .bg(palette.surface)
            // The compositor only closes a panel with the clicks on other programs.
            .on_any_mouse_down(|_, _, cx| panel::close(cx))
            .map(|bar| match (self.shape, self.position) {
                (Shape::Floating, _) => bar
                    .border(border)
                    .border_color(palette.border_strong)
                    .rounded(px(metrics::RADIUS_LG)),
                (Shape::Full, Position::Top) => bar.border_b(border).border_color(palette.border),
                (Shape::Full, Position::Bottom) => {
                    bar.border_t(border).border_color(palette.border)
                }
            })
            .children(apps.map(|(index, item)| self.app(index, &item, hovered, cx)))
            .child(div().flex_1())
            .children(self.battery.map(|battery| self.battery(battery, cx)))
            .child(self.clock(hovered, window, cx))
    }
}

/// A mark for each window of an application. The first one is longer in the active one.
fn marks(item: &Item, cx: &App) -> impl IntoElement + use<> {
    let palette = cx.palette();
    let active = item.active;
    let color = if active {
        palette.accent
    } else {
        palette.fg_muted
    };
    h_flex()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(metrics::DOT_BOTTOM))
        .justify_center()
        .gap(px(metrics::DOT_GAP))
        .children((0..item.windows.min(metrics::DOTS_MAX)).map(move |place| {
            let width = if active && place == 0 {
                metrics::DOT_ACTIVE
            } else {
                metrics::DOT
            };
            div()
                .w(px(width))
                .h(px(metrics::DOT))
                .rounded(px(metrics::DOT / 2.0))
                .bg(color)
        }))
}

/// Updates the time and the battery once a minute. In between the bar does nothing.
fn every_minute(cx: &mut Context<Bar>) -> Task<()> {
    cx.spawn(async move |bar, cx| {
        loop {
            let now = Local::now();
            let wait = clock::until_next_minute(now.second(), now.nanosecond());
            cx.background_executor().timer(wait).await;
            let battery = cx
                .background_executor()
                .spawn(async { power::battery() })
                .await;
            let updated = bar.update(cx, |bar, cx| {
                bar.now = Local::now();
                bar.battery = battery;
                cx.notify();
            });
            if updated.is_err() {
                break;
            }
        }
    })
}
