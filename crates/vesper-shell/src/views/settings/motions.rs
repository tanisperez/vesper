//! The page of the animations: which ones there are, and how long each one takes.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::switch_halo::switch_halo;
use telaio_ui::components::{LabeledRow, NumberStepper, SecondaryButton};
use vesper_core::motion::{LEAST, MOST, Motion, Motions, STEP};

use super::{note, rows};
use crate::live;
use crate::state::settings::Settings;

pub fn initial_button(cx: &App) -> SecondaryButton {
    let initial = cx.global::<Settings>().motions == Motions::default();
    SecondaryButton::new("initial-motions", t!("motions.initial"))
        .icon(Icon::new(IconName::Undo2))
        .disabled(initial)
        .on_click(|_, window, cx| {
            live::change(window, cx, |settings| settings.motions = Motions::default());
        })
}

pub fn page(settings: &Settings, cx: &App) -> Vec<AnyElement> {
    let all = Switch::new("motions")
        .checked(settings.motions.on)
        .on_click(|on, window, cx| {
            let on = *on;
            live::change(window, cx, |settings| settings.motions.on = on);
        });
    let all = switch_halo("motions-halo", all, &cx.palette());
    vec![
        rows(
            [LabeledRow::new(t!("motions.title"), all).description(t!("motions.about"))],
            cx,
        ),
        rows(Motion::ALL.map(|motion| row(motion, settings, cx)), cx),
        note(
            t!("motions.note", least = LEAST, most = MOST, step = STEP),
            cx,
        ),
    ]
}

fn row(motion: Motion, settings: &Settings, cx: &App) -> LabeledRow {
    let (name, about) = match motion {
        Motion::Open => (t!("motions.open"), t!("motions.open_about")),
        Motion::Close => (t!("motions.close"), t!("motions.close_about")),
        Motion::Minimize => (t!("motions.minimize"), t!("motions.minimize_about")),
        Motion::Place => (t!("motions.place"), t!("motions.place_about")),
        Motion::Desktop => (t!("motions.desktop"), t!("motions.desktop_about")),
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
