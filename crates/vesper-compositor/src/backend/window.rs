//! Vesper as a window of another desktop, to try it.

use std::time::Duration;

use smithay::backend::egl::EGLDevice;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::winit::{self, WinitEvent, WinitGraphicsBackend};
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind;
use smithay::reexports::winit::dpi::LogicalSize;
use smithay::reexports::winit::window::Window;
use smithay::utils::Transform;
use smithay::wayland::presentation::Refresh;

use super::{Backend, Drawn};
use vesper_core::layout::Area;
use vesper_core::screens;

use crate::Failure;
use crate::render::{BACKGROUND, BLACK};
use crate::state::{Vesper, frame};

const REFRESH: i32 = 60_000;
const SIZE: (f64, f64) = (1280.0, 800.0);

pub struct Inside {
    window: WinitGraphicsBackend<GlesRenderer>,
    damage: OutputDamageTracker,
}

pub fn start(state: &mut Vesper) -> Result<(), Failure> {
    let attributes = Window::default_attributes()
        .with_title("Vesper")
        .with_inner_size(LogicalSize::new(SIZE.0, SIZE.1));
    let (mut window, events) = winit::init_from_attributes::<GlesRenderer>(attributes)?;
    window.window().set_cursor_visible(false);
    let mode = Mode {
        size: window.window_size(),
        refresh: REFRESH,
    };
    let output = Output::new(
        "Window-1".to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Vesper".to_string(),
            model: "Window".to_string(),
        },
    );
    output.create_global::<Vesper>(&state.display);
    output.change_current_state(Some(mode), Some(Transform::Flipped180), None, None);
    output.set_preferred(mode);
    let device = EGLDevice::device_for_display(window.renderer().egl_context().display());
    let node = device
        .and_then(|device| device.try_get_render_node())
        .ok()
        .flatten();
    state.prepare(window.renderer(), node.map(|node| node.dev_id()))?;
    let damage = OutputDamageTracker::from_output(&output);
    state.backend = Some(Backend::Window(Box::new(Inside { window, damage })));
    let about = screens::Screen {
        plug: output.name(),
        key: output.name(),
        name: output.name(),
        own: false,
        pixels: (mode.size.w, mode.size.h),
        area: Area::new(0, 0, mode.size.w, mode.size.h),
        usual: 100,
        scale: 100,
        modes: Vec::new(),
        mode: screens::Mode::default(),
        turn: screens::Turn::None,
        shows: screens::Shows::Own,
        warms: false,
    };
    state.add_screen(output.clone(), about);
    state
        .handle
        .insert_source(events, move |event, (), state| match event {
            WinitEvent::Resized { size, .. } => {
                let mode = Mode {
                    size,
                    refresh: REFRESH,
                };
                output.change_current_state(Some(mode), None, None, None);
                output.set_preferred(mode);
                for place in 0..state.screens.len() {
                    state.screens[place].about.pixels = (size.w, size.h);
                    state.scale_screen(place);
                }
                state.arrange_screens();
            }
            WinitEvent::Input(event) => state.input(event),
            WinitEvent::Redraw => state.changed(),
            WinitEvent::CloseRequested => state.signal.stop(),
            WinitEvent::Focus(_) => {}
        })?;
    Ok(())
}

impl Inside {
    pub fn renderer(&mut self) -> &mut GlesRenderer {
        self.window.renderer()
    }

    pub fn draw(&mut self, state: &mut Vesper, output: &Output) -> Drawn {
        let age = self.window.buffer_age().unwrap_or(0);
        let drawn = {
            let (renderer, mut target) = match self.window.bind() {
                Ok(bound) => bound,
                Err(error) => {
                    log::warn!("nowhere to draw: {error}");
                    return Drawn::Untold;
                }
            };
            let (elements, background) = match state.rest.is_off() {
                true => (Vec::new(), BLACK),
                false => (state.elements(renderer, output, true), BACKGROUND),
            };
            let result =
                self.damage
                    .render_output(renderer, &mut target, age, &elements, background);
            result.map(|result| (result.damage.cloned(), result.states))
        };
        match drawn {
            Ok((damage, states)) => {
                if let Some(damage) = damage {
                    if let Err(error) = self.window.submit(Some(&damage)) {
                        log::warn!("a picture was lost: {error}");
                    }
                    let mut feedback = state.feedback(output, &states);
                    let refresh = Refresh::fixed(frame(output));
                    let now: Duration = state.clock.now().into();
                    feedback.presented::<_, smithay::utils::Monotonic>(
                        now,
                        refresh,
                        0,
                        Kind::Vsync,
                    );
                }
                state.tell_drawn(output);
            }
            Err(error) => log::warn!("a picture was not drawn: {error}"),
        }
        Drawn::Untold
    }
}
