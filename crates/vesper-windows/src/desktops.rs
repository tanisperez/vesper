//! The virtual desktops: with `org_kde_plasma_virtual_desktop` in KWin, and with `ext_workspace_v1` in
//! Sway and others.

use wayland_client::globals::GlobalList;
use wayland_client::{Connection, Dispatch, Proxy as _, QueueHandle, event_created_child};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1},
    ext_workspace_manager_v1::{
        self, EVT_WORKSPACE_GROUP_OPCODE, EVT_WORKSPACE_OPCODE, ExtWorkspaceManagerV1,
    },
};
use wayland_protocols_plasma::plasma_virtual_desktop::client::{
    org_kde_plasma_virtual_desktop::{self, OrgKdePlasmaVirtualDesktop},
    org_kde_plasma_virtual_desktop_management::{self, OrgKdePlasmaVirtualDesktopManagement},
};

use crate::State;

/// A desktop in the words of its compositor.
pub trait Space: Send {
    fn show(&self);
}

/// What is known of a desktop.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    /// How the compositor calls it, when that is a text.
    pub key: String,
    pub name: String,
    pub active: bool,
    /// The compositor keeps it out of the bars.
    pub hidden: bool,
    /// Where it is, in the compositors that say it.
    pub place: Vec<u32>,
}

/// Without desktops the bar only does not show them.
pub fn bind(globals: &GlobalList, queue: &QueueHandle<State>) {
    let plasma = globals.bind::<OrgKdePlasmaVirtualDesktopManagement, _, _>(queue, 1..=2, ());
    if plasma.is_err()
        && let Err(error) = globals.bind::<ExtWorkspaceManagerV1, _, _>(queue, 1..=1, ())
    {
        log::info!("the compositor does not tell its desktops: {error}");
    }
}

impl Space for OrgKdePlasmaVirtualDesktop {
    fn show(&self) {
        self.request_activate();
    }
}

struct Workspace {
    handle: ExtWorkspaceHandleV1,
    manager: ExtWorkspaceManagerV1,
}

impl Space for Workspace {
    fn show(&self) {
        self.handle.activate();
        self.manager.commit();
    }
}

impl Dispatch<OrgKdePlasmaVirtualDesktopManagement, ()> for State {
    fn event(
        state: &mut Self,
        manager: &OrgKdePlasmaVirtualDesktopManagement,
        event: org_kde_plasma_virtual_desktop_management::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_virtual_desktop_management::Event;
        match event {
            Event::DesktopCreated {
                desktop_id,
                position,
            } => {
                let id = state.next_id();
                let desktop = manager.get_virtual_desktop(desktop_id.clone(), queue, id);
                let entry = Entry {
                    id,
                    key: desktop_id,
                    ..Entry::default()
                };
                state.open_desktop(entry, Some(position as usize), desktop);
            }
            Event::DesktopRemoved { desktop_id } => {
                state.close_desktop(|entry| entry.key == desktop_id);
            }
            _ => {}
        }
    }
}

impl Dispatch<OrgKdePlasmaVirtualDesktop, u64> for State {
    fn event(
        state: &mut Self,
        _: &OrgKdePlasmaVirtualDesktop,
        event: org_kde_plasma_virtual_desktop::Event,
        id: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_virtual_desktop::Event;
        match event {
            Event::Name { name } => state.change_desktop(*id, |entry| entry.name = name),
            Event::Activated => state.change_desktop(*id, |entry| entry.active = true),
            Event::Deactivated => state.change_desktop(*id, |entry| entry.active = false),
            Event::Removed => state.close_desktop(|entry| entry.id == *id),
            _ => {}
        }
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        manager: &ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_workspace_manager_v1::Event::Workspace { workspace } = event {
            let id = state.next_id();
            state.handles.insert(workspace.id(), id);
            let entry = Entry {
                id,
                ..Entry::default()
            };
            let manager = manager.clone();
            let workspace = Workspace {
                handle: workspace,
                manager,
            };
            state.open_desktop(entry, None, workspace);
        }
    }

    event_created_child!(State, ExtWorkspaceManagerV1, [
        EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ()),
        EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, ()),
    ]);
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for State {
    fn event(
        _: &mut Self,
        group: &ExtWorkspaceGroupHandleV1,
        event: ext_workspace_group_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_workspace_group_handle_v1::Event::Removed = event {
            group.destroy();
        }
    }
}

impl Dispatch<ExtWorkspaceHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_workspace_handle_v1::{Event, State as Flags};
        let Some(id) = state.handles.get(&handle.id()).copied() else {
            return;
        };
        match event {
            Event::Name { name } => state.change_desktop(id, |entry| entry.name = name),
            Event::Coordinates { coordinates } => {
                state.change_desktop(id, |entry| entry.place = crate::numbers(&coordinates));
            }
            Event::State { state: flags } => state.change_desktop(id, |entry| {
                let flags = Flags::from_bits_retain(flags.into());
                entry.active = flags.contains(Flags::Active);
                entry.hidden = flags.contains(Flags::Hidden);
            }),
            Event::Removed => {
                state.handles.remove(&handle.id());
                state.close_desktop(|entry| entry.id == id);
                handle.destroy();
            }
            _ => {}
        }
    }
}
