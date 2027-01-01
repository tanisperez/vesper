//! The bar: the applications, the battery and the clock.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, Timelike as _};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, h_flex};
use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::{Palette, PaletteExt as _};
use vesper_core::bar::{Pager, Part, Position, Shape, Sizes};
use vesper_core::battery::{Battery, Level};
use vesper_core::calendar::MAX_WEEKS;
use vesper_core::clock;
use vesper_core::desktops::{self, Change};
use vesper_core::input::split_layout;
use vesper_core::layout::Area;
use vesper_core::link::{BAR, Icon as Placed, Request};
use vesper_core::magnify::{Row as Icons, Seat};
use vesper_core::motion::Motion;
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
use super::{Shared, Tasks, pager, settings};
use crate::state::growth::Growth;
use crate::state::settings::Settings;
use crate::state::taskbar::Item;
use crate::state::{date, keys, locale};
use crate::theme::metrics::{self, Look};
use crate::{desktop, live, screens};

/// How long the icons take to grow, when they do.
fn growing(settings: &Settings) -> Option<Duration> {
    let bigger = settings.magnify.size() > settings.bar_sizes.icon();
    let time = settings.motions.time(Motion::Icons);
    time.filter(|_| bigger)
}

/// The size of the icons that grow, when they do.
fn biggest(settings: &Settings) -> Option<f32> {
    growing(settings).map(|_| f32::from(settings.magnify.size()))
}

fn look(settings: &Settings) -> Look {
    Look::new(settings.bar_sizes, settings.shape)
}

/// How much higher than the bar its window is, for its shadow and for the icons that grow.
fn room(settings: &Settings) -> f32 {
    look(settings).room(biggest(settings), settings.position)
}

fn background(settings: &Settings) -> WindowBackgroundAppearance {
    match settings.shape {
        Shape::Full if growing(settings).is_none() => WindowBackgroundAppearance::Opaque,
        _ => WindowBackgroundAppearance::Transparent,
    }
}

/// The window of the bar on a screen. A floating one has its shadow in it, up to the edge of the screen. The compositor keeps the other windows out of its place, and not out of the one
/// where its icons grow.
pub fn window_options(
    settings: &Settings,
    display: Option<DisplayId>,
    apps: usize,
) -> WindowOptions {
    let edge = match settings.position {
        Position::Top => Anchor::TOP,
        Position::Bottom => Anchor::BOTTOM,
    };
    let look = look(settings);
    // Without a width of its own, the compositor stretches it between both sides.
    let (anchor, width) = match settings.shape {
        Shape::Full => (edge | Anchor::LEFT | Anchor::RIGHT, 0.0),
        // Only until the bar knows what it shows.
        Shape::Floating => (edge, look.step() * (apps + 1) as f32 + 2.0 * look.side()),
    };
    let height = px(f32::from(settings.bar_sizes.height()) + look.edge());
    WindowOptions {
        titlebar: None,
        focus: false,
        display_id: display,
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(width), height + px(room(settings))),
        ))),
        app_id: Some(vesper_cli::IDENTITY.app_id.to_string()),
        window_background: background(settings),
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: BAR.to_string(),
            layer: Layer::Top,
            anchor,
            exclusive_zone: Some(height),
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
    look: Look,
    /// How much higher than the bar its window is.
    room: f32,
    growth: Growth,
    /// The free place after the applications, as it was drawn.
    free: Rc<Cell<Pixels>>,
    /// The parts of the window that take the pointer.
    touched: Vec<Bounds<Pixels>>,
    shared: Shared,
    now: DateTime<Local>,
    /// Where the button of each panel was drawn.
    buttons: [Rc<Cell<Bounds<Pixels>>>; Kind::COUNT],
    /// What the wheel moved over the sound, still less than a step.
    wheel: f32,
    /// The application that is being moved, and the place where it would go.
    moving: Option<(usize, usize)>,
    /// The icon of the system that is being moved.
    taken: Option<Part>,
    /// Where the first application was drawn.
    first: Rc<Cell<Pixels>>,
    /// What the compositor knows of the places of the applications.
    told: Rc<RefCell<Option<Request>>>,
    /// Whether the clock shows them.
    seconds: bool,
    _ticks: Task<()>,
}

/// An application while it is moved, from its place in the bar.
#[derive(Clone)]
struct Moved {
    index: usize,
    icon: Option<Arc<RenderImage>>,
    /// Where its button starts, from where the pointer can take it.
    top: f32,
}

impl Render for Moved {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let (side, icon) = metrics::moved(cx.global::<Settings>().bar_sizes);
        div().pt(px(self.top)).child(
            h_flex()
                .size(px(side))
                .justify_center()
                .rounded(px(metrics::RADIUS_MD))
                .bg(palette.overlay)
                .shadow(palette.shadow.clone())
                .child(app_icon(self.icon.as_ref(), icon, cx)),
        )
    }
}

/// An icon of the system while it is moved. It stays in the bar, in the place where it would go.
struct Taken;

impl Render for Taken {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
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
        cx.observe_global_in::<desktop::Lying>(window, |_, _, cx| {
            let pager = cx.global::<Settings>().pager;
            if !matches!(pager, Pager::Numbers | Pager::One) {
                cx.notify();
            }
        })
        .detach();
        // The button of the open panel stays lit.
        cx.observe_global::<Panels>(|_, cx| cx.notify()).detach();
        // One that opens later finds everything as it is, without a change that gives it its width.
        cx.defer_in(window, |bar, window, cx| bar.fit(window, cx));
        Self {
            position: settings.position,
            shape: settings.shape,
            sizes: settings.bar_sizes,
            look: look(settings),
            room: room(settings),
            growth: Growth::new(Instant::now()),
            free: Rc::default(),
            touched: Vec::new(),
            shared,
            now: Local::now(),
            buttons: Default::default(),
            wheel: 0.0,
            moving: None,
            taken: None,
            first: Rc::default(),
            told: Rc::default(),
            seconds: settings.clock_seconds,
            _ticks: tick(settings.clock_seconds, cx),
        }
    }

    fn refresh<T>(&mut self, _: Entity<T>, window: &mut Window, cx: &mut Context<Self>) {
        self.fit(window, cx);
        cx.notify();
    }

    /// Takes the sizes of the settings. The compositor gives the bar its new height.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.global::<Settings>();
        let (sizes, room, seconds) = (settings.bar_sizes, room(settings), settings.clock_seconds);
        window.set_background_appearance(background(settings));
        self.look = Look::new(sizes, self.shape);
        let old = std::mem::replace(&mut self.sizes, sizes);
        let old_room = std::mem::replace(&mut self.room, room);
        if std::mem::replace(&mut self.seconds, seconds) != seconds {
            self.now = Local::now();
            self._ticks = tick(seconds, cx);
        }
        if (old.height(), old_room) != (sizes.height(), room) {
            let width = match self.shape {
                // Both sides of the screen decide it.
                Shape::Full => px(0.0),
                Shape::Floating => window.viewport_size().width,
            };
            window.set_exclusive_zone(self.height() + px(self.look.edge()));
            window.resize(size(width, self.window_height()));
        }
        self.fit(window, cx);
        cx.notify();
    }

    fn height(&self) -> Pixels {
        px(f32::from(self.sizes.height()))
    }

    fn window_height(&self) -> Pixels {
        self.height() + px(self.room + self.look.edge())
    }

    /// The applications when none of them grows.
    fn icons(&self, cx: &App) -> Icons {
        let icon = f32::from(self.sizes.icon());
        Icons {
            count: self.shared.tasks.read(cx).bar.len(),
            icon,
            step: self.look.step(),
            room: f32::from(self.free.get()),
            tight: self.shape == Shape::Floating,
        }
    }

    /// Where a place of the window is from the middle of the first application.
    fn after_first(&self, x: Pixels) -> f32 {
        f32::from(x - self.first.get()) - self.look.app.0 / 2.0
    }

    /// The pointer moved. Nothing is drawn again when it is far from the applications.
    fn follow_pointer(&self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let settings = cx.global::<Settings>();
        if growing(settings).is_none() {
            return;
        }
        let (icons, pointer) = (self.icons(cx), self.after_first(at.x));
        if settings.magnify.reaches(&icons, pointer) || self.touched.len() > 1 {
            cx.notify();
        }
    }

    /// Where the applications are now, which asks for another frame while they move.
    fn seats(&mut self, hovered: bool, window: &Window, cx: &App) -> Vec<Seat> {
        let settings = cx.global::<Settings>();
        let (time, now) = (growing(settings), Instant::now());
        let busy = cx.has_active_drag() || panel::any_open(cx);
        self.growth
            .go(hovered && !busy && time.is_some(), now, time);
        if self.growth.moves(now, time) {
            window.request_animation_frame();
        }
        let pointer = self.after_first(window.mouse_position().x);
        let part = self.growth.at(now, time);
        settings.magnify.seats(&self.icons(cx), pointer, part)
    }

    /// Lets the windows under the bar have the pointer where there is no icon that grew.
    fn take_pointer(&mut self, seats: &[Seat], window: &Window) {
        let side = px(self.look.side());
        let width = window.viewport_size().width - 2.0 * side;
        let top = match self.position {
            Position::Top => px(self.look.edge()),
            Position::Bottom => px(self.room),
        };
        let bar = Bounds::new(point(side, top), size(width, self.height()));
        let middle = self.first.get() + px(self.look.app.0 / 2.0);
        let grown = seats.iter().filter_map(|seat| {
            let out = self.look.icon_out(seat.size, self.position, true).ceil();
            let side = px(seat.size + metrics::ICON_GAP);
            let left = middle + px(seat.middle) - side / 2.0;
            let top = match self.position {
                Position::Top => bar.bottom(),
                Position::Bottom => top - px(out),
            };
            (out > 0.0).then(|| Bounds::new(point(left, top), size(side.ceil(), px(out))))
        });
        let touched: Vec<_> = std::iter::once(bar).chain(grown).collect();
        if self.touched != touched {
            window.set_input_region(Some(&touched));
            self.touched = touched;
        }
    }

    fn battery(&self, cx: &App) -> Option<Battery> {
        self.shared.power.read(cx).state.battery
    }

    fn volume(&self, cx: &App) -> Option<Volume> {
        let output = self.shared.sound.read(cx).state.output.as_ref()?;
        Some(output.volume)
    }

    /// The desktops to show: a single one says nothing.
    fn desktops<'a>(&self, cx: &'a App) -> &'a [Desktop] {
        match self.shared.tasks.read(cx).desktops.as_slice() {
            [_] => &[],
            desktops => desktops,
        }
    }

    fn pager_look(&self, cx: &App) -> pager::Look {
        let pager = cx.global::<Settings>().pager;
        pager::Look {
            pager: match desktop::is_vesper(cx) {
                true => pager,
                false => pager.blind(),
            },
            scale: self.look.pager,
        }
    }

    /// What each desktop shows.
    fn desktop_cells(&self, window: &Window, cx: &App) -> Vec<pager::Cell> {
        let desktops = self.desktops(cx);
        let marks = match desktop::is_vesper(cx) {
            true => (1..=desktops.len())
                .map(|number| number.to_string())
                .collect(),
            false => marks(desktops),
        };
        let screen = window.display(cx).map(|screen| {
            let area = screens::area(&*screen, cx);
            let whole = |length: Pixels| f32::from(length).round() as i32;
            let (corner, size) = (area.origin, area.size);
            Area::new(
                whole(corner.x),
                whole(corner.y),
                whole(size.width),
                whole(size.height),
            )
        });
        let names = cx.global::<Settings>().desktop_names;
        let cells = desktops.iter().zip(marks).enumerate();
        let cells = cells.map(|(place, (desktop, mark))| pager::Cell {
            mark: own_name(place, desktop)
                .filter(|_| names)
                .map_or(mark, str::to_string),
            active: desktop.active,
            windows: screen.map_or_else(Vec::new, |screen| desktop::windows_on(place, screen, cx)),
        });
        cells.collect()
    }

    /// The icons of the system to show, in their order. Only the main screen has them.
    fn parts(&self, window: &Window, cx: &App) -> Vec<Part> {
        if !screens::is_main(window, cx) {
            return Vec::new();
        }
        let parts = cx.global::<Settings>().parts;
        parts
            .shown()
            .filter(|part| self.shared.has(*part, cx))
            .collect()
    }

    /// How wide the date and the time are. The time always has the same width, so nothing moves with it.
    fn clock_widths(&self, window: &Window, cx: &App) -> (f32, f32) {
        let wide = |text: String, size: f32, weight| {
            f32::from(hint::text_width(text, size, weight, window).ceil())
        };
        let times = ('0'..='9').map(|digit| {
            let text = date::widest(digit, self.seconds);
            wide(text, self.look.time, FontWeight::MEDIUM)
        });
        let date = cx.global::<Settings>().clock_date.then(|| {
            let date = date::date(&self.now, &rust_i18n::locale());
            wide(date, self.look.date, FontWeight::NORMAL)
        });
        (date.unwrap_or(0.0), times.fold(0.0, f32::max))
    }

    fn clock_width(&self, window: &Window, cx: &App) -> f32 {
        let (date, time) = self.clock_widths(window, cx);
        let text = match self.look.lines {
            true => date.max(time),
            false if date > 0.0 => date + metrics::CLOCK_GAP + time,
            false => time,
        };
        text + 2.0 * metrics::CLOCK_PADDING
    }

    fn part_width(&self, part: Part) -> f32 {
        match part {
            Part::Battery => self.look.battery,
            _ => self.look.status.0,
        }
    }

    /// Gives a floating bar the width of what it shows. The compositor decides the one of a full bar.
    fn fit(&self, window: &mut Window, cx: &App) {
        if self.shape == Shape::Full {
            return;
        }
        let (look, line) = (&self.look, self.look.line_width());
        let count = self.shared.tasks.read(cx).bar.len();
        let apps = (count as f32 * look.step() - metrics::BAR_GAP).max(0.0);
        let spring = look.growth_gap(biggest(cx.global::<Settings>()));
        let mut parts = vec![look.start.0, line, apps, spring];
        let cells = self.desktop_cells(window, cx);
        if !cells.is_empty() {
            let pager = self.pager_look(cx).width(&cells, window);
            parts.extend([line, pager + 2.0 * metrics::PAGER_PADDING]);
        }
        parts.push(line);
        parts.extend(
            self.parts(window, cx)
                .into_iter()
                .map(|part| self.part_width(part)),
        );
        parts.push(self.clock_width(window, cx));
        let width = px((look.width(&parts) + 2.0 * look.side()).ceil());
        if window.viewport_size().width != width {
            window.resize(size(width, self.window_height()));
        }
    }

    fn app(
        &self,
        index: usize,
        item: &Item,
        (seat, space): (Seat, f32),
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let (drawn, pointed) = (bounds.clone(), self.shared.tasks.clone());
        let position = self.position;
        let out = biggest(cx.global::<Settings>()).map_or(0.0, |biggest| {
            self.look.icon_out(biggest, position, item.windows > 0)
        });
        let place = panel::Place {
            out: px(out),
            ..self.place()
        };
        let palette = cx.palette();
        let icon = item.shortcut.icon.clone();
        // The big one is only for when the other does not have enough pixels.
        let needed = (seat.size * window.scale_factor()).ceil() as i32;
        let few = |icon: &Arc<RenderImage>| icon.size(0).width.0 < needed;
        let big = item.shortcut.big.as_ref();
        let shown = big.filter(|_| icon.as_ref().is_none_or(few));
        let picture = app_icon(shown.or(icon.as_ref()), seat.size, cx);
        let (width, height) = self.look.app;
        // The button goes out of the bar as its icon does, and both are drawn where the icon is now.
        let top = self.button_top();
        let middle = width / 2.0 + seat.middle - index as f32 * (width + metrics::BAR_GAP);
        let more = seat.size - f32::from(self.sizes.icon());
        let usual_top = top + self.look.icon_middle() - f32::from(self.sizes.icon()) / 2.0;
        let (icon_top, marks) = match position {
            Position::Top => (usual_top, more),
            Position::Bottom => (usual_top - more, 0.0),
        };
        let (shadow, name_of) = (
            palette.shadow.clone(),
            SharedString::from(format!("app {index}")),
        );
        let grows = growing(cx.global::<Settings>()).is_some();
        let wide = width.min(space);
        let behind = div()
            .id("behind")
            .absolute()
            .left(px(middle - wide / 2.0))
            .top(px(top))
            .w(px(wide))
            .h(px(height))
            .rounded(px(self.look.radius))
            .opacity(1.0 - (2.0 * seat.grown).min(1.0))
            // A dock only says it with the mark under the icon.
            .when(item.active && self.shape == Shape::Full, |behind| {
                behind.bg(palette.pressed)
            })
            .when(hovered && !item.active && !grows, |behind| {
                behind.group_hover(name_of.clone(), |style| style.bg(palette.hover))
            })
            .group_active(name_of.clone(), |style| style.bg(palette.pressed));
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
            .group(name_of)
            .absolute()
            .top_0()
            .w(px(width))
            .h(px(height + self.room))
            .child(behind)
            .children((seat.grown > 0.0).then(|| {
                let side = seat.size * metrics::ICON_SHADOW_PART;
                div()
                    .absolute()
                    .left(px(middle - side / 2.0))
                    .top(px(icon_top + seat.size - metrics::ICON_SHADOW_LINE))
                    .w(px(side))
                    .h(px(metrics::ICON_SHADOW_LINE))
                    .rounded_full()
                    .opacity(seat.grown)
                    .shadow(shadow)
            }))
            .child(
                div()
                    .absolute()
                    .left(px(middle - seat.size / 2.0))
                    .top(px(icon_top))
                    .child(picture),
            )
            .children((item.windows > 0).then(|| {
                let marks = top + height - self.look.dot_bottom - metrics::DOT + marks;
                dots(item, self.look.dots(), cx)
                    .left(px(middle - width / 2.0))
                    .w(px(width))
                    .top(px(marks))
            }))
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
            .on_drag(Moved { index, icon, top }, |moved, _, _, cx| {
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
                        ..place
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
            height: self.height(),
            out: px(0.0),
            edge: px(self.look.edge()),
            side: px(self.look.side()),
        }
    }

    /// Where the buttons of the applications start in the ones that go out of the bar.
    fn button_top(&self) -> f32 {
        match self.position {
            Position::Top => 0.0,
            Position::Bottom => self.room,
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
        // The settings have only one window.
        let another = windows == 0 || item.shortcut.application.id != settings::APP_ID;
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
            if another {
                rows.extend([open.hint(keys).into(), Row::Line]);
            }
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

    /// All the desktops, when the bar only shows the one in use.
    fn desktops_menu(&self, left: Pixels, window: &Window, cx: &mut App) {
        if panel::is_open(Kind::Menu, window, cx) {
            return panel::close(cx);
        }
        let desktops = self.desktops(cx).iter().enumerate();
        let rows = desktops.map(|(place, desktop)| {
            let (tasks, id) = (self.shared.tasks.clone(), desktop.id);
            let icon = match desktop.active {
                true => IconName::Check,
                false => IconName::Monitor,
            };
            menu::item(icon, desktop_name(place, desktop), move |_, cx| {
                tasks.read(cx).show(id);
            })
            .into()
        });
        let rows = rows.collect();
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
        let step = self.look.step();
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

    /// Takes the icon that is being moved to the place of the one under the pointer. It is kept when it is let go.
    fn move_part(&mut self, part: Part, x: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        if self.taken != Some(part) {
            self.taken = Some(part);
            cx.notify();
        }
        let shown = self.parts(window, cx);
        let Some(from) = shown.iter().position(|other| *other == part) else {
            return;
        };
        // Past the middle of another one, so a wide one does not come back.
        let middle = |part: &Part| self.buttons[kind_of(*part) as usize].get().center().x;
        let after = shown[from + 1..].iter().rfind(|other| x > middle(other));
        let before = shown[..from].iter().find(|other| x < middle(other));
        if let Some(other) = after.or(before).copied() {
            live::try_out(window, cx, |settings| {
                let to = settings.parts.place(other);
                settings.parts.relocate(part, to);
            });
        }
    }

    fn end_part(&mut self, cx: &mut Context<Self>) {
        if self.taken.take().is_some() {
            live::save(cx);
            cx.notify();
        }
    }

    /// The applications, each one in its place whatever it grew.
    fn apps(
        &self,
        seats: &[Seat],
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let tasks = self.shared.tasks.read(cx);
        let moving = self.moving.filter(|_| cx.has_active_drag());
        let apps = tasks.bar.items().enumerate().zip(seats);
        let apps = apps.filter(|((index, _), _)| moving.is_none_or(|(from, _)| from != *index));
        // What each one has between its neighbours.
        let space = |place: usize| {
            let near = |pair: &[Seat]| pair[1].middle - pair[0].middle;
            let pairs = seats[place.saturating_sub(1)..].windows(2);
            pairs.take(2).map(near).fold(f32::MAX, f32::min)
        };
        let mut apps: Vec<Stateful<Div>> = apps
            .map(|((index, item), seat)| {
                let space = space(index) - metrics::BAR_GAP;
                self.app(index, &item, (*seat, space), hovered, window, cx)
            })
            .collect();
        if let Some((_, to)) = moving {
            let palette = cx.palette();
            let first = self.first.clone();
            let (width, height) = self.look.app;
            let gap = div()
                .id("gap")
                .absolute()
                .top(px(self.button_top()))
                .w(px(width))
                .h(px(height))
                .rounded(px(self.look.radius))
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
            apps.insert(to.min(apps.len()), gap);
        }
        let (width, height) = self.look.app;
        let step = width + metrics::BAR_GAP;
        let all = (apps.len() as f32 * step - metrics::BAR_GAP).max(0.0);
        let apps = apps.into_iter().enumerate();
        let apps = apps.map(move |(place, app)| app.left(px(place as f32 * step)));
        // Each one goes out of it on the side of the windows.
        div().flex_none().w(px(all)).h(px(height)).child(
            div()
                .relative()
                .top(px(-self.button_top()))
                .size_full()
                .children(apps),
        )
    }

    /// Tells the compositor where each application was drawn, which is where its windows go when they are minimized.
    fn tell_icons(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        if !desktop::is_vesper(cx) {
            return None;
        }
        let (first, told) = (self.first.clone(), self.told.clone());
        let app_ids = self.shared.tasks.read(cx).bar.app_ids();
        let width = self.look.app.0;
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
            ..self.place()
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
            Kind::Keyboard => {
                let (layouts, used) = desktop::layouts(cx);
                let next = (used + 1) % layouts.len().max(1);
                desktop::ask(&Request::Layout(next), cx);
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
            .h(px(self.look.status.1))
            .justify_center()
            .whitespace_nowrap()
            .rounded(px(self.look.radius))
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
            .w(px(self.look.start.0))
            .h(px(self.look.start.1))
            .when(open, |button| button.bg(palette.accent_subtle))
            .child(star(self.look.star, palette.accent_text))
    }

    fn pager(
        &self,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let palette = cx.palette();
        let (look, cells) = (self.pager_look(cx), self.desktop_cells(window, cx));
        let desktops = self.desktops(cx);
        let vesper = desktop::is_vesper(cx);
        // One that already shows its name does not say it again.
        let names = !(cx.global::<Settings>().desktop_names && look.pager.writes());
        let bar = self.place();
        let button = |place: usize, drawn: Div| {
            let bounds = Rc::new(Cell::new(Bounds::default()));
            let (at_now, menu) = (bounds.clone(), bounds.clone());
            let (list, pointed) = (bounds.clone(), self.shared.tasks.clone());
            let (tasks, desktop) = (self.shared.tasks.clone(), &desktops[place]);
            let id = desktop.id;
            drawn
                .id(("desktop", place))
                .role(Role::Button)
                .aria_label(desktop_name(place, desktop))
                .aria_selected(desktop.active)
                .when(hovered, |button| button.hover(|style| style.opacity(0.8)))
                .child(
                    canvas(move |at, _, _| at_now.set(at), |_, (), _, _| {})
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
                            ..bar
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
                .map(|button| match look.pager {
                    Pager::One => button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |bar, _, window, cx| {
                            cx.stop_propagation();
                            hint::close(cx);
                            bar.desktops_menu(list.get().left(), window, cx);
                        }),
                    ),
                    _ => button.on_click(move |_, _, cx| {
                        hint::close(cx);
                        tasks.read(cx).show(id);
                    }),
                })
                .into_any_element()
        };
        (!cells.is_empty()).then(|| {
            look.draw(&cells, window, &palette, button)
                .px(px(metrics::PAGER_PADDING))
        })
    }

    /// An icon of the system, with its panel.
    fn part(
        &self,
        part: Part,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        let palette = cx.palette();
        let button = match part {
            Part::Keyboard => self.keyboard(hovered, window, cx),
            Part::Wifi => self.wifi(hovered, window, cx),
            Part::Bluetooth => self.bluetooth(hovered, window, cx),
            Part::Sound => self.sound(self.volume(cx)?, hovered, window, cx),
            Part::Battery => self.charge(self.battery(cx)?, hovered, window, cx),
            Part::Notices => self.bell(hovered, window, cx),
        };
        let taken = self.taken == Some(part) && cx.has_active_drag();
        let mark = div()
            .absolute()
            .inset_0()
            .rounded(px(self.look.radius))
            .border(px(1.5))
            .border_color(palette.accent);
        let button = button
            .w(px(self.part_width(part)))
            .when(taken, |button| button.bg(palette.accent_subtle).child(mark))
            .on_drag(part, |_, _, _, cx| {
                // The press opened it.
                panel::close(cx);
                cx.new(|_| Taken)
            });
        Some(button)
    }

    fn icon(&self, icon: IconName) -> Icon {
        Icon::new(icon).with_size(px(self.look.icon))
    }

    /// The layout in use, in the letters of its country.
    fn keyboard(&self, hovered: bool, window: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let (layouts, used) = desktop::layouts(cx);
        let code = layouts.get(used).map_or("", |code| split_layout(code).0);
        let code = code.to_uppercase();
        let label = t!("bar.keyboard", name = code).into_owned();
        self.button(Kind::Keyboard, label, hovered, window, cx)
            .child(
                div()
                    .text_size(px(self.look.time))
                    .font_weight(FontWeight::MEDIUM)
                    .child(code),
            )
    }

    fn wifi(&self, hovered: bool, window: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let wifi = &self.shared.wifi.read(cx).state;
        let label = match wifi.current() {
            _ if !wifi.enabled => t!("bar.wifi_off"),
            Some(network) => t!("bar.wifi", name = network.name()),
            None => t!("bar.wifi_none"),
        };
        self.button(Kind::Wifi, label.into_owned(), hovered, window, cx)
            .child(status_icon(wifi, self.look.icon))
    }

    fn bluetooth(&self, hovered: bool, window: &Window, cx: &Context<Self>) -> Stateful<Div> {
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
        self.button(Kind::Bluetooth, label.into_owned(), hovered, window, cx)
            .child(self.icon(icon))
    }

    fn sound(
        &self,
        volume: Volume,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let label = match volume.muted {
            true => t!("bar.muted"),
            false => t!("bar.volume", percent = volume.percent),
        };
        self.button(Kind::Sound, label.into_owned(), hovered, window, cx)
            .child(self.icon(volume_icon(volume)))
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

    fn bell(&self, hovered: bool, window: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let palette = cx.palette();
        let notices = &self.shared.notices.read(cx).state;
        let unseen = notices.unseen();
        let label = match unseen {
            0 => t!("notices.title").into_owned(),
            count => locale::plural("bar.notices", count),
        };
        let icon = match notices.is_quiet(&self.now) {
            true => IconName::BellOff,
            false => IconName::Bell,
        };
        let (over, beside) = metrics::BELL_MARK_OUT;
        let mark = div()
            .absolute()
            .top(px(-over))
            .right(px(-beside))
            .size(px(metrics::BELL_MARK))
            .rounded_full()
            .bg(palette.accent);
        let bell = div().relative().child(self.icon(icon));
        self.button(Kind::Notices, label, hovered, window, cx)
            .child(bell.when(unseen > 0, |bell| bell.child(mark)))
    }

    fn charge(
        &self,
        battery: Battery,
        hovered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let label = t!("bar.battery", percent = battery.percent).into_owned();
        self.button(Kind::Battery, label, hovered, window, cx)
            .gap(px(5.0))
            .text_size(px(self.look.text))
            .child(battery_icon(battery, cx).with_size(px(self.look.icon)))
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
        let time = match self.seconds {
            true => date::time_with_seconds(&self.now),
            false => date::time(&self.now),
        };
        let time = div()
            .text_size(px(self.look.time))
            .font_weight(FontWeight::MEDIUM)
            .child(time);
        let date = cx.global::<Settings>().clock_date.then(|| {
            div()
                .text_size(px(self.look.date))
                .text_color(cx.palette().fg_muted)
                .child(date)
        });
        let button = self
            .button(Kind::Calendar, label, hovered, window, cx)
            .w(px(self.clock_width(window, cx)));
        match self.look.lines {
            true => button
                .flex_col()
                .gap(px(metrics::CLOCK_LINE_GAP))
                .child(time.line_height(px(1.25 * self.look.time)))
                .children(date.map(|date| date.line_height(px(1.25 * self.look.date)))),
            false => button
                .gap(px(metrics::CLOCK_GAP))
                .children(date)
                .child(time),
        }
    }
}

impl Render for Bar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        log::trace!("render of the bar");
        let palette = cx.palette();
        let fonts = telaio_ui::Fonts::default();
        let border = px(metrics::BAR_BORDER);
        let (edge, side) = (px(self.look.edge()), px(self.look.side()));
        // gpui keeps the last place of the pointer when it leaves a window, and what was under it would
        // stay lit.
        let hovered = window.is_window_hovered();
        let seats = self.seats(hovered, window, cx);
        self.take_pointer(&seats, window);
        let free = self.free.clone();
        let free = canvas(move |at, _, _| free.set(at.size.width), |_, (), _, _| {});
        let (shape, position) = (self.shape, self.position);
        let edges = |part: Div| match (shape, position) {
            // Its line is on it, and takes no place.
            (Shape::Floating, _) => part,
            (Shape::Full, Position::Top) => part.border_b(border),
            (Shape::Full, Position::Bottom) => part.border_t(border),
        };
        let at_edge = |part: Div| match position {
            Position::Top => part.top(edge),
            Position::Bottom => part.bottom(edge),
        };
        // Apart, because a border is drawn over what its box has, and the icons go over it.
        let behind = div()
            .absolute()
            .left(side)
            .right(side)
            .h(self.height())
            .map(edges)
            .map(at_edge)
            .map(|behind| match shape {
                Shape::Floating => glass(behind, self.look.round, &palette),
                Shape::Full => behind.bg(palette.surface).border_color(palette.border),
            });
        let cells = self.pager(hovered, window, cx);
        let parts = self.parts(window, cx).into_iter();
        let parts: Vec<_> = parts
            .filter_map(|part| self.part(part, hovered, window, cx))
            .collect();
        let bar = h_flex()
            .absolute()
            .left(side)
            .right(side)
            .h(self.height())
            .px(px(self.look.padding))
            .gap(px(metrics::BAR_GAP))
            .font_family(fonts.ui_family)
            .text_size(px(fonts.ui_size))
            .text_color(palette.fg)
            .map(edges)
            .children(self.tell_icons(cx))
            .child(self.start(hovered, window, cx))
            .child(line(&self.look, cx))
            .child(self.apps(&seats, hovered, window, cx))
            .child(div().flex_1().child(free.size_full()))
            .children(cells.map(|cells| {
                h_flex()
                    .flex_none()
                    .gap(px(metrics::BAR_GAP))
                    .child(line(&self.look, cx))
                    .child(cells)
            }))
            .child(line(&self.look, cx))
            .children(parts)
            .child(self.clock(hovered, window, cx));
        div()
            .relative()
            .size_full()
            // The compositor only closes a panel with the clicks on other programs.
            .on_any_mouse_down(cx.listener(|bar, event: &MouseDownEvent, window, cx| {
                panel::close(cx);
                if event.button == MouseButton::Right {
                    hint::close(cx);
                    bar.bar_menu(event.position.x, window, cx);
                }
            }))
            .on_mouse_move(cx.listener(|bar, event: &MouseMoveEvent, _, cx| {
                bar.follow_pointer(event.position, cx);
            }))
            .on_drag_move(cx.listener(|bar, event: &DragMoveEvent<Moved>, _, cx| {
                let from = event.drag(cx).index;
                bar.move_app(from, event.event.position.x, cx);
            }))
            .on_drop(cx.listener(|bar, _: &Moved, window, cx| bar.end_move(window, cx)))
            .on_drag_move(cx.listener(|bar, event: &DragMoveEvent<Part>, window, cx| {
                let part = *event.drag(cx);
                bar.move_part(part, event.event.position.x, window, cx);
            }))
            .on_drop(cx.listener(|bar, _: &Part, _, cx| bar.end_part(cx)))
            // The bar is low, and the pointer leaves it easily.
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|bar, _, window, cx| {
                    bar.end_move(window, cx);
                    bar.end_part(cx);
                }),
            )
            .child(behind)
            .child(at_edge(bar))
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

/// The button of an icon of the system opens this.
fn kind_of(part: Part) -> Kind {
    match part {
        Part::Keyboard => Kind::Keyboard,
        Part::Wifi => Kind::Wifi,
        Part::Bluetooth => Kind::Bluetooth,
        Part::Sound => Kind::Sound,
        Part::Battery => Kind::Battery,
        Part::Notices => Kind::Notices,
    }
}

/// What a floating bar is made of: what is under it shows a little.
fn glass(behind: Div, round: f32, palette: &Palette) -> Div {
    let (surface, light, dark) = match palette.dark {
        true => (0.90, white().opacity(0.12), black().opacity(0.35)),
        false => (0.92, white().opacity(0.9), black().opacity(0.10)),
    };
    let edge = BoxShadow::new(px(0.0), px(0.0), dark).spread_radius(px(1.0));
    let mut shadow = vec![edge];
    shadow.extend(palette.shadow.iter().cloned());
    behind
        .bg(palette.surface.opacity(surface))
        .border(px(metrics::BAR_BORDER))
        .border_color(light)
        .rounded(px(round))
        .shadow(shadow)
}

/// What separates the parts of the bar.
fn line(look: &Look, cx: &App) -> Div {
    let (height, margin) = look.line;
    div()
        .flex_none()
        .w(px(1.0))
        .h(px(height))
        .mx(px(margin))
        .bg(cx.palette().border_strong)
}

/// A mark for each window of an application, while they fit. The first one is longer in the active one.
fn dots(item: &Item, most: usize, cx: &App) -> Div {
    let palette = cx.palette();
    let active = item.active;
    let color = if active {
        palette.accent
    } else {
        palette.fg_muted
    };
    h_flex()
        .absolute()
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

/// Updates the time once a minute, or once a second when it shows them. In between the bar does nothing.
fn tick(seconds: bool, cx: &mut Context<Bar>) -> Task<()> {
    cx.spawn(async move |bar, cx| {
        loop {
            let now = Local::now();
            let wait = match seconds {
                true => clock::until_next_second(now.nanosecond()),
                false => clock::until_next_minute(now.second(), now.nanosecond()),
            };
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
