//! The page of the sound: where it comes out and in, and how loud each application is.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{LabeledRow, SecondaryButton};
use vesper_core::sound::{MAX, Output, Sound as State};
use vesper_system::sound::{Request, Target};
use vesper_system::test_sound::{self, Sample};

use super::controls::{Choice, Dial};
use super::{note, part};
use crate::views::{Shared, Sound};

/// What the search of the settings finds here.
pub const WORDS: [&str; 6] = [
    "sound.output",
    "sound.input",
    "sound.device",
    "sound.volume",
    "sound.balance",
    "sound.applications",
];

/// What a number changes. An application keeps its own while its sounds come and go.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Output,
    Balance,
    Input,
    Application(String),
}

pub struct Page {
    sound: Entity<Sound>,
    output: Entity<Choice>,
    input: Entity<Choice>,
    dials: HashMap<Key, Entity<Dial>>,
    sample: Option<Arc<Sample>>,
    playing: bool,
}

/// How a list calls one of its places.
fn value(place: &Output) -> String {
    format!(
        "{}\n{}",
        place.device,
        place.port.as_deref().unwrap_or_default()
    )
}

fn place(value: &str) -> (String, Option<String>) {
    let (device, port) = value.split_once('\n').unwrap_or((value, ""));
    let port = (!port.is_empty()).then(|| port.to_string());
    (device.to_string(), port)
}

/// What to ask for a number, with what sounds now.
fn request(key: &Key, number: u8, state: &State) -> Option<Request> {
    let output = state.output.as_ref();
    Some(match key {
        Key::Output => Request::Volume(Target::Output(output?.id.clone()), number),
        Key::Balance => Request::Balance(output?.id.clone(), number),
        Key::Input => Request::Volume(Target::Input(state.input.as_ref()?.id.clone()), number),
        Key::Application(name) => {
            let mut all = state.applications.iter();
            let application = all.find(|application| application.name == *name)?;
            Request::Volume(Target::Application(application.streams.clone()), number)
        }
    })
}

/// All the numbers of the page.
fn numbers(state: &State) -> Vec<(Key, u8)> {
    let output = state.output.as_ref();
    let volume = output.map(|output| (Key::Output, output.volume.percent));
    let balance = output.and_then(|output| Some((Key::Balance, output.balance?)));
    let input = state.input.as_ref();
    let input = input.map(|input| (Key::Input, input.volume.percent));
    let applications = state.applications.iter().map(|application| {
        let key = Key::Application(application.name.clone());
        (key, application.volume.percent)
    });
    let numbers = volume.into_iter().chain(balance).chain(input);
    numbers
        .chain(applications)
        .map(|(key, number)| (key, number.min(MAX)))
        .collect()
}

impl Page {
    /// None without the services of the bar.
    pub fn new(window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let sound = cx.try_global::<Shared>()?.sound.clone();
        let choice =
            |id, request: fn(String, Option<String>) -> Request, window: &mut _, cx: &mut _| {
                let sound = sound.clone();
                Choice::free(
                    id,
                    false,
                    move |value, _, cx: &mut App| {
                        let (device, port) = place(value);
                        sound.read(cx).ask(request(device, port));
                    },
                    window,
                    cx,
                )
            };
        let output = choice("output", Request::Output, window, cx);
        let input = choice("input", Request::Input, window, cx);
        Some(cx.new(|cx| {
            cx.observe_in(&sound, window, |page: &mut Self, _, window, cx| {
                page.follow(window, cx);
                cx.notify();
            })
            .detach();
            let found = cx.background_spawn(async { test_sound::sample() });
            cx.spawn(async move |page, cx| {
                let sample = found.await.map(Arc::new);
                let _ = page.update(cx, |page, cx| {
                    page.sample = sample;
                    cx.notify();
                });
            })
            .detach();
            let mut page = Self {
                sound,
                output,
                input,
                dials: HashMap::new(),
                sample: None,
                playing: false,
            };
            page.follow(window, cx);
            page
        }))
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.sound.read(cx).state.clone();
        for (choice, places) in [(&self.output, &state.outputs), (&self.input, &state.inputs)] {
            let offered = places
                .iter()
                .map(|place| (value(place), place.name.clone()));
            let offered = offered.collect();
            let now = places.iter().find(|place| place.active).map(value);
            choice.update(cx, |choice, cx| {
                choice.show(offered, now.as_deref(), window, cx);
            });
        }
        let numbers = numbers(&state);
        self.dials
            .retain(|key, _| numbers.iter().any(|(known, _)| known == key));
        for (key, number) in numbers {
            match self.dials.get(&key) {
                Some(dial) => dial.update(cx, |dial, cx| dial.show(number.into(), window, cx)),
                None => {
                    let dial = self.dial(key.clone(), number, window, cx);
                    self.dials.insert(key, dial);
                }
            }
        }
    }

    fn dial(&self, key: Key, now: u8, window: &mut Window, cx: &mut App) -> Entity<Dial> {
        let (sound, label) = (self.sound.clone(), key.clone());
        Dial::free(
            move || match &label {
                Key::Output | Key::Input => t!("sound.volume").into_owned(),
                Key::Balance => t!("sound.balance").into_owned(),
                Key::Application(name) => name.clone(),
            },
            |number| t!("energy.percent", number = number).into_owned(),
            (0..=MAX.into(), 1, now.into()),
            Rc::new(move |number, _, cx| {
                let sound = sound.read(cx);
                if let Some(request) = request(&key, number as u8, &sound.state) {
                    sound.ask(request);
                }
            }),
            |_| {},
            window,
            cx,
        )
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        let Some(sample) = self.sample.clone() else {
            return;
        };
        self.playing = true;
        let played = cx.background_spawn(async move { sample.play() });
        cx.spawn(async move |page, cx| {
            played.await;
            let _ = page.update(cx, |page, cx| {
                page.playing = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn row(&self, name: impl Into<SharedString>, key: &Key) -> Option<LabeledRow> {
        let dial = self.dials.get(key)?;
        Some(LabeledRow::new(name, dial.clone()))
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.sound.read(cx).state;
        let device = |choice: &Entity<Choice>| LabeledRow::new(t!("sound.device"), choice.clone());
        let try_it = self.sample.is_some().then(|| {
            let button = SecondaryButton::new("try-sound", t!("sound.play"))
                .icon(Icon::new(IconName::Play))
                .disabled(self.playing)
                .on_click(cx.listener(|page, _, _, cx| page.play(cx)));
            LabeledRow::new(t!("sound.try"), button)
        });
        let output = state.output.as_ref().map(|_| {
            let rows = [Some(device(&self.output))]
                .into_iter()
                .chain([
                    self.row(t!("sound.volume"), &Key::Output),
                    self.row(t!("sound.balance"), &Key::Balance),
                    try_it,
                ])
                .flatten();
            part(t!("sound.output"), rows, cx)
        });
        let input = state.input.as_ref().map(|_| {
            let volume = self.row(t!("sound.volume"), &Key::Input);
            let rows = [Some(device(&self.input)), volume].into_iter().flatten();
            part(t!("sound.input"), rows, cx)
        });
        let applications = state.applications.iter().filter_map(|application| {
            let key = Key::Application(application.name.clone());
            self.row(application.name.clone(), &key)
        });
        let applications: Vec<_> = applications.collect();
        let applications = match applications.is_empty() {
            true => v_flex()
                .gap(px(6.0))
                .child(super::part_title(t!("sound.applications"), cx))
                .child(note(t!("sound.nothing_sounds"), cx))
                .into_any_element(),
            false => part(t!("sound.applications"), applications, cx),
        };
        let none = (output.is_none() && input.is_none()).then(|| note(t!("sound.none"), cx));
        v_flex()
            .gap(px(18.0))
            .children(none)
            .children(output)
            .children(input)
            .child(applications)
    }
}
