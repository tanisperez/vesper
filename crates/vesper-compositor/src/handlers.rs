//! What Smithay asks for each protocol.

use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::time::Duration;

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::renderer::ImportDma as _;
use smithay::backend::renderer::utils::{on_commit_buffer_handler, with_renderer_surface_state};
use smithay::desktop::{
    LayerSurface, PopupGrab, PopupKeyboardGrab, PopupKind, PopupManager, PopupPointerGrab,
    PopupUngrabStrategy, Window, WindowSurfaceType, find_popup_root_surface, get_popup_toplevel_coords,
    layer_map_for_output,
};
use smithay::input::keyboard::LedState;
use smithay::input::pointer::{CursorImageStatus, CursorImageSurfaceData, Focus, PointerHandle};
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::output::Output;
use smithay::reexports::calloop::Interest;
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_data_source::WlDataSource;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_seat::WlSeat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, Resource as _};
use smithay::utils::{Logical, Point, Rectangle, SERIAL_COUNTER, Serial};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    BufferAssignment, CompositorClientState, CompositorHandler, CompositorState, SurfaceAttributes,
    add_blocker, add_pre_commit_hook, is_sync_subsurface, with_states,
};
use smithay::wayland::dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier, get_dmabuf};
use smithay::wayland::fractional_scale::{FractionalScaleHandler, with_fractional_scale};
use smithay::wayland::idle_inhibit::IdleInhibitHandler;
use smithay::wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState};
use smithay::wayland::input_method::{InputMethodHandler, PopupSurface as InputPopup};
use smithay::wayland::keyboard_shortcuts_inhibit::{
    KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState, KeyboardShortcutsInhibitor,
};
use smithay::wayland::output::OutputHandler;
use smithay::wayland::pointer_constraints::{PointerConstraintsHandler, with_pointer_constraint};
use smithay::wayland::seat::WaylandFocus as _;
use smithay::wayland::security_context::{
    SecurityContext, SecurityContextHandler, SecurityContextListenerSource,
};
use smithay::wayland::selection::data_device::{
    ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler, set_data_device_focus,
};
use smithay::wayland::selection::ext_data_control::{DataControlHandler, DataControlState};
use smithay::wayland::selection::primary_selection::{
    PrimarySelectionHandler, PrimarySelectionState, set_primary_focus,
};
use smithay::wayland::selection::{SelectionHandler, SelectionSource, SelectionTarget};
use smithay::wayland::shell::wlr_layer::{
    Layer, LayerSurface as WlrLayer, LayerSurfaceData, WlrLayerShellHandler, WlrLayerShellState,
};
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::wayland::tablet_manager::TabletSeatHandler;
use smithay::wayland::xdg_activation::{
    XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
};
use smithay::wayland::xdg_foreign::{XdgForeignHandler, XdgForeignState};
use smithay::xwayland::XWaylandClientData;
use vesper_core::motion::Motion;
use vesper_core::layout::{Edges, Zone};

use crate::arrangement;
use crate::focus::KeyboardFocus;
use crate::state::{Dragged, Program, Vesper};
use crate::windows::Place;

/// How long the bar has to open its start menu.
const MENU_TIME: Duration = Duration::from_secs(1);

impl BufferHandler for Vesper {
    fn buffer_destroyed(&mut self, _: &WlBuffer) {}
}

impl CompositorHandler for Vesper {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }

    #[allow(clippy::expect_used)]
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        if let Some(program) = client.get_data::<Program>() {
            return &program.compositor;
        }
        let x11 = client.get_data::<XWaylandClientData>();
        &x11.expect("only programs and Xwayland connect")
            .compositor_state
    }

    /// What a program showed is still there, and not anymore when its window goes away.
    fn destroyed(&mut self, surface: &WlSurface) {
        if let Some(id) = self.by_surface(surface).map(|managed| managed.id) {
            self.goes(id, Motion::Close);
        }
    }

    fn new_surface(&mut self, surface: &WlSurface) {
        // What the graphics card has not finished waits, and does not stop the others.
        add_pre_commit_hook::<Self, _>(surface, |state, _, surface| {
            let picture = with_states(surface, |states| {
                let mut attributes = states.cached_state.get::<SurfaceAttributes>();
                match &attributes.pending().buffer {
                    Some(BufferAssignment::NewBuffer(buffer)) => get_dmabuf(buffer).cloned().ok(),
                    _ => None,
                }
            });
            let (Some(picture), Some(client)) = (picture, surface.client()) else {
                return;
            };
            if let Ok((blocker, source)) = picture.generate_blocker(Interest::READ) {
                let waiting = state.handle.insert_source(source, move |(), _, state| {
                    let display = state.display.clone();
                    state
                        .client_compositor_state(&client)
                        .blocker_cleared(state, &display);
                    state.changed();
                    Ok(())
                });
                if waiting.is_ok() {
                    add_blocker(surface, blocker);
                }
            }
        });
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.popups.commit(surface);
        if !is_sync_subsurface(surface) {
            let root = crate::input::root(surface);
            if let Some(managed) = self.by_surface(&root) {
                managed.window.on_commit();
            }
        }
        if let CursorImageStatus::Surface(cursor) = &self.cursor
            && cursor == surface
        {
            with_states(surface, |states| {
                let moved = states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .current()
                    .buffer_delta
                    .take();
                let hotspot = states.data_map.get::<CursorImageSurfaceData>();
                if let (Some(moved), Some(Ok(mut data))) = (moved, hotspot.map(|data| data.lock()))
                {
                    data.hotspot -= moved;
                }
            });
        }
        if let Some(id) = self.by_surface(surface).map(|managed| managed.id) {
            self.window_committed(id, surface);
        } else if let Some(PopupKind::Xdg(popup)) = self.popups.find_popup(surface) {
            if !popup.is_initial_configure_sent()
                && let Err(error) = popup.send_configure()
            {
                log::warn!("a menu could not open: {error}");
            }
        } else if let Some(output) = self.output_of_layer(surface) {
            self.layer_committed(&output, surface);
        }
    }
}

impl Vesper {
    fn window_committed(&mut self, id: u32, surface: &WlSurface) {
        let Some(managed) = self.managed(id) else {
            return;
        };
        let ready = managed.ready;
        let Some(toplevel) = managed.window.toplevel().cloned() else {
            return self.window_drawn(id);
        };
        if !toplevel.is_initial_configure_sent() {
            if let Some(output) = self.output_in_use() {
                let free = self.free_area(&output);
                toplevel.with_pending_state(|state| {
                    state.bounds = Some((free.width, free.height).into());
                });
                if let Some(place) = self.managed(id).map(|managed| managed.place)
                    && place != Place::Free
                {
                    self.put_on(id, place, &output);
                }
            }
            toplevel.send_configure();
            return;
        }
        let drawn = with_renderer_surface_state(surface, |state| state.buffer().is_some());
        match (ready, drawn.unwrap_or_default()) {
            (false, true) => self.show_new(id),
            (true, false) => {
                // It has to be told its size again if it comes back.
                self.hide_window(id);
                toplevel.reset_initial_configure_sent();
            }
            (true, true) => self.window_drawn(id),
            (false, false) => {}
        }
    }

    fn output_of_layer(&self, surface: &WlSurface) -> Option<Output> {
        let own = |output: &&Output| {
            let map = layer_map_for_output(output);
            map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .is_some()
        };
        self.space.outputs().find(own).cloned()
    }

    fn layer_committed(&mut self, output: &Output, surface: &WlSurface) {
        self.arrange_layers(output);
        let configured = with_states(surface, |states| {
            let data = states.data_map.get::<LayerSurfaceData>();
            data.and_then(|data| data.lock().ok().map(|data| data.initial_configure_sent))
        });
        if configured == Some(false) {
            let map = layer_map_for_output(output);
            if let Some(layer) = map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL) {
                layer.layer_surface().send_configure();
            }
        }
        let own = self
            .seat
            .get_keyboard()
            .and_then(|keyboard| keyboard.current_focus());
        let exclusive = self.exclusive_layer();
        if exclusive.is_some() && own != exclusive {
            self.focus_keyboard(exclusive);
        }
        // It may have opened under a pointer that does not move.
        let at = self.pointer.current_location();
        let under = self.surface_under(at).map(|(surface, _)| surface);
        if self.pointer.current_focus() != under {
            self.look_under_pointer();
        }
    }

    /// Keeps a menu inside of the screen.
    fn unconstrain(&self, popup: &PopupSurface) {
        let kind = PopupKind::Xdg(popup.clone());
        let Ok(root) = find_popup_root_surface(&kind) else {
            return;
        };
        let place = if let Some(managed) = self.by_surface(&root) {
            self.output_of(managed)
                .map(|output| (output, managed.location))
        } else {
            self.output_of_layer(&root).and_then(|output| {
                let map = layer_map_for_output(&output);
                let layer = map.layer_for_surface(&root, WindowSurfaceType::TOPLEVEL)?;
                let origin = self.space.output_geometry(&output)?.loc;
                let location = map.layer_geometry(layer)?.loc + origin;
                drop(map);
                Some((output, location))
            })
        };
        let Some((output, origin)) = place else {
            return;
        };
        let mut target = self.space.output_geometry(&output).unwrap_or_default();
        target.loc -= origin + get_popup_toplevel_coords(&kind);
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }

    fn start_of(
        &self,
        surface: &WlSurface,
        serial: Serial,
    ) -> Option<(u32, smithay::input::pointer::GrabStartData<Self>)> {
        if !self.pointer.has_grab(serial) {
            return None;
        }
        let start = self.pointer.grab_start_data()?;
        let (focus, _) = start.focus.as_ref()?;
        let same = focus.id().same_client_as(&surface.id());
        same.then_some(())?;
        Some((self.by_surface(surface)?.id, start))
    }

    fn id_of(&self, toplevel: &ToplevelSurface) -> Option<u32> {
        self.by_surface(toplevel.wl_surface())
            .map(|managed| managed.id)
    }

    /// Changes the place of a window that may not be on the screen yet. The protocol wants an answer always.
    fn ask_place(&mut self, toplevel: &ToplevelSurface, place: Place) {
        let Some(id) = self.id_of(toplevel) else {
            return;
        };
        if !toplevel.is_initial_configure_sent() {
            if let Some(managed) = self.managed_mut(id) {
                managed.place = place;
            }
            return;
        }
        self.put(id, place);
        toplevel.send_configure();
    }
}

impl XdgShellHandler for Vesper {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.shell
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        self.add_window(Window::new_wayland_window(surface), false, false);
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        if let Some(id) = self.id_of(&surface) {
            self.forget_window(id);
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _: PositionerState) {
        self.unconstrain(&surface);
        if let Err(error) = self.popups.track_popup(PopupKind::Xdg(surface)) {
            log::warn!("a menu could not open: {error}");
        }
    }

    fn popup_destroyed(&mut self, surface: PopupSurface) {
        self.menu_closed(&surface);
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.unconstrain(&surface);
        surface.send_repositioned(token);
    }

    fn move_request(&mut self, surface: ToplevelSurface, _: WlSeat, serial: Serial) {
        if let Some((id, start)) = self.start_of(surface.wl_surface(), serial) {
            self.start_move(id, start);
        }
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        _: WlSeat,
        serial: Serial,
        edge: xdg_toplevel::ResizeEdge,
    ) {
        use xdg_toplevel::ResizeEdge as Edge;
        let edges = Edges {
            left: matches!(edge, Edge::Left | Edge::TopLeft | Edge::BottomLeft),
            right: matches!(edge, Edge::Right | Edge::TopRight | Edge::BottomRight),
            top: matches!(edge, Edge::Top | Edge::TopLeft | Edge::TopRight),
            bottom: matches!(edge, Edge::Bottom | Edge::BottomLeft | Edge::BottomRight),
        };
        if edges != Edges::default()
            && let Some((id, start)) = self.start_of(surface.wl_surface(), serial)
        {
            self.start_resize(id, edges, start);
        }
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        self.ask_place(&surface, Place::Zone(Zone::Full));
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        let id = self.id_of(&surface);
        let place = id
            .and_then(|id| self.managed(id))
            .map(|managed| managed.place);
        if place == Some(Place::Zone(Zone::Full)) {
            self.ask_place(&surface, Place::Free);
        }
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, output: Option<WlOutput>) {
        let output = output.as_ref().and_then(Output::from_resource);
        match (output, self.id_of(&surface)) {
            (Some(output), Some(id)) if surface.is_initial_configure_sent() => {
                self.put_on(id, Place::FullScreen, &output);
                surface.send_configure();
            }
            _ => self.ask_place(&surface, Place::FullScreen),
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        let managed = self.id_of(&surface).and_then(|id| self.managed(id));
        if let Some(managed) = managed.filter(|managed| managed.place == Place::FullScreen) {
            let before = managed.before;
            self.ask_place(&surface, before);
        }
    }

    fn minimize_request(&mut self, surface: ToplevelSurface) {
        if let Some(id) = self.id_of(&surface) {
            self.minimize(id);
        }
    }

    fn grab(&mut self, surface: PopupSurface, _: WlSeat, serial: Serial) {
        self.give_popup(surface, serial);
    }
}

impl Vesper {
    /// Gives the keyboard to a menu, which closes with a click out of it.
    fn give_popup(&mut self, surface: PopupSurface, serial: Serial) {
        let popup = PopupKind::Xdg(surface.clone());
        let Ok(root) = find_popup_root_surface(&popup) else {
            return;
        };
        let focus = match self.by_surface(&root) {
            Some(managed) => Some(KeyboardFocus::Window(managed.window.clone())),
            None => self.layer_of(&root).map(KeyboardFocus::Layer),
        };
        let Some(focus) = focus.filter(|_| !self.lock.is_on() || self.is_of_lock(&root)) else {
            return;
        };
        let seat = self.seat.clone();
        let grab = self.popups.grab_popup(focus, popup, &seat, serial);
        let Ok(mut grab): Result<PopupGrab<Self>, _> = grab else {
            return;
        };
        let before = grab.previous_serial().unwrap_or(serial);
        if let Some(keyboard) = seat.get_keyboard() {
            if keyboard.is_grabbed() && !(keyboard.has_grab(serial) || keyboard.has_grab(before)) {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            keyboard.set_focus(self, grab.current_grab(), serial);
            keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        }
        let pointer = self.pointer.clone();
        if pointer.is_grabbed() && !(pointer.has_grab(serial) || pointer.has_grab(before)) {
            grab.ungrab(PopupUngrabStrategy::All);
            return;
        }
        pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        self.menus.push(surface);
    }
}

impl XdgDecorationHandler for Vesper {
    /// A program that can leave its title bar to the desktop does.
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        self.decorate(&toplevel, Mode::ServerSide);
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, mode: Mode) {
        self.decorate(&toplevel, mode);
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        self.decorate(&toplevel, Mode::ServerSide);
    }
}

impl Vesper {
    fn decorate(&mut self, toplevel: &ToplevelSurface, mode: Mode) {
        toplevel.with_pending_state(|state| state.decoration_mode = Some(mode));
        let Some(id) = self.id_of(toplevel) else {
            return;
        };
        let framed = mode == Mode::ServerSide;
        if let Some(managed) = self.managed_mut(id)
            && managed.framed != framed
        {
            managed.framed = framed;
            let place = managed.place;
            if managed.ready && place != Place::Free {
                self.put(id, place);
            }
        }
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }
}

impl WlrLayerShellHandler for Vesper {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layers
    }

    fn new_layer_surface(
        &mut self,
        surface: WlrLayer,
        output: Option<WlOutput>,
        _: Layer,
        namespace: String,
    ) {
        let output = output
            .as_ref()
            .and_then(Output::from_resource)
            .or_else(|| self.output_in_use());
        let Some(output) = output else {
            return surface.send_close();
        };
        let layer = LayerSurface::new(surface, namespace);
        if let Err(error) = layer_map_for_output(&output).map_layer(&layer) {
            log::warn!("a bar could not open: {error}");
        }
    }

    fn new_popup(&mut self, _: WlrLayer, popup: PopupSurface) {
        self.unconstrain(&popup);
        let asked = self.keys.menu.take();
        if asked.is_none_or(|asked| asked.elapsed() > MENU_TIME) {
            return;
        }
        let surface = popup.wl_surface().clone();
        // Before its first commit, which is when it may have asked for it.
        add_pre_commit_hook::<Self, _>(&surface, move |state, _, _| {
            let keyboard = state.seat.get_keyboard();
            let free = keyboard.is_some_and(|keyboard| !keyboard.is_grabbed());
            if free && !popup.is_initial_configure_sent() {
                state.give_popup(popup.clone(), SERIAL_COUNTER.next_serial());
            }
        });
    }

    fn layer_destroyed(&mut self, surface: WlrLayer) {
        let clicked = self.clicked_layer.take();
        self.clicked_layer = clicked.filter(|layer| *layer.layer_surface() != surface);
        let outputs: Vec<Output> = self.space.outputs().cloned().collect();
        for output in outputs {
            let mut map = layer_map_for_output(&output);
            let layer = map
                .layers()
                .find(|layer| *layer.layer_surface() == surface)
                .cloned();
            if let Some(layer) = layer {
                map.unmap_layer(&layer);
                drop(map);
                self.rearrange_windows();
            }
        }
        self.focus_active();
    }
}

impl SeatHandler for Vesper {
    type KeyboardFocus = KeyboardFocus;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seats
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focus: Option<&KeyboardFocus>) {
        let surface = focus.and_then(|focus| focus.wl_surface());
        let client = surface.and_then(|surface| self.display.get_client(surface.id()).ok());
        set_data_device_focus(&self.display, seat, client.clone());
        set_primary_focus(&self.display, seat, client);
    }

    fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
        self.cursor = image;
        self.changed();
    }

    fn led_state_changed(&mut self, _: &Seat<Self>, leds: LedState) {
        if let Some(backend) = &mut self.backend {
            backend.lights(leds);
        }
    }
}

impl TabletSeatHandler for Vesper {}

impl SelectionHandler for Vesper {
    type SelectionUserData = ();

    fn new_selection(
        &mut self,
        kind: SelectionTarget,
        source: Option<SelectionSource>,
        _: Seat<Self>,
    ) {
        if let Some(x11) = &mut self.x11
            && let Err(error) = x11.new_selection(kind, source.map(|source| source.mime_types()))
        {
            log::warn!("the X11 programs do not have the clipboard: {error}");
        }
    }

    fn send_selection(
        &mut self,
        kind: SelectionTarget,
        mime: String,
        to: OwnedFd,
        _: Seat<Self>,
        (): &(),
    ) {
        let handle = self.handle.clone();
        if let Some(x11) = &mut self.x11
            && let Err(error) = x11.send_selection(kind, mime, to, handle)
        {
            log::warn!("the clipboard of an X11 program did not come: {error}");
        }
    }
}

impl DataDeviceHandler for Vesper {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data
    }
}

impl ClientDndGrabHandler for Vesper {
    fn started(&mut self, _: Option<WlDataSource>, icon: Option<WlSurface>, _: Seat<Self>) {
        self.dragged = icon.map(|surface| Dragged {
            surface,
            offset: Point::default(),
        });
    }

    fn dropped(&mut self, _: Option<WlSurface>, _: bool, _: Seat<Self>) {
        self.dragged = None;
        self.changed();
    }
}

impl ServerDndGrabHandler for Vesper {}

impl PrimarySelectionHandler for Vesper {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary
    }
}

impl DataControlHandler for Vesper {
    fn data_control_state(&self) -> &DataControlState {
        &self.data_control
    }
}

impl ShmHandler for Vesper {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}

impl DmabufHandler for Vesper {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf
    }

    fn dmabuf_imported(&mut self, _: &DmabufGlobal, picture: Dmabuf, notifier: ImportNotifier) {
        let renderer = self.backend.as_mut().map(|backend| backend.renderer());
        if renderer.is_some_and(|renderer| renderer.import_dmabuf(&picture, None).is_ok()) {
            if let Err(error) = notifier.successful::<Self>() {
                log::debug!("a program left before its picture: {error}");
            }
        } else {
            notifier.failed();
        }
    }
}

impl OutputHandler for Vesper {}

impl FractionalScaleHandler for Vesper {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let window = self.window_of(&surface).and_then(|id| self.managed(id));
        let output = window.and_then(|managed| self.output_of(managed));
        let output = output.or_else(|| self.output_of_layer(&crate::input::root(&surface)));
        if let Some(output) = output.or_else(|| self.output_in_use()) {
            with_states(&surface, |states| {
                with_fractional_scale(states, |scale| {
                    scale.set_preferred_scale(arrangement::of(&output))
                });
            });
        }
    }
}

impl XdgActivationHandler for Vesper {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.activation
    }

    /// Only what the user does lets a program bring a window to the front.
    fn token_created(&mut self, _: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        let Some((serial, seat)) = data.serial else {
            return false;
        };
        let keyboard = self.seat.get_keyboard();
        let keyboard = keyboard.and_then(|keyboard| keyboard.last_enter());
        let last = [keyboard, self.pointer.last_enter()];
        Seat::from_resource(&seat).as_ref() == Some(&self.seat)
            && last
                .iter()
                .flatten()
                .any(|last| serial.is_no_older_than(last))
    }

    fn request_activation(
        &mut self,
        _: XdgActivationToken,
        data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        const LONG: std::time::Duration = std::time::Duration::from_secs(10);
        if data.timestamp.elapsed() < LONG
            && let Some(id) = self.by_surface(&surface).map(|managed| managed.id)
        {
            self.activate(id);
        }
    }
}

impl XdgForeignHandler for Vesper {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.foreign
    }
}

impl IdleNotifierHandler for Vesper {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.idle
    }
}

impl IdleInhibitHandler for Vesper {
    fn inhibit(&mut self, surface: WlSurface) {
        self.awake.push(surface);
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        self.awake.retain(|awake| *awake != surface);
    }
}

impl KeyboardShortcutsInhibitHandler for Vesper {
    fn keyboard_shortcuts_inhibit_state(&mut self) -> &mut KeyboardShortcutsInhibitState {
        &mut self.shortcuts
    }

    fn new_inhibitor(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        inhibitor.activate();
    }
}

impl PointerConstraintsHandler for Vesper {
    fn new_constraint(&mut self, surface: &WlSurface, pointer: &PointerHandle<Self>) {
        if pointer.current_focus().as_ref() == Some(surface) {
            with_pointer_constraint(surface, pointer, |constraint| {
                if let Some(constraint) = constraint {
                    constraint.activate();
                }
            });
        }
    }

    fn cursor_position_hint(
        &mut self,
        surface: &WlSurface,
        pointer: &PointerHandle<Self>,
        at: Point<f64, Logical>,
    ) {
        let active = with_pointer_constraint(surface, pointer, |constraint| {
            constraint.is_some_and(|constraint| constraint.is_active())
        });
        if let Some(managed) = self.by_surface(surface).filter(|_| active) {
            let origin = managed.location - managed.window.geometry().loc;
            pointer.set_location(origin.to_f64() + at);
        }
    }
}

impl InputMethodHandler for Vesper {
    fn new_popup(&mut self, surface: InputPopup) {
        if let Err(error) = self.popups.track_popup(PopupKind::from(surface)) {
            log::warn!("the input method could not open its list: {error}");
        }
    }

    fn popup_repositioned(&mut self, _: InputPopup) {}

    fn dismiss_popup(&mut self, surface: InputPopup) {
        if let Some(parent) = surface.get_parent().map(|parent| parent.surface.clone()) {
            let _ = PopupManager::dismiss_popup(&parent, &PopupKind::from(surface));
        }
    }

    fn parent_geometry(&self, parent: &WlSurface) -> Rectangle<i32, Logical> {
        self.by_surface(parent)
            .map(|managed| managed.window.geometry())
            .unwrap_or_default()
    }
}

impl SecurityContextHandler for Vesper {
    fn context_created(&mut self, source: SecurityContextListenerSource, _: SecurityContext) {
        let listening = self.handle.insert_source(source, |stream, (), state| {
            let program = Program {
                sandboxed: true,
                ..Program::default()
            };
            if let Err(error) = state.display.insert_client(stream, Arc::new(program)) {
                log::warn!("a program could not connect: {error}");
            }
        });
        if let Err(error) = listening {
            log::warn!("a sandbox has no session: {error}");
        }
    }
}

smithay::delegate_compositor!(Vesper);
smithay::delegate_shm!(Vesper);
smithay::delegate_dmabuf!(Vesper);
smithay::delegate_output!(Vesper);
smithay::delegate_seat!(Vesper);
smithay::delegate_data_device!(Vesper);
smithay::delegate_primary_selection!(Vesper);
smithay::delegate_ext_data_control!(Vesper);
smithay::delegate_xdg_shell!(Vesper);
smithay::delegate_xdg_decoration!(Vesper);
smithay::delegate_xdg_activation!(Vesper);
smithay::delegate_xdg_foreign!(Vesper);
smithay::delegate_layer_shell!(Vesper);
smithay::delegate_viewporter!(Vesper);
smithay::delegate_fractional_scale!(Vesper);
smithay::delegate_presentation!(Vesper);
smithay::delegate_single_pixel_buffer!(Vesper);
smithay::delegate_cursor_shape!(Vesper);
smithay::delegate_idle_notify!(Vesper);
smithay::delegate_idle_inhibit!(Vesper);
smithay::delegate_keyboard_shortcuts_inhibit!(Vesper);
smithay::delegate_pointer_constraints!(Vesper);
smithay::delegate_pointer_gestures!(Vesper);
smithay::delegate_relative_pointer!(Vesper);
smithay::delegate_text_input_manager!(Vesper);
smithay::delegate_input_method_manager!(Vesper);
smithay::delegate_security_context!(Vesper);
