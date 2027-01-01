//! Where the picture goes and where the keys come from.

pub mod screens;
pub mod window;

use smithay::backend::renderer::ImportDma as _;
use smithay::backend::renderer::ImportEgl as _;
use smithay::backend::renderer::ImportMemWl as _;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::desktop::layer_map_for_output;
use smithay::desktop::utils::{
    OutputPresentationFeedback, send_frames_surface_tree,
    surface_presentation_feedback_flags_from_states,
};
use smithay::input::keyboard::LedState;
use smithay::input::pointer::CursorImageStatus;
use smithay::output::Output;
use smithay::wayland::dmabuf::DmabufFeedbackBuilder;

use crate::Failure;
use crate::render::Painter;
use crate::state::Vesper;

/// What came of drawing a screen.
pub enum Drawn {
    /// The screen will tell when it shows it.
    Told,
    /// Nothing was another, or nobody will tell.
    Untold,
    /// There is no screen to draw on now.
    Off,
}

pub enum Backend {
    Window(Box<window::Inside>),
    Screens(Box<screens::Screens>),
}

impl Backend {
    pub fn renderer(&mut self) -> &mut GlesRenderer {
        match self {
            Backend::Window(window) => window.renderer(),
            Backend::Screens(screens) => screens.renderer(),
        }
    }

    pub fn draw(&mut self, state: &mut Vesper, output: &Output) -> Drawn {
        match self {
            Backend::Window(window) => window.draw(state, output),
            Backend::Screens(screens) => screens.draw(state, output),
        }
    }

    /// Until the next picture. A window has nothing to turn off, and draws nothing.
    pub fn turn_off(&mut self) {
        if let Backend::Screens(screens) = self {
            screens.turn_off();
        }
    }

    pub fn change_terminal(&mut self, number: i32) {
        if let Backend::Screens(screens) = self {
            screens.change_terminal(number);
        }
    }

    pub fn set_devices_up(&mut self, input: &vesper_core::input::Input) {
        if let Backend::Screens(screens) = self {
            screens.set_devices_up(input);
        }
    }

    /// A window has the light of its desktop.
    pub fn warm(&mut self, light: u16) {
        if let Backend::Screens(screens) = self {
            screens.warm(light);
        }
    }

    pub fn lights(&mut self, leds: LedState) {
        if let Backend::Screens(screens) = self {
            screens.lights(leds);
        }
    }
}

impl Vesper {
    /// What both ways of drawing need, before any program connects.
    fn prepare(&mut self, renderer: &mut GlesRenderer, card: Option<u64>) -> Result<(), Failure> {
        self.painter = Some(Painter::new(renderer)?);
        self.shm.update_formats(renderer.shm_formats());
        if let Err(error) = renderer.bind_wl_display(&self.display) {
            log::debug!("no pictures through EGL: {error}");
        }
        let formats = renderer.dmabuf_formats();
        let feedback = card.map(|card| DmabufFeedbackBuilder::new(card, formats.clone()).build());
        match feedback {
            Some(Ok(feedback)) => {
                self.dmabuf
                    .create_global_with_default_feedback::<Self>(&self.display, &feedback);
            }
            _ => {
                self.dmabuf.create_global::<Self>(&self.display, formats);
            }
        }
        Ok(())
    }

    /// Lets the programs of a screen draw again.
    fn tell_drawn(&self, output: &Output) {
        let time = self.start.elapsed();
        let zero = Some(std::time::Duration::ZERO);
        let own = |_: &_, _: &_| Some(output.clone());
        let windows = self.space.elements().filter(|_| !self.lock.is_on());
        for window in windows {
            // One on two screens follows only the first.
            if self.space.outputs_for_element(window).first() == Some(output) {
                window.send_frame(output, time, zero, own);
            }
        }
        let map = layer_map_for_output(output);
        for layer in map.layers().filter(|layer| self.is_seen(layer)) {
            layer.send_frame(output, time, zero, own);
        }
        if let CursorImageStatus::Surface(surface) = &self.cursor {
            send_frames_surface_tree(surface, output, time, zero, own);
        }
        if let Some(dragged) = &self.dragged {
            send_frames_surface_tree(&dragged.surface, output, time, zero, own);
        }
    }

    /// Who wants to know when its picture is seen.
    fn feedback(
        &self,
        output: &Output,
        states: &RenderElementStates,
    ) -> OutputPresentationFeedback {
        let mut feedback = OutputPresentationFeedback::new(output);
        let own = |_: &_, _: &_| Some(output.clone());
        let flags =
            |surface: &_, _: &_| surface_presentation_feedback_flags_from_states(surface, states);
        let windows = self.space.elements().filter(|_| !self.lock.is_on());
        for window in windows {
            if self.space.outputs_for_element(window).first() == Some(output) {
                window.take_presentation_feedback(&mut feedback, own, flags);
            }
        }
        let map = layer_map_for_output(output);
        for layer in map.layers().filter(|layer| self.is_seen(layer)) {
            layer.take_presentation_feedback(&mut feedback, own, flags);
        }
        feedback
    }
}
