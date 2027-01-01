//! The windows: where they are, which one is in use, and in which desktop.
//!
//! A window that is minimized or in another desktop is not in the space. The one in use is the first of
//! `recent` that is there.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};

use smithay::desktop::{Space, Window, WindowSurface, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Size};
use smithay::wayland::compositor::with_states;
use smithay::wayland::seat::WaylandFocus as _;
use smithay::wayland::shell::xdg::{SurfaceCachedState, XdgToplevelSurfaceData};
use vesper_core::desktops::{INITIAL, MOST, Named, destinations};
use vesper_core::layout::{self, Area, Arrow, Edges, Split, Zone};
use vesper_core::motion::Motion;

use crate::choosing::Choosing;
use crate::focus::KeyboardFocus;
use crate::motion::Moving;
use crate::render::Frame;
use crate::state::{Vesper, rectangle};

/// The title bar that Vesper draws for the programs that do not have one. As the one of telaio.
pub const TITLE_BAR: i32 = 40;
/// How far from the window the pointer takes its edge.
pub const BORDER: i32 = 8;

/// A virtual desktop.
#[derive(Debug)]
pub struct Desktop {
    /// Never used twice.
    pub id: u32,
    /// Empty when it only has its number.
    pub name: String,
}

impl Desktop {
    fn next_id() -> u32 {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    /// The ones of a session until the shell says which ones it wants.
    pub fn initial() -> Vec<Self> {
        let desktop = |_| Self {
            id: Self::next_id(),
            name: String::new(),
        };
        (0..INITIAL).map(desktop).collect()
    }
}

/// How a window is on its screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    /// Where the user leaves it.
    #[default]
    Free,
    Zone(Zone),
    FullScreen,
}

/// The change of size that the user is doing, until the program draws the last one.
#[derive(Debug, Clone, Copy)]
pub struct Resizing {
    pub edges: Edges,
    pub from: Area,
    pub over: bool,
}

pub struct Managed {
    pub id: u32,
    pub window: Window,
    /// It has something to show. A program creates its windows before.
    pub ready: bool,
    pub desktop: usize,
    pub minimized: bool,
    pub place: Place,
    /// Before it was in full screen.
    pub before: Place,
    /// Where it was before it was snapped, with its title bar.
    pub free: Option<Area>,
    /// Of what the program draws. The space has it too while the window is there.
    pub location: Point<i32, Logical>,
    /// Vesper draws its title bar.
    pub framed: bool,
    pub frame: Frame,
    pub resizing: Cell<Option<Resizing>>,
    pub moving: Option<Moving>,
    /// A menu or a tooltip of an X11 program, which goes where it wants.
    pub loose: bool,
}

impl Managed {
    /// It shares the screen with others.
    pub fn snapped(&self) -> bool {
        matches!(self.place, Place::Zone(zone) if zone != Zone::Full)
    }

    pub fn title_bar(&self) -> i32 {
        if self.framed && self.place != Place::FullScreen {
            TITLE_BAR
        } else {
            0
        }
    }

    pub fn title(&self) -> String {
        match self.window.underlying_surface() {
            WindowSurface::Wayland(surface) => {
                named(surface.wl_surface(), |data| data.title.clone())
            }
            WindowSurface::X11(surface) => surface.title(),
        }
    }

    pub fn app_id(&self) -> String {
        match self.window.underlying_surface() {
            WindowSurface::Wayland(surface) => {
                named(surface.wl_surface(), |data| data.app_id.clone())
            }
            WindowSurface::X11(surface) => surface.class(),
        }
    }

    pub fn close(&self) {
        match self.window.underlying_surface() {
            WindowSurface::Wayland(surface) => surface.send_close(),
            WindowSurface::X11(surface) => {
                if let Err(error) = surface.close() {
                    log::warn!("could not close a window: {error}");
                }
            }
        }
    }

    /// The least and the most that the program accepts, without the title bar.
    pub fn limits(&self) -> ((i32, i32), (i32, i32)) {
        let (least, most) = match self.window.underlying_surface() {
            WindowSurface::Wayland(surface) => with_states(surface.wl_surface(), |states| {
                let mut state = states.cached_state.get::<SurfaceCachedState>();
                let state = state.current();
                (state.min_size, state.max_size)
            }),
            WindowSurface::X11(surface) => (
                surface.min_size().unwrap_or_default(),
                surface.max_size().unwrap_or_default(),
            ),
        };
        ((least.w, least.h), (most.w, most.h))
    }

    /// Whether its size can be changed.
    pub fn resizable(&self) -> bool {
        let (least, most) = self.limits();
        !self.loose && (most.0 == 0 || most.1 == 0 || least != most)
    }

    /// Its size, or a smaller one when it does not fit in what is free of a screen.
    fn fitting(&self, free: Area) -> Size<i32, Logical> {
        let size = self.window.geometry().size;
        if !self.resizable() || free.width <= 0 || free.height <= 0 {
            return size;
        }
        let (least, _) = self.limits();
        let side = |own: i32, free: i32, least: i32| own.min(free.max(least));
        let height = free.height - self.title_bar();
        Size::from((
            side(size.w, free.width, least.0),
            side(size.h, height, least.1),
        ))
    }

    fn tell_size(&self, size: Size<i32, Logical>) {
        let (x, y) = self.location.into();
        let inner = Area::new(x, y, size.w, size.h);
        tell_place(&self.window, Place::Free, Some(inner));
    }

    /// The window that this one is a dialog of.
    pub fn parent(&self) -> Option<WlSurface> {
        self.window
            .toplevel()
            .and_then(|toplevel| toplevel.parent())
    }
}

fn named(
    surface: &WlSurface,
    read: impl FnOnce(&smithay::wayland::shell::xdg::XdgToplevelSurfaceRoleAttributes) -> Option<String>,
) -> String {
    with_states(surface, |states| {
        let data = states.data_map.get::<XdgToplevelSurfaceData>()?;
        let data = data.lock().ok()?;
        read(&data)
    })
    .unwrap_or_default()
}

impl Vesper {
    pub fn add_window(&mut self, window: Window, framed: bool, loose: bool) -> u32 {
        self.last_window += 1;
        self.windows.push(Managed {
            id: self.last_window,
            window,
            ready: false,
            desktop: self.desktop,
            minimized: false,
            place: Place::Free,
            before: Place::Free,
            free: None,
            location: Point::default(),
            framed,
            frame: Frame::default(),
            resizing: Cell::new(None),
            moving: None,
            loose,
        });
        self.last_window
    }

    pub fn managed(&self, id: u32) -> Option<&Managed> {
        self.windows.iter().find(|managed| managed.id == id)
    }

    pub fn managed_mut(&mut self, id: u32) -> Option<&mut Managed> {
        self.windows.iter_mut().find(|managed| managed.id == id)
    }

    pub fn by_window(&self, window: &Window) -> Option<&Managed> {
        self.windows
            .iter()
            .find(|managed| managed.window == *window)
    }

    pub fn by_surface(&self, surface: &WlSurface) -> Option<&Managed> {
        let own = |managed: &&Managed| managed.window.wl_surface().as_deref() == Some(surface);
        self.windows.iter().find(own)
    }

    /// With its title bar.
    pub fn outer_area(&self, managed: &Managed) -> Area {
        let size = managed.window.geometry().size;
        let bar = managed.title_bar();
        let location = managed.location;
        Area::new(location.x, location.y - bar, size.w, size.h + bar)
    }

    /// The screen where most of a window is.
    pub fn output_of(&self, managed: &Managed) -> Option<Output> {
        let outer = rectangle(self.outer_area(managed));
        let shared = |output: &&Output| {
            let screen = self.space.output_geometry(output).unwrap_or_default();
            let both = screen.intersection(outer);
            both.map_or(0, |both| i64::from(both.size.w) * i64::from(both.size.h))
        };
        let best = self.space.outputs().max_by_key(shared);
        best.filter(|output| shared(output) > 0)
            .cloned()
            .or_else(|| self.output_in_use())
    }

    fn visible(&self, managed: &Managed) -> bool {
        managed.ready && !managed.minimized && managed.desktop == self.desktop
    }

    /// The window in use.
    pub fn active(&self) -> Option<u32> {
        if self.clicked_layer.is_some() {
            return None;
        }
        let seen = |id: &&u32| {
            self.managed(**id)
                .is_some_and(|managed| self.visible(managed))
        };
        self.recent.iter().find(seen).copied()
    }

    /// The first thing a program draws in a window: it is on the screen from now on.
    pub fn show_new(&mut self, id: u32) {
        let Some(output) = self.output_in_use() else {
            return;
        };
        let free = self.free_area(&output);
        let Some(managed) = self.managed(id) else {
            return;
        };
        let drawn = managed.window.geometry().size;
        let bar = managed.title_bar();
        let size = managed.fitting(free);
        // A dialog is in the middle of its window.
        let parent = managed.parent().and_then(|parent| self.by_surface(&parent));
        let around = parent.map(|parent| self.outer_area(parent));
        let taken: Vec<_> = self
            .windows
            .iter()
            .filter(|other| self.visible(other) && around.is_none())
            .map(|other| self.outer_area(other))
            .map(|area| (area.x, area.y))
            .collect();
        let (x, y) = layout::place(around.unwrap_or(free), size.w, size.h + bar, &taken);
        let place = managed.place;
        let loose = managed.loose;
        if let Some(managed) = self.managed_mut(id) {
            managed.ready = true;
            if !loose {
                managed.location = (x, y + bar).into();
            }
            if place != Place::Free {
                managed.free = Some(Area::new(x, y, size.w, size.h + bar));
            }
        }
        match place {
            Place::Free => {
                self.map(id);
                if size != drawn
                    && let Some(managed) = self.managed(id)
                {
                    managed.tell_size(size);
                }
            }
            place => {
                self.map(id);
                self.fill(id, place, &output);
            }
        }
        self.comes(id, Motion::Open);
        if !loose {
            self.activate(id);
        }
    }

    fn map(&mut self, id: u32) {
        let Some(managed) = self.managed(id) else {
            return;
        };
        if self.visible(managed) {
            let (window, location) = (managed.window.clone(), managed.location);
            self.space.map_element(window, location, false);
        }
        self.changed();
    }

    /// Takes a window out of the screen. The program may show it again.
    pub fn hide_window(&mut self, id: u32) {
        self.goes(id, Motion::Close);
        if let Some(managed) = self.managed_mut(id) {
            managed.ready = false;
            managed.minimized = false;
            let window = managed.window.clone();
            self.space.unmap_elem(&window);
        }
        self.focus_active();
    }

    pub fn forget_window(&mut self, id: u32) {
        self.hide_window(id);
        self.windows.retain(|managed| managed.id != id);
        self.recent.retain(|recent| *recent != id);
        self.not_to_choose(id);
    }

    /// Brings a window to the front, with its dialogs, from wherever it is.
    pub fn activate(&mut self, id: u32) {
        let Some(managed) = self.managed_mut(id) else {
            return;
        };
        if managed.loose {
            return;
        }
        let was_minimized = std::mem::take(&mut managed.minimized);
        let desktop = managed.desktop;
        if desktop != self.desktop {
            self.show_desktop(desktop);
        } else if was_minimized {
            self.map(id);
            self.comes(id, Motion::Minimize);
        }
        self.recent.retain(|recent| *recent != id);
        self.recent.insert(0, id);
        self.clicked_layer = None;
        self.raise(id);
        self.focus_active();
    }

    fn raise(&mut self, id: u32) {
        let Some(managed) = self.managed(id) else {
            return;
        };
        let window = managed.window.clone();
        if self.space.element_location(&window).is_some() {
            self.space.raise_element(&window, false);
        }
        if let (Some(surface), Some(x11)) = (window.x11_surface(), self.x11.as_mut())
            && let Err(error) = x11.raise_window(surface)
        {
            log::debug!("could not raise an X11 window: {error}");
        }
        let own = window.wl_surface().map(std::borrow::Cow::into_owned);
        let dialogs: Vec<u32> = self
            .windows
            .iter()
            .filter(|other| other.id != id && own.is_some() && other.parent() == own)
            .map(|other| other.id)
            .collect();
        for dialog in dialogs {
            self.raise(dialog);
        }
    }

    /// Gives the keyboard to the window in use, to the desktop after a click on it, or to nobody.
    pub fn focus_active(&mut self) {
        let active = self.active();
        for managed in &self.windows {
            if managed.window.set_activated(Some(managed.id) == active)
                && let Some(toplevel) = managed.window.toplevel()
                && toplevel.is_initial_configure_sent()
            {
                toplevel.send_pending_configure();
            }
        }
        // While the user changes of window, the one in use does not see the keys.
        let switching = self.choosing.as_ref().is_some_and(Choosing::switching);
        let focus = active
            .filter(|_| !switching && !self.lock.is_on())
            .and_then(|id| self.managed(id));
        let focus = focus.map(|managed| KeyboardFocus::Window(managed.window.clone()));
        let clicked = self.clicked_layer.clone();
        let clicked = clicked.filter(|_| !switching && !self.lock.is_on());
        let focus = focus.or(clicked.map(KeyboardFocus::Layer));
        self.focus_keyboard(self.exclusive_layer().or(focus));
        self.changed();
    }

    pub fn focus_keyboard(&mut self, focus: Option<KeyboardFocus>) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        if keyboard.current_focus() != focus {
            keyboard.set_focus(self, focus, SERIAL_COUNTER.next_serial());
        }
    }

    pub fn minimize(&mut self, id: u32) {
        self.goes(id, Motion::Minimize);
        let Some(managed) = self.managed_mut(id) else {
            return;
        };
        managed.minimized = true;
        let window = managed.window.clone();
        self.space.unmap_elem(&window);
        // It is the last one that comes back by itself.
        if let Some(place) = self.recent.iter().position(|recent| *recent == id) {
            let id = self.recent.remove(place);
            self.recent.push(id);
        }
        self.focus_active();
    }

    pub fn show_desktop(&mut self, desktop: usize) {
        if desktop >= self.desktops.len() || desktop == self.desktop {
            return;
        }
        let was = std::mem::replace(&mut self.desktop, desktop);
        self.clicked_layer = None;
        self.slide_from(was);
        self.show_windows();
        self.look_under_pointer();
    }

    /// Puts the windows of the desktop in use on the screen, and only them.
    fn show_windows(&mut self) {
        let shown: Vec<_> = self.space.elements().cloned().collect();
        for window in shown {
            self.space.unmap_elem(&window);
        }
        // From the back to the front.
        let ids: Vec<u32> = self.recent.iter().rev().copied().collect();
        for id in ids {
            self.map(id);
        }
        self.focus_active();
    }

    /// Changes the desktops, with their windows.
    pub fn set_desktops(&mut self, now: &[Named]) {
        let now = &now[..now.len().min(MOST)];
        if now.is_empty() {
            return;
        }
        self.stop_sliding();
        let count = self.desktops.len();
        let places = destinations(count, now);
        let mut before: Vec<Option<Desktop>> = self.desktops.drain(..).map(Some).collect();
        for named in now {
            let was = named.was.and_then(|was| before.get_mut(was)?.take());
            self.desktops.push(Desktop {
                id: was.map_or_else(Desktop::next_id, |desktop| desktop.id),
                name: named.name.clone(),
            });
        }
        let place = |desktop: usize| places.get(desktop).copied().unwrap_or_default();
        let stays =
            |desktop: usize| now.get(place(desktop)).and_then(|now| now.was) == Some(desktop);
        for managed in &mut self.windows {
            managed.desktop = place(managed.desktop);
        }
        self.splits.retain_mut(|(_, desktop, _)| {
            let stays = stays(*desktop);
            *desktop = place(*desktop);
            stays
        });
        self.desktop = place(self.desktop);
        // The one in use may have the windows of one that is gone.
        if !(0..count).all(stays) {
            self.show_windows();
            self.look_under_pointer();
        }
    }

    /// Takes the window in use to another desktop, and goes with it.
    pub fn move_to_desktop(&mut self, id: u32, desktop: usize) {
        if desktop >= self.desktops.len() {
            return;
        }
        if let Some(managed) = self.managed_mut(id) {
            managed.desktop = desktop;
            let window = managed.window.clone();
            self.space.unmap_elem(&window);
            self.show_desktop(desktop);
        }
    }

    /// Puts a window in a part of its screen, or back where it was.
    pub fn put(&mut self, id: u32, place: Place) {
        let output = self.managed(id).and_then(|managed| self.output_of(managed));
        if let Some(output) = output {
            self.put_on(id, place, &output);
        }
    }

    pub fn put_on(&mut self, id: u32, place: Place, output: &Output) {
        let before = self.before(id);
        let told = self.fill(id, place, output);
        self.moved_from(id, before, told);
    }

    /// The same, at once. Gives the size that the program was told, with the title bar.
    fn fill(&mut self, id: u32, place: Place, output: &Output) -> Option<(i32, i32)> {
        let (free, screen) = (self.free_area(output), self.screen_area(output));
        let desktop = self.managed(id)?.desktop;
        // The first one of a screen starts with the halves.
        if !self
            .windows
            .iter()
            .any(|other| other.snapped() && other.desktop == desktop)
        {
            self.splits
                .retain(|(other, number, _)| (other, *number) != (output, desktop));
        }
        let split = self.split(output, desktop);
        let now = self.outer_area(self.managed(id)?);
        let managed = self.managed_mut(id)?;
        if managed.place == Place::Free && managed.ready {
            managed.free = Some(now);
        }
        if place == Place::FullScreen && managed.place != Place::FullScreen {
            managed.before = managed.place;
        }
        managed.place = place;
        let bar = managed.title_bar();
        let target = match place {
            Place::FullScreen => Some(screen),
            Place::Zone(zone) => Some(zone.area(free, split)),
            Place::Free => managed.free.take(),
        };
        let inner =
            target.map(|area| Area::new(area.x, area.y + bar, area.width, area.height - bar));
        if let Some(inner) = inner {
            managed.location = (inner.x, inner.y).into();
        }
        tell_place(&managed.window, place, inner);
        let (window, location) = (managed.window.clone(), managed.location);
        if self.space.element_location(&window).is_some() {
            relocate(&mut self.space, &window, location);
        }
        self.changed();
        target.map(|area| (area.width, area.height))
    }

    pub fn split(&self, output: &Output, desktop: usize) -> Split {
        let own = self
            .splits
            .iter()
            .find(|(other, number, _)| (other, *number) == (output, desktop));
        own.map(|(_, _, split)| *split).unwrap_or_default()
    }

    /// Changes between a place and where the window was before.
    pub fn toggle(&mut self, id: u32, place: Place) {
        let Some(managed) = self.managed(id) else {
            return;
        };
        let next = match managed.place {
            now if now != place => place,
            Place::FullScreen => managed.before,
            _ => Place::Free,
        };
        self.put(id, next);
    }

    /// Moves a window with an arrow of the keyboard.
    pub fn snap(&mut self, id: u32, arrow: Arrow) {
        let Some(managed) = self.managed(id) else {
            return;
        };
        if managed.place == Place::FullScreen || !managed.resizable() {
            return;
        }
        let from = match managed.place {
            Place::Zone(zone) => Some(zone),
            _ => None,
        };
        if from.is_none() && arrow == Arrow::Down {
            return self.minimize(id);
        }
        let place = Zone::step(from, arrow).map_or(Place::Free, Place::Zone);
        self.put(id, place);
        self.offer_the_rest(id);
    }

    /// Puts a window in the middle of what the bars leave free, with its own size.
    pub fn center(&mut self, id: u32) {
        let Some(managed) = self.managed(id) else {
            return;
        };
        if managed.place == Place::FullScreen || managed.loose {
            return;
        }
        let Some(output) = self.output_of(managed) else {
            return;
        };
        let now = self.outer_area(managed);
        let size = managed.free.unwrap_or(now);
        let bar = managed.title_bar();
        let free = self.free_area(&output);
        let (x, y) = layout::place(free, size.width, size.height, &[]);
        if managed.place == Place::Free {
            let before = self.before(id);
            self.move_window(id, (x, y + bar).into());
            return self.moved_from(id, before, None);
        }
        if let Some(managed) = self.managed_mut(id) {
            managed.free = Some(Area::new(x, y, size.width, size.height));
        }
        self.put(id, Place::Free);
    }

    pub fn move_window(&mut self, id: u32, location: Point<i32, Logical>) {
        if let Some(managed) = self.managed_mut(id) {
            managed.location = location;
            let window = managed.window.clone();
            relocate(&mut self.space, &window, location);
        }
        self.changed();
    }

    /// The program drew something new. While its size changes, the edges that do not move stay.
    pub fn window_drawn(&mut self, id: u32) {
        let Some(managed) = self.managed(id) else {
            return;
        };
        let Some(resizing) = managed.resizing.get() else {
            return;
        };
        let size = managed.window.geometry().size;
        let (x, y) = resizing.edges.anchor(resizing.from, size.w, size.h);
        if resizing.over {
            managed.resizing.set(None);
        }
        if managed.location != Point::from((x, y)) {
            self.move_window(id, (x, y).into());
        }
    }

    /// The screens or the bars are others: the windows that fill a part of a screen fill it again, and the
    /// others stay where they can be reached.
    pub fn rearrange_windows(&mut self) {
        let ids: Vec<u32> = self.windows.iter().map(|managed| managed.id).collect();
        for id in ids {
            let Some(managed) = self.managed(id) else {
                continue;
            };
            if managed.loose || !managed.ready {
                continue;
            }
            let place = managed.place;
            let outer = self.outer_area(managed);
            let bar = managed.title_bar();
            let Some(output) = self.output_of(managed) else {
                continue;
            };
            if place != Place::Free {
                self.fill(id, place, &output);
                continue;
            }
            let free = self.free_area(&output);
            let (x, y) = layout::reachable(free, outer, TITLE_BAR);
            if (x, y) != (outer.x, outer.y) {
                self.move_window(id, (x, y + bar).into());
            }
        }
    }

    /// The screens have less room than before: the windows that do not fit anymore get smaller.
    pub fn fit_windows(&mut self) {
        let mut moved = Vec::new();
        for managed in &self.windows {
            let free = self
                .output_of(managed)
                .map(|output| self.free_area(&output));
            let Some(free) = free.filter(|_| managed.ready && managed.place == Place::Free) else {
                continue;
            };
            let size = managed.fitting(free);
            if managed.loose || size == managed.window.geometry().size {
                continue;
            }
            managed.tell_size(size);
            let bar = managed.title_bar();
            let (x, y) = layout::place(free, size.w, size.h + bar, &[]);
            moved.push((managed.id, (x, y + bar)));
        }
        for (id, location) in moved {
            self.move_window(id, location.into());
        }
    }

    /// Whether a window in full screen covers the bars of a screen.
    pub fn covered(&self, output: &Output) -> Option<&Managed> {
        let front = self
            .space
            .elements()
            .rev()
            .filter_map(|window| self.by_window(window));
        let mut front = front
            .filter(|managed| !managed.loose && self.output_of(managed).as_ref() == Some(output));
        front
            .next()
            .filter(|managed| managed.place == Place::FullScreen)
    }

    /// The layers may be others after what a program drew.
    pub fn arrange_layers(&mut self, output: &Output) {
        let before = self.free_area(output);
        layer_map_for_output(output).arrange();
        if self.free_area(output) != before {
            self.rearrange_windows();
        }
        self.changed();
    }
}

/// Moves a window of the space. The space would bring it to the front.
fn relocate(space: &mut Space<Window>, window: &Window, location: Point<i32, Logical>) {
    let above: Vec<Window> = space
        .elements()
        .rev()
        .take_while(|other| *other != window)
        .cloned()
        .collect();
    space.map_element(window.clone(), location, false);
    for other in above.iter().rev() {
        space.raise_element(other, false);
    }
}

/// Tells a program where its window is.
fn tell_place(window: &Window, place: Place, inner: Option<Area>) {
    match window.underlying_surface() {
        WindowSurface::Wayland(toplevel) => {
            toplevel.with_pending_state(|state| {
                state.size = inner.map(|area| Size::from((area.width.max(1), area.height.max(1))));
                let states = [
                    (State::Maximized, place == Place::Zone(Zone::Full)),
                    (State::Fullscreen, place == Place::FullScreen),
                ];
                for (name, on) in states {
                    if on {
                        state.states.set(name);
                    } else {
                        state.states.unset(name);
                    }
                }
            });
            if toplevel.is_initial_configure_sent() {
                toplevel.send_pending_configure();
            }
        }
        WindowSurface::X11(surface) => {
            let told = [
                surface
                    .set_maximized(place == Place::Zone(Zone::Full))
                    .map_err(|error| error.to_string()),
                surface
                    .set_fullscreen(place == Place::FullScreen)
                    .map_err(|error| error.to_string()),
                surface
                    .configure(inner.map(rectangle))
                    .map_err(|error| error.to_string()),
            ];
            if let Some(error) = told.into_iter().find_map(Result::err) {
                log::debug!("could not tell an X11 window its place: {error}");
            }
        }
    }
}
