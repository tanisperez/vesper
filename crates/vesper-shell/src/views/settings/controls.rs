//! What the rows of the settings are changed with. Each one reads its value from the settings and writes it there, so a
//! page only says which value is its own.

use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui_kit::component::h_flex;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::searchable_select::{
    SearchableSelect, SelectHandle, SelectOption, on_pick, pick, select_state, set_options,
};
use telaio_ui::components::switch_halo::switch_halo;
use telaio_ui::components::{Slider, SliderEvent, SliderState};

use crate::live;
use crate::state::settings::Settings;
use crate::theme::metrics;

/// Something on or off.
pub fn switch(
    id: &'static str,
    on: bool,
    set: fn(&mut Settings, bool),
    cx: &App,
) -> impl IntoElement + use<> {
    let switch = Switch::new(id).checked(on).on_click(move |on, window, cx| {
        let on = *on;
        live::change(window, cx, |settings| set(settings, on));
    });
    halo(id, switch, cx)
}

/// The look of a switch, for the ones that do something else.
pub fn halo(id: &'static str, switch: Switch, cx: &App) -> impl IntoElement + use<> {
    let halo = SharedString::from(format!("{id}-halo"));
    switch_halo(halo, switch, &cx.palette())
}

/// The value and the name of what can be chosen, in the language of now.
pub type Offer = fn() -> Vec<(&'static str, String)>;

/// A list to choose one value from.
pub struct Choice {
    id: &'static str,
    searched: bool,
    offered: Vec<(String, String)>,
    list: SelectHandle,
    _picking: Subscription,
}

fn options(offered: &[(String, String)]) -> Vec<SelectOption> {
    let option = |(value, name): &(String, String)| SelectOption::new(value.clone(), name.clone());
    offered.iter().map(option).collect()
}

impl Choice {
    /// One of the settings.
    pub fn new(
        id: &'static str,
        offer: Offer,
        get: fn(&Settings) -> &'static str,
        set: fn(&mut Settings, &str),
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let offered = move || -> Vec<(String, String)> {
            let offered = offer().into_iter();
            offered
                .map(|(value, name)| (value.to_string(), name))
                .collect()
        };
        let choice = Self::free(
            id,
            false,
            move |value, window, cx| {
                live::change(window, cx, |settings| set(settings, value));
            },
            window,
            cx,
        );
        choice.update(cx, |choice, cx| {
            let now = get(cx.global::<Settings>());
            choice.show(offered(), Some(now), window, cx);
            cx.observe_global_in::<Settings>(window, move |this, window, cx| {
                let now = get(cx.global::<Settings>());
                this.show(offered(), Some(now), window, cx);
            })
            .detach();
        });
        choice
    }

    /// One whose values are not of the settings. It has none until [`Self::show`]. A long list is `searched`.
    pub fn free(
        id: &'static str,
        searched: bool,
        change: impl Fn(&str, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let list = select_state(Vec::new(), None, searched, window, cx);
            let picking = on_pick(&list, window, cx, move |_, value, window, cx| {
                change(value, window, cx);
            });
            Self {
                id,
                searched,
                offered: Vec::new(),
                list,
                _picking: picking,
            }
        })
    }

    pub fn show(
        &mut self,
        offered: Vec<(String, String)>,
        now: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if offered != self.offered {
            set_options(&self.list, options(&offered), self.searched, window, cx);
            self.offered = offered;
            cx.notify();
        }
        if let Some(now) = now {
            pick(&self.list, now, window, cx);
        }
    }
}

impl Render for Choice {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SearchableSelect::new(self.id, &self.list).width(metrics::SETTINGS_LIST)
    }
}

/// A number that is dragged, with its unit at the right.
pub struct Dial {
    label: Rc<dyn Fn() -> String>,
    unit: fn(u16) -> String,
    now: u16,
    /// While the user drags it, what comes from another place is already old.
    moving: bool,
    slider: Entity<SliderState>,
}

/// How a number of the settings is read and written.
#[derive(Clone)]
pub struct Number {
    pub range: RangeInclusive<u16>,
    pub step: u16,
    pub get: fn(&Settings) -> u16,
    pub set: fn(&mut Settings, u16),
}

/// What a number that is dragged does.
pub type Changing = Rc<dyn Fn(u16, &mut Window, &mut App)>;

impl Dial {
    pub fn new(
        label: fn() -> String,
        unit: fn(u16) -> String,
        number: Number,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let (get, set) = (number.get, number.set);
        let now = get(cx.global::<Settings>());
        let change = Rc::new(move |value: u16, window: &mut Window, cx: &mut App| {
            live::try_out(window, cx, |settings| set(settings, value));
        });
        let dial = Self::free(
            label,
            unit,
            (number.range, number.step, now),
            change,
            |cx| live::save(cx),
            window,
            cx,
        );
        dial.update(cx, |_, cx| {
            cx.observe_global_in::<Settings>(window, move |this, window, cx| {
                this.show(get(cx.global::<Settings>()), window, cx);
            })
            .detach();
        });
        dial
    }

    /// One whose value is not of the settings. `change` is called while it moves, and `end` when it is let go.
    pub fn free(
        label: impl Fn() -> String + 'static,
        unit: fn(u16) -> String,
        (range, step, now): (RangeInclusive<u16>, u16, u16),
        change: Changing,
        end: fn(&mut App),
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let slider = cx.new(|_| {
                SliderState::new()
                    .min(f32::from(*range.start()))
                    .max(f32::from(*range.end()))
                    .step(f32::from(step))
                    .default_value(f32::from(now))
            });
            cx.subscribe_in(
                &slider,
                window,
                move |this: &mut Self, _, event, window, cx| match event {
                    SliderEvent::Change(value) => {
                        this.moving = true;
                        this.now = value.end().round() as u16;
                        change(this.now, window, cx);
                        cx.notify();
                    }
                    SliderEvent::Release(_) => {
                        this.moving = false;
                        end(cx);
                    }
                },
            )
            .detach();
            Self {
                label: Rc::new(label),
                unit,
                now,
                moving: false,
                slider,
            }
        })
    }

    /// Goes to a value that changed in another place.
    pub fn show(&mut self, now: u16, window: &mut Window, cx: &mut Context<Self>) {
        if self.now == now || self.moving {
            return;
        }
        self.now = now;
        self.slider.update(cx, |slider, cx| {
            slider.set_value(f32::from(now), window, cx)
        });
        cx.notify();
    }
}

impl Render for Dial {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap(px(12.0))
            .child(
                div()
                    .w(px(metrics::SIZE_SLIDER))
                    .child(Slider::new(&self.slider).accessibility_label((self.label)())),
            )
            .child(
                h_flex()
                    .w(px(metrics::DIAL_NUMBER))
                    .justify_end()
                    .whitespace_nowrap()
                    .text_color(cx.palette().fg_muted)
                    .child((self.unit)(self.now)),
            )
    }
}
