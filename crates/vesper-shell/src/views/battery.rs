//! The panel of the battery: the charge, the energy mode, the light of the screen and what keeps the computer on.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::switch_halo::switch_halo;
use telaio_ui::components::{SliderEvent, SliderState};
use vesper_core::bar::Position;
use vesper_core::battery::{Battery, Level, Mode};
use vesper_system::brightness;
use vesper_system::power::Request;
use vesper_system::session::{self, Keeper};

use super::settings::{self, Page};
use super::{Power, panel};
use crate::energy::keeper;
use crate::state::energy;
use crate::theme::metrics;

pub struct BatteryPanel {
    position: Position,
    power: Entity<Power>,
    /// `None` when no screen lets its light be changed.
    brightness: Option<Entity<SliderState>>,
    /// What did not let the computer sleep when the panel opened.
    keepers: Vec<Keeper>,
    focus: FocusHandle,
}

impl BatteryPanel {
    pub fn new(
        position: Position,
        power: Entity<Power>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.observe(&power, |_, _, cx| cx.notify()).detach();
        if let Some(keeper) = keeper(cx) {
            cx.observe(&keeper, |_, _, cx| cx.notify()).detach();
            let keepers = cx.background_executor().spawn(session::keepers());
            cx.spawn(async move |this, cx| {
                let keepers = keepers.await;
                let _ = this.update(cx, |this, cx| {
                    this.keepers = keepers;
                    cx.notify();
                });
            })
            .detach();
        }
        let read = cx.background_executor().spawn(async { brightness::read() });
        cx.spawn(async move |this, cx| {
            let Some(percent) = read.await else { return };
            let _ = this.update(cx, |this, cx| {
                let slider = cx.new(|_| {
                    // Zero turns some screens off.
                    SliderState::new()
                        .min(1.0)
                        .max(100.0)
                        .step(1.0)
                        .default_value(f32::from(percent.max(1)))
                });
                cx.subscribe(&slider, |this, _, event, cx| {
                    if let SliderEvent::Change(value) = event {
                        let percent = value.end().round() as u8;
                        this.power.read(cx).ask(Request::Brightness(percent));
                        cx.notify();
                    }
                })
                .detach();
                this.brightness = Some(slider);
                cx.notify();
            });
        })
        .detach();
        Self {
            position,
            power,
            brightness: None,
            keepers: Vec::new(),
            focus,
        }
    }

    fn charge(battery: Battery, limit: Option<u8>, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let color = match battery.level() {
            Level::Low => palette.warning,
            Level::Critical => palette.danger,
            _ => palette.success,
        };
        let height = px(metrics::CHARGE_HEIGHT);
        v_flex()
            .px(px(metrics::PANEL_PADDING))
            .pb(px(6.0))
            .gap(px(10.0))
            .child(
                h_flex()
                    .items_end()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(metrics::CHARGE_TEXT))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("bar.percent", percent = battery.percent).into_owned()),
                    )
                    .child(
                        div()
                            // On the line of the number, whose text is bigger.
                            .pb(px(metrics::CHARGE_TIME_LIFT))
                            .text_size(px(12.0))
                            .text_color(palette.fg_muted)
                            .child(energy::left(battery, limit, &rust_i18n::locale())),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(height)
                    .rounded(height / 2.0)
                    .bg(palette.border_strong)
                    .child(
                        div()
                            .w(relative(f32::from(battery.percent) / 100.0))
                            .h(height)
                            .rounded(height / 2.0)
                            .bg(color),
                    ),
            )
    }

    fn modes(&self, modes: &[Mode], active: Option<Mode>, cx: &App) -> Div {
        let modes = modes.iter().map(|mode| {
            let (power, mode) = (self.power.clone(), *mode);
            let name = energy::mode(mode, &rust_i18n::locale());
            panel::choice(("mode", mode as usize), name, active == Some(mode), cx)
                .on_click(move |_, _, cx| power.read(cx).ask(Request::Mode(mode)))
        });
        v_flex().gap(px(metrics::PANEL_ROW_GAP)).children(modes)
    }

    /// Only over the compositor of Vesper, which is the one that turns the screens off.
    fn kept_on(&self, cx: &App) -> Option<Div> {
        let palette = cx.palette();
        let keeper = keeper(cx)?;
        let on = keeper.read(cx).is_kept_on();
        let switch = Switch::new("keep-on").checked(on).on_click({
            let keeper = keeper.clone();
            move |on, _, cx| keeper.update(cx, |keeper, cx| keeper.keep_on(*on, cx))
        });
        let small = |text: String| {
            div()
                .px(px(metrics::PANEL_PADDING))
                .pb(px(4.0))
                .text_size(px(metrics::PANEL_SECTION_TEXT))
                .text_color(palette.fg_muted)
                .child(text)
        };
        let keepers = self.keepers.iter().map(|keeper| {
            let name = &keeper.name;
            small(match &keeper.why {
                None => t!("battery.music", name = name).into_owned(),
                Some(why) => t!("battery.keeps", name = name, why = why).into_owned(),
            })
        });
        let settings = panel::choice("energy", t!("battery.settings").into_owned(), false, cx)
            .text_color(palette.accent_text)
            .on_click(|_, _, cx| {
                panel::close(cx);
                settings::open_page(Page::Power, cx);
            });
        Some(
            v_flex()
                .mt(px(6.0))
                .pt(px(6.0))
                .border_t_1()
                .border_color(palette.border)
                .child(
                    h_flex()
                        .h(px(metrics::PANEL_ROW))
                        .px(px(metrics::PANEL_PADDING))
                        .justify_between()
                        .child(t!("battery.keep_on").into_owned())
                        .child(
                            switch_halo("keep-on-halo", switch, &palette)
                                .aria_label(t!("battery.keep_on").into_owned()),
                        ),
                )
                .child(small(t!("battery.keep_on_about").into_owned()))
                .children(keepers)
                .child(settings),
        )
    }
}

impl Render for BatteryPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let power = &self.power.read(cx).state;
        let content = v_flex()
            .gap(px(2.0))
            .children(
                power
                    .battery
                    .map(|battery| Self::charge(battery, power.limit, cx)),
            )
            .when(!power.modes.is_empty(), |content| {
                content
                    .child(panel::section(t!("battery.mode"), cx))
                    .child(self.modes(&power.modes, power.mode, cx))
            })
            .when_some(self.brightness.as_ref(), |content, slider| {
                let label = t!("battery.brightness");
                let icon = Icon::new(IconName::Sun).with_size(px(metrics::PANEL_ICON));
                content
                    .child(panel::section(label.clone(), cx))
                    .child(panel::slider(icon, label, slider, cx))
            })
            .children(self.kept_on(cx));
        let title = t!("battery.title").into_owned();
        panel::frame(title, div(), content, self.position, &self.focus, cx)
    }
}
