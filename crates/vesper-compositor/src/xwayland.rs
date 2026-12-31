//! The X11 programs: Xwayland gives them surfaces, and Vesper is their window manager.

use std::os::fd::OwnedFd;
use std::process::Stdio;

use smithay::desktop::Window;
use smithay::utils::{Logical, Rectangle, Size};
use smithay::wayland::selection::SelectionTarget;
use smithay::wayland::selection::data_device::{
    clear_data_device_selection, current_data_device_selection_userdata,
    request_data_device_client_selection, set_data_device_selection,
};
use smithay::wayland::selection::primary_selection::{
    clear_primary_selection, current_primary_selection_userdata, request_primary_client_selection,
    set_primary_selection,
};
use smithay::wayland::xwayland_shell::{XWaylandShellHandler, XWaylandShellState};
use smithay::xwayland::xwm::{Reorder, ResizeEdge, XwmId};
use smithay::xwayland::{X11Surface, X11Wm, XWayland, XWaylandEvent, XwmHandler};
use vesper_core::layout::{Edges, Zone};

use crate::focus::KeyboardFocus;
use crate::state::Vesper;
use crate::windows::Place;

impl Vesper {
    /// Without Xwayland there are no X11 programs, and nothing else changes.
    pub fn start_x11(&mut self) {
        let started = XWayland::spawn(
            &self.display,
            None,
            std::iter::empty::<(String, String)>(),
            true,
            Stdio::null(),
            Stdio::null(),
            |_| (),
        );
        let (xwayland, client) = match started {
            Ok(started) => started,
            Err(error) => return log::warn!("there are no X11 programs: {error}"),
        };
        let following = self
            .handle
            .insert_source(xwayland, move |event, (), state| match event {
                XWaylandEvent::Ready {
                    x11_socket,
                    display_number,
                } => match X11Wm::start_wm(state.handle.clone(), x11_socket, client.clone()) {
                    Ok(mut manager) => {
                        if let Some(image) = state.cursors.plain() {
                            let size = Size::from((image.width as u16, image.height as u16));
                            let hot = (image.xhot as u16, image.yhot as u16).into();
                            if let Err(error) = manager.set_cursor(&image.pixels_rgba, size, hot) {
                                log::debug!("the X11 programs have no pointer: {error}");
                            }
                        }
                        state.x11 = Some(manager);
                        state.x11_display = Some(display_number);
                        log::info!("the X11 programs are at :{display_number}");
                        state.x11_ready();
                    }
                    Err(error) => {
                        log::warn!("there are no X11 programs: {error}");
                        state.x11_ready();
                    }
                },
                XWaylandEvent::Error => {
                    log::warn!("Xwayland did not start");
                    state.x11_ready();
                }
            });
        match following {
            Ok(_) => self.session.wait_for_x11(),
            Err(error) => log::warn!("there are no X11 programs: {error}"),
        }
    }

    fn x11_id(&self, surface: &X11Surface) -> Option<u32> {
        let own =
            |managed: &&crate::windows::Managed| managed.window.x11_surface() == Some(surface);
        self.windows.iter().find(own).map(|managed| managed.id)
    }

    fn x11_place(&mut self, surface: &X11Surface, on: bool, place: Place) {
        let Some(managed) = self.x11_id(surface).and_then(|id| self.managed(id)) else {
            return;
        };
        if (managed.place == place) != on {
            self.toggle(managed.id, place);
        }
    }
}

impl XWaylandShellHandler for Vesper {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        &mut self.xwayland_shell
    }
}

impl XwmHandler for Vesper {
    #[allow(clippy::expect_used)]
    fn xwm_state(&mut self, _: XwmId) -> &mut X11Wm {
        self.x11.as_mut().expect("only the window manager asks")
    }

    fn new_window(&mut self, _: XwmId, _: X11Surface) {}
    fn new_override_redirect_window(&mut self, _: XwmId, _: X11Surface) {}

    fn map_window_request(&mut self, _: XwmId, surface: X11Surface) {
        if let Err(error) = surface.set_mapped(true) {
            return log::warn!("an X11 window could not open: {error}");
        }
        let framed = !surface.is_decorated();
        let id = self.add_window(Window::new_x11_window(surface.clone()), framed, false);
        self.show_new(id);
        if let Some(managed) = self.managed(id) {
            let area = Rectangle::new(managed.location, managed.window.geometry().size);
            if let Err(error) = surface.configure(area) {
                log::debug!("an X11 window does not know its place: {error}");
            }
        }
    }

    fn mapped_override_redirect_window(&mut self, _: XwmId, surface: X11Surface) {
        let location = surface.geometry().loc;
        let id = self.add_window(Window::new_x11_window(surface), false, true);
        if let Some(managed) = self.managed_mut(id) {
            managed.location = location;
        }
        self.show_new(id);
    }

    fn unmapped_window(&mut self, _: XwmId, surface: X11Surface) {
        if let Some(id) = self.x11_id(&surface) {
            self.forget_window(id);
        }
        if !surface.is_override_redirect() {
            let _ = surface.set_mapped(false);
        }
    }

    fn destroyed_window(&mut self, _: XwmId, surface: X11Surface) {
        if let Some(id) = self.x11_id(&surface) {
            self.forget_window(id);
        }
    }

    /// They choose their size, but not where they are.
    fn configure_request(
        &mut self,
        _: XwmId,
        surface: X11Surface,
        _: Option<i32>,
        _: Option<i32>,
        width: Option<u32>,
        height: Option<u32>,
        _: Option<Reorder>,
    ) {
        let mut area = surface.geometry();
        let free = self
            .x11_id(&surface)
            .and_then(|id| self.managed(id))
            .is_none_or(|managed| managed.place == Place::Free);
        if free {
            area.size.w = width.map_or(area.size.w, |width| width as i32);
            area.size.h = height.map_or(area.size.h, |height| height as i32);
        }
        let _ = surface.configure(area);
    }

    fn configure_notify(
        &mut self,
        _: XwmId,
        surface: X11Surface,
        area: Rectangle<i32, Logical>,
        _: Option<u32>,
    ) {
        let Some(id) = self.x11_id(&surface) else {
            return;
        };
        if self
            .managed(id)
            .is_some_and(|managed| managed.location != area.loc)
        {
            self.move_window(id, area.loc);
        }
        self.changed();
    }

    fn maximize_request(&mut self, _: XwmId, surface: X11Surface) {
        self.x11_place(&surface, true, Place::Zone(Zone::Full));
    }

    fn unmaximize_request(&mut self, _: XwmId, surface: X11Surface) {
        self.x11_place(&surface, false, Place::Zone(Zone::Full));
    }

    fn fullscreen_request(&mut self, _: XwmId, surface: X11Surface) {
        self.x11_place(&surface, true, Place::FullScreen);
    }

    fn unfullscreen_request(&mut self, _: XwmId, surface: X11Surface) {
        self.x11_place(&surface, false, Place::FullScreen);
    }

    fn minimize_request(&mut self, _: XwmId, surface: X11Surface) {
        if let Some(id) = self.x11_id(&surface) {
            self.minimize(id);
        }
    }

    fn resize_request(&mut self, _: XwmId, surface: X11Surface, _: u32, edge: ResizeEdge) {
        use ResizeEdge as Edge;
        let edges = Edges {
            left: matches!(edge, Edge::Left | Edge::TopLeft | Edge::BottomLeft),
            right: matches!(edge, Edge::Right | Edge::TopRight | Edge::BottomRight),
            top: matches!(edge, Edge::Top | Edge::TopLeft | Edge::TopRight),
            bottom: matches!(edge, Edge::Bottom | Edge::BottomLeft | Edge::BottomRight),
        };
        if let (Some(id), Some(start)) = (self.x11_id(&surface), self.pointer.grab_start_data()) {
            self.start_resize(id, edges, start);
        }
    }

    fn move_request(&mut self, _: XwmId, surface: X11Surface, _: u32) {
        if let (Some(id), Some(start)) = (self.x11_id(&surface), self.pointer.grab_start_data()) {
            self.start_move(id, start);
        }
    }

    /// Only the X11 program that has the keyboard reads the clipboard.
    fn allow_selection_access(&mut self, _: XwmId, _: SelectionTarget) -> bool {
        let focus = self
            .seat
            .get_keyboard()
            .and_then(|keyboard| keyboard.current_focus());
        matches!(focus, Some(KeyboardFocus::Window(window)) if window.is_x11())
    }

    fn send_selection(&mut self, _: XwmId, kind: SelectionTarget, mime: String, to: OwnedFd) {
        let sent = match kind {
            SelectionTarget::Clipboard => {
                request_data_device_client_selection(&self.seat, mime, to)
                    .map_err(|error| error.to_string())
            }
            SelectionTarget::Primary => request_primary_client_selection(&self.seat, mime, to)
                .map_err(|error| error.to_string()),
        };
        if let Err(error) = sent {
            log::debug!("an X11 program did not get the clipboard: {error}");
        }
    }

    fn new_selection(&mut self, _: XwmId, kind: SelectionTarget, mimes: Vec<String>) {
        match kind {
            SelectionTarget::Clipboard => {
                set_data_device_selection(&self.display, &self.seat, mimes, ())
            }
            SelectionTarget::Primary => set_primary_selection(&self.display, &self.seat, mimes, ()),
        }
    }

    fn cleared_selection(&mut self, _: XwmId, kind: SelectionTarget) {
        match kind {
            SelectionTarget::Clipboard
                if current_data_device_selection_userdata(&self.seat).is_some() =>
            {
                clear_data_device_selection(&self.display, &self.seat);
            }
            SelectionTarget::Primary
                if current_primary_selection_userdata(&self.seat).is_some() =>
            {
                clear_primary_selection(&self.display, &self.seat);
            }
            _ => {}
        }
    }

    fn disconnected(&mut self, _: XwmId) {
        log::warn!("Xwayland ended");
        self.x11 = None;
        self.x11_display = None;
    }
}

smithay::delegate_xwayland_shell!(Vesper);
