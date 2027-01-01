//! The page of the Bluetooth: the devices of the user, and the ones around to pair them.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{IconButton, LabeledRow, PrimaryButton, SecondaryButton, StatusBadge};
use telaio_ui::{PaletteExt as _, Tone};
use vesper_core::bluetooth::{Ask, Device};
use vesper_system::bluetooth::Request;

use super::controls::halo;
use super::{note, part, part_title, rows, thing};
use crate::theme::metrics;
use crate::views::bluetooth::icon;
use crate::views::{Bluetooth, Shared, hinted};

/// What the search of the settings finds here.
pub const WORDS: [&str; 4] = [
    "bluetooth.title",
    "bluetooth.visible",
    "bluetooth.yours",
    "bluetooth.near",
];

pub struct Page {
    bluetooth: Entity<Bluetooth>,
    seen: bool,
    /// It asked for the devices around.
    looking: bool,
}

impl Page {
    /// None without the services of the bar.
    pub fn new(cx: &mut App) -> Option<Entity<Self>> {
        let bluetooth = cx.try_global::<Shared>()?.bluetooth.clone();
        Some(cx.new(|cx| {
            cx.observe(&bluetooth, |page: &mut Self, _, cx| {
                // It may have been turned on or off in this page.
                page.look(page.seen, cx);
                cx.notify();
            })
            .detach();
            cx.on_release(|page: &mut Self, cx| page.look(false, cx))
                .detach();
            Self {
                bluetooth,
                seen: false,
                looking: false,
            }
        }))
    }

    /// Looks for devices only while the page is seen: it uses the radio all the time. The others see the computer
    /// only meanwhile too.
    pub fn look(&mut self, seen: bool, cx: &mut App) {
        self.seen = seen;
        let bluetooth = self.bluetooth.read(cx);
        let can = bluetooth.state.enabled;
        if seen && can && !self.looking {
            bluetooth.ask(Request::Look(true));
        }
        if !seen && self.looking {
            bluetooth.ask(Request::Look(false));
            if bluetooth.state.visible {
                bluetooth.ask(Request::Show(false));
            }
        }
        self.looking = seen && can;
    }

    fn ask(&self, request: Request) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let bluetooth = self.bluetooth.clone();
        move |_, _, cx| bluetooth.read(cx).ask(request.clone())
    }

    fn picture(device: &Device) -> Icon {
        Icon::new(icon(device.kind)).with_size(px(metrics::PANEL_ICON))
    }

    /// One that is already paired.
    fn own(&self, place: usize, device: &Device, cx: &App) -> AnyElement {
        let state = match (device.connected, device.busy) {
            (true, true) => StatusBadge::new(t!("bluetooth.disconnecting")).busy(true),
            (false, true) => StatusBadge::new(t!("bluetooth.connecting")).busy(true),
            (true, false) => StatusBadge::new(t!("bluetooth.connected")).tone(Tone::Success),
            (false, false) => StatusBadge::new(t!("bluetooth.not_connected")),
        };
        let (text, request) = match device.connected {
            true => (
                t!("bluetooth.disconnect"),
                Request::Disconnect(device.id.clone()),
            ),
            false => (t!("bluetooth.connect"), Request::Connect(device.id.clone())),
        };
        let change = SecondaryButton::new(("change", place), text)
            .disabled(device.busy)
            .on_click(self.ask(request));
        let forget = IconButton::new("button", IconName::Trash)
            .disabled(device.busy)
            .on_click(self.ask(Request::Forget(device.id.clone())));
        let forget = hinted::button(("forget", place), forget, t!("bluetooth.forget"));
        let battery = device.battery.filter(|_| device.connected);
        let battery =
            battery.map(|battery| t!("bluetooth.battery_only", percent = battery).into_owned());
        let end = h_flex()
            .gap(px(10.0))
            .child(state)
            .child(change)
            .child(forget);
        thing(Self::picture(device), device.name.clone(), battery, end, cx)
    }

    /// One of the ones around.
    fn near(&self, place: usize, device: &Device, ask: Option<&Ask>, cx: &App) -> AnyElement {
        let asked = ask.filter(|ask| ask.device == device.id);
        let detail = asked.map(|ask| match ask.confirm {
            true => t!("bluetooth.same_code", code = ask.code).into_owned(),
            false => t!("bluetooth.write_code", code = ask.code).into_owned(),
        });
        let end = match asked {
            Some(ask) if ask.confirm => h_flex()
                .gap(px(8.0))
                .child(
                    SecondaryButton::new(("no", place), t!("bluetooth.no"))
                        .on_click(self.ask(Request::Confirm(false))),
                )
                .child(
                    PrimaryButton::new(("yes", place), t!("bluetooth.yes"))
                        .on_click(self.ask(Request::Confirm(true))),
                )
                .into_any_element(),
            _ if device.busy => StatusBadge::new(t!("bluetooth.pairing"))
                .busy(true)
                .into_any_element(),
            _ => SecondaryButton::new(("pair", place), t!("bluetooth.pair"))
                .on_click(self.ask(Request::Pair(device.id.clone())))
                .into_any_element(),
        };
        thing(Self::picture(device), device.name.clone(), detail, end, cx)
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bluetooth = self.bluetooth.read(cx);
        let state = &bluetooth.state;
        if !state.present {
            return v_flex().child(note(t!("bluetooth.missing"), cx));
        }
        let switch = |id: &'static str, on: bool, request: fn(bool) -> Request| {
            let bluetooth = self.bluetooth.clone();
            let switch = Switch::new(id)
                .checked(on)
                .on_click(move |on, _, cx| bluetooth.read(cx).ask(request(*on)));
            halo(id, switch, cx)
        };
        let mut first = vec![LabeledRow::new(
            t!("bluetooth.title"),
            switch("enabled", state.enabled, Request::Enable),
        )];
        if state.enabled {
            first.push(
                LabeledRow::new(
                    t!("bluetooth.visible"),
                    switch("visible", state.visible, Request::Show),
                )
                .description(t!("bluetooth.visible_about")),
            );
        }
        let own = state.devices.iter().enumerate();
        let own: Vec<_> = own
            .map(|(place, device)| self.own(place, device, cx))
            .collect();
        let near = state.near.iter().enumerate();
        let near: Vec<_> = near
            .map(|(place, device)| self.near(place, device, state.asks.as_ref(), cx))
            .collect();
        let palette = cx.palette();
        let title = h_flex()
            .justify_between()
            .child(part_title(t!("bluetooth.near"), cx))
            .when(state.looking, |title| {
                title.child(
                    div()
                        .text_size(px(metrics::PANEL_SECTION_TEXT))
                        .text_color(palette.fg_muted)
                        .child(t!("bluetooth.looking").into_owned()),
                )
            });
        v_flex()
            .gap(px(18.0))
            .child(part(t!("bluetooth.title"), first, cx))
            .when(!own.is_empty(), |page| {
                page.child(part(t!("bluetooth.yours"), own, cx))
            })
            .when(state.enabled, |page| {
                page.child(
                    v_flex()
                        .gap(px(6.0))
                        .child(title)
                        .child(match near.is_empty() {
                            true => note(t!("bluetooth.near_none"), cx),
                            false => rows(near, cx),
                        }),
                )
            })
    }
}
