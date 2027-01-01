//! The windows and the desktops, told to the bar: `zwlr_foreign_toplevel_manager_v1` and `ext_workspace_v1`.
//!
//! What was told is kept, and after each turn of the loop only what is another is told. So nobody has to
//! remember to tell it.

use std::collections::HashMap;

use smithay::output::Output;
use smithay::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_group_handle_v1::{
    self, ExtWorkspaceGroupHandleV1, GroupCapabilities,
};
use smithay::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_handle_v1::{
    self, ExtWorkspaceHandleV1, State as DesktopState, WorkspaceCapabilities,
};
use smithay::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_manager_v1::{
    self, ExtWorkspaceManagerV1,
};
use smithay::reexports::wayland_protocols_wlr::foreign_toplevel::v1::server::zwlr_foreign_toplevel_handle_v1::{
    self, State, ZwlrForeignToplevelHandleV1,
};
use smithay::reexports::wayland_protocols_wlr::foreign_toplevel::v1::server::zwlr_foreign_toplevel_manager_v1::{
    self, ZwlrForeignToplevelManagerV1,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use vesper_core::layout::Zone;
use vesper_core::link::{Event, Lying};

use crate::state::{Vesper, trusted};
use crate::windows::{Managed, Place};

/// What was told of a window.
#[derive(Debug, Clone, PartialEq, Default)]
struct Told {
    title: String,
    app_id: String,
    states: Vec<u32>,
    parent: Option<u32>,
    outputs: Vec<Output>,
}

/// What was told of a desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ToldDesktop {
    id: u32,
    name: String,
    place: usize,
    active: bool,
}

impl ToldDesktop {
    fn state(&self) -> DesktopState {
        match self.active {
            true => DesktopState::Active,
            false => DesktopState::empty(),
        }
    }
}

struct Listener {
    manager: ZwlrForeignToplevelManagerV1,
    windows: HashMap<u32, (ZwlrForeignToplevelHandleV1, Told)>,
}

struct Watcher {
    manager: ExtWorkspaceManagerV1,
    group: ExtWorkspaceGroupHandleV1,
    desktops: Vec<(ExtWorkspaceHandleV1, ToldDesktop)>,
    outputs: Vec<Output>,
}

pub struct Lists {
    listeners: Vec<Listener>,
    watchers: Vec<Watcher>,
    /// What a program asked of the desktops, until it says that it is all.
    asked: HashMap<ClientId, u32>,
    /// What the shell knows of where the windows are, or nothing when it has just started.
    pub lying: Option<Vec<Lying>>,
    /// Whether the shell knows that a window has the whole screen.
    pub full: bool,
}

impl Lists {
    pub fn new(display: &DisplayHandle) -> Self {
        display.create_global::<Vesper, ZwlrForeignToplevelManagerV1, ()>(3, ());
        display.create_global::<Vesper, ExtWorkspaceManagerV1, ()>(1, ());
        Self {
            listeners: Vec::new(),
            watchers: Vec::new(),
            asked: HashMap::new(),
            lying: None,
            full: false,
        }
    }
}

fn bytes(numbers: &[u32]) -> Vec<u8> {
    numbers
        .iter()
        .flat_map(|number| number.to_ne_bytes())
        .collect()
}

impl Vesper {
    /// Tells the shell where the windows are, for the small ones of its bar. Not while one moves.
    fn tell_lying(&mut self) {
        if !self.link.is_open() || self.pointer.is_grabbed() {
            return;
        }
        let seen = |managed: &&Managed| managed.ready && !managed.minimized && !managed.loose;
        let windows = self.recent.iter().rev();
        let windows = windows.filter_map(|id| self.managed(*id)).filter(seen);
        let now: Vec<Lying> = windows
            .map(|managed| Lying {
                desktop: managed.desktop,
                area: self.outer_area(managed),
            })
            .collect();
        if self.lists.lying.as_ref() != Some(&now) {
            self.link.tell(Event::Lying(now.clone()));
            self.lists.lying = Some(now);
        }
    }

    /// Tells the shell when the window in front takes the whole screen.
    fn tell_full(&mut self) {
        let here = |managed: &&Managed| managed.desktop == self.desktop && !managed.minimized;
        let windows = self.recent.iter().filter_map(|id| self.managed(*id));
        let front = windows.filter(here).find(|managed| managed.ready);
        let full = front.is_some_and(|managed| managed.place == Place::FullScreen);
        if self.lists.full != full && self.link.is_open() {
            self.link.tell(Event::FullScreen(full));
            self.lists.full = full;
        }
    }

    pub fn tell_lists(&mut self) {
        self.tell_lying();
        self.tell_full();
        let mut lists = std::mem::take(&mut self.lists.listeners);
        lists.retain(|listener| listener.manager.is_alive());
        if !lists.is_empty() {
            let now = self.windows_now();
            for listener in &mut lists {
                self.tell_windows(listener, &now);
            }
        }
        self.lists.listeners = lists;
        let mut watchers = std::mem::take(&mut self.lists.watchers);
        watchers.retain(|watcher| watcher.manager.is_alive());
        for watcher in &mut watchers {
            self.tell_desktops(watcher);
        }
        self.lists.watchers = watchers;
    }

    fn windows_now(&self) -> Vec<(u32, Told)> {
        let active = self.active();
        let shown = self
            .windows
            .iter()
            .filter(|managed| managed.ready && !managed.loose);
        let told = |managed: &Managed| {
            let states = [
                (State::Maximized, managed.place == Place::Zone(Zone::Full)),
                (State::Minimized, managed.minimized),
                (State::Activated, active == Some(managed.id)),
                (State::Fullscreen, managed.place == Place::FullScreen),
            ];
            let states = states
                .into_iter()
                .filter(|(_, on)| *on)
                .map(|(state, _)| state as u32);
            let parent = managed.parent().and_then(|parent| self.by_surface(&parent));
            Told {
                title: managed.title(),
                app_id: managed.app_id(),
                states: states.collect(),
                parent: parent.map(|parent| parent.id),
                outputs: self.space.outputs_for_element(&managed.window),
            }
        };
        shown.map(|managed| (managed.id, told(managed))).collect()
    }

    fn tell_windows(&self, listener: &mut Listener, now: &[(u32, Told)]) {
        listener.windows.retain(|id, (handle, _)| {
            let there = now.iter().any(|(other, _)| other == id);
            if !there {
                handle.closed();
            }
            there && handle.is_alive()
        });
        let Some(client) = listener.manager.client() else {
            return;
        };
        for (id, new) in now {
            if !listener.windows.contains_key(id) {
                let version = listener.manager.version();
                let handle = client.create_resource::<ZwlrForeignToplevelHandleV1, u32, Self>(
                    &self.display,
                    version,
                    *id,
                );
                let Ok(handle) = handle else {
                    return;
                };
                listener.manager.toplevel(&handle);
                listener.windows.insert(*id, (handle, Told::default()));
                self.tell_window(listener, &client, *id, new, true);
            } else {
                self.tell_window(listener, &client, *id, new, false);
            }
        }
    }

    fn tell_window(
        &self,
        listener: &mut Listener,
        client: &Client,
        id: u32,
        new: &Told,
        first: bool,
    ) {
        let parent = new.parent.and_then(|parent| listener.windows.get(&parent));
        let parent = parent.map(|(handle, _)| handle.clone());
        let Some((handle, old)) = listener.windows.get_mut(&id) else {
            return;
        };
        if !first && old == new {
            return;
        }
        if first || old.title != new.title {
            handle.title(new.title.clone());
        }
        if first || old.app_id != new.app_id {
            handle.app_id(new.app_id.clone());
        }
        if first || old.states != new.states {
            handle.state(bytes(&new.states));
        }
        if old.parent != new.parent
            && handle.version() >= zwlr_foreign_toplevel_handle_v1::EVT_PARENT_SINCE
        {
            handle.parent(parent.as_ref());
        }
        for output in new
            .outputs
            .iter()
            .filter(|output| !old.outputs.contains(output))
        {
            for output in output.client_outputs(client) {
                handle.output_enter(&output);
            }
        }
        for output in old
            .outputs
            .iter()
            .filter(|output| !new.outputs.contains(output))
        {
            for output in output.client_outputs(client) {
                handle.output_leave(&output);
            }
        }
        handle.done();
        *old = new.clone();
    }

    fn desktops_now(&self) -> Vec<ToldDesktop> {
        let desktops = self.desktops.iter().enumerate();
        let told = desktops.map(|(place, desktop)| ToldDesktop {
            id: desktop.id,
            name: match desktop.name.trim() {
                "" => (place + 1).to_string(),
                name => name.to_string(),
            },
            place,
            active: place == self.desktop,
        });
        told.collect()
    }

    fn tell_desktops(&self, watcher: &mut Watcher) {
        let Some(client) = watcher.manager.client() else {
            return;
        };
        let outputs: Vec<Output> = self.space.outputs().cloned().collect();
        let now: Vec<ToldDesktop> = self.desktops_now();
        let same = now.iter().eq(watcher.desktops.iter().map(|(_, told)| told));
        if same && watcher.outputs == outputs {
            return;
        }
        for output in outputs
            .iter()
            .filter(|output| !watcher.outputs.contains(output))
        {
            for output in output.client_outputs(&client) {
                watcher.group.output_enter(&output);
            }
        }
        for output in watcher
            .outputs
            .iter()
            .filter(|output| !outputs.contains(output))
        {
            for output in output.client_outputs(&client) {
                watcher.group.output_leave(&output);
            }
        }
        watcher.desktops.retain(|(handle, told)| {
            let stays = now.iter().any(|desktop| desktop.id == told.id);
            if !stays {
                watcher.group.workspace_leave(handle);
                handle.removed();
            }
            stays
        });
        for desktop in now {
            let place = desktop.place;
            let known = watcher.desktops.iter_mut();
            let known = known.into_iter().find(|(_, told)| told.id == desktop.id);
            if let Some((handle, told)) = known {
                if told.name != desktop.name {
                    handle.name(desktop.name.clone());
                }
                if told.place != place {
                    handle.coordinates(bytes(&[place as u32]));
                }
                if told.active != desktop.active {
                    handle.state(desktop.state());
                }
                *told = desktop;
                continue;
            }
            let version = watcher.manager.version();
            let handle = client.create_resource::<ExtWorkspaceHandleV1, u32, Self>(
                &self.display,
                version,
                desktop.id,
            );
            let Ok(handle) = handle else {
                return;
            };
            watcher.manager.workspace(&handle);
            handle.id(format!("vesper-{}", desktop.id));
            handle.name(desktop.name.clone());
            handle.coordinates(bytes(&[place as u32]));
            handle.capabilities(WorkspaceCapabilities::Activate);
            handle.state(desktop.state());
            watcher.group.workspace_enter(&handle);
            watcher.desktops.push((handle, desktop));
        }
        watcher.desktops.sort_by_key(|(_, told)| told.place);
        watcher.manager.done();
        watcher.outputs = outputs;
    }
}

impl GlobalDispatch<ZwlrForeignToplevelManagerV1, ()> for Vesper {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        manager: New<ZwlrForeignToplevelManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        state.lists.listeners.push(Listener {
            manager: init.init(manager, ()),
            windows: HashMap::new(),
        });
    }

    fn can_view(client: Client, (): &()) -> bool {
        trusted(&client)
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Vesper {
    fn request(
        state: &mut Self,
        _: &Client,
        manager: &ZwlrForeignToplevelManagerV1,
        request: zwlr_foreign_toplevel_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Request::Stop = request {
            state
                .lists
                .listeners
                .retain(|listener| listener.manager != *manager);
            manager.finished();
        }
    }
}

impl Dispatch<ZwlrForeignToplevelHandleV1, u32> for Vesper {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwlrForeignToplevelHandleV1,
        request: zwlr_foreign_toplevel_handle_v1::Request,
        id: &u32,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Request;
        let id = *id;
        let Some(managed) = state.managed(id) else {
            return;
        };
        let place = managed.place;
        match request {
            Request::SetMaximized => state.put(id, Place::Zone(Zone::Full)),
            Request::UnsetMaximized if place == Place::Zone(Zone::Full) => {
                state.put(id, Place::Free)
            }
            Request::SetMinimized => state.minimize(id),
            // It only comes to the front when it is asked for.
            Request::UnsetMinimized if managed.minimized => state.activate(id),
            Request::Activate { .. } => state.activate(id),
            Request::Close => managed.close(),
            Request::SetFullscreen { output } => {
                match output.as_ref().and_then(Output::from_resource) {
                    Some(output) => state.put_on(id, Place::FullScreen, &output),
                    None => state.put(id, Place::FullScreen),
                }
            }
            Request::UnsetFullscreen if place == Place::FullScreen => {
                state.toggle(id, Place::FullScreen)
            }
            _ => {}
        }
    }
}

impl GlobalDispatch<ExtWorkspaceManagerV1, ()> for Vesper {
    fn bind(
        state: &mut Self,
        display: &DisplayHandle,
        client: &Client,
        manager: New<ExtWorkspaceManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let manager = init.init(manager, ());
        let version = manager.version();
        let Ok(group) =
            client.create_resource::<ExtWorkspaceGroupHandleV1, (), Self>(display, version, ())
        else {
            return;
        };
        manager.workspace_group(&group);
        group.capabilities(GroupCapabilities::empty());
        state.lists.watchers.push(Watcher {
            manager,
            group,
            desktops: Vec::new(),
            outputs: Vec::new(),
        });
    }

    fn can_view(client: Client, (): &()) -> bool {
        trusted(&client)
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for Vesper {
    fn request(
        state: &mut Self,
        client: &Client,
        manager: &ExtWorkspaceManagerV1,
        request: ext_workspace_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            ext_workspace_manager_v1::Request::Commit => {
                if let Some(desktop) = state.lists.asked.remove(&client.id()) {
                    let mut desktops = state.desktops.iter();
                    if let Some(place) = desktops.position(|known| known.id == desktop) {
                        state.show_desktop(place);
                    }
                }
            }
            ext_workspace_manager_v1::Request::Stop => {
                state
                    .lists
                    .watchers
                    .retain(|watcher| watcher.manager != *manager);
                manager.finished();
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for Vesper {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtWorkspaceGroupHandleV1,
        _: ext_workspace_group_handle_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<ExtWorkspaceHandleV1, u32> for Vesper {
    fn request(
        state: &mut Self,
        client: &Client,
        _: &ExtWorkspaceHandleV1,
        request: ext_workspace_handle_v1::Request,
        desktop: &u32,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let ext_workspace_handle_v1::Request::Activate = request {
            state.lists.asked.insert(client.id(), *desktop);
        }
    }
}
