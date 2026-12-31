//! The panel of the sound: the volume, the outputs, the applications and the microphone.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_app::program_icons::{Program, ProgramIcons};
use telaio_ui::components::{SliderEvent, SliderState};
use vesper_core::bar::Position;
use vesper_core::sound::{Kind, Loudness, MAX, Volume};
use vesper_system::sound::{Request, Target};

use super::{Sound, panel};
use crate::theme::metrics;

/// What a slider moves. An application keeps its slider while its sounds come and go.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Output,
    Input,
    Application(String),
}

struct Fader {
    slider: Entity<SliderState>,
    target: Target,
    volume: Volume,
    /// While the user moves it, what the server answers is already old.
    moving: bool,
    _events: Subscription,
}

pub struct SoundPanel {
    position: Position,
    sound: Entity<Sound>,
    icons: Arc<ProgramIcons>,
    faders: HashMap<Key, Fader>,
    /// By program, once they are looked for.
    pictures: HashMap<String, Option<Arc<RenderImage>>>,
    focus: FocusHandle,
}

impl SoundPanel {
    pub fn new(
        position: Position,
        sound: Entity<Sound>,
        icons: Arc<ProgramIcons>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.observe_in(&sound, window, |this, _, window, cx| {
            this.follow(window, cx);
            cx.notify();
        })
        .detach();
        let mut this = Self {
            position,
            sound,
            icons,
            faders: HashMap::new(),
            pictures: HashMap::new(),
            focus,
        };
        this.follow(window, cx);
        this
    }

    /// Puts the sliders where the volumes are.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sound = &self.sound.read(cx).state;
        let mut volumes: Vec<(Key, Target, Volume)> = Vec::new();
        if let Some(output) = &sound.output {
            let target = Target::Output(output.id.clone());
            volumes.push((Key::Output, target, output.volume));
        }
        if let Some(input) = &sound.input {
            volumes.push((Key::Input, Target::Input(input.id.clone()), input.volume));
        }
        let mut programs = Vec::new();
        for application in &sound.applications {
            let target = Target::Application(application.streams.clone());
            let key = Key::Application(application.name.clone());
            volumes.push((key, target, application.volume));
            programs.extend(application.program.clone());
        }
        self.faders
            .retain(|key, _| volumes.iter().any(|(known, ..)| known == key));
        for (key, target, volume) in volumes {
            let value = f32::from(volume.percent.min(MAX));
            match self.faders.get_mut(&key) {
                Some(fader) => {
                    fader.target = target;
                    fader.volume = volume;
                    if !fader.moving {
                        fader
                            .slider
                            .update(cx, |slider, cx| slider.set_value(value, window, cx));
                    }
                }
                None => {
                    let fader = Self::fader(key.clone(), target, volume, cx);
                    self.faders.insert(key, fader);
                }
            }
        }
        self.look_for(programs, cx);
    }

    fn fader(key: Key, target: Target, volume: Volume, cx: &mut Context<Self>) -> Fader {
        let slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(f32::from(MAX))
                .step(1.0)
                .default_value(f32::from(volume.percent.min(MAX)))
        });
        let events = cx.subscribe(&slider, move |this, _, event, cx| {
            let Some(fader) = this.faders.get_mut(&key) else {
                return;
            };
            match event {
                SliderEvent::Change(value) => {
                    fader.moving = true;
                    let percent = value.end().round() as u8;
                    let sound = this.sound.read(cx);
                    sound.ask(Request::Volume(fader.target.clone(), percent));
                    if fader.volume.muted {
                        fader.volume.muted = false;
                        sound.ask(Request::Mute(fader.target.clone(), false));
                    }
                }
                SliderEvent::Release(_) => fader.moving = false,
            }
            cx.notify();
        });
        Fader {
            slider,
            target,
            volume,
            moving: false,
            _events: events,
        }
    }

    /// Finds the icons of the new programs, which reads files.
    fn look_for(&mut self, programs: Vec<String>, cx: &mut Context<Self>) {
        for name in programs {
            if self.pictures.contains_key(&name) {
                continue;
            }
            self.pictures.insert(name.clone(), None);
            let icons = self.icons.clone();
            let found = cx.background_executor().spawn(async move {
                let program = Program {
                    name: name.clone(),
                    path: None,
                    command: None,
                };
                (icons.find(&program), name)
            });
            cx.spawn(async move |this, cx| {
                let (picture, name) = found.await;
                let _ = this.update(cx, |this, cx| {
                    this.pictures.insert(name, picture);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// A slider with its picture, which silences it.
    fn volume(
        &self,
        key: &Key,
        label: SharedString,
        picture: AnyElement,
        cx: &App,
    ) -> Option<impl IntoElement + use<>> {
        let fader = self.faders.get(key)?;
        let (sound, target) = (self.sound.clone(), fader.target.clone());
        let mute = !fader.volume.muted;
        let name = match mute {
            true => t!("sound.mute", name = label),
            false => t!("sound.unmute", name = label),
        };
        let id = ElementId::Name(format!("mute-{key:?}").into());
        let button = div()
            .id(id)
            .role(Role::Button)
            .aria_label(name.into_owned())
            .flex_none()
            .cursor_pointer()
            .when(fader.volume.muted, |button| {
                button.opacity(metrics::MUTED_OPACITY)
            })
            .child(picture)
            .on_click(move |_, _, cx| {
                sound.read(cx).ask(Request::Mute(target.clone(), mute));
            });
        Some(panel::slider(button, label, &fader.slider, cx))
    }

    fn picture(&self, program: Option<&String>) -> AnyElement {
        let picture = program.and_then(|name| self.pictures.get(name)?.clone());
        match picture {
            Some(picture) => img(picture)
                .size(px(metrics::PANEL_PICTURE))
                .into_any_element(),
            None => icon(IconName::AppWindow),
        }
    }
}

fn icon(icon: IconName) -> AnyElement {
    Icon::new(icon)
        .with_size(px(metrics::PANEL_ICON))
        .into_any_element()
}

/// The icon of a volume, the same in the bar and in the panel.
pub fn volume_icon(volume: Volume) -> IconName {
    match volume.loudness() {
        Loudness::Muted => IconName::VolumeX,
        Loudness::Low => IconName::Volume1,
        Loudness::High => IconName::Volume2,
    }
}

impl Render for SoundPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.sound.read(cx).state;
        let output = state.output.as_ref().and_then(|output| {
            let picture = icon(volume_icon(output.volume));
            self.volume(&Key::Output, t!("sound.volume").into(), picture, cx)
        });
        let outputs = state.outputs.iter().enumerate().map(|(index, output)| {
            let kind = match output.kind {
                Kind::Speakers => IconName::Speaker,
                Kind::Headphones => IconName::Headphones,
                Kind::Screen => IconName::Monitor,
                Kind::Other => IconName::Volume2,
            };
            let sound = self.sound.clone();
            let request = Request::Output(output.device.clone(), output.port.clone());
            panel::row(
                ("output", index),
                icon(kind),
                &output.name,
                None,
                output.active,
                cx,
            )
            .on_click(move |_, _, cx| sound.read(cx).ask(request.clone()))
        });
        let applications = state.applications.iter().filter_map(|application| {
            let key = Key::Application(application.name.clone());
            let picture = self.picture(application.program.as_ref());
            self.volume(&key, application.name.clone().into(), picture, cx)
        });
        let input = state.input.as_ref().and_then(|input| {
            let picture = icon(match input.volume.muted {
                true => IconName::MicOff,
                false => IconName::Mic,
            });
            self.volume(&Key::Input, t!("sound.input").into(), picture, cx)
        });
        let content = v_flex()
            .gap(px(metrics::PANEL_ROW_GAP))
            .children(output)
            .when(!state.outputs.is_empty(), |content| {
                content
                    .child(panel::section(t!("sound.output"), cx))
                    .children(outputs)
            })
            .when(!state.applications.is_empty(), |content| {
                content
                    .child(panel::section(t!("sound.applications"), cx))
                    .children(applications)
            })
            .when_some(input, |content, input| {
                content
                    .child(panel::section(t!("sound.input"), cx))
                    .child(input)
            });
        let title = t!("sound.title").into_owned();
        panel::frame(title, div(), content, self.position, &self.focus, cx)
    }
}

/// The next volume, as with the wheel over its icon.
pub fn step(sound: &Entity<Sound>, up: bool, cx: &mut App) {
    sound.update(cx, |sound, cx| {
        let Some(output) = &mut sound.state.output else {
            return;
        };
        // Already here, because the next step may come before the answer.
        let was_muted = std::mem::take(&mut output.volume.muted);
        output.volume.percent = output.volume.step(up);
        let (target, percent) = (Target::Output(output.id.clone()), output.volume.percent);
        sound.ask(Request::Volume(target.clone(), percent));
        if was_muted {
            sound.ask(Request::Mute(target, false));
        }
        cx.notify();
    });
}

/// Mutes what sounds or the microphone, or stops it.
pub fn mute(sound: &Entity<Sound>, microphone: bool, cx: &App) {
    let sound = sound.read(cx);
    let (device, target): (_, fn(String) -> Target) = match microphone {
        true => (&sound.state.input, Target::Input),
        false => (&sound.state.output, Target::Output),
    };
    if let Some(device) = device {
        let muted = !device.volume.muted;
        sound.ask(Request::Mute(target(device.id.clone()), muted));
    }
}
