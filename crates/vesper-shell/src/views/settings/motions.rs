//! The page of the animations: which ones there are, how long each one takes, and how the icons of the bar grow.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::switch_halo::switch_halo;
use telaio_ui::components::{LabeledRow, NumberStepper, SecondaryButton, SliderEvent, SliderState};
use vesper_core::magnify::Magnify;
use vesper_core::motion::{LEAST, MOST, Motion, Motions, STEP};

use super::{note, rows, segments, sizes};
use crate::state::settings::Settings;
use crate::{desktop, live};

pub fn initial_button(cx: &App) -> SecondaryButton {
    let settings = cx.global::<Settings>();
    let initial = (settings.motions, settings.magnify) == Default::default();
    SecondaryButton::new("initial-motions", t!("motions.initial"))
        .icon(Icon::new(IconName::Undo2))
        .disabled(initial)
        .on_click(|_, window, cx| {
            live::change(window, cx, |settings| {
                settings.motions = Motions::default();
                settings.magnify = Magnify::default();
            });
        })
}

/// How the icons of the bar grow. The size changes while the user drags it.
pub struct Icons {
    size: Entity<SliderState>,
}

impl Icons {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now = |cx: &App| f32::from(cx.global::<Settings>().magnify.size());
        let first = now(cx);
        let size = cx.new(|_| {
            SliderState::new()
                .min(f32::from(*Magnify::SIZES.start()))
                .max(f32::from(*Magnify::SIZES.end()))
                .step(2.0)
                .default_value(first)
        });
        cx.subscribe_in(&size, window, |_, _, event, window, cx| match event {
            SliderEvent::Change(value) => {
                let pixels = value.end().round() as u16;
                live::try_out(window, cx, |settings| {
                    settings.magnify = settings.magnify.with_size(pixels);
                });
            }
            SliderEvent::Release(_) => live::save(cx),
        })
        .detach();
        cx.observe_global_in::<Settings>(window, move |icons, window, cx| {
            let now = now(cx);
            if icons.size.read(cx).value().end() != now {
                let size = icons.size.clone();
                size.update(cx, |size, cx| size.set_value(now, window, cx));
            }
            cx.notify();
        })
        .detach();
        Self { size }
    }
}

impl Render for Icons {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = cx.global::<Settings>();
        let size = t!("motions.icons_size");
        let slider = sizes::slider(&self.size, &size, settings.magnify.size());
        let reaches = [1, 2, 3].map(|reach: u8| (reach, reach.to_string()));
        let reach = segments(
            "icons-neighbours",
            reaches,
            settings.magnify.reach(),
            |settings, reach| settings.magnify = settings.magnify.with_reach(reach),
        );
        rows(
            [
                row(Motion::Icons, settings, cx),
                LabeledRow::new(size.clone(), slider),
                LabeledRow::new(t!("motions.icons_neighbours"), reach),
            ],
            cx,
        )
    }
}

pub fn page(settings: &Settings, icons: &Entity<Icons>, cx: &App) -> Vec<AnyElement> {
    let all = Switch::new("motions")
        .checked(settings.motions.on)
        .on_click(|on, window, cx| {
            let on = *on;
            live::change(window, cx, |settings| settings.motions.on = on);
        });
    let all = switch_halo("motions-halo", all, &cx.palette());
    let mut parts = vec![
        rows(
            [LabeledRow::new(t!("motions.title"), all).description(t!("motions.about"))],
            cx,
        ),
        icons.clone().into_any_element(),
    ];
    // The windows of another desktop are not of Vesper.
    if desktop::is_vesper(cx) {
        let windows = Motion::ALL.into_iter();
        let windows = windows.filter(|motion| *motion != Motion::Icons);
        parts.insert(1, rows(windows.map(|motion| row(motion, settings, cx)), cx));
        parts.push(note(
            t!("motions.note", least = LEAST, most = MOST, step = STEP),
            cx,
        ));
    }
    parts
}

fn row(motion: Motion, settings: &Settings, cx: &App) -> LabeledRow {
    let (name, about) = match motion {
        Motion::Open => (t!("motions.open"), t!("motions.open_about")),
        Motion::Close => (t!("motions.close"), t!("motions.close_about")),
        Motion::Minimize => (t!("motions.minimize"), t!("motions.minimize_about")),
        Motion::Place => (t!("motions.place"), t!("motions.place_about")),
        Motion::Desktop => (t!("motions.desktop"), t!("motions.desktop_about")),
        Motion::Icons => (t!("motions.icons"), t!("motions.icons_about")),
    };
    let timed = settings.motions.of(motion);
    let time = NumberStepper::new(("time", motion as usize), timed.time as f32)
        .step(STEP as f32)
        .range(LEAST as f32, MOST as f32)
        .unit("ms")
        .on_change(move |time, window, cx| {
            live::change(window, cx, |settings| {
                let mut timed = settings.motions.of(motion);
                timed.time = time as u32;
                settings.motions.set(motion, timed);
            });
        });
    let on = Switch::new(("motion", motion as usize))
        .checked(timed.on)
        .on_click(move |on, window, cx| {
            let on = *on;
            live::change(window, cx, |settings| {
                let mut timed = settings.motions.of(motion);
                timed.on = on;
                settings.motions.set(motion, timed);
            });
        });
    let on = switch_halo(("motion-halo", motion as usize), on, &cx.palette());
    LabeledRow::new(name, h_flex().gap(px(16.0)).child(time).child(on)).description(about)
}
