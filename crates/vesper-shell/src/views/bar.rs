//! The bar: the applications, the battery and the clock.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use chrono::{DateTime, Local, Timelike as _};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, h_flex};
use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use vesper_core::bar::{Position, Shape, Sizes};
use vesper_core::battery::{Battery, Level};
use vesper_core::calendar::MAX_WEEKS;
use vesper_core::clock;
use vesper_core::desktops::{self, Change};
use vesper_core::link::{BAR, Icon as Placed, Request};
use vesper_core::shortcuts::Command;
use vesper_core::sound::Volume;
use vesper_core::windows::{Desktop, marks, own_name};

use super::battery::BatteryPanel;
use super::bluetooth::BluetoothPanel;
use super::calendar::Calendar;
use super::hint::{self, Target};
use super::menu::{self, Row};
use super::notices::NoticesPanel;
use super::panel::{self, Kind, Panels};
use super::pick::Pick;
use super::sound::{SoundPanel, volume_icon};
use super::start::{StartPanel, star};
use super::tasks::MONITOR;
use super::wifi::{WifiPanel, status_icon};
use super::{Shared, Tasks, settings};
use crate::state::settings::Settings;
use crate::state::taskbar::Item;
use crate::state::{date, keys, locale};
use crate::theme::metrics;
use crate::{desktop, screens};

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
        Shape::Floating => (edge, metrics::floating_width(settings.bar_sizes, apps, 0.0)),
    };
    let margin = px(settings.shape.margin());
    let height = px(f32::from(settings.bar_sizes.height()));
    WindowOptions {
        titlebar: None,
        focus: false,
        display_id: display,
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(width), height),
        ))),
        app_id: Some(vesper_cli::IDENTITY.app_id.to_string()),
        window_background: match settings.shape {
            Shape::Full => WindowBackgroundAppearance::Opaque,
            Shape::Floating => WindowBackgroundAppearance::Transparent,
        },
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: BAR.to_string(),
            layer: Layer::Top,
            anchor,
            exclusive_zone: Some(height),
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
    sizes: Sizes,
    shared: Shared,
    now: DateTime<Local>,
    /// Where the button of each panel was drawn.
    buttons: [Rc<Cell<Bounds<Pixels>>>; Kind::COUNT],
    /// What the wheel moved over the sound, still less than a step.
    wheel: f32,
    /// The application that is being moved, and the place where it would go.
    moving: Option<(usize, usize)>,
    /// Where the first application was drawn.
    first: Rc<Cell<Pixels>>,
    /// What the compositor knows of the places of the applications.
    told: Rc<RefCell<Option<Request>>>,
    _minutes: Task<()>,
}

/// An application while it is moved, from its place in the bar.
#[derive(Clone)]
struct Moved {
    index: usize,
    icon: Option<Arc<RenderImage>>,
}

impl Render for Moved {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let (side, icon) = metrics::moved(cx.global::<Settings>().bar_sizes);
        h_flex()
            .size(px(side))
            .justify_center()
            .rounded(px(metrics::RADIUS_MD))
            .bg(palette.overlay)
            .shadow(palette.shadow.clone())
            .child(app_icon(self.icon.as_ref(), icon, cx))
    }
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
        cx.observe_global_in::<Settings>(window, Self::follow)
            .detach();
        // The button of the open panel stays lit.
        cx.observe_global::<Panels>(|_, cx| cx.notify()).detach();
        // One that opens later finds everything as it is, without a change that gives it its width.
        cx.defer_in(window, |bar, window, cx| bar.fit(window, cx));
        Self {
            position: settings.position,
            shape: settings.shape,
            sizes: settings.bar_sizes,
            shared,
            now: Local::now(),
            buttons: Default::default(),
            wheel: 0.0,
            moving: None,
            first: Rc::default(),
            told: Rc::default(),
            _minutes: every_minute(cx),
        }
    }

    fn refresh<T>(&mut self, _: Entity<T>, window: &mut Window, cx: &mut Context<Self>) {
        self.fit(window, cx);
        cx.notify();
    }

    /// Takes the sizes of the settings. The compositor gives the bar its new height.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sizes = cx.global::<Settings>().bar_sizes;
        let old = std::mem::replace(&mut self.sizes, sizes);
        if old.height() != sizes.height() {
            let height = px(f32::from(sizes.height()));
            let width = match self.shape {
                // Both sides of the screen decide it.
                Shape::Full => px(0.0),
                Shape::Floating => window.viewport_size().width,
            };
            window.set_exclusive_zone(height);
            window.resize(size(width, height));
        }
        self.fit(window, cx);
        cx.notify();
    }

    /// A length of what is not an application, which grows with the bar.
    fn grown(&self, length: f32) -> Pixels {
        px(metrics::grown(self.sizes, length))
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
            true => f32::from(self.grown(metrics::BELL)) + metrics::BAR_GAP,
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

    /// What each desktop shows: its name when the settings say so, or its number.
    fn desktop_marks(&self, cx: &App) -> Vec<String> {
        let desktops = self.desktops(cx);
        let places = desktops.iter().enumerate();
        if cx.global::<Settings>().desktop_names {
            let names = places.map(|(place, desktop)| match own_name(place, desktop) {
                Some(name) => name.to_string(),
                None => (place + 1).to_string(),
            });
            return names.collect();
        }
        match desktop::is_vesper(cx) {
            true => places.map(|(place, _)| (place + 1).to_string()).collect(),
            false => marks(desktops),
        }
    }

    fn desktop_widths(&self, window: &Window, cx: &App) -> Vec<f32> {
        let least = f32::from(self.grown(metrics::DESKTOP));
        let widths = self.desktop_marks(cx).into_iter().map(|mark| {
            let size = f32::from(self.grown(metrics::STATUS_TEXT));
            let text = hint::text_width(mark, size, FontWeight::MEDIUM, window);
            let width = f32::from(text.ceil()) + 2.0 * metrics::DESKTOP_PADDING;
            width.clamp(least, f32::from(self.grown(metrics::DESKTOP_MAX)))
        });
        match cx.global::<Settings>().desktop_names {
            true => widths.collect(),
            false => vec![least; widths.len()],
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
            self.sizes,
            apps,
            self.bell_width(cx)
                + metrics::desktops_width(&self.desktop_widths(window, cx))
                + metrics::status_width(self.sizes, icons, self.battery(cx).is_some()),
        ));
        if window.viewport_size().width != width {
            window.resize(size(width, px(f32::from(self.sizes.height()))));
        }
    }

    fn app(
        &self,
        index: usize,
        item: &Item,
        hovered: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let (drawn, pointed) = (bounds.clone(), self.shared.tasks.clone());
        let (position, shape) = (self.position, self.shape);
        let palette = cx.palette();
        let icon = item.shortcut.icon.clone();
        let picture = app_icon(icon.as_ref(), f32::from(self.sizes.icon()), cx);
        let (width, height) = metrics::app_button(self.sizes);
        let (menu, first) = (bounds.clone(), self.first.clone());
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
            .w(px(width))
            .h(px(height))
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
            .children((item.windows > 0).then(|| dots(item, metrics::dots(self.sizes), cx)))
            .child(
                canvas(
                    move |at, _, _| {
                        drawn.set(at);
                        if index == 0 {
                            first.set(at.left());
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |bar, _, window, cx| {
                    cx.stop_propagation();
                    hint::close(cx);
                    bar.app_menu(index, menu.get().left(), window, cx);
                }),
            )
            .on_drag(Moved { index, icon }, |moved, _, _, cx| {
                hint::close(cx);
                cx.new(|_| moved.clone())
            })
            // Only with the pointer in the bar: with its last place, gpui would believe that it never left.
            .when(hovered, |button| {
                button.on_hover(move |over, window, cx| {
                    if !over {
                        return hint::leave_it(Target::App(index), window, cx);
                    }
                    let place = panel::Place {
                        button: bounds.get(),
                        position,
                        shape,
                    };
                    hint::enter(Target::App(index), place, pointed.clone(), window, cx);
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

    fn place(&self) -> panel::Place {
        panel::Place {
            button: Bounds::default(),
            position: self.position,
            shape: self.shape,
        }
    }

    /// The menu of an application, whose button starts at `left`.
    fn app_menu(&self, index: usize, left: Pixels, window: &Window, cx: &mut App) {
        let tasks = self.shared.tasks.clone();
        let bar = &tasks.read(cx).bar;
        let Some(item) = bar.items().nth(index) else {
            return;
        };
        let (windows, pinned) = (item.windows, bar.is_pinned(index));
        let can_start = item.shortcut.application.can_start();
        let keys = |command| shortcut_hint(command, index, cx);
        let mut rows: Vec<Row> = Vec::new();
        if can_start {
            let (name, keys) = match windows {
                0 => (t!("menu.open"), keys(Command::App)),
                _ => (t!("menu.another"), keys(Command::Another)),
            };
            let tasks = tasks.clone();
            let open = menu::item(IconName::Plus, name, move |_, cx| {
                tasks.read(cx).start_another(index, cx);
            });
            rows.extend([open.hint(keys).into(), Row::Line]);
            let (icon, name) = match pinned {
                true => (IconName::PinOff, t!("menu.unpin")),
                false => (IconName::Pin, t!("menu.pin")),
            };
            let id = item.shortcut.application.id.clone();
            let tasks = self.shared.tasks.clone();
            let pin = menu::item(icon, name, move |window, cx| {
                tasks.update(cx, |tasks, cx| {
                    tasks.arrange(|bar| bar.toggle_pin(&id), window, cx);
                });
            });
            rows.push(pin.into());
        }
        if windows > 0 {
            if can_start {
                rows.push(Row::Line);
            }
            let close = locale::plural("menu.close", windows);
            let close = menu::item(IconName::X, close, move |_, cx| {
                tasks.read(cx).close_all(index);
            });
            rows.push(close.danger().into());
        }
        menu::open(
            rows,
            left,
            metrics::APP_MENU,
            None,
            self.place(),
            window,
            cx,
        );
    }

    /// The menu of a desktop of Vesper.
    fn desktop_menu(&self, place: usize, left: Pixels, window: &Window, cx: &mut App) {
        let count = cx.global::<Settings>().desktops.len();
        let does = |icon, name: std::borrow::Cow<'static, str>, change: Change| {
            menu::item(icon, name, move |window, cx| {
                desktop::change(&change, window, cx);
            })
        };
        let rename = menu::item(IconName::Pencil, t!("menu.rename"), move |_, cx| {
            settings::open_desktop(place, cx);
        });
        let to = |to| Change::Move { from: place, to };
        let before = does(
            IconName::ArrowLeft,
            t!("menu.move_left"),
            to(place.saturating_sub(1)),
        );
        let after = does(IconName::ArrowRight, t!("menu.move_right"), to(place + 1));
        let add = does(IconName::Plus, t!("menu.add_desktop"), Change::Add);
        let remove = does(
            IconName::Trash,
            t!("menu.remove_desktop"),
            Change::Remove(place),
        );
        let all = menu::item(IconName::Settings2, t!("menu.desktop_settings"), |_, cx| {
            settings::open_page(settings::Page::Desktops, cx);
        });
        let rows = vec![
            rename.into(),
            before.disabled(place == 0).into(),
            after.disabled(place + 1 >= count).into(),
            Row::Line,
            add.disabled(count >= desktops::MOST).into(),
            remove.danger().disabled(count < 2).into(),
            Row::Line,
            all.into(),
        ];
        let (width, place) = (metrics::DESKTOP_MENU, self.place());
        menu::open(rows, left, width, None, place, window, cx);
    }

    /// The menu of the bar itself.
    fn bar_menu(&self, left: Pixels, window: &Window, cx: &mut App) {
        let tasks = self.shared.tasks.clone();
        let mut rows: Vec<Row> = Vec::new();
        if tasks.read(cx).has_monitor() {
            let keys = shortcut_hint(Command::Monitor, 0, cx);
            let tasks = tasks.clone();
            let monitor = menu::item(IconName::Activity, t!("menu.monitor"), move |_, cx| {
                tasks.read(cx).open(MONITOR, cx);
            });
            rows.extend([monitor.hint(keys).into(), Row::Line]);
        }
        // For the next time.
        tasks.update(cx, Tasks::look_for_known);
        let (start, position) = (self.shared.start.clone(), self.position);
        let bar = window.window_handle();
        let pick = menu::shows(IconName::Pin, t!("menu.pick"), move |window, cx| {
            let (start, tasks) = (start.clone(), tasks.clone());
            cx.new(|cx| Pick::new(position, start, tasks, bar, window, cx))
        });
        let settings = menu::item(IconName::Settings2, t!("menu.bar_settings"), |_, cx| {
            settings::open_page(settings::Page::Bar, cx);
        });
        rows.extend([pick.into(), settings.into()]);
        let room = Some(metrics::PICK_PANEL);
        menu::open(
            rows,
            left,
            metrics::BAR_MENU,
            room,
            self.place(),
            window,
            cx,
        );
    }

    /// Where an application would go if it were left at `x`.
    fn move_app(&mut self, from: usize, x: Pixels, cx: &mut Context<Self>) {
        let step = metrics::app_button(self.sizes).0 + metrics::BAR_GAP;
        let place = (f32::from(x - self.first.get()) / step).floor().max(0.0) as usize;
        let to = self.shared.tasks.read(cx).bar.reach(from, place);
        if self.moving != Some((from, to)) {
            self.moving = Some((from, to));
            cx.notify();
        }
    }

    fn end_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((from, to)) = self.moving.take() {
            self.shared.tasks.update(cx, |tasks, cx| {
                tasks.arrange(|bar| bar.relocate(from, to), window, cx);
            });
            cx.notify();
        }
    }

    fn apps(&self, hovered: bool, cx: &Context<Self>) -> Vec<AnyElement> {
        let tasks = self.shared.tasks.read(cx);
        let moving = self.moving.filter(|_| cx.has_active_drag());
        let apps = tasks.bar.items().enumerate();
        let apps = apps.filter(|(index, _)| moving.is_none_or(|(from, _)| from != *index));
        let mut apps: Vec<AnyElement> = apps
            .map(|(index, item)| self.app(index, &item, hovered, cx).into_any_element())
            .collect();
        if let Some((_, to)) = moving {
            let palette = cx.palette();
            let first = self.first.clone();
            let (width, height) = metrics::app_button(self.sizes);
            let gap = div()
                .relative()
                .flex_none()
                .w(px(width))
                .h(px(height))
                .rounded(px(metrics::RADIUS_MD))
                .border_1()
                .border_dashed()
                .border_color(palette.accent)
                .bg(palette.accent_subtle)
                .when(to == 0, |gap| {
                    let drawn = move |at: Bounds<Pixels>, _: &mut Window, _: &mut App| {
                        first.set(at.left() - px(1.0));
                    };
                    gap.child(canvas(drawn, |_, (), _, _| {}).absolute().size_full())
                });
            apps.insert(to.min(apps.len()), gap.into_any_element());
        }
        apps
    }

    /// Tells the compositor where each application was drawn, which is where its windows go when they are minimized.
    fn tell_icons(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        if !desktop::is_vesper(cx) {
            return None;
        }
        let (first, told) = (self.first.clone(), self.told.clone());
        let app_ids = self.shared.tasks.read(cx).bar.app_ids();
        let width = metrics::app_button(self.sizes).0;
        let tell = move |at: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
            let corner = window
                .display(cx)
                .map(|screen| screens::area(&*screen, cx).origin);
            let corner = corner.unwrap_or_default();
            let step = width + metrics::BAR_GAP;
            let middle = f32::from(first.get()) + width / 2.0;
            let icons = app_ids.into_iter().enumerate();
            let icons = icons.filter(|(_, app_ids)| !app_ids.is_empty());
            let icons = icons.map(|(place, app_ids)| Placed {
                app_ids,
                middle: (
                    (middle + place as f32 * step).round() as i32,
                    f32::from(at.center().y).round() as i32,
                ),
            });
            let now = Request::Icons {
                screen: (f32::from(corner.x) as i32, f32::from(corner.y) as i32),
                icons: icons.collect(),
            };
            let mut told = told.borrow_mut();
            if told.as_ref() != Some(&now) {
                desktop::ask(&now, cx);
                *told = Some(now);
            }
        };
        // All the places are known when the first thing is painted.
        Some(canvas(|_, _, _| {}, tell).absolute().inset_0())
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
            // It has no button.
            Kind::Menu => {}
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
            .h(px(metrics::status_height(self.sizes)))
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
            .w(self.grown(metrics::START_BUTTON))
            .when(open, |button| button.bg(palette.accent_subtle))
            .child(star(
                f32::from(self.grown(metrics::START_STAR)),
                palette.accent_text,
            ))
    }

    fn pager(
        &self,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let palette = cx.palette();
        let desktops = self.desktops(cx);
        let marks = self.desktop_marks(cx).into_iter();
        let marks = marks.zip(self.desktop_widths(window, cx));
        let named = desktops.iter().zip(marks).enumerate();
        let vesper = desktop::is_vesper(cx);
        // One that already shows its name does not say it again.
        let names = !cx.global::<Settings>().desktop_names;
        let (position, shape) = (self.position, self.shape);
        let buttons = named.map(|(place, (desktop, (mark, width)))| {
            let bounds = Rc::new(Cell::new(Bounds::default()));
            let (drawn, menu) = (bounds.clone(), bounds.clone());
            let pointed = self.shared.tasks.clone();
            let (tasks, id) = (self.shared.tasks.clone(), desktop.id);
            let color = match desktop.active {
                true => palette.accent_text,
                false => palette.fg_muted,
            };
            h_flex()
                .id(("desktop", place))
                .role(Role::Button)
                .aria_label(desktop_name(place, desktop))
                .relative()
                .aria_selected(desktop.active)
                .flex_none()
                .w(px(width))
                .h(self.grown(metrics::DESKTOP))
                .justify_center()
                .rounded(px(metrics::RADIUS_SM))
                .text_size(self.grown(metrics::STATUS_TEXT))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .when(desktop.active, |button| button.bg(palette.accent_subtle))
                .when(hovered && !desktop.active, |button| {
                    button.hover(|style| style.bg(palette.hover))
                })
                .active(|style| style.bg(palette.pressed))
                .child(div().px(px(2.0)).min_w_0().truncate().child(mark))
                .child(
                    canvas(move |at, _, _| drawn.set(at), |_, (), _, _| {})
                        .absolute()
                        .size_full(),
                )
                .when(hovered && names, |button| {
                    button.on_hover(move |over, window, cx| {
                        let target = Target::Desktop(place);
                        if !over {
                            return hint::leave_it(target, window, cx);
                        }
                        let place = panel::Place {
                            button: bounds.get(),
                            position,
                            shape,
                        };
                        hint::enter(target, place, pointed.clone(), window, cx);
                    })
                })
                .when(vesper, |button| {
                    button.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |bar, _, window, cx| {
                            cx.stop_propagation();
                            hint::close(cx);
                            bar.desktop_menu(place, menu.get().left(), window, cx);
                        }),
                    )
                })
                .on_click(move |_, _, cx| {
                    hint::close(cx);
                    tasks.read(cx).show(id);
                })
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
                .w(self.grown(metrics::STATUS_BUTTON))
                .child(status_icon(
                    wifi,
                    f32::from(self.grown(metrics::STATUS_ICON)),
                ))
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
                .w(self.grown(metrics::STATUS_BUTTON))
                .child(Icon::new(icon).with_size(self.grown(metrics::STATUS_ICON)))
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
            .w(self.grown(metrics::STATUS_BUTTON))
            .child(Icon::new(volume_icon(volume)).with_size(self.grown(metrics::STATUS_ICON)))
            .on_scroll(cx.listener(|bar, event: &ScrollEvent, _, cx| {
                bar.wheel += match event.delta {
                    ScrollDelta::Lines(lines) => lines.y / metrics::WHEEL_LINES,
                    ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / metrics::WHEEL_STEP,
                };
                let steps = bar.wheel.trunc();
                bar.wheel -= steps;
                for _ in 0..steps.abs() as usize {
                    super::step_volume(&bar.shared.sound, steps > 0.0, cx);
                }
            }))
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
            .top(self.grown(metrics::BELL_MARK_INSET))
            .right(self.grown(metrics::BELL_MARK_INSET))
            .size(self.grown(metrics::BELL_MARK))
            .rounded_full()
            .bg(palette.accent);
        notices.present.then(|| {
            self.button(Kind::Notices, label, hovered, window, cx)
                .w(self.grown(metrics::BELL))
                .child(Icon::new(icon).with_size(self.grown(metrics::BELL_ICON)))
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
            .w(self.grown(metrics::BATTERY_WIDTH))
            .gap(px(6.0))
            .text_size(self.grown(metrics::STATUS_TEXT))
            .child(battery_icon(battery, cx).with_size(self.grown(metrics::STATUS_ICON)))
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
            .w(self.grown(metrics::CLOCK_WIDTH))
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
        h_flex()
            .relative()
            .size_full()
            .px(px(metrics::BAR_PADDING))
            .gap(px(metrics::BAR_GAP))
            .font_family(fonts.ui_family)
            .text_size(self.grown(fonts.ui_size))
            .text_color(palette.fg)
            .bg(palette.surface)
            // The compositor only closes a panel with the clicks on other programs.
            .on_any_mouse_down(cx.listener(|bar, event: &MouseDownEvent, window, cx| {
                panel::close(cx);
                if event.button == MouseButton::Right {
                    hint::close(cx);
                    bar.bar_menu(event.position.x, window, cx);
                }
            }))
            .on_drag_move(cx.listener(|bar, event: &DragMoveEvent<Moved>, _, cx| {
                let from = event.drag(cx).index;
                bar.move_app(from, event.event.position.x, cx);
            }))
            .on_drop(cx.listener(|bar, _: &Moved, window, cx| bar.end_move(window, cx)))
            // The bar is low, and the pointer leaves it easily.
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|bar, _, window, cx| bar.end_move(window, cx)),
            )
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
            .children(self.tell_icons(cx))
            .child(self.start(hovered, window, cx))
            .child(line(cx))
            .children(self.apps(hovered, cx))
            .child(div().flex_1())
            .children(self.pager(hovered, window, cx))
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

/// How a desktop is called.
pub fn desktop_name(place: usize, desktop: &Desktop) -> String {
    match own_name(place, desktop) {
        Some(name) => name.to_string(),
        None => t!("bar.desktop", number = place + 1).into_owned(),
    }
}

fn app_icon(icon: Option<&Arc<RenderImage>>, size: f32, cx: &App) -> AnyElement {
    match icon {
        Some(icon) => img(icon.clone()).size(px(size)).into_any_element(),
        None => Icon::new(IconName::AppWindow)
            .with_size(px(size))
            .text_color(cx.palette().fg_muted)
            .into_any_element(),
    }
}

/// The keys of a command, where they work.
fn shortcut_hint(command: Command, place: usize, cx: &App) -> Option<String> {
    let shortcuts = &cx.global::<Settings>().shortcuts;
    keys::hint(shortcuts, command, place).filter(|_| desktop::is_vesper(cx))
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

/// A mark for each window of an application, while they fit. The first one is longer in the active one.
fn dots(item: &Item, most: usize, cx: &App) -> impl IntoElement + use<> {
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
        .children((0..item.windows.min(most)).map(move |place| {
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
