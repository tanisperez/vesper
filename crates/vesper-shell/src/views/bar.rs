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
use vesper_core::sound::Volume;
use vesper_core::windows::{Desktop, marks};
use vesper_system::sound::{Request, Target};

use super::Shared;
use super::battery::BatteryPanel;
use super::bluetooth::BluetoothPanel;
use super::calendar::Calendar;
use super::hint;
use super::notices::NoticesPanel;
use super::panel::{self, Kind, Panels};
use super::sound::{SoundPanel, volume_icon};
use super::start::{StartPanel, star};
use super::wifi::{WifiPanel, status_icon};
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
) -> WindowOptions {
    let edge = match settings.position {
        Position::Top => Anchor::TOP,
        Position::Bottom => Anchor::BOTTOM,
    };
    // Without a width of its own, the compositor stretches it between both sides.
    let (anchor, width) = match settings.shape {
        Shape::Full => (edge | Anchor::LEFT | Anchor::RIGHT, 0.0),
        Shape::Floating => (edge, metrics::floating_width(apps, 0.0)),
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
    shared: Shared,
    now: DateTime<Local>,
    /// Where the button of each panel was drawn.
    buttons: [Rc<Cell<Bounds<Pixels>>>; Kind::COUNT],
    /// What the wheel moved over the sound, still less than a step.
    wheel: f32,
    _minutes: Task<()>,
}

impl Bar {
    pub fn new(
        settings: &Settings,
        shared: Shared,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&shared.tasks, window, Self::refresh).detach();
        cx.observe_in(&shared.power, window, Self::refresh).detach();
        cx.observe_in(&shared.sound, window, Self::refresh).detach();
        cx.observe_in(&shared.notices, window, Self::refresh)
            .detach();
        cx.observe_in(&shared.wifi, window, Self::refresh).detach();
        cx.observe_in(&shared.bluetooth, window, Self::refresh)
            .detach();
        // The button of the open panel stays lit.
        cx.observe_global::<Panels>(|_, cx| cx.notify()).detach();
        // One that opens later finds everything as it is, without a change that gives it its width.
        cx.defer_in(window, |bar, window, cx| bar.fit(window, cx));
        Self {
            position: settings.position,
            shape: settings.shape,
            shared,
            now: Local::now(),
            buttons: Default::default(),
            wheel: 0.0,
            _minutes: every_minute(cx),
        }
    }

    fn refresh<T>(&mut self, _: Entity<T>, window: &mut Window, cx: &mut Context<Self>) {
        self.fit(window, cx);
        cx.notify();
    }

    fn battery(&self, cx: &App) -> Option<Battery> {
        self.shared.power.read(cx).state.battery
    }

    fn volume(&self, cx: &App) -> Option<Volume> {
        let output = self.shared.sound.read(cx).state.output.as_ref()?;
        Some(output.volume)
    }

    fn bell_width(&self, cx: &App) -> f32 {
        match self.shared.notices.read(cx).state.present {
            true => metrics::BELL + metrics::BAR_GAP,
            false => 0.0,
        }
    }

    /// The desktops to show: a single one says nothing.
    fn desktops<'a>(&self, cx: &'a App) -> &'a [Desktop] {
        match self.shared.tasks.read(cx).desktops.as_slice() {
            [_] => &[],
            desktops => desktops,
        }
    }

    /// Gives a floating bar the width of what it shows. The compositor decides the one of a full bar.
    fn fit(&self, window: &mut Window, cx: &App) {
        if self.shape == Shape::Full {
            return;
        }
        let apps = self.shared.tasks.read(cx).bar.len();
        let icons = [
            self.shared.wifi.read(cx).state.present,
            self.shared.bluetooth.read(cx).state.present,
            self.volume(cx).is_some(),
        ];
        let icons = icons.into_iter().filter(|shown| *shown).count();
        let width = px(metrics::floating_width(
            apps,
            self.bell_width(cx)
                + metrics::desktops_width(self.desktops(cx).len())
                + metrics::status_width(icons, self.battery(cx).is_some()),
        ));
        if window.viewport_size().width != width {
            window.resize(size(width, px(HEIGHT)));
        }
    }

    fn app(&self, index: usize, item: &Item, hovered: bool, cx: &App) -> impl IntoElement + use<> {
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let (drawn, pointed) = (bounds.clone(), self.shared.tasks.clone());
        let (position, shape) = (self.position, self.shape);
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
        let (click, another) = (self.shared.tasks.clone(), self.shared.tasks.clone());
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
            .children((item.windows > 0).then(|| dots(item, cx)))
            .child(
                canvas(move |at, _, _| drawn.set(at), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            // Only with the pointer in the bar: with its last place, gpui would believe that it never left.
            .when(hovered, |button| {
                button.on_hover(move |over, window, cx| {
                    if !over {
                        return hint::leave_app(index, window, cx);
                    }
                    let place = panel::Place {
                        button: bounds.get(),
                        position,
                        shape,
                    };
                    hint::enter(index, place, pointed.clone(), window, cx);
                })
            })
            .on_click(move |_, _, cx| {
                hint::close(cx);
                click.read(cx).click(index, cx);
            })
            .on_aux_click(move |event, _, cx| {
                if event.is_middle_click() {
                    another.read(cx).start_another(index, cx);
                }
            })
    }

    /// With its key.
    pub fn toggle_start(&self, window: &Window, cx: &mut App) {
        self.toggle(Kind::Start, window, cx);
    }

    /// Opens the panel of a button, or closes it.
    fn toggle(&self, kind: Kind, window: &Window, cx: &mut App) {
        let position = self.position;
        let place = panel::Place {
            button: self.buttons[kind as usize].get(),
            position,
            shape: self.shape,
        };
        let room = |(width, height): (f32, f32)| size(px(width), px(height));
        match kind {
            Kind::Start => {
                let start = self.shared.start.clone();
                let build = move |window: &mut Window, cx: &mut App| {
                    cx.new(|cx| StartPanel::new(position, start, window, cx))
                };
                panel::toggle(kind, &place, room(metrics::START_PANEL), window, cx, build);
            }
            Kind::Wifi => {
                let wifi = self.shared.wifi.clone();
                let build = move |window: &mut Window, cx: &mut App| {
                    cx.new(|cx| WifiPanel::new(position, wifi, window, cx))
                };
                panel::toggle(kind, &place, room(metrics::LIST_PANEL), window, cx, build);
            }
            Kind::Bluetooth => {
                let bluetooth = self.shared.bluetooth.clone();
                let build = move |window: &mut Window, cx: &mut App| {
                    cx.new(|cx| BluetoothPanel::new(position, bluetooth, window, cx))
                };
                panel::toggle(kind, &place, room(metrics::LIST_PANEL), window, cx, build);
            }
            Kind::Sound => {
                let sound = self.shared.sound.clone();
                let icons = self.shared.tasks.read(cx).icons.clone();
                let build = move |window: &mut Window, cx: &mut App| {
                    cx.new(|cx| SoundPanel::new(position, sound, icons, window, cx))
                };
                panel::toggle(kind, &place, room(metrics::SOUND_PANEL), window, cx, build);
            }
            Kind::Battery => {
                let power = self.shared.power.clone();
                let build = move |window: &mut Window, cx: &mut App| {
                    cx.new(|cx| BatteryPanel::new(position, power, window, cx))
                };
                panel::toggle(
                    kind,
                    &place,
                    room(metrics::BATTERY_PANEL),
                    window,
                    cx,
                    build,
                );
            }
            Kind::Notices => {
                let (notices, faces) = (self.shared.notices.clone(), self.shared.faces.clone());
                let build = move |window: &mut Window, cx: &mut App| {
                    cx.new(|cx| NoticesPanel::new(position, notices, faces, window, cx))
                };
                panel::toggle(
                    kind,
                    &place,
                    room(metrics::NOTICES_PANEL),
                    window,
                    cx,
                    build,
                );
            }
            Kind::Calendar => {
                let size = (metrics::CALENDAR_WIDTH, metrics::calendar_height(MAX_WEEKS));
                let build = move |window: &mut Window, cx: &mut App| {
                    cx.new(|cx| Calendar::new(position, window, cx))
                };
                panel::toggle(kind, &place, room(size), window, cx, build);
            }
        }
    }

    /// The button of a panel.
    fn button(
        &self,
        kind: Kind,
        label: String,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let open = panel::is_open(kind, window, cx);
        let bounds = self.buttons[kind as usize].clone();
        h_flex()
            .id(("status", kind as usize))
            .role(Role::Button)
            .aria_label(label)
            .relative()
            .flex_none()
            .h(px(metrics::STATUS_HEIGHT))
            .justify_center()
            .whitespace_nowrap()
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
                cx.listener(move |bar, _, window, cx| {
                    cx.stop_propagation();
                    hint::close(cx);
                    bar.toggle(kind, window, cx);
                }),
            )
    }

    fn start(
        &self,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let label = t!("bar.start").into_owned();
        let open = panel::is_open(Kind::Start, window, cx);
        self.button(Kind::Start, label, hovered, window, cx)
            .w(px(metrics::START_BUTTON))
            .when(open, |button| button.bg(palette.accent_subtle))
            .child(star(metrics::START_STAR, palette.accent_text))
    }

    fn pager(&self, hovered: bool, cx: &App) -> Option<impl IntoElement + use<>> {
        let palette = cx.palette();
        let desktops = self.desktops(cx);
        let named = desktops.iter().zip(marks(desktops)).enumerate();
        let buttons = named.map(|(place, (desktop, mark))| {
            let (tasks, id) = (self.shared.tasks.clone(), desktop.id);
            let color = match desktop.active {
                true => palette.accent_text,
                false => palette.fg_muted,
            };
            h_flex()
                .id(("desktop", place))
                .role(Role::Button)
                .aria_label(match desktop.name.is_empty() {
                    true => t!("bar.desktop", number = place + 1).into_owned(),
                    false => desktop.name.clone(),
                })
                .aria_selected(desktop.active)
                .flex_none()
                .size(px(metrics::DESKTOP))
                .justify_center()
                .rounded(px(metrics::RADIUS_SM))
                .text_size(px(metrics::STATUS_TEXT))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .when(desktop.active, |button| button.bg(palette.accent_subtle))
                .when(hovered && !desktop.active, |button| {
                    button.hover(|style| style.bg(palette.hover))
                })
                .child(mark)
                .on_click(move |_, _, cx| tasks.read(cx).show(id))
        });
        let buttons: Vec<_> = buttons.collect();
        (!buttons.is_empty()).then(|| {
            h_flex()
                .flex_none()
                .gap(px(metrics::BAR_GAP))
                .child(
                    h_flex()
                        .px(px(metrics::DESKTOPS_PADDING))
                        .gap(px(metrics::BAR_GAP))
                        .children(buttons),
                )
                .child(line(cx))
        })
    }

    /// `None` in a computer without Wi-Fi.
    fn wifi(
        &self,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let wifi = &self.shared.wifi.read(cx).state;
        let label = match wifi.current() {
            _ if !wifi.enabled => t!("bar.wifi_off"),
            Some(network) => t!("bar.wifi", name = network.name()),
            None => t!("bar.wifi_none"),
        };
        wifi.present.then(|| {
            self.button(Kind::Wifi, label.into_owned(), hovered, window, cx)
                .w(px(metrics::STATUS_BUTTON))
                .child(status_icon(wifi))
        })
    }

    /// `None` in a computer without Bluetooth.
    fn bluetooth(
        &self,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let bluetooth = &self.shared.bluetooth.read(cx).state;
        let names: Vec<&str> = bluetooth
            .connected()
            .map(|device| device.name.as_str())
            .collect();
        let (icon, label) = match bluetooth.enabled {
            false => (IconName::BluetoothOff, t!("bar.bluetooth_off")),
            true if names.is_empty() => (IconName::Bluetooth, t!("bar.bluetooth_on")),
            true => (
                IconName::Bluetooth,
                t!("bar.bluetooth", names = names.join(", ")),
            ),
        };
        bluetooth.present.then(|| {
            self.button(Kind::Bluetooth, label.into_owned(), hovered, window, cx)
                .w(px(metrics::STATUS_BUTTON))
                .child(Icon::new(icon).with_size(px(metrics::STATUS_ICON)))
        })
    }

    fn sound(
        &self,
        volume: Volume,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = match volume.muted {
            true => t!("bar.muted"),
            false => t!("bar.volume", percent = volume.percent),
        };
        self.button(Kind::Sound, label.into_owned(), hovered, window, cx)
            .w(px(metrics::STATUS_BUTTON))
            .child(Icon::new(volume_icon(volume)).with_size(px(metrics::STATUS_ICON)))
            .on_scroll(cx.listener(|bar, event: &ScrollEvent, _, cx| {
                bar.wheel += match event.delta {
                    ScrollDelta::Lines(lines) => lines.y / metrics::WHEEL_LINES,
                    ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / metrics::WHEEL_STEP,
                };
                let steps = bar.wheel.trunc();
                bar.wheel -= steps;
                for _ in 0..steps.abs() as usize {
                    bar.step_volume(steps > 0.0, cx);
                }
            }))
    }

    fn step_volume(&self, up: bool, cx: &mut App) {
        self.shared.sound.update(cx, |sound, cx| {
            let Some(output) = &mut sound.state.output else {
                return;
            };
            // Already here, because the next step may come before the answer.
            let was_muted = std::mem::take(&mut output.volume.muted);
            output.volume.percent = output.volume.step(up);
            let (target, percent) = (Target::Output(output.id.clone()), output.volume.percent);
            sound.ask(Request::Volume(target.clone(), percent));
            if was_muted {
                sound.ask(Request::Mute(target, false));
            }
            cx.notify();
        });
    }

    /// `None` when another program has the notifications.
    fn bell(
        &self,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let palette = cx.palette();
        let notices = &self.shared.notices.read(cx).state;
        let unseen = notices.unseen();
        let label = match unseen {
            0 => t!("notices.title").into_owned(),
            count => locale::plural("bar.notices", count),
        };
        let icon = match notices.silent {
            true => IconName::BellOff,
            false => IconName::Bell,
        };
        let mark = div()
            .absolute()
            .top(px(metrics::BELL_MARK_INSET))
            .right(px(metrics::BELL_MARK_INSET))
            .size(px(metrics::BELL_MARK))
            .rounded_full()
            .bg(palette.accent);
        notices.present.then(|| {
            self.button(Kind::Notices, label, hovered, window, cx)
                .w(px(metrics::BELL))
                .child(Icon::new(icon).with_size(px(metrics::BELL_ICON)))
                .when(unseen > 0, |button| button.child(mark))
        })
    }

    fn charge(
        &self,
        battery: Battery,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = t!("bar.battery", percent = battery.percent).into_owned();
        self.button(Kind::Battery, label, hovered, window, cx)
            .w(px(metrics::BATTERY_WIDTH))
            .gap(px(6.0))
            .text_size(px(metrics::STATUS_TEXT))
            .child(battery_icon(battery, cx))
            .child(t!("bar.percent", percent = battery.percent).into_owned())
    }

    fn clock(
        &self,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let date = date::date(&self.now, &rust_i18n::locale());
        let label = t!("calendar.open", date = date).into_owned();
        self.button(Kind::Calendar, label, hovered, window, cx)
            .w(px(metrics::CLOCK_WIDTH))
            .gap(px(8.0))
            .child(div().text_color(cx.palette().fg_muted).child(date))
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
        let tasks = self.shared.tasks.read(cx);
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
            .child(self.start(hovered, window, cx))
            .child(line(cx))
            .children(apps.map(|(index, item)| self.app(index, &item, hovered, cx)))
            .child(div().flex_1())
            .children(self.pager(hovered, cx))
            .children(self.wifi(hovered, window, cx))
            .children(self.bluetooth(hovered, window, cx))
            .children(
                self.volume(cx)
                    .map(|volume| self.sound(volume, hovered, window, cx)),
            )
            .children(
                self.battery(cx)
                    .map(|battery| self.charge(battery, hovered, window, cx)),
            )
            .child(self.clock(hovered, window, cx))
            .children(self.bell(hovered, window, cx))
    }
}

/// What separates the parts of the bar.
fn line(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .w(px(metrics::START_LINE_SPACE))
        .justify_center()
        .child(
            div()
                .w(px(1.0))
                .h(px(metrics::START_LINE_HEIGHT))
                .bg(cx.palette().border_strong),
        )
}

/// A mark for each window of an application. The first one is longer in the active one.
fn dots(item: &Item, cx: &App) -> impl IntoElement + use<> {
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

/// How much charge there is.
pub fn battery_icon(battery: Battery, cx: &App) -> Icon {
    let palette = cx.palette();
    let (icon, color) = match battery.level() {
        Level::Plugged => (IconName::BatteryCharging, palette.fg),
        Level::Full => (IconName::BatteryFull, palette.fg),
        Level::Medium => (IconName::BatteryMedium, palette.fg),
        Level::Low => (IconName::BatteryLow, palette.warning),
        Level::Critical => (IconName::BatteryWarning, palette.danger),
    };
    Icon::new(icon)
        .with_size(px(metrics::STATUS_ICON))
        .text_color(color)
}

/// Updates the time once a minute. In between the bar does nothing.
fn every_minute(cx: &mut Context<Bar>) -> Task<()> {
    cx.spawn(async move |bar, cx| {
        loop {
            let now = Local::now();
            let wait = clock::until_next_minute(now.second(), now.nanosecond());
            cx.background_executor().timer(wait).await;
            let updated = bar.update(cx, |bar, cx| {
                bar.now = Local::now();
                cx.notify();
            });
            if updated.is_err() {
                break;
            }
        }
    })
}
