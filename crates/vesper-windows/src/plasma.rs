//! The windows of KWin, with `org_kde_plasma_window_management`.

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_plasma::plasma_window_management::client::{
    org_kde_plasma_window::{self, OrgKdePlasmaWindow},
    org_kde_plasma_window_management::{self, OrgKdePlasmaWindowManagement},
};

use crate::{State, Target, lock};

/// From 13 on the windows come with a UUID. KWin 6.8 says nothing of them to the older ones.
const VERSIONS: std::ops::RangeInclusive<u32> = 13..=16;

/// The bits of the state of a window.
const ACTIVE: u32 = 0x1;
const MINIMIZED: u32 = 0x2;
const SKIP_TASKBAR: u32 = 0x1000;

pub fn bind(globals: &GlobalList, queue: &QueueHandle<State>) -> Result<(), BindError> {
    globals
        .bind::<OrgKdePlasmaWindowManagement, _, _>(queue, VERSIONS, ())
        .map(drop)
}

impl Target for OrgKdePlasmaWindow {
    fn activate(&self) {
        self.set_state(MINIMIZED, 0);
        self.set_state(ACTIVE, ACTIVE);
    }

    fn minimize(&self) {
        self.set_state(MINIMIZED, MINIMIZED);
    }

    fn close(&self) {
        OrgKdePlasmaWindow::close(self);
    }
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for State {
    fn event(
        state: &mut Self,
        manager: &OrgKdePlasmaWindowManagement,
        event: org_kde_plasma_window_management::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let org_kde_plasma_window_management::Event::WindowWithUuid { uuid, .. } = event {
            let id = state.next_id();
            let window = manager.get_window_by_uuid(uuid.clone(), queue, id);
            state.open(id, window);
            lock(&state.targets).uuids.insert(id, uuid);
        }
    }
}

impl Dispatch<OrgKdePlasmaWindow, u64> for State {
    fn event(
        state: &mut Self,
        window: &OrgKdePlasmaWindow,
        event: org_kde_plasma_window::Event,
        id: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_window::Event;
        match event {
            Event::TitleChanged { title } => state.name(*id, title),
            Event::AppIdChanged { app_id } => state.change(*id, |entry| entry.app_id = app_id),
            Event::StateChanged { flags } => state.change(*id, |entry| {
                entry.active = flags & ACTIVE != 0;
                entry.minimized = flags & MINIMIZED != 0;
                entry.hidden = flags & SKIP_TASKBAR != 0;
            }),
            Event::ParentWindow { parent } => {
                state.change(*id, |entry| entry.child = parent.is_some());
            }
            Event::InitialState => state.change(*id, |entry| entry.ready = true),
            Event::Unmapped => {
                state.close(*id);
                window.destroy();
            }
            _ => {}
        }
    }
}
