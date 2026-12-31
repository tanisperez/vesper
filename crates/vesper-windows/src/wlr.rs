//! The windows of Sway and the other compositors of wlroots, with
//! `zwlr_foreign_toplevel_manager_v1`.

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::{Connection, Dispatch, Proxy as _, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, EVT_TOPLEVEL_OPCODE, ZwlrForeignToplevelManagerV1},
};

use crate::{State, Target};

/// The values of the state of a window.
const MINIMIZED: u32 = 1;
const ACTIVATED: u32 = 2;

pub fn bind(globals: &GlobalList, queue: &QueueHandle<State>) -> Result<(), BindError> {
    // Who brings a window to the front.
    let seat = globals.bind::<WlSeat, _, _>(queue, 1..=1, ())?;
    globals
        .bind::<ZwlrForeignToplevelManagerV1, _, _>(queue, 1..=3, seat)
        .map(drop)
}

struct Toplevel {
    handle: ZwlrForeignToplevelHandleV1,
    seat: WlSeat,
}

impl Target for Toplevel {
    fn activate(&self) {
        self.handle.unset_minimized();
        self.handle.activate(&self.seat);
    }

    fn minimize(&self) {
        self.handle.set_minimized();
    }

    fn close(&self) {
        self.handle.close();
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: wl_seat::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, WlSeat> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        seat: &WlSeat,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            let id = state.next_id();
            state.handles.insert(toplevel.id(), id);
            let seat = seat.clone();
            state.open(
                id,
                Toplevel {
                    handle: toplevel,
                    seat,
                },
            );
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Event;
        let Some(id) = state.handles.get(&handle.id()).copied() else {
            return;
        };
        match event {
            Event::Title { title } => state.name(id, title),
            Event::AppId { app_id } => state.change(id, |entry| entry.app_id = app_id),
            Event::State { state: values } => state.change(id, |entry| {
                let values = crate::numbers(&values);
                entry.active = values.contains(&ACTIVATED);
                entry.minimized = values.contains(&MINIMIZED);
            }),
            Event::Parent { parent } => state.change(id, |entry| entry.child = parent.is_some()),
            Event::Done => state.change(id, |entry| entry.ready = true),
            Event::Closed => {
                state.handles.remove(&handle.id());
                state.close(id);
                handle.destroy();
            }
            _ => {}
        }
    }
}
