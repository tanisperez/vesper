//! The sizes of the bar, in its page of the settings. They change while the user drags them.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{LabeledRow, SecondaryButton, Slider, SliderEvent, SliderState};
use vesper_core::bar::Sizes;

use super::rows;
use crate::live;
use crate::state::settings::Settings;
use crate::theme::metrics;

pub struct BarSizes {
    height: Entity<SliderState>,
    icon: Entity<SliderState>,
}

pub fn initial_button(cx: &App) -> SecondaryButton {
    let initial = cx.global::<Settings>().bar_sizes == Sizes::default();
    SecondaryButton::new("initial-sizes", t!("settings.initial_sizes"))
        .icon(gpui_kit::component::Icon::new(
            gpui_kit::assets::IconName::Undo2,
        ))
        .disabled(initial)
        .on_click(|_, window, cx| {
            live::change(window, cx, |settings| settings.bar_sizes = Sizes::default());
        })
}

impl BarSizes {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sizes = cx.global::<Settings>().bar_sizes;
        let slider = |range: std::ops::RangeInclusive<u16>, now: u16, cx: &mut Context<Self>| {
            cx.new(|_| {
                SliderState::new()
                    .min(f32::from(*range.start()))
                    .max(f32::from(*range.end()))
                    .step(1.0)
                    .default_value(f32::from(now))
            })
        };
        let height = slider(Sizes::HEIGHTS, sizes.height(), cx);
        let icon = slider(Sizes::ICONS, sizes.icon(), cx);
        follow(&height, Sizes::with_height, window, cx);
        follow(&icon, Sizes::with_icon, window, cx);
        cx.observe_global_in::<Settings>(window, |this, window, cx| {
            // One may have moved the other.
            let sizes = cx.global::<Settings>().bar_sizes;
            for (slider, now) in [(&this.height, sizes.height()), (&this.icon, sizes.icon())] {
                let now = f32::from(now);
                if slider.read(cx).value().end() != now {
                    slider.update(cx, |slider, cx| slider.set_value(now, window, cx));
                }
            }
            cx.notify();
        })
        .detach();
        Self { height, icon }
    }
}

fn follow(
    slider: &Entity<SliderState>,
    with: fn(Sizes, u16) -> Sizes,
    window: &mut Window,
    cx: &mut Context<BarSizes>,
) {
    cx.subscribe_in(slider, window, move |_, _, event, window, cx| match event {
        SliderEvent::Change(value) => {
            let pixels = value.end().round() as u16;
            live::try_out(window, cx, |settings| {
                settings.bar_sizes = with(settings.bar_sizes, pixels);
            });
        }
        SliderEvent::Release(_) => live::save(cx),
    })
    .detach();
}

impl Render for BarSizes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sizes = cx.global::<Settings>().bar_sizes;
        let slider = |state: &Entity<SliderState>, label: &str, pixels: u16| {
            let number = t!("settings.pixels", number = pixels).into_owned();
            h_flex()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(metrics::SIZE_SLIDER))
                        .child(Slider::new(state).accessibility_label(label.to_string())),
                )
                .child(
                    h_flex()
                        .w(px(metrics::SIZE_NUMBER))
                        .justify_end()
                        .whitespace_nowrap()
                        .child(number),
                )
        };
        let (height, icon) = (t!("settings.bar_height"), t!("settings.bar_icons"));
        rows(
            [
                LabeledRow::new(
                    height.clone(),
                    slider(&self.height, &height, sizes.height()),
                )
                .description(t!("settings.bar_height_about")),
                LabeledRow::new(icon.clone(), slider(&self.icon, &icon, sizes.icon()))
                    .description(t!("settings.bar_icons_about")),
            ],
            cx,
        )
    }
}
