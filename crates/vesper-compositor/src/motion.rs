//! What moves on the screens: the windows that open, close or change of place, and the desktops. Everything else of
//! Vesper already is where it ends, so nothing waits for it. See [`vesper_core::motion`].

use std::time::{Duration, Instant};

use smithay::backend::renderer::Renderer as _;
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::utils::RescaleRenderElement;
use smithay::backend::renderer::element::{Id, Kind};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::desktop::{Window, layer_map_for_output};
use smithay::output::Output;
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale, Transform};
use vesper_core::link::{BAR, Icon};
use vesper_core::motion::{Glide, Look, Motion, Motions, Strip, Swipe, ease};

use crate::render::{Element, View};
use crate::state::Vesper;
use crate::windows::Managed;

/// How a window was at a moment, with its shadow.
pub struct Picture {
    pub texture: GlesTexture,
    /// What it has, from the corner of the window.
    pub area: Rectangle<i32, Logical>,
    /// The size of the window.
    pub size: (i32, i32),
}

impl Picture {
    /// The window at the place of a look, with its shadow around.
    pub fn element(&self, renderer: &GlesRenderer, look: Look, alpha: f64, view: View) -> Element {
        let scale = Scale::from((
            look.width / f64::from(self.size.0.max(1)),
            look.height / f64::from(self.size.1.max(1)),
        ));
        let corner = Point::<f64, Logical>::from((
            look.x + f64::from(self.area.loc.x) * scale.x,
            look.y + f64::from(self.area.loc.y) * scale.y,
        ));
        let at = (corner - view.origin.to_f64()).to_physical(view.scale);
        let at: Point<i32, Physical> = at.to_i32_round();
        let whole = TextureRenderElement::from_static_texture(
            Id::new(),
            renderer.context_id(),
            at.to_f64(),
            self.texture.clone(),
            1,
            Transform::Normal,
            Some(alpha as f32),
            None,
            Some(self.area.size),
            None,
            Kind::Unspecified,
        );
        RescaleRenderElement::from_element(whole, at, scale).into()
    }
}

/// How much of a time is done.
#[derive(Debug, Clone, Copy)]
struct Clock {
    start: Instant,
    time: Duration,
}

impl Clock {
    fn new(time: Duration) -> Self {
        let start = Instant::now();
        Self { start, time }
    }

    fn part(&self, now: Instant) -> f64 {
        let since = now.saturating_duration_since(self.start);
        ease(since.as_secs_f64() / self.time.as_secs_f64())
    }

    fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.time
    }
}

/// A window on its way to where it is.
pub struct Moving {
    clock: Clock,
    from: Look,
    /// Its size when it started, and the one that its program was told, which takes some time to draw it.
    told: Option<((i32, i32), (i32, i32))>,
    /// It goes away while the new one is already under it.
    before: Option<Picture>,
    /// Where it is drawn before it goes to the screen.
    canvas: Option<GlesTexture>,
}

/// A window that is not there anymore.
struct Ghost {
    id: u32,
    clock: Clock,
    from: Look,
    to: Look,
    picture: Picture,
    /// How many windows were over it.
    under: usize,
}

impl Ghost {
    fn look(&self, now: Instant) -> Look {
        self.from.toward(self.to, self.clock.part(now))
    }
}

struct Slide {
    strip: Strip,
    /// The fingers have it while there is none.
    glide: Option<Run>,
}

/// On its way to the desktop in use, since a moment and for a time.
#[derive(Clone, Copy)]
struct Run {
    start: Instant,
    time: Duration,
    glide: Glide,
}

impl Run {
    fn since(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.start).as_secs_f64()
    }
}

/// The fingers over the touchpad, which may be for the desktops.
struct Fingers {
    swipe: Swipe,
    /// How far the screen was from where they alone would have it, when they took it.
    base: f64,
    ours: bool,
}

/// What to do with a movement of the fingers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    /// It is for the program under the pointer.
    Program,
    /// It is for the program, which does not know that it started.
    Late,
    Ours,
}

#[derive(Default)]
pub struct Stage {
    pub motions: Motions,
    /// Whether three fingers change of desktop.
    pub gesture: bool,
    /// The last movement of the fingers without the acceleration of the pointer, which Smithay does not give. With
    /// it the desktops would not go as far as the fingers.
    pub plain: Option<Point<f64, Logical>>,
    ghosts: Vec<Ghost>,
    slide: Option<Slide>,
    fingers: Option<Fingers>,
    /// The ones of the bar of each screen, by its corner.
    icons: Vec<((i32, i32), Vec<Icon>)>,
}

/// A window before it changes of place.
pub struct Before {
    look: Look,
    size: (i32, i32),
    picture: Option<Picture>,
}

/// What is drawn, from the front.
pub enum Shown {
    Window(Window),
    Ghost(Box<Element>),
}

impl Vesper {
    /// Where a window goes, even if its program did not draw that size yet.
    fn end_of(&self, managed: &Managed) -> Look {
        let mut area = self.outer_area(managed);
        let told = managed.moving.as_ref().and_then(|moving| moving.told);
        if let Some((was, told)) = told
            && was == (area.width, area.height)
        {
            (area.width, area.height) = told;
        }
        Look::still(area)
    }

    fn look(&self, managed: &Managed, now: Instant) -> Look {
        let end = self.end_of(managed);
        match &managed.moving {
            Some(moving) => moving.from.toward(end, moving.clock.part(now)),
            None => end,
        }
    }

    /// The time of a motion for a window that is on the screen.
    fn time_for(&self, id: u32, motion: Motion) -> Option<Duration> {
        let managed = self.managed(id)?;
        let seen = self.space.element_location(&managed.window).is_some();
        let time = self.stage.motions.time(motion)?;
        (seen && !managed.loose && !self.lock.is_on()).then_some(time)
    }

    fn take_picture(&mut self, id: u32) -> Option<Picture> {
        let managed = self.managed(id)?;
        let window = managed.window.clone();
        let output = self.output_of(managed)?;
        let scale = output.current_scale().fractional_scale();
        let mut backend = self.backend.take()?;
        let drawn = self.draw_whole(backend.renderer(), &window, scale, None);
        self.backend = Some(backend);
        drawn
            .inspect_err(|error| log::debug!("a window goes without moving: {error}"))
            .ok()
    }

    /// A window that is just there comes from nothing, or from its icon.
    pub fn comes(&mut self, id: u32, motion: Motion) {
        let now = Instant::now();
        let ghost = self.stage.ghosts.iter().position(|ghost| ghost.id == id);
        let ghost = ghost.map(|place| self.stage.ghosts.remove(place));
        let Some(time) = self.time_for(id, motion) else {
            return;
        };
        let Some(managed) = self.managed(id) else {
            return;
        };
        let still = Look::still(self.outer_area(managed));
        let from = match (ghost, motion) {
            (Some(ghost), _) => ghost.look(now),
            (None, Motion::Minimize) => still.in_icon(self.icon_of(managed)),
            _ => still.gone(),
        };
        self.start(id, time, from, None, None);
    }

    /// A window that is still there, just before it is not.
    pub fn goes(&mut self, id: u32, motion: Motion) {
        let Some(time) = self.time_for(id, motion) else {
            return;
        };
        let Some(picture) = self.take_picture(id) else {
            return;
        };
        let Some(managed) = self.managed_mut(id) else {
            return;
        };
        let moving = managed.moving.take();
        let window = managed.window.clone();
        let Some(managed) = self.managed(id) else {
            return;
        };
        let still = Look::still(self.outer_area(managed));
        let clock = Clock::new(time);
        let from = moving.map_or(still, |moving| {
            moving.from.toward(still, moving.clock.part(clock.start))
        });
        let to = match motion {
            Motion::Minimize => still.in_icon(self.icon_of(managed)),
            _ => still.gone(),
        };
        let over = self.space.elements().rev();
        let under = over.take_while(|other| **other != window).count();
        self.stage.ghosts.push(Ghost {
            id,
            clock,
            from,
            to,
            picture,
            under,
        });
    }

    /// How a window is, before it changes of place.
    pub fn before(&mut self, id: u32) -> Option<Before> {
        self.time_for(id, Motion::Place)?;
        let picture = self.take_picture(id);
        let managed = self.managed(id)?;
        let outer = self.outer_area(managed);
        Some(Before {
            look: self.look(managed, Instant::now()),
            size: (outer.width, outer.height),
            picture,
        })
    }

    /// It is in another place since then, and its program knows the size that it has to draw.
    pub fn moved_from(&mut self, id: u32, before: Option<Before>, told: Option<(i32, i32)>) {
        let Some((before, time)) = before.zip(self.time_for(id, Motion::Place)) else {
            return;
        };
        let told = told.map(|told| (before.size, told));
        self.start(id, time, before.look, told, before.picture);
        if let Some(managed) = self.managed(id)
            && self.end_of(managed) == before.look
            && let Some(managed) = self.managed_mut(id)
        {
            managed.moving = None;
        }
    }

    fn start(
        &mut self,
        id: u32,
        time: Duration,
        from: Look,
        told: Option<((i32, i32), (i32, i32))>,
        before: Option<Picture>,
    ) {
        if let Some(managed) = self.managed_mut(id) {
            managed.moving = Some(Moving {
                clock: Clock::new(time),
                from,
                told,
                before,
                canvas: None,
            });
        }
        self.changed();
    }

    /// The middle of the icon of a window in the bar of its screen.
    fn icon_of(&self, managed: &Managed) -> (f64, f64) {
        let output = self.output_of(managed);
        let screen = output.as_ref().and_then(|output| {
            let area = self.space.output_geometry(output)?;
            Some((output, area))
        });
        let Some((output, screen)) = screen else {
            return (0.0, 0.0);
        };
        let map = layer_map_for_output(output);
        let bar = map.layers().find(|layer| layer.namespace() == BAR);
        let bar = bar.and_then(|bar| map.layer_geometry(bar));
        let corner = (screen.loc.x, screen.loc.y);
        let icons = self.stage.icons.iter().find(|(at, _)| *at == corner);
        let app_id = managed.app_id();
        let icon = icons.and_then(|(_, icons)| {
            let own = |icon: &&Icon| icon.app_ids.contains(&app_id);
            icons.iter().find(own)
        });
        let (x, y) = match (bar, icon) {
            (Some(bar), Some(icon)) => (bar.loc.x + icon.middle.0, bar.loc.y + icon.middle.1),
            (Some(bar), None) => (bar.loc.x + bar.size.w / 2, bar.loc.y + bar.size.h / 2),
            (None, _) => (screen.size.w / 2, screen.size.h),
        };
        (f64::from(corner.0 + x), f64::from(corner.1 + y))
    }

    pub fn set_icons(&mut self, screen: (i32, i32), icons: Vec<Icon>) {
        self.stage.icons.retain(|(at, _)| *at != screen);
        self.stage.icons.push((screen, icons));
    }

    /// Where the screen is over the desktops.
    fn slide_at(&self, now: Instant) -> f64 {
        match &self.stage.slide {
            Some(Slide {
                glide: Some(run), ..
            }) => run.glide.at(run.since(now)),
            Some(Slide { strip, .. }) => strip.from,
            None => self.desktop as f64,
        }
    }

    /// The desktop in use is another one, and its windows come from a side.
    pub fn slide_from(&mut self, was: usize) {
        self.stage.ghosts.clear();
        let now = Instant::now();
        // What is asked for with the keys while the fingers are down goes first.
        self.stage.fingers = None;
        let (at, speed) = match &self.stage.slide {
            Some(Slide {
                glide: Some(run), ..
            }) => {
                let since = run.since(now);
                (run.glide.at(since), run.glide.speed_at(since))
            }
            Some(Slide { strip, .. }) => (strip.from, 0.0),
            None => (was as f64, 0.0),
        };
        self.slide_to(Strip::change(at, was, self.desktop), speed);
    }

    /// From a place, at the speed that it has there.
    fn slide_to(&mut self, strip: Strip, speed: f64) {
        let time = self.stage.motions.time(Motion::Desktop);
        self.stage.slide = time.filter(|_| !self.lock.is_on()).map(|time| {
            let glide = Glide::new(strip.from, self.desktop as f64, speed, time);
            let start = Instant::now();
            Slide {
                strip,
                glide: Some(Run { start, time, glide }),
            }
        });
        self.changed();
    }

    /// The desktops are others.
    pub fn stop_sliding(&mut self) {
        self.stage.slide = None;
        self.stage.fingers = None;
    }

    /// Whether the fingers may be for the desktops. Nobody else knows about them then.
    pub fn fingers_down(&mut self, fingers: u32) -> bool {
        self.stage.fingers = None;
        let ours = fingers == 3
            && self.stage.gesture
            && self.desktops.len() > 1
            && !self.lock.is_on()
            && !self.pointer.is_grabbed();
        if ours {
            self.stage.fingers = Some(Fingers {
                swipe: Swipe::default(),
                base: 0.0,
                ours: false,
            });
        }
        ours
    }

    pub fn fingers_move(&mut self, moved: Point<f64, Logical>, time: u32) -> Fate {
        let seen = self.slide_at(Instant::now());
        let (desktop, count) = (self.desktop, self.desktops.len());
        let Some(fingers) = &mut self.stage.fingers else {
            return Fate::Program;
        };
        fingers.swipe.moves((moved.x, moved.y), time);
        if !fingers.ours {
            match fingers.swipe.sideways() {
                // They take it from where it is, which may be on its way.
                Some(true) => {
                    fingers.ours = true;
                    fingers.base = seen - fingers.swipe.at(desktop, count);
                }
                Some(false) => {
                    self.stage.fingers = None;
                    return Fate::Late;
                }
                None => return Fate::Ours,
            }
        }
        let at = fingers.swipe.at(desktop, count) + fingers.base;
        if self.stage.motions.time(Motion::Desktop).is_some() {
            let strip = Strip {
                from: at,
                instead: None,
            };
            self.stage.slide = Some(Slide { strip, glide: None });
        }
        Fate::Ours
    }

    pub fn fingers_up(&mut self, time: u32, cancelled: bool) -> Fate {
        let Some(fingers) = self.stage.fingers.take() else {
            return Fate::Program;
        };
        if !fingers.ours {
            return Fate::Ours;
        }
        let (desktop, count) = (self.desktop, self.desktops.len());
        let end = fingers.swipe.end(desktop, count, time);
        let strip = self.stage.slide.as_ref().map(|slide| slide.strip);
        if !cancelled && end != desktop {
            self.show_desktop(end);
        }
        if let Some(strip) = strip {
            self.slide_to(strip, fingers.swipe.leaves(desktop, count, time));
        }
        Fate::Ours
    }

    /// Whether there is something to draw in the next picture even if nothing else changes.
    pub fn is_moving(&self) -> bool {
        let sliding = self.stage.slide.as_ref();
        !self.stage.ghosts.is_empty()
            || sliding.is_some_and(|slide| slide.glide.is_some())
            || self.windows.iter().any(|managed| managed.moving.is_some())
    }

    /// Forgets what already arrived.
    pub fn end_motions(&mut self) {
        if !self.is_moving() {
            return;
        }
        let now = Instant::now();
        self.stage.ghosts.retain(|ghost| !ghost.clock.is_over(now));
        for managed in &mut self.windows {
            managed.moving.take_if(|moving| moving.clock.is_over(now));
        }
        let slide = &mut self.stage.slide;
        let over = |run: Run| now.saturating_duration_since(run.start) >= run.time;
        slide.take_if(|slide| slide.glide.is_some_and(over));
        self.changed();
    }

    /// The windows on a screen from the front, and how far to the right the ones of each desktop are.
    pub fn windows_seen(
        &self,
        renderer: &GlesRenderer,
        output: &Output,
        view: View,
    ) -> Vec<(Shown, i32)> {
        let now = Instant::now();
        let own: Vec<Window> = self.space.elements().rev().cloned().collect();
        if self.stage.slide.is_some() {
            let at = self.slide_at(now);
            log::trace!("the desktops are at {at:.4}");
            let width = self
                .space
                .output_geometry(output)
                .unwrap_or_default()
                .size
                .w;
            let strip = self.stage.slide.as_ref().map(|slide| slide.strip);
            let seen = strip.map(|strip| strip.seen(at, self.desktops.len()));
            let mut shown = Vec::new();
            for (desktop, far) in seen.unwrap_or_default() {
                let far = (far * f64::from(width)).round() as i32;
                let windows: Vec<Window> = match desktop == self.desktop {
                    true => own.clone(),
                    false => self.windows_of(desktop),
                };
                let windows = windows.into_iter().filter(|window| {
                    let managed = self.by_window(window);
                    managed.is_some_and(|managed| self.output_of(managed).as_ref() == Some(output))
                });
                shown.extend(windows.map(|window| (Shown::Window(window), far)));
            }
            return shown;
        }
        let own = own.into_iter().map(|window| (Shown::Window(window), 0));
        let mut shown: Vec<_> = own.collect();
        // Each one goes before the windows that were under it, and the first ones move the places of the others.
        let mut ghosts: Vec<&Ghost> = self.stage.ghosts.iter().collect();
        ghosts.sort_by_key(|ghost| std::cmp::Reverse(ghost.under));
        for ghost in ghosts {
            let look = ghost.look(now);
            let element = ghost.picture.element(renderer, look, look.alpha, view);
            let place = ghost.under.min(shown.len());
            shown.insert(place, (Shown::Ghost(Box::new(element)), 0));
        }
        shown
    }

    /// The ones that are not minimized in a desktop that is not in use, from the front.
    fn windows_of(&self, desktop: usize) -> Vec<Window> {
        let windows = self.recent.iter().filter_map(|id| self.managed(*id));
        windows
            .filter(|managed| managed.ready && !managed.minimized && managed.desktop == desktop)
            .map(|managed| managed.window.clone())
            .collect()
    }

    /// A window on its way. Gives false when it is where it goes.
    pub fn moving_elements(
        &mut self,
        renderer: &mut GlesRenderer,
        window: &Window,
        view: View,
        elements: &mut Vec<Element>,
    ) -> bool {
        let now = Instant::now();
        let Some(managed) = self.by_window(window) else {
            return false;
        };
        let (id, look) = (managed.id, self.look(managed, now));
        let Some(moving) = self
            .managed_mut(id)
            .and_then(|managed| managed.moving.as_mut())
        else {
            return false;
        };
        let canvas = moving.canvas.take();
        let picture = match self.draw_whole(renderer, window, view.scale.x, canvas) {
            Ok(picture) => picture,
            Err(error) => {
                log::debug!("a window does not move: {error}");
                return false;
            }
        };
        let moving = self
            .managed_mut(id)
            .and_then(|managed| managed.moving.as_mut());
        if let Some(moving) = moving {
            if let Some(before) = &moving.before {
                let alpha = 1.0 - moving.clock.part(now);
                elements.push(before.element(renderer, look, alpha, view));
            }
            elements.push(picture.element(renderer, look, look.alpha, view));
            moving.canvas = Some(picture.texture);
        }
        true
    }
}
