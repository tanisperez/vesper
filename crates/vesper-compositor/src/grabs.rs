//! What the pointer does while its button is down on the edge or the title of a window: it moves the window or
//! changes its size, and no program hears of it.

use smithay::input::pointer::{
    AxisFrame, ButtonEvent, CursorIcon, CursorImageStatus, GestureHoldBeginEvent,
    GestureHoldEndEvent, GesturePinchBeginEvent, GesturePinchEndEvent, GesturePinchUpdateEvent,
    GestureSwipeBeginEvent, GestureSwipeEndEvent, GestureSwipeUpdateEvent, GrabStartData,
    MotionEvent, PointerGrab, PointerInnerHandle, RelativeMotionEvent,
};
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Size};
use vesper_core::layout::{Area, Edges, GAP, Split, Zone};

use crate::state::{Vesper, rectangle};
use crate::windows::{Place, Resizing};

type Focus = Option<(WlSurface, Point<f64, Logical>)>;
type Handle<'a> = PointerInnerHandle<'a, Vesper>;

/// How far the pointer goes before a snapped window comes loose.
const LOOSE: f64 = 8.0;

/// What both have in common.
macro_rules! rest_of_the_grab {
    () => {
        fn relative_motion(
            &mut self,
            state: &mut Vesper,
            handle: &mut Handle<'_>,
            _: Focus,
            event: &RelativeMotionEvent,
        ) {
            handle.relative_motion(state, None, event);
        }

        fn button(&mut self, state: &mut Vesper, handle: &mut Handle<'_>, event: &ButtonEvent) {
            handle.button(state, event);
            if handle.current_pressed().is_empty() {
                handle.unset_grab(self, state, event.serial, event.time, true);
            }
        }

        fn axis(&mut self, _: &mut Vesper, _: &mut Handle<'_>, _: AxisFrame) {}

        fn frame(&mut self, state: &mut Vesper, handle: &mut Handle<'_>) {
            handle.frame(state);
        }

        fn gesture_swipe_begin(
            &mut self,
            _: &mut Vesper,
            _: &mut Handle<'_>,
            _: &GestureSwipeBeginEvent,
        ) {
        }
        fn gesture_swipe_update(
            &mut self,
            _: &mut Vesper,
            _: &mut Handle<'_>,
            _: &GestureSwipeUpdateEvent,
        ) {
        }
        fn gesture_swipe_end(
            &mut self,
            _: &mut Vesper,
            _: &mut Handle<'_>,
            _: &GestureSwipeEndEvent,
        ) {
        }
        fn gesture_pinch_begin(
            &mut self,
            _: &mut Vesper,
            _: &mut Handle<'_>,
            _: &GesturePinchBeginEvent,
        ) {
        }
        fn gesture_pinch_update(
            &mut self,
            _: &mut Vesper,
            _: &mut Handle<'_>,
            _: &GesturePinchUpdateEvent,
        ) {
        }
        fn gesture_pinch_end(
            &mut self,
            _: &mut Vesper,
            _: &mut Handle<'_>,
            _: &GesturePinchEndEvent,
        ) {
        }
        fn gesture_hold_begin(
            &mut self,
            _: &mut Vesper,
            _: &mut Handle<'_>,
            _: &GestureHoldBeginEvent,
        ) {
        }
        fn gesture_hold_end(
            &mut self,
            _: &mut Vesper,
            _: &mut Handle<'_>,
            _: &GestureHoldEndEvent,
        ) {
        }

        fn start_data(&self) -> &GrabStartData<Vesper> {
            &self.start
        }
    };
}

pub struct Move {
    pub start: GrabStartData<Vesper>,
    pub id: u32,
    pub from: Point<i32, Logical>,
}

impl PointerGrab<Vesper> for Move {
    fn motion(
        &mut self,
        state: &mut Vesper,
        handle: &mut Handle<'_>,
        _: Focus,
        event: &MotionEvent,
    ) {
        handle.motion(state, None, event);
        state.cursor = CursorImageStatus::Named(CursorIcon::Grabbing);
        let moved = event.location - self.start.location;
        let Some(managed) = state.managed(self.id) else {
            return;
        };
        if managed.place != Place::Free {
            if moved.x.hypot(moved.y) < LOOSE {
                return;
            }
            // It comes back to its size under the pointer, at the same part of its width.
            let now = state.outer_area(managed);
            let bar = managed.title_bar();
            let width = managed.free.map_or(now.width, |free| free.width);
            let part = (self.start.location.x - f64::from(now.x)) / f64::from(now.width.max(1));
            let x = event.location.x - part * f64::from(width);
            state.put(self.id, Place::Free);
            self.start.location = event.location;
            self.from = Point::from((x.round() as i32, now.y + bar));
            state.move_window(self.id, self.from);
            return;
        }
        let to = self.from.to_f64() + moved;
        state.move_window(self.id, to.to_i32_round());
        state.preview = preview(state, self.id, event.location);
    }

    rest_of_the_grab!();

    fn unset(&mut self, state: &mut Vesper) {
        let (id, from) = (self.id, self.from);
        // The pointer is locked until this ends, and where the window goes needs it.
        state
            .handle
            .insert_idle(move |state| state.end_move(id, from));
    }
}

impl Vesper {
    fn end_move(&mut self, id: u32, from: Point<i32, Logical>) {
        if let Some((zone, _)) = self.preview.take()
            && let Some(output) = self.output_in_use()
        {
            self.put_on(id, Place::Zone(zone), &output);
            // It comes back to where it was taken from, not to the edge.
            let bar = self.managed(id).map_or(0, |managed| managed.title_bar());
            if let Some(managed) = self.managed_mut(id)
                && let Some(free) = &mut managed.free
            {
                (free.x, free.y) = (from.x, from.y - bar);
            }
        }
        self.cursor = CursorImageStatus::default_named();
        self.look_under_pointer();
        self.changed();
        self.offer_the_rest(id);
    }
}

fn preview(
    state: &Vesper,
    id: u32,
    at: Point<f64, Logical>,
) -> Option<(Zone, smithay::utils::Rectangle<i32, Logical>)> {
    if !state.managed(id)?.resizable() {
        return None;
    }
    let output = state.output_at(at)?;
    let at = at.to_i32_floor::<i32>();
    let zone = Zone::at_edge(state.screen_area(&output), at.x, at.y)?;
    let area = zone.area(
        state.free_area(&output),
        state.split(&output, state.desktop),
    );
    let area = match zone {
        // So its border is seen.
        Zone::Full => Area::new(
            area.x + GAP,
            area.y + GAP,
            area.width - 2 * GAP,
            area.height - 2 * GAP,
        ),
        _ => area,
    };
    Some((zone, rectangle(area)))
}

/// Moves the gap between windows that are side by side.
pub struct Share {
    pub start: GrabStartData<Vesper>,
    pub output: Output,
    pub from: Split,
    /// Across, and down.
    pub shares: (bool, bool),
    pub edges: Edges,
}

impl PointerGrab<Vesper> for Share {
    fn motion(
        &mut self,
        state: &mut Vesper,
        handle: &mut Handle<'_>,
        _: Focus,
        event: &MotionEvent,
    ) {
        handle.motion(state, None, event);
        state.cursor = CursorImageStatus::Named(edge_cursor(self.edges));
        let moved = (event.location - self.start.location).to_i32_round::<i32>();
        let free = state.free_area(&self.output);
        let split = self.from.moved(free, (moved.x, moved.y), self.shares);
        let desktop = state.desktop;
        state
            .splits
            .retain(|(other, number, _)| (other, *number) != (&self.output, desktop));
        state.splits.push((self.output.clone(), desktop, split));
        state.rearrange_windows();
        // It is seen in the middle of the gap.
        let first = Zone::TopLeft.area(free, split);
        state.moving_gap = Some(if self.shares.0 {
            Area::new(
                first.right() + 1,
                free.y + GAP,
                GAP - 2,
                free.height - 2 * GAP,
            )
        } else {
            Area::new(
                free.x + GAP,
                first.bottom() + 1,
                free.width - 2 * GAP,
                GAP - 2,
            )
        });
    }

    rest_of_the_grab!();

    fn unset(&mut self, state: &mut Vesper) {
        state.moving_gap = None;
        state.cursor = CursorImageStatus::default_named();
        state.changed();
    }
}

pub struct Resize {
    pub start: GrabStartData<Vesper>,
    pub id: u32,
    pub edges: Edges,
    /// Without the title bar.
    pub from: Area,
}

impl Resize {
    fn tell(&self, state: &Vesper, size: Option<(i32, i32)>) {
        let Some(managed) = state.managed(self.id) else {
            return;
        };
        if let Some(toplevel) = managed.window.toplevel() {
            toplevel.with_pending_state(|pending| {
                if let Some(size) = size {
                    pending.states.set(State::Resizing);
                    pending.size = Some(Size::from(size));
                } else {
                    pending.states.unset(State::Resizing);
                }
            });
            toplevel.send_pending_configure();
        }
        if let (Some(surface), Some((width, height))) = (managed.window.x11_surface(), size) {
            let (x, y) = self.edges.anchor(self.from, width, height);
            if let Err(error) = surface.configure(rectangle(Area::new(x, y, width, height))) {
                log::debug!("could not change the size of an X11 window: {error}");
            }
        }
    }
}

impl PointerGrab<Vesper> for Resize {
    fn motion(
        &mut self,
        state: &mut Vesper,
        handle: &mut Handle<'_>,
        _: Focus,
        event: &MotionEvent,
    ) {
        handle.motion(state, None, event);
        state.cursor = CursorImageStatus::Named(edge_cursor(self.edges));
        let Some(managed) = state.managed(self.id) else {
            return;
        };
        let moved = (event.location - self.start.location).to_i32_round::<i32>();
        let (least, most) = managed.limits();
        let size = self
            .edges
            .resize(self.from, (moved.x, moved.y), least, most);
        self.tell(state, Some(size));
    }

    rest_of_the_grab!();

    fn unset(&mut self, state: &mut Vesper) {
        self.tell(state, None);
        if let Some(managed) = state.managed(self.id) {
            // It ends with the next thing that the program draws.
            managed.resizing.set(Some(Resizing {
                edges: self.edges,
                from: self.from,
                over: true,
            }));
        }
        state.cursor = CursorImageStatus::default_named();
        state.changed();
    }
}

pub fn edge_cursor(edges: Edges) -> CursorIcon {
    match (edges.left, edges.right, edges.top, edges.bottom) {
        (true, _, true, _) => CursorIcon::NwResize,
        (true, _, _, true) => CursorIcon::SwResize,
        (_, true, true, _) => CursorIcon::NeResize,
        (_, true, _, true) => CursorIcon::SeResize,
        (true, ..) => CursorIcon::WResize,
        (_, true, ..) => CursorIcon::EResize,
        (_, _, true, _) => CursorIcon::NResize,
        _ => CursorIcon::SResize,
    }
}

impl Vesper {
    pub fn start_move(&mut self, id: u32, start: GrabStartData<Vesper>) {
        let Some(managed) = self.managed(id) else {
            return;
        };
        if managed.place == Place::FullScreen || managed.loose {
            return;
        }
        let from = managed.location;
        let pointer = self.pointer.clone();
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        pointer.set_grab(
            self,
            Move { start, id, from },
            serial,
            smithay::input::pointer::Focus::Clear,
        );
    }

    pub fn start_resize(&mut self, id: u32, edges: Edges, start: GrabStartData<Vesper>) {
        let Some(managed) = self.managed(id) else {
            return;
        };
        if managed.place == Place::FullScreen || !managed.resizable() {
            return;
        }
        let shares = match managed.place {
            Place::Zone(zone) => zone.shares(edges),
            _ => (false, false),
        };
        if shares != (false, false)
            && let Some(output) = self.output_of(managed)
        {
            let from = self.split(&output, managed.desktop);
            let grab = Share {
                start,
                output,
                from,
                shares,
                edges,
            };
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            let pointer = self.pointer.clone();
            return pointer.set_grab(self, grab, serial, smithay::input::pointer::Focus::Clear);
        }
        let bar = managed.title_bar();
        let outer = self.outer_area(managed);
        let from = Area::new(outer.x, outer.y + bar, outer.width, outer.height - bar);
        managed.resizing.set(Some(Resizing {
            edges,
            from,
            over: false,
        }));
        // From now on it is wherever the user leaves it.
        if let Some(managed) = self.managed_mut(id) {
            managed.place = Place::Free;
            managed.free = None;
            if let Some(toplevel) = managed.window.toplevel() {
                toplevel.with_pending_state(|state| {
                    for name in [
                        State::Maximized,
                        State::TiledLeft,
                        State::TiledRight,
                        State::TiledTop,
                        State::TiledBottom,
                    ] {
                        state.states.unset(name);
                    }
                });
            }
        }
        let pointer = self.pointer.clone();
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        let grab = Resize {
            start,
            id,
            edges,
            from,
        };
        pointer.set_grab(self, grab, serial, smithay::input::pointer::Focus::Clear);
    }
}
