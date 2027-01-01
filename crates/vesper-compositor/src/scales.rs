//! How big everything is on each screen: the size that the user chose, or the usual one of that screen.

use smithay::desktop::layer_map_for_output;
use smithay::output::{Output, Scale};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point};
use smithay::wayland::compositor::SurfaceData;
use smithay::wayland::fractional_scale::with_fractional_scale;
use vesper_core::link::Event;
use vesper_core::screens::{Screen, closest};

use crate::state::{Vesper, area};

#[derive(Default)]
pub struct Scales {
    /// The ones that the user chose, by the key of their screen.
    chosen: Vec<(String, u16)>,
    /// What the shell knows of the screens.
    told: Vec<Screen>,
    /// The programs have to be told again.
    pub changed: bool,
}

pub fn of(output: &Output) -> f64 {
    output.current_scale().fractional_scale()
}

impl Vesper {
    pub fn set_scales(&mut self, chosen: Vec<(String, u16)>) {
        if self.scales.chosen == chosen {
            return;
        }
        self.scales.chosen = chosen;
        let at = self.pointer.current_location();
        let under = self.output_at(at);
        // The pointer stays over the same point of the glass.
        let corner = |state: &Self, output: &Output| state.space.output_geometry(output);
        let from = under.as_ref().and_then(|output| {
            let corner = corner(self, output)?.loc.to_f64();
            let inside: Point<f64, Logical> = at - corner;
            Some((inside.x * of(output), inside.y * of(output)))
        });
        let mut changed = false;
        for place in 0..self.screens.len() {
            changed |= self.scale_screen(place);
        }
        if !changed {
            return;
        }
        self.arrange_screens();
        self.fit_windows();
        if let (Some(output), Some((x, y))) = (&under, from)
            && let Some(screen) = corner(self, output)
        {
            let inside = Point::from((x / of(output), y / of(output)));
            self.pointer.set_location(screen.loc.to_f64() + inside);
            self.look_under_pointer();
        }
    }

    /// Gives a screen its size. Says whether it was another.
    pub fn scale_screen(&mut self, place: usize) -> bool {
        let screen = &mut self.screens[place];
        let about = &mut screen.about;
        let chosen = self.scales.chosen.iter();
        let mut chosen = chosen
            .filter(|(key, _)| *key == about.key)
            .map(|(_, scale)| *scale);
        let scale = chosen.next().unwrap_or(about.usual);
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
        self.scales.changed = true;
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
        if again || self.scales.told != screens {
            self.link.tell(Event::Screens(screens.clone()));
            self.scales.told = screens;
        }
    }

    /// Tells each program the scale of its screen, when one changed or a window may have gone to another.
    pub fn tell_scales(&mut self) {
        let mut all = self.screens.iter().map(|screen| of(&screen.output));
        let first = all.next();
        let same = all.all(|scale| Some(scale) == first);
        if same && !self.scales.changed {
            return;
        }
        self.scales.changed = false;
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

/// It only tells a program what it does not know.
fn teller(output: &Output) -> impl FnMut(&WlSurface, &SurfaceData) + use<> {
    let scale = of(output);
    move |_, states| {
        with_fractional_scale(states, |told| told.set_preferred_scale(scale));
    }
}
