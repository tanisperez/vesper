//! Everything the compositor knows, and its loop.

use std::ffi::OsString;
use std::sync::Arc;
use std::time::{Duration, Instant};

use smithay::desktop::{PopupManager, Space, Window, layer_map_for_output};
use smithay::input::keyboard::XkbConfig;
use smithay::input::pointer::{CursorImageStatus, PointerHandle};
use smithay::input::{Seat, SeatState};
use smithay::output::Output;
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{EventLoop, Interest, LoopHandle, LoopSignal, Mode, PostAction};
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, Display, DisplayHandle};
use smithay::utils::{Clock, Logical, Monotonic, Point, Rectangle, SERIAL_COUNTER};
use smithay::wayland::compositor::{CompositorClientState, CompositorState};
use smithay::wayland::cursor_shape::CursorShapeManagerState;
use smithay::wayland::dmabuf::DmabufState;
use smithay::wayland::fractional_scale::FractionalScaleManagerState;
use smithay::wayland::idle_inhibit::IdleInhibitManagerState;
use smithay::wayland::idle_notify::IdleNotifierState;
use smithay::wayland::input_method::InputMethodManagerState;
use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState;
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::pointer_constraints::PointerConstraintsState;
use smithay::wayland::pointer_gestures::PointerGesturesState;
use smithay::wayland::presentation::PresentationState;
use smithay::wayland::relative_pointer::RelativePointerManagerState;
use smithay::wayland::security_context::SecurityContextState;
use smithay::wayland::selection::data_device::DataDeviceState;
use smithay::wayland::selection::ext_data_control::DataControlState;
use smithay::wayland::selection::primary_selection::PrimarySelectionState;
use smithay::wayland::shell::wlr_layer::WlrLayerShellState;
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
use smithay::wayland::shell::xdg::{PopupSurface, XdgShellState};
use smithay::wayland::shm::ShmState;
use smithay::wayland::single_pixel_buffer::SinglePixelBufferState;
use smithay::wayland::socket::ListeningSocketSource;
use smithay::wayland::text_input::TextInputManagerState;
use smithay::wayland::viewporter::ViewporterState;
use smithay::wayland::xdg_activation::XdgActivationState;
use smithay::wayland::xdg_foreign::XdgForeignState;
use smithay::wayland::xwayland_shell::XWaylandShellState;
use smithay::xwayland::X11Wm;
use vesper_core::energy::Lid;
use vesper_core::layout::{Area, Split, Zone};
use vesper_core::screens;

use crate::Failure;
use crate::backend::{Backend, Drawn};
use crate::capture::Captures;
use crate::choosing::Choosing;
use crate::cursor::Cursors;
use crate::keys::Keys;
use crate::link::Link;
use crate::lists::Lists;
use crate::lock::Lock;
use crate::motion::Stage;
use crate::render::Painter;
use crate::rest::Rest;
use crate::scales::Scales;
use crate::session::Session;
use crate::windows::{Desktop, Managed};

/// What is known of each program that connects.
#[derive(Default)]
pub struct Program {
    pub compositor: CompositorClientState,
    /// It runs inside of a sandbox, and does not get what only a part of the desktop needs.
    pub sandboxed: bool,
}

impl ClientData for Program {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

/// Whether a program may use the protocols of the desktop itself.
pub fn trusted(client: &Client) -> bool {
    let program = client.get_data::<Program>();
    program.is_none_or(|program| !program.sandboxed)
}

/// A screen, and whether it has to be drawn.
pub struct Screen {
    pub output: Output,
    pub about: screens::Screen,
    /// Something changed since it was drawn.
    pub dirty: bool,
    /// The last picture is not shown yet.
    pub waiting: bool,
}

pub struct Dragged {
    pub surface: WlSurface,
    pub offset: Point<i32, Logical>,
}

/// The protocols that Smithay answers by itself. They only have to live.
struct Globals {
    _outputs: OutputManagerState,
    _viewporter: ViewporterState,
    _presentation: PresentationState,
    _scales: FractionalScaleManagerState,
    _pixels: SinglePixelBufferState,
    _shapes: CursorShapeManagerState,
    _inhibit: IdleInhibitManagerState,
    _decoration: XdgDecorationState,
}

pub struct Vesper {
    pub handle: LoopHandle<'static, Vesper>,
    pub signal: LoopSignal,
    pub display: DisplayHandle,
    pub clock: Clock<Monotonic>,
    pub start: Instant,
    pub socket: OsString,
    /// Out of its place only while it draws.
    pub backend: Option<Backend>,
    pub painter: Option<Painter>,
    pub session: Session,

    pub screens: Vec<Screen>,
    pub scales: Scales,
    /// The windows of the desktop in use that are not minimized, from the back to the front.
    pub space: Space<Window>,
    /// All of them, in the order they opened.
    pub windows: Vec<Managed>,
    pub last_window: u32,
    /// The numbers of the windows, the last used first.
    pub recent: Vec<u32>,
    /// The desktop itself, while it has the keyboard because of a click. No window is in use then.
    pub clicked_layer: Option<smithay::desktop::LayerSurface>,
    pub desktops: Vec<Desktop>,
    pub desktop: usize,
    /// Where the window that is being dragged would go.
    pub preview: Option<(Zone, Rectangle<i32, Logical>)>,
    /// How the windows that are side by side share each screen of each desktop. The others share it in halves.
    pub splits: Vec<(Output, usize, Split)>,
    /// The gap that the user is moving.
    pub moving_gap: Option<Area>,
    pub choosing: Option<Choosing>,
    pub stage: Stage,
    pub link: Link,
    /// It draws the screens for a picture that the user asked for.
    pub freezing: bool,
    pub lock: Lock,
    pub popups: PopupManager,
    /// The open menus that have the keyboard.
    pub menus: Vec<PopupSurface>,
    /// How many buttons of the pointer are down.
    pub pressed: usize,
    pub lists: Lists,
    pub captures: Captures,

    pub seat: Seat<Self>,
    pub pointer: PointerHandle<Self>,
    pub keys: Keys,
    pub cursor: CursorImageStatus,
    pub cursors: Cursors,
    /// How the user wants the keyboard and the pointers, until the shell says it, as they are usually.
    pub input: vesper_core::input::Input,
    /// Whether the numbers of the keyboard were already turned on.
    pub numbers_set: bool,
    /// The place of the layout that the shell knows.
    pub layout_told: usize,
    pub dragged: Option<Dragged>,
    /// The surfaces that keep the screen on.
    pub awake: Vec<WlSurface>,
    pub rest: Rest,
    pub lid: Lid,

    pub compositor: CompositorState,
    pub shell: XdgShellState,
    pub layers: WlrLayerShellState,
    pub shm: ShmState,
    pub dmabuf: DmabufState,
    pub seats: SeatState<Self>,
    pub data: DataDeviceState,
    pub primary: PrimarySelectionState,
    pub data_control: DataControlState,
    pub activation: XdgActivationState,
    pub foreign: XdgForeignState,
    pub idle: IdleNotifierState<Self>,
    pub shortcuts: KeyboardShortcutsInhibitState,
    pub xwayland_shell: XWaylandShellState,
    pub x11: Option<X11Wm>,
    pub x11_display: Option<u32>,
    _globals: Globals,
}

const REPEAT_DELAY: i32 = 400;
const REPEAT_RATE: i32 = 30;

impl Vesper {
    pub fn new(events: &EventLoop<'static, Self>, display: Display<Self>) -> Result<Self, Failure> {
        let handle = events.handle();
        let dh = display.handle();
        let clock = Clock::new();
        let source = ListeningSocketSource::new_auto()?;
        let socket = source.socket_name().to_os_string();
        handle.insert_source(source, |stream, (), state| {
            if let Err(error) = state
                .display
                .insert_client(stream, Arc::new(Program::default()))
            {
                log::warn!("a program could not connect: {error}");
            }
        })?;
        handle.insert_source(
            Generic::new(display, Interest::READ, Mode::Level),
            |_, display, state| {
                // SAFETY: the display is never taken out of its source, nor dropped before it.
                #[allow(unsafe_code)]
                unsafe { display.get_mut() }.dispatch_clients(state)?;
                state.changed();
                Ok(PostAction::Continue)
            },
        )?;

        let mut seats = SeatState::new();
        let mut seat = seats.new_wl_seat(&dh, "seat0");
        let pointer = seat.add_pointer();
        let layout = crate::keys::layout();
        if let Err(error) = seat.add_keyboard(layout.config(), REPEAT_DELAY, REPEAT_RATE) {
            log::warn!(
                "the keyboard layout {:?} does not work: {error}",
                layout.layout
            );
            seat.add_keyboard(XkbConfig::default(), REPEAT_DELAY, REPEAT_RATE)?;
        }

        let primary = PrimarySelectionState::new::<Self>(&dh);
        TextInputManagerState::new::<Self>(&dh);
        InputMethodManagerState::new::<Self, _>(&dh, trusted);
        RelativePointerManagerState::new::<Self>(&dh);
        PointerConstraintsState::new::<Self>(&dh);
        PointerGesturesState::new::<Self>(&dh);
        SecurityContextState::new::<Self, _>(&dh, trusted);
        crate::fixes::offer(&dh);
        let globals = Globals {
            _outputs: OutputManagerState::new_with_xdg_output::<Self>(&dh),
            _viewporter: ViewporterState::new::<Self>(&dh),
            _presentation: PresentationState::new::<Self>(&dh, clock.id() as u32),
            _scales: FractionalScaleManagerState::new::<Self>(&dh),
            _pixels: SinglePixelBufferState::new::<Self>(&dh),
            _shapes: CursorShapeManagerState::new::<Self>(&dh),
            _inhibit: IdleInhibitManagerState::new::<Self>(&dh),
            _decoration: XdgDecorationState::new::<Self>(&dh),
        };
        Ok(Self {
            signal: events.get_signal(),
            start: Instant::now(),
            socket,
            backend: None,
            painter: None,
            session: Session::default(),
            screens: Vec::new(),
            scales: Scales::default(),
            space: Space::default(),
            windows: Vec::new(),
            last_window: 0,
            recent: Vec::new(),
            clicked_layer: None,
            desktops: Desktop::initial(),
            desktop: 0,
            preview: None,
            splits: Vec::new(),
            moving_gap: None,
            choosing: None,
            stage: Stage::default(),
            link: Link::default(),
            freezing: false,
            lock: Lock::default(),
            popups: PopupManager::default(),
            menus: Vec::new(),
            pressed: 0,
            lists: Lists::new(&dh),
            captures: Captures::new(&dh),
            seat,
            pointer,
            keys: Keys::default(),
            cursor: CursorImageStatus::default_named(),
            cursors: Cursors::load(),
            input: vesper_core::input::Input::default(),
            numbers_set: false,
            layout_told: 0,
            dragged: None,
            awake: Vec::new(),
            rest: Rest::default(),
            lid: Lid::default(),
            compositor: CompositorState::new::<Self>(&dh),
            shell: XdgShellState::new::<Self>(&dh),
            layers: WlrLayerShellState::new_with_filter::<Self, _>(&dh, trusted),
            shm: ShmState::new::<Self>(&dh, Vec::new()),
            dmabuf: DmabufState::new(),
            seats,
            data: DataDeviceState::new::<Self>(&dh),
            data_control: DataControlState::new::<Self, _>(&dh, Some(&primary), trusted),
            primary,
            activation: XdgActivationState::new::<Self>(&dh),
            foreign: XdgForeignState::new::<Self>(&dh),
            idle: IdleNotifierState::new(&dh, handle.clone()),
            shortcuts: KeyboardShortcutsInhibitState::new::<Self>(&dh),
            xwayland_shell: XWaylandShellState::new::<Self>(&dh),
            x11: None,
            x11_display: None,
            _globals: globals,
            handle,
            display: dh,
            clock,
        })
    }

    /// Something that is on a screen may be another. Only drawing says whether it is.
    pub fn changed(&mut self) {
        for screen in &mut self.screens {
            screen.dirty = true;
        }
    }

    /// At the end of each turn of the loop, which sleeps until there is something to do.
    pub fn after_events(&mut self) {
        self.space.refresh();
        self.popups.cleanup();
        self.awake.retain(smithay::utils::IsAlive::alive);
        let kept_on = self.is_kept_on();
        self.idle.set_is_inhibited(kept_on);
        self.end_motions();
        self.paste();
        self.tell_scales();
        self.draw();
        self.give_captures(None);
        self.tell_lists();
        if let Err(error) = self.display.flush_clients() {
            log::warn!("could not answer the programs: {error}");
        }
    }

    /// The window in use gets the keyboard and the pointer again when the last menu closes. Smithay would leave the
    /// keyboard to who opened the menu, which may be the bar, and the pointer with the menu until it moves.
    pub fn menu_closed(&mut self, closed: &PopupSurface) {
        let before = self.menus.len();
        self.menus.retain(|menu| menu != closed && menu.alive());
        if before == 0 || !self.menus.is_empty() {
            return;
        }
        // Now that its surface is still there, so its program knows that it does not have the keys anymore. gpui would
        // repeat for ever the one that closed it.
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.unset_grab(self);
        }
        self.focus_active();
        let pointer = self.pointer.clone();
        if pointer.is_grabbed() && self.pressed == 0 {
            let time = self.clock.now().as_millis();
            pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), time);
            self.look_under_pointer();
        }
    }

    fn draw(&mut self) {
        for place in 0..self.screens.len() {
            let screen = &mut self.screens[place];
            if !screen.dirty || screen.waiting {
                continue;
            }
            screen.dirty = false;
            let moving = self.is_moving();
            let screen = &mut self.screens[place];
            let output = screen.output.clone();
            let Some(mut backend) = self.backend.take() else {
                return;
            };
            let drawn = backend.draw(self, &output);
            self.backend = Some(backend);
            self.give_captures(Some(&output));
            let Some(screen) = self
                .screens
                .iter_mut()
                .find(|screen| screen.output == output)
            else {
                continue;
            };
            screen.dirty |= moving;
            match drawn {
                // The screen tells when it shows it.
                Drawn::Told => screen.waiting = true,
                // Nobody will tell. The programs wait for the next picture all the same.
                Drawn::Untold => {
                    screen.waiting = true;
                    let timer = Timer::from_duration(frame(&output));
                    let shown = self.handle.insert_source(timer, move |_, (), state| {
                        state.shown(&output);
                        TimeoutAction::Drop
                    });
                    if let Err(error) = shown {
                        log::error!("no more pictures: {error}");
                    }
                }
                Drawn::Off => {}
            }
        }
    }

    /// The last picture of a screen is on it, so there may be another.
    pub fn shown(&mut self, output: &Output) {
        if let Some(screen) = self
            .screens
            .iter_mut()
            .find(|screen| screen.output == *output)
        {
            screen.waiting = false;
        }
    }

    /// Adds a screen at the right of the others.
    pub fn add_screen(&mut self, output: Output, about: screens::Screen) {
        self.screens.push(Screen {
            output,
            about,
            dirty: true,
            waiting: false,
        });
        self.scale_screen(self.screens.len() - 1);
        self.arrange_screens();
    }

    pub fn remove_screen(&mut self, output: &Output) {
        self.screens.retain(|screen| screen.output != *output);
        self.space.unmap_output(output);
        self.arrange_screens();
    }

    /// Puts the screens side by side, and the windows inside of them.
    pub fn arrange_screens(&mut self) {
        let mut x = 0;
        for screen in &self.screens {
            let output = &screen.output;
            output.change_current_state(None, None, None, Some((x, 0).into()));
            self.space.map_output(output, (x, 0));
            layer_map_for_output(output).arrange();
            x += self
                .space
                .output_geometry(output)
                .unwrap_or_default()
                .size
                .w;
        }
        self.rearrange_windows();
        self.tell_screens(false);
        self.changed();
    }

    /// The screen under a point, or else the first one.
    pub fn output_at(&self, at: Point<f64, Logical>) -> Option<Output> {
        let under = self.space.output_under(at).next();
        under.or_else(|| self.space.outputs().next()).cloned()
    }

    /// The screen of the pointer, where the new things open.
    pub fn output_in_use(&self) -> Option<Output> {
        self.output_at(self.pointer.current_location())
    }

    /// What the bars leave free of a screen.
    pub fn free_area(&self, output: &Output) -> Area {
        let screen = self.space.output_geometry(output).unwrap_or_default();
        let free = layer_map_for_output(output).non_exclusive_zone();
        Area::new(
            screen.loc.x + free.loc.x,
            screen.loc.y + free.loc.y,
            free.size.w,
            free.size.h,
        )
    }

    pub fn screen_area(&self, output: &Output) -> Area {
        area(self.space.output_geometry(output).unwrap_or_default())
    }

    /// What is under the pointer may be another without it moving.
    pub fn look_under_pointer(&mut self) {
        let pointer = self.pointer.clone();
        if pointer.is_grabbed() {
            return;
        }
        let location = pointer.current_location();
        let event = smithay::input::pointer::MotionEvent {
            location,
            serial: SERIAL_COUNTER.next_serial(),
            time: self.clock.now().as_millis(),
        };
        let under = self.surface_under(location);
        pointer.motion(self, under, &event);
        pointer.frame(self);
        self.show_edges(location);
    }
}

/// How long a picture stays on the screen.
pub fn frame(output: &Output) -> Duration {
    let refresh = output.current_mode().map_or(60_000, |mode| mode.refresh);
    Duration::from_secs_f64(1000.0 / f64::from(refresh.max(1000)))
}

pub fn area(rectangle: Rectangle<i32, Logical>) -> Area {
    let (loc, size) = (rectangle.loc, rectangle.size);
    Area::new(loc.x, loc.y, size.w, size.h)
}

pub fn rectangle(area: Area) -> Rectangle<i32, Logical> {
    Rectangle::new((area.x, area.y).into(), (area.width, area.height).into())
}
