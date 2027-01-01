//! The keyboard, the pointer and the touchpad.

use std::time::Instant;

use smithay::backend::input::{
    AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, GestureBeginEvent as _,
    GestureEndEvent as _, GesturePinchUpdateEvent as _, GestureSwipeUpdateEvent as _, InputBackend,
    InputEvent, KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
    PointerMotionEvent, Switch, SwitchState, SwitchToggleEvent,
};
use smithay::desktop::{WindowSurfaceType, layer_map_for_output};
use smithay::input::keyboard::{FilterResult, Keycode, Keysym, ModifiersState};
use smithay::input::pointer::{
    AxisFrame, ButtonEvent, CursorIcon, CursorImageStatus, GestureHoldBeginEvent,
    GestureHoldEndEvent, GesturePinchBeginEvent, GesturePinchEndEvent, GesturePinchUpdateEvent,
    GestureSwipeBeginEvent, GestureSwipeEndEvent, GestureSwipeUpdateEvent, GrabStartData,
    MotionEvent, RelativeMotionEvent,
};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER};
use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitorSeat as _;
use smithay::wayland::pointer_constraints::{PointerConstraint, with_pointer_constraint};
use smithay::wayland::seat::WaylandFocus as _;
use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer};
use vesper_core::captures::Take;
use vesper_core::layout::{Arrow, Edges};
use vesper_core::link::{Event as Told, Press};
use vesper_core::shortcuts::{Command, Held, Keys, SUPER};

use crate::choosing::{Choosing, NAMESPACE};
use crate::focus::KeyboardFocus;
use crate::grabs::edge_cursor;
use crate::keys::{self, Action, Choose, Paste};
use crate::motion::Fate;
use crate::render::{Button, button_at};
use crate::state::Vesper;
use crate::windows::{BORDER, Place};

pub const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;
const MIDDLE: u32 = 0x112;
/// How far a notch of the wheel goes, in the units of the touchpads.
const NOTCH: f64 = 15.0;

/// A part of a window that Vesper draws, or the border around it.
enum Part {
    Title,
    Button(Button),
    Edge(Edges),
}

impl Vesper {
    pub fn input<B: InputBackend>(&mut self, event: InputEvent<B>) {
        match &event {
            // The key that turned the screens off is let go after it.
            InputEvent::Keyboard { event }
                if event.state() == KeyState::Released && self.rest.is_off() =>
            {
                let time = event.time_msec();
                return self.real_key(event.key_code(), event.state(), time, false);
            }
            InputEvent::SwitchToggle { event } => {
                if event.switch() != Some(Switch::Lid) {
                    return;
                }
                let closed = event.state() == SwitchState::On;
                self.close_lid(closed);
                if closed {
                    return;
                }
            }
            _ => {}
        }
        let seat = self.seat.clone();
        self.idle.notify_activity(&seat);
        let woke = self.used();
        self.changed();
        match event {
            InputEvent::Keyboard { event } => {
                let time = event.time_msec();
                self.real_key(event.key_code(), event.state(), time, woke);
            }
            InputEvent::PointerMotion { event } => self.pointer_moved::<B>(&event),
            InputEvent::PointerMotionAbsolute { event } => self.pointer_put::<B>(&event),
            InputEvent::PointerButton { event } => {
                self.button(event.button_code(), event.state(), event.time_msec());
                self.end_sticky_click(event.state(), event.time_msec());
            }
            InputEvent::PointerAxis { event } => self.wheel::<B>(&event),
            event => self.gesture(event),
        }
    }

    /// The key that turns the screens on is not for a window that nobody saw. The lock does take it, as the first
    /// letter of the password.
    pub fn key(&mut self, code: Keycode, pressed: KeyState, time: u32, woke: bool) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let inhibited = keyboard.current_focus().is_some_and(|focus| {
            let surface = focus.wl_surface();
            let inhibitor = surface
                .and_then(|surface| self.seat.keyboard_shortcuts_inhibitor_for_surface(&surface));
            inhibitor.is_some_and(|inhibitor| inhibitor.is_active())
        });
        if self.lock.is_on() && keyboard.is_grabbed() {
            // What takes the keys, as a method of input, would see the password.
            keyboard.unset_grab(self);
            self.focus_active();
        }
        let serial = SERIAL_COUNTER.next_serial();
        let action = keyboard.input(
            self,
            code,
            pressed,
            serial,
            time,
            |state, modifiers, key| {
                let super_key = matches!(key.modified_sym(), Keysym::Super_L | Keysym::Super_R);
                let choosing = state.choosing.as_ref().map(Choosing::switching);
                if pressed == KeyState::Released {
                    let left = state
                        .choosing
                        .as_ref()
                        .is_some_and(|choosing| choosing.let_go(keys::held(modifiers)));
                    if left {
                        state.keys.then = Some(Action::Choose(Choose::Take));
                    } else if super_key && std::mem::take(&mut state.keys.alone) {
                        if state.keys.listening {
                            state.hear(Held::default(), SUPER);
                        } else {
                            let alone = state.keys.shortcuts.find(Held::default(), SUPER);
                            state.keys.then =
                                alone.map(|(command, place)| Action::Command(command, place));
                        }
                    }
                    let kept = &mut state.keys.kept;
                    let before = kept.len();
                    kept.retain(|kept| *kept != code.raw());
                    return if kept.len() == before {
                        FilterResult::Forward
                    } else {
                        FilterResult::Intercept(None)
                    };
                }
                if state.lock.is_on() {
                    return match keys::fixed(key.modified_sym()) {
                        Some(action) => {
                            state.keys.kept.push(code.raw());
                            FilterResult::Intercept(Some(action))
                        }
                        None => FilterResult::Forward,
                    };
                }
                if woke {
                    state.keys.kept.push(code.raw());
                    return FilterResult::Intercept(None);
                }
                let raw = key
                    .raw_latin_sym_or_raw_current_sym()
                    .unwrap_or(key.modified_sym());
                let ModifiersState {
                    ctrl, alt, shift, ..
                } = *modifiers;
                state.keys.alone = super_key && !ctrl && !alt && !shift && !inhibited;
                if let Some(bigger) = state.zooms(modifiers, raw) {
                    state.keys.alone = false;
                    state.keys.kept.push(code.raw());
                    return FilterResult::Intercept(Some(Action::Zoom(bigger)));
                }
                let action = keys::action(
                    &state.keys.shortcuts,
                    modifiers,
                    code.raw(),
                    key.modified_sym(),
                    raw,
                );
                let fixed = matches!(action, Some(Action::Terminal(_) | Action::Press(_)));
                if state.keys.listening && !fixed && !raw.is_modifier_key() {
                    state.keys.kept.push(code.raw());
                    state.hear(keys::held(modifiers), &keys::name(code.raw(), raw));
                    return FilterResult::Intercept(None);
                }
                if let Some(switching) = choosing {
                    let again = match action {
                        Some(Action::Switch { back: true, .. }) => Some(Choose::Previous),
                        Some(Action::Switch { .. }) => Some(Choose::Next),
                        _ => None,
                    };
                    let chosen = keys::choose(shift, code.raw(), raw, switching)
                        .or(again.filter(|_| switching));
                    if chosen.is_some() && (switching || !(ctrl || alt || modifiers.logo)) {
                        state.keys.kept.push(code.raw());
                        return FilterResult::Intercept(chosen.map(Action::Choose));
                    }
                    if switching {
                        state.keys.kept.push(code.raw());
                        return FilterResult::Intercept(None);
                    }
                    // Any other key is for the window in use.
                    if !super_key && !shift {
                        state.keys.then = Some(Action::Choose(Choose::Cancel));
                    }
                }
                match action {
                    // Another session can always be reached.
                    Some(action) if !inhibited || matches!(action, Action::Terminal(_)) => {
                        state.keys.kept.push(code.raw());
                        FilterResult::Intercept(Some(action))
                    }
                    _ => FilterResult::Forward,
                }
            },
        );
        self.follow_layout();
        for action in [self.keys.then.take(), action.flatten()]
            .into_iter()
            .flatten()
        {
            // Who presses it with the screens off wants to see them.
            if !(woke && matches!(action, Action::Press(Press::Power))) {
                self.act(action);
            }
        }
    }

    fn act(&mut self, action: Action) {
        if self.lock.is_on() && !action.while_locked() {
            return;
        }
        let active = self.active();
        match (action, active) {
            (Action::Terminal(number), _) => {
                if let Some(backend) = &mut self.backend {
                    backend.change_terminal(number);
                }
            }
            (Action::Zoom(bigger), _) => self.zoom(bigger),
            (Action::Press(press), _) => self.link.tell(Told::Press(press)),
            (Action::Switch { same, back, held }, _) => self.start_switching(same, back, held),
            (Action::Choose(choose), _) => self.choose(choose),
            (Action::Command(command, place), active) => self.command(command, place, active),
        }
        self.look_under_pointer();
    }

    /// `place` is which one of the keys of the command it was.
    fn command(&mut self, command: Command, place: usize, active: Option<u32>) {
        let beside = match place {
            0 => self.desktop.checked_sub(1),
            _ => Some(self.desktop + 1),
        };
        match (command, active) {
            (Command::Menu, _) => {
                self.keys.menu = Some(Instant::now());
                let at = self.pointer.current_location().to_i32_floor::<i32>();
                self.link.tell(Told::Menu { x: at.x, y: at.y });
            }
            (Command::App | Command::Another, _) => self.link.tell(Told::App {
                place,
                another: command == Command::Another,
            }),
            (Command::Launcher, _) => self.link.tell(Told::Launcher),
            (Command::Monitor, _) => self.link.tell(Told::Monitor),
            (Command::Files, _) => self.link.tell(Told::Files),
            (Command::Clipboard, _) => self.link.tell(Told::Clipboard),
            (Command::Lock, _) => self.lock(),
            (Command::Layout, _) => self.use_layout(None),
            (Command::Capture, _) => self.freeze(Take::Screen),
            (Command::CaptureRegion, _) => self.freeze(Take::Region),
            (Command::CaptureWindow, _) => self.freeze(Take::Window),
            (Command::Desktop, _) => self.show_desktop(place),
            (Command::Beside, _) => {
                if let Some(desktop) = beside {
                    self.show_desktop(desktop);
                }
            }
            (Command::MoveToDesktop, Some(id)) => self.move_to_desktop(id, place),
            (Command::MoveBeside, Some(id)) => {
                if let Some(desktop) = beside {
                    self.move_to_desktop(id, desktop);
                }
            }
            (Command::Close, Some(id)) => {
                if let Some(managed) = self.managed(id) {
                    managed.close();
                }
            }
            (Command::Snap, Some(id)) => {
                let arrows = [Arrow::Left, Arrow::Right, Arrow::Up, Arrow::Down];
                if let Some(arrow) = arrows.get(place) {
                    self.snap(id, *arrow);
                }
            }
            (Command::Center, Some(id)) => self.center(id),
            (Command::FullScreen, Some(id)) => self.toggle(id, Place::FullScreen),
            // They need a window, or are another action.
            _ => {}
        }
    }

    /// Presses the keys that paste, once the user let go of theirs and a window has the keyboard.
    pub fn paste(&mut self) {
        let Some(Paste { terminal, until }) = self.keys.paste else {
            return;
        };
        if self.lock.is_on() || Instant::now() > until {
            self.keys.paste = None;
            return;
        }
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let window = matches!(keyboard.current_focus(), Some(KeyboardFocus::Window(_)));
        if !window || !keyboard.pressed_keys().is_empty() {
            return;
        }
        self.keys.paste = None;
        let letter = keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().ok()?;
            let layout = xkb.active_layout();
            let writes = |code: &u32| {
                let keys = xkb.raw_syms_for_key_in_layout((*code).into(), layout);
                keys.first() == Some(&Keysym::v)
            };
            (keys::FIRST..=keys::LAST).find(writes)
        });
        let mut codes = vec![keys::CONTROL];
        codes.extend(terminal.then_some(keys::SHIFT));
        // The layouts of other alphabets have no V, and the programs look at the key.
        codes.push(letter.unwrap_or(keys::V));
        let time = self.clock.now().as_millis();
        let down = codes.iter().map(|code| (*code, KeyState::Pressed));
        let up = codes.iter().rev().map(|code| (*code, KeyState::Released));
        for (code, state) in down.chain(up) {
            let serial = SERIAL_COUNTER.next_serial();
            keyboard.input::<(), _>(self, code.into(), state, serial, time, |_, _, _| {
                FilterResult::Forward
            });
        }
    }

    /// Some keys for a shortcut of the settings.
    fn hear(&mut self, held: Held, name: &str) {
        let cancelled = held == Held::default() && name == "Escape";
        let heard = (!cancelled).then(|| Keys::new(held, name));
        self.link.tell(Told::Heard(heard));
    }

    /// What the key under Escape writes, for the settings.
    pub fn tell_above_tab(&mut self) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let written = keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().ok()?;
            let layout = xkb.active_layout();
            let keys = xkb.raw_syms_for_key_in_layout(keys::UNDER_ESCAPE.into(), layout);
            keys.first()?.key_char()
        });
        if let Some(written) = written {
            self.link.tell(Told::AboveTab(written));
        }
    }

    /// A bar or a menu that wants the whole keyboard. Of several, the one of the screen with the pointer.
    pub fn exclusive_layer(&self) -> Option<KeyboardFocus> {
        let in_use = self.output_in_use();
        in_use
            .iter()
            .chain(self.space.outputs())
            .find_map(|output| {
                let map = layer_map_for_output(output);
                let wants = |layer: &&smithay::desktop::LayerSurface| {
                    self.is_seen(layer)
                        && matches!(layer.layer(), Layer::Top | Layer::Overlay)
                        && layer.cached_state().keyboard_interactivity
                            == KeyboardInteractivity::Exclusive
                };
                map.layers()
                    .rev()
                    .find(wants)
                    .cloned()
                    .map(KeyboardFocus::Layer)
            })
    }

    fn pointer_moved<B: InputBackend>(&mut self, event: &B::PointerMotionEvent) {
        let pointer = self.pointer.clone();
        let from = pointer.current_location();
        let under = self.surface_under(from);
        let relative = RelativeMotionEvent {
            delta: event.delta(),
            delta_unaccel: event.delta_unaccel(),
            utime: event.time(),
        };
        pointer.relative_motion(self, under.clone(), &relative);
        let to = self.inside(from + event.delta());
        // A game may keep the pointer.
        if let Some((surface, origin)) = &under {
            let mut stays = false;
            let moved = self.surface_under(to);
            with_pointer_constraint(surface, &pointer, |constraint| {
                let Some(constraint) = constraint.filter(|constraint| constraint.is_active())
                else {
                    return;
                };
                let within = |at: Point<f64, Logical>| {
                    let at = (at - *origin).to_i32_round();
                    constraint.region().is_none_or(|region| region.contains(at))
                };
                stays = within(from)
                    && match &*constraint {
                        PointerConstraint::Locked(_) => true,
                        PointerConstraint::Confined(_) => {
                            !within(to)
                                || moved.as_ref().map(|(surface, _)| surface) != Some(surface)
                        }
                    };
            });
            if stays {
                return pointer.frame(self);
            }
        }
        self.pointer_to(to, event.time_msec());
    }

    fn pointer_put<B: InputBackend>(&mut self, event: &B::PointerMotionAbsoluteEvent) {
        let screens = self
            .space
            .outputs()
            .filter_map(|output| self.space.output_geometry(output));
        let Some(all) = screens.reduce(|all, screen| all.merge(screen)) else {
            return;
        };
        let to = event.position_transformed(all.size) + all.loc.to_f64();
        self.pointer_to(self.inside(to), event.time_msec());
    }

    pub fn pointer_to(&mut self, location: Point<f64, Logical>, time: u32) {
        let pointer = self.pointer.clone();
        let under = self.surface_under(location);
        let event = MotionEvent {
            location,
            serial: SERIAL_COUNTER.next_serial(),
            time,
        };
        pointer.motion(self, under.clone(), &event);
        // The first one after a menu closes only ends its grab.
        if pointer.current_location() != location && !pointer.is_grabbed() {
            pointer.motion(self, under.clone(), &event);
        }
        pointer.frame(self);
        if let Some((surface, origin)) = under {
            with_pointer_constraint(&surface, &pointer, |constraint| {
                if let Some(constraint) = constraint.filter(|constraint| !constraint.is_active()) {
                    let at = (location - origin).to_i32_round();
                    if constraint.region().is_none_or(|region| region.contains(at)) {
                        constraint.activate();
                    }
                }
            });
        }
        self.show_edges(location);
    }

    /// The shape of the pointer over what Vesper draws.
    pub fn show_edges(&mut self, location: Point<f64, Logical>) {
        if self.pointer.is_grabbed() {
            return;
        }
        let part = self.part_under(location);
        for managed in &mut self.windows {
            managed.frame.hovered = match part {
                Some((id, Part::Button(button))) if id == managed.id => Some(button),
                _ => None,
            };
        }
        // Over a program it is the one that the program says.
        if self.pointer.current_focus().is_none() {
            self.cursor = CursorImageStatus::Named(match part {
                Some((_, Part::Edge(edges))) => edge_cursor(edges),
                _ => CursorIcon::Default,
            });
        }
    }

    /// The nearest point that is on a screen.
    pub fn inside(&self, at: Point<f64, Logical>) -> Point<f64, Logical> {
        let screens = self
            .space
            .outputs()
            .filter_map(|output| self.space.output_geometry(output));
        let near = screens.map(|screen| {
            let (first, last) = (screen.loc.to_f64(), (screen.loc + screen.size).to_f64());
            Point::from((
                at.x.clamp(first.x, (last.x - 1.0).max(first.x)),
                at.y.clamp(first.y, (last.y - 1.0).max(first.y)),
            ))
        });
        let far = |point: &Point<f64, Logical>| (point.x - at.x).hypot(point.y - at.y);
        near.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(at)
    }

    /// The surface that gets what the pointer does, and where it starts.
    pub fn surface_under(
        &self,
        at: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        let output = self.space.output_under(at).next()?;
        let origin = self.space.output_geometry(output)?.loc;
        let map = layer_map_for_output(output);
        let on_layer = |kind: Layer| {
            let seen = map
                .layers_on(kind)
                .rev()
                .filter(|layer| self.is_seen(layer));
            seen.into_iter().find_map(|layer| {
                let from = origin + map.layer_geometry(layer)?.loc;
                let (surface, offset) =
                    layer.surface_under(at - from.to_f64(), WindowSurfaceType::ALL)?;
                Some((surface, (from + offset).to_f64()))
            })
        };
        if let Some(found) = on_layer(Layer::Overlay) {
            return Some(found);
        }
        if self.lock.is_on() {
            return None;
        }
        if self.covered(output).is_none()
            && let Some(found) = on_layer(Layer::Top)
        {
            return Some(found);
        }
        for window in self.space.elements().rev() {
            let from = self.space.element_location(window)? - window.geometry().loc;
            let managed = self.by_window(window);
            // The shadow that a program draws does not take the gap between two windows. Its menus go out of it.
            let beside = managed
                .filter(|managed| managed.snapped())
                .is_some_and(|managed| {
                    let point = at.to_i32_floor::<i32>();
                    !self.outer_area(managed).contains(point.x, point.y)
                });
            let kind = if beside {
                WindowSurfaceType::POPUP | WindowSurfaceType::SUBSURFACE
            } else {
                WindowSurfaceType::ALL
            };
            if let Some((surface, offset)) = window.surface_under(at - from.to_f64(), kind) {
                return Some((surface, (from + offset).to_f64()));
            }
            // What Vesper draws around it covers what is behind.
            let own = managed.and_then(|managed| self.part_of(managed.id, at));
            if own.is_some() {
                return None;
            }
        }
        on_layer(Layer::Bottom).or_else(|| on_layer(Layer::Background))
    }

    fn part_under(&self, at: Point<f64, Logical>) -> Option<(u32, Part)> {
        if self.lock.is_on() || self.surface_under(at).is_some() {
            return None;
        }
        self.space.elements().rev().find_map(|window| {
            let id = self.by_window(window)?.id;
            Some((id, self.part_of(id, at)?))
        })
    }

    fn part_of(&self, id: u32, at: Point<f64, Logical>) -> Option<Part> {
        let managed = self.managed(id);
        let managed = managed.filter(|managed| managed.framed || managed.snapped())?;
        if managed.place == Place::FullScreen {
            return None;
        }
        let at = at.to_i32_floor::<i32>();
        let outer = self.outer_area(managed);
        if outer.contains(at.x, at.y) {
            if at.y >= outer.y + managed.title_bar() {
                return None;
            }
            let button = button_at(outer.width, at.x - outer.x, managed.resizable());
            return Some(button.map_or(Part::Title, Part::Button));
        }
        if !managed.resizable() {
            return None;
        }
        let edges = Edges::at(outer, BORDER, at.x, at.y)?;
        let moves = match managed.place {
            Place::Free => true,
            // Only what is between two windows.
            Place::Zone(zone) => zone.shares(edges) != (false, false),
            Place::FullScreen => false,
        };
        moves.then_some(Part::Edge(edges))
    }

    pub fn button(&mut self, button: u32, state: ButtonState, time: u32) {
        let pointer = self.pointer.clone();
        let serial = SERIAL_COUNTER.next_serial();
        self.keys.alone = false;
        self.pressed = match state {
            ButtonState::Pressed => self.pressed + 1,
            ButtonState::Released => self.pressed.saturating_sub(1),
        };
        if state == ButtonState::Pressed && !pointer.is_grabbed() {
            let location = pointer.current_location();
            let start = GrabStartData {
                focus: None,
                button,
                location,
            };
            if self.press(button, location, start) {
                return;
            }
        }
        let event = ButtonEvent {
            button,
            state,
            serial,
            time,
        };
        pointer.button(self, &event);
        pointer.frame(self);
    }

    /// Whether the desktop takes the press for itself.
    fn press(&mut self, button: u32, at: Point<f64, Logical>, start: GrabStartData<Self>) -> bool {
        let modifiers = self
            .seat
            .get_keyboard()
            .map(|keyboard| keyboard.modifier_state());
        let logo = modifiers.is_some_and(|modifiers| modifiers.logo);
        if self.choosing.is_some() {
            let layer = self
                .surface_under(at)
                .and_then(|(surface, _)| self.layer_of(&surface));
            if layer.is_some_and(|layer| layer.namespace() == NAMESPACE) {
                return false;
            }
            self.choose(Choose::Cancel);
        }
        if let Some((id, part)) = self.part_under(at) {
            self.activate(id);
            match (part, button) {
                (Part::Edge(edges), LEFT) => self.start_resize(id, edges, start),
                (Part::Title, LEFT) if self.is_double_click(id) => {
                    self.toggle(id, Place::Zone(vesper_core::layout::Zone::Full));
                }
                (Part::Title, LEFT) => self.start_move(id, start),
                (Part::Title, MIDDLE) => self.minimize(id),
                (Part::Button(button), LEFT) => self.press_button(id, button),
                _ => {}
            }
            return true;
        }
        let under = self.surface_under(at);
        let window = under
            .as_ref()
            .and_then(|(surface, _)| self.window_of(surface));
        if let Some(id) = window {
            self.activate(id);
            if logo && matches!(button, LEFT | RIGHT) {
                let at = at.to_i32_floor::<i32>();
                let outer = self.managed(id).map(|managed| self.outer_area(managed));
                match (button, outer) {
                    (RIGHT, Some(outer)) => {
                        self.start_resize(id, Edges::nearest(outer, at.x, at.y), start)
                    }
                    _ => self.start_move(id, start),
                }
                return true;
            }
        } else if let Some((surface, _)) = &under {
            // A bar that wants the keyboard gets it with a click.
            let layer = self.layer_of(surface);
            if let Some(layer) =
                layer.filter(smithay::desktop::LayerSurface::can_receive_keyboard_focus)
            {
                let asks = layer.cached_state().keyboard_interactivity;
                if asks == KeyboardInteractivity::OnDemand {
                    self.clicked_layer = Some(layer);
                    self.focus_active();
                } else {
                    self.focus_keyboard(Some(KeyboardFocus::Layer(layer)));
                }
            }
        }
        false
    }

    fn press_button(&mut self, id: u32, button: Button) {
        match button {
            Button::Minimize => self.minimize(id),
            Button::Maximize => self.toggle(id, Place::Zone(vesper_core::layout::Zone::Full)),
            Button::Close => {
                if let Some(managed) = self.managed(id) {
                    managed.close();
                }
            }
        }
    }

    fn is_double_click(&mut self, id: u32) -> bool {
        const FAST: std::time::Duration = std::time::Duration::from_millis(400);
        let Some(managed) = self.managed_mut(id) else {
            return false;
        };
        let last = managed.frame.clicked.replace(std::time::Instant::now());
        let double = last.is_some_and(|last| last.elapsed() < FAST);
        if double {
            managed.frame.clicked = None;
        }
        double
    }

    /// The window of a surface, which may be of a menu or a part of it.
    pub fn window_of(&self, surface: &WlSurface) -> Option<u32> {
        let root = root(surface);
        let found = self
            .windows
            .iter()
            .find(|managed| managed.window.wl_surface().as_deref() == Some(&root));
        found.map(|managed| managed.id)
    }

    pub fn layer_of(&self, surface: &WlSurface) -> Option<smithay::desktop::LayerSurface> {
        let root = root(surface);
        self.space.outputs().find_map(|output| {
            let map = layer_map_for_output(output);
            map.layer_for_surface(&root, WindowSurfaceType::TOPLEVEL)
                .cloned()
        })
    }

    fn wheel<B: InputBackend>(&mut self, event: &B::PointerAxisEvent) {
        let source = event.source();
        let mut frame = AxisFrame::new(event.time_msec()).source(source);
        for axis in [Axis::Horizontal, Axis::Vertical] {
            let notches = event.amount_v120(axis);
            let amount = event
                .amount(axis)
                .unwrap_or_else(|| notches.unwrap_or_default() * NOTCH / 120.0);
            if amount != 0.0 {
                frame = frame
                    .relative_direction(axis, event.relative_direction(axis))
                    .value(axis, amount);
                if let Some(notches) = notches {
                    frame = frame.v120(axis, notches as i32);
                }
            }
            if source == AxisSource::Finger && event.amount(axis) == Some(0.0) {
                frame = frame.stop(axis);
            }
        }
        let pointer = self.pointer.clone();
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    fn gesture<B: InputBackend>(&mut self, event: InputEvent<B>) {
        let pointer = self.pointer.clone();
        let serial = SERIAL_COUNTER.next_serial();
        match event {
            InputEvent::GestureSwipeBegin { event } => {
                let (time, fingers) = (event.time_msec(), event.fingers());
                if self.fingers_down(fingers) {
                    return;
                }
                pointer.gesture_swipe_begin(
                    self,
                    &GestureSwipeBeginEvent {
                        serial,
                        time,
                        fingers,
                    },
                );
            }
            InputEvent::GestureSwipeUpdate { event } => {
                let (time, delta) = (event.time_msec(), event.delta());
                let moved = self.stage.plain.take().unwrap_or(delta);
                match self.fingers_move(moved, time) {
                    Fate::Ours => return,
                    Fate::Late => pointer.gesture_swipe_begin(
                        self,
                        &GestureSwipeBeginEvent {
                            serial,
                            time,
                            fingers: 3,
                        },
                    ),
                    Fate::Program => {}
                }
                pointer.gesture_swipe_update(self, &GestureSwipeUpdateEvent { time, delta });
            }
            InputEvent::GestureSwipeEnd { event } => {
                let (time, cancelled) = (event.time_msec(), event.cancelled());
                if self.fingers_up(time, cancelled) == Fate::Ours {
                    return;
                }
                pointer.gesture_swipe_end(
                    self,
                    &GestureSwipeEndEvent {
                        serial,
                        time,
                        cancelled,
                    },
                );
            }
            InputEvent::GesturePinchBegin { event } => {
                let (time, fingers) = (event.time_msec(), event.fingers());
                pointer.gesture_pinch_begin(
                    self,
                    &GesturePinchBeginEvent {
                        serial,
                        time,
                        fingers,
                    },
                );
            }
            InputEvent::GesturePinchUpdate { event } => {
                let event = GesturePinchUpdateEvent {
                    time: event.time_msec(),
                    delta: event.delta(),
                    scale: event.scale(),
                    rotation: event.rotation(),
                };
                pointer.gesture_pinch_update(self, &event);
            }
            InputEvent::GesturePinchEnd { event } => {
                let (time, cancelled) = (event.time_msec(), event.cancelled());
                pointer.gesture_pinch_end(
                    self,
                    &GesturePinchEndEvent {
                        serial,
                        time,
                        cancelled,
                    },
                );
            }
            InputEvent::GestureHoldBegin { event } => {
                let (time, fingers) = (event.time_msec(), event.fingers());
                pointer.gesture_hold_begin(
                    self,
                    &GestureHoldBeginEvent {
                        serial,
                        time,
                        fingers,
                    },
                );
            }
            InputEvent::GestureHoldEnd { event } => {
                let (time, cancelled) = (event.time_msec(), event.cancelled());
                pointer.gesture_hold_end(
                    self,
                    &GestureHoldEndEvent {
                        serial,
                        time,
                        cancelled,
                    },
                );
            }
            _ => {}
        }
    }
}

/// The surface that a menu or a part of a window belongs to.
pub fn root(surface: &WlSurface) -> WlSurface {
    let mut root = surface.clone();
    while let Some(parent) = smithay::wayland::compositor::get_parent(&root) {
        root = parent;
    }
    root
}
