//! The bar: the applications, the battery and the clock.

use std::sync::Arc;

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
use vesper_core::clock;
use vesper_system::applications::Application;
use vesper_system::power;

use crate::state::date;
use crate::state::settings::Settings;
use crate::theme::metrics;

/// The name the compositor sees, for its own rules.
const NAMESPACE: &str = "vesper-bar";

/// An application of the bar with its icon.
#[derive(Clone)]
pub struct Shortcut {
    pub application: Application,
    /// `None` when the icon theme has none for it.
    pub icon: Option<Arc<RenderImage>>,
}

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
    shortcuts: Vec<Shortcut>,
    battery: Option<Battery>,
    now: DateTime<Local>,
    _minutes: Task<()>,
}

impl Bar {
    pub fn new(
        settings: &Settings,
        shortcuts: Vec<Shortcut>,
        battery: Option<Battery>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            position: settings.position,
            shape: settings.shape,
            shortcuts,
            battery,
            now: Local::now(),
            _minutes: every_minute(cx),
        }
    }

    fn app(&self, index: usize, shortcut: &Shortcut, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let application = shortcut.application.clone();
        let picture = match &shortcut.icon {
            Some(icon) => img(icon.clone())
                .size(px(metrics::APP_ICON))
                .into_any_element(),
            None => Icon::new(IconName::AppWindow)
                .with_size(px(metrics::APP_ICON))
                .text_color(palette.fg_muted)
                .into_any_element(),
        };
        div()
            .id(("app", index))
            .role(Role::Button)
            .aria_label(application.name.clone())
            .flex_none()
            .w(px(metrics::APP_BUTTON_WIDTH))
            .h(px(metrics::APP_BUTTON_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(metrics::RADIUS_MD))
            .hover(|style| style.bg(palette.hover))
            .active(|style| style.bg(palette.pressed))
            .child(picture)
            .on_click(move |_, _, cx| start(application.clone(), cx))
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

    fn clock(&self, cx: &App) -> impl IntoElement + use<> {
        h_flex()
            .flex_none()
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        log::trace!("render of the bar");
        let palette = cx.palette();
        let fonts = telaio_ui::Fonts::default();
        let border = px(metrics::BAR_BORDER);
        let apps = self.shortcuts.iter().enumerate();
        h_flex()
            .size_full()
            .px(px(metrics::BAR_PADDING))
            .gap(px(metrics::BAR_GAP))
            .font_family(fonts.ui_family)
            .text_size(px(fonts.ui_size))
            .text_color(palette.fg)
            .bg(palette.surface)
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
            .children(apps.map(|(index, shortcut)| self.app(index, shortcut, cx)))
            .child(div().flex_1())
            .children(self.battery.map(|battery| self.battery(battery, cx)))
            .child(self.clock(cx))
    }
}

/// Starts an application without stopping the bar.
fn start(application: Application, cx: &App) {
    log::info!("start {}", application.id);
    cx.background_executor()
        .spawn(async move {
            if let Err(error) = application.launch() {
                log::warn!("could not start {}: {error}", application.id);
            }
        })
        .detach();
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
