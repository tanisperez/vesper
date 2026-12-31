//! Who has the keyboard. The pointer is always over a surface, or over nothing.

use std::borrow::Cow;

use smithay::backend::input::KeyState;
use smithay::desktop::{LayerSurface, PopupKind, Window, WindowSurface};
use smithay::input::Seat;
use smithay::input::keyboard::{KeyboardTarget, KeysymHandle, ModifiersState};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Serial};
use smithay::wayland::seat::WaylandFocus;

use crate::state::Vesper;

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum KeyboardFocus {
    Window(Window),
    Layer(LayerSurface),
    Popup(PopupKind),
}

/// An X11 window also has to know it by its own means.
macro_rules! tell {
    ($focus:expr, $target:ident => $told:expr) => {
        match $focus {
            KeyboardFocus::Window(window) => match window.underlying_surface() {
                WindowSurface::Wayland(toplevel) => {
                    let $target = toplevel.wl_surface();
                    $told
                }
                WindowSurface::X11($target) => $told,
            },
            KeyboardFocus::Layer(layer) => {
                let $target = layer.wl_surface();
                $told
            }
            KeyboardFocus::Popup(popup) => {
                let $target = popup.wl_surface();
                $told
            }
        }
    };
}

impl IsAlive for KeyboardFocus {
    fn alive(&self) -> bool {
        match self {
            KeyboardFocus::Window(window) => window.alive(),
            KeyboardFocus::Layer(layer) => layer.alive(),
            KeyboardFocus::Popup(popup) => popup.alive(),
        }
    }
}

impl KeyboardTarget<Vesper> for KeyboardFocus {
    fn enter(
        &self,
        seat: &Seat<Vesper>,
        state: &mut Vesper,
        keys: Vec<KeysymHandle<'_>>,
        serial: Serial,
    ) {
        tell!(self, target => KeyboardTarget::enter(target, seat, state, keys, serial));
    }

    fn leave(&self, seat: &Seat<Vesper>, state: &mut Vesper, serial: Serial) {
        tell!(self, target => KeyboardTarget::leave(target, seat, state, serial));
    }

    fn key(
        &self,
        seat: &Seat<Vesper>,
        state: &mut Vesper,
        key: KeysymHandle<'_>,
        pressed: KeyState,
        serial: Serial,
        time: u32,
    ) {
        tell!(self, target => KeyboardTarget::key(target, seat, state, key, pressed, serial, time));
    }

    fn modifiers(
        &self,
        seat: &Seat<Vesper>,
        state: &mut Vesper,
        modifiers: ModifiersState,
        serial: Serial,
    ) {
        tell!(self, target => KeyboardTarget::modifiers(target, seat, state, modifiers, serial));
    }
}

impl WaylandFocus for KeyboardFocus {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        match self {
            KeyboardFocus::Window(window) => window.wl_surface(),
            KeyboardFocus::Layer(layer) => Some(Cow::Borrowed(layer.wl_surface())),
            KeyboardFocus::Popup(popup) => Some(Cow::Borrowed(popup.wl_surface())),
        }
    }
}

impl From<PopupKind> for KeyboardFocus {
    fn from(popup: PopupKind) -> Self {
        KeyboardFocus::Popup(popup)
    }
}

impl From<KeyboardFocus> for WlSurface {
    /// Where the pointer goes while a menu has everything. An X11 window without a surface has no menus.
    fn from(focus: KeyboardFocus) -> Self {
        match focus {
            KeyboardFocus::Popup(popup) => popup.into(),
            KeyboardFocus::Layer(layer) => layer.wl_surface().clone(),
            KeyboardFocus::Window(window) => match window.wl_surface() {
                Some(surface) => surface.into_owned(),
                None => unreachable!("a window with a menu has a surface"),
            },
        }
    }
}
