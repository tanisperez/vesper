//! What the user chose of the screens, done: how big everything is on each one, how it is turned and where it is.

use smithay::desktop::layer_map_for_output;
use smithay::output::{Output, Scale};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Transform};
use smithay::wayland::compositor::SurfaceData;
use smithay::wayland::fractional_scale::with_fractional_scale;
use vesper_core::link::Event;
use vesper_core::night::DAY;
use vesper_core::screens::{self, Screen, Shows, Turn, Wanted, closest};

use crate::state::{Vesper, area};

pub struct Arrangement {
    pub wanted: Wanted,
    /// The screens that are plugged in and show nothing, because the user said so.
    pub off: Vec<Screen>,
    /// How warm the light is, in kelvins.
    pub warmth: u16,
    /// What the shell knows of the screens.
    told: Vec<Screen>,
    /// The programs have to be told their scale again.
    pub changed: bool,
}

impl Default for Arrangement {
    fn default() -> Self {
        Self {
            wanted: Wanted::default(),
            off: Vec::new(),
            warmth: DAY,
            told: Vec::new(),
            changed: false,
        }
    }
}

pub fn of(output: &Output) -> f64 {
    output.current_scale().fractional_scale()
}

impl Vesper {
    pub fn arrange_as(&mut self, wanted: Wanted) {
        if self.arrangement.wanted == wanted {
            return;
        }
        self.arrangement.wanted = wanted;
        let at = self.pointer.current_location();
        let under = self.output_at(at);
        // The pointer stays over the same point of the glass.
        let corner = |state: &Self, output: &Output| state.space.output_geometry(output);
        let from = under.as_ref().and_then(|output| {
            let corner = corner(self, output)?.loc.to_f64();
            let inside: Point<f64, Logical> = at - corner;
            Some((inside.x * of(output), inside.y * of(output)))
        });
        self.show_screens();
        for place in 0..self.screens.len() {
            self.scale_screen(place);
            self.turn_screen(place);
        }
        self.arrange_screens();
        self.fit_windows();
        if let (Some(output), Some((x, y))) = (&under, from)
            && let Some(screen) = corner(self, output)
        {
            let inside = Point::from((x / of(output), y / of(output)));
            let to = self.inside(screen.loc.to_f64() + inside);
            self.pointer.set_location(to);
        } else {
            let to = self.inside(at);
            self.pointer.set_location(to);
        }
        self.look_under_pointer();
    }

    pub fn warm(&mut self, light: u16) {
        self.arrangement.warmth = light;
        if let Some(backend) = &mut self.backend {
            backend.warm(light);
        }
    }

    /// A window of another desktop is never turned.
    fn turn_screen(&mut self, place: usize) {
        let screen = &mut self.screens[place];
        let turn = self.arrangement.wanted.of(&screen.about.key).turn;
        if screen.about.turn == turn || screen.about.modes.is_empty() {
            return;
        }
        screen.about.turn = turn;
        screen
            .output
            .change_current_state(None, Some(transform(turn)), None, None);
    }

    /// Puts the screens together, and each window in the same place of its screen.
    pub fn arrange_screens(&mut self) {
        let windows: Vec<(u32, Output, Point<i32, Logical>)> = self
            .windows
            .iter()
            .filter(|managed| !managed.loose && managed.ready)
            .filter_map(|managed| {
                let output = self.output_of(managed)?;
                let corner = self.space.output_geometry(&output)?.loc;
                Some((managed.id, output, managed.location - corner))
            })
            .collect();
        let own = self.screens.iter().enumerate();
        let own = own.filter(|(_, screen)| screen.about.shows == Shows::Own);
        let mut own: Vec<_> = own
            .map(|(number, screen)| {
                let wanted = self.arrangement.wanted.of(&screen.about.key).place;
                let size = self.size_of(&screen.output);
                (number, wanted, size)
            })
            .collect();
        // The ones that have a place go first. The others follow, in the order that they came.
        own.sort_by_key(|(number, place, _)| (place.is_none(), *place, *number));
        let sizes: Vec<_> = own.iter().map(|(_, place, size)| (*place, *size)).collect();
        let corners = screens::arrange(&sizes);
        for ((number, ..), corner) in own.into_iter().zip(corners) {
            let output = &self.screens[number].output;
            output.change_current_state(None, None, None, Some(corner.into()));
            self.space.map_output(output, corner);
            layer_map_for_output(output).arrange();
        }
        for (id, output, inside) in windows {
            if let Some(screen) = self.space.output_geometry(&output)
                && self
                    .managed(id)
                    .is_some_and(|managed| managed.location != screen.loc + inside)
            {
                self.move_window(id, screen.loc + inside);
            }
        }
        self.rearrange_windows();
        self.tell_screens(false);
        self.changed();
    }

    /// The size of a screen for the programs, also before it is among the others.
    fn size_of(&self, output: &Output) -> (i32, i32) {
        let Some(mode) = output.current_mode() else {
            return (0, 0);
        };
        let size = output.current_transform().transform_size(mode.size);
        let size = size.to_f64().to_logical(of(output)).to_i32_ceil::<i32>();
        (size.w, size.h)
    }

    /// The screen whose picture another one has.
    pub fn mirrored(&self, output: &Output) -> Option<Output> {
        let mut screens = self.screens.iter();
        let same =
            screens.any(|screen| screen.output == *output && screen.about.shows == Shows::Same);
        let own = || {
            self.screens
                .iter()
                .find(|screen| screen.about.shows == Shows::Own)
        };
        same.then(own)?.map(|screen| screen.output.clone())
    }

    /// Gives a screen its size. Says whether it was another.
    pub fn scale_screen(&mut self, place: usize) -> bool {
        let screen = &mut self.screens[place];
        let about = &mut screen.about;
        let chosen = self.arrangement.wanted.of(&about.key).scale;
        let scale = chosen.unwrap_or(about.usual);
        about.scale = closest(about.pixels, scale);
        let new = match about.scale {
            whole if whole % 100 == 0 => Scale::Integer(i32::from(whole / 100)),
            other => Scale::Fractional(f64::from(other) / 100.0),
        };
        if of(&screen.output) == new.fractional_scale() {
            return false;
        }
        log::info!("{}: {} %", about.plug, about.scale);
        screen
            .output
            .change_current_state(None, None, Some(new), None);
        self.arrangement.changed = true;
        true
    }

    /// Tells the shell which screens there are, when they are others or `again`.
    pub fn tell_screens(&mut self, again: bool) {
        let mut screens = Vec::new();
        for screen in &self.screens {
            let mut about = screen.about.clone();
            about.area = area(
                self.space
                    .output_geometry(&screen.output)
                    .unwrap_or_default(),
            );
            screens.push(about);
        }
        screens.extend(self.arrangement.off.iter().cloned());
        if again || self.arrangement.told != screens {
            self.link.tell(Event::Screens(screens.clone()));
            self.arrangement.told = screens;
        }
    }

    /// Tells each program the scale of its screen, when one changed or a window may have gone to another.
    pub fn tell_scales(&mut self) {
        let mut all = self.screens.iter().map(|screen| of(&screen.output));
        let first = all.next();
        let same = all.all(|scale| Some(scale) == first);
        if same && !self.arrangement.changed {
            return;
        }
        self.arrangement.changed = false;
        for managed in &self.windows {
            if let Some(output) = self.output_of(managed) {
                managed.window.with_surfaces(teller(&output));
            }
        }
        for screen in &self.screens {
            for layer in layer_map_for_output(&screen.output).layers() {
                layer.with_surfaces(teller(&screen.output));
            }
        }
    }
}

/// How the picture goes on a screen that is turned.
fn transform(turn: Turn) -> Transform {
    match turn {
        Turn::None => Transform::Normal,
        Turn::Right => Transform::_90,
        Turn::Over => Transform::_180,
        Turn::Left => Transform::_270,
    }
}

/// It only tells a program what it does not know.
fn teller(output: &Output) -> impl FnMut(&WlSurface, &SurfaceData) + use<> {
    let scale = of(output);
    move |_, states| {
        with_fractional_scale(states, |told| told.set_preferred_scale(scale));
    }
}
