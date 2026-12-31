//! The panel of the Wi-Fi: its switch and the networks around.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use vesper_core::bar::Position;
use vesper_core::wifi::{Band, Link, Network, Signal, Wifi as State};
use vesper_system::wifi::Request;

use super::{Wifi, panel};
use crate::theme::metrics;

pub struct WifiPanel {
    position: Position,
    wifi: Entity<Wifi>,
    focus: FocusHandle,
}

impl WifiPanel {
    pub fn new(
        position: Position,
        wifi: Entity<Wifi>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.observe(&wifi, |_, _, cx| cx.notify()).detach();
        wifi.read(cx).ask(Request::Scan);
        Self {
            position,
            wifi,
            focus,
        }
    }

    fn network(&self, index: usize, network: &Network, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let band = match network.band {
            Band::Ghz2 => t!("wifi.band_2"),
            Band::Ghz5 => t!("wifi.band_5"),
            Band::Ghz6 => t!("wifi.band_6"),
        };
        let detail = match network.link {
            Link::None => None,
            Link::Connecting => Some(t!("wifi.connecting").into_owned()),
            Link::Connected => Some(t!("wifi.connected", band = band).into_owned()),
        };
        let icon = signal_icon(network.signal, metrics::PANEL_ICON);
        let used = network.link == Link::Connected;
        let row = panel::row(("network", index), icon, &network.name(), detail, used, cx);
        if network.link != Link::None {
            return row;
        }
        let (wifi, ssid) = (self.wifi.clone(), network.ssid.clone());
        let end = match network.secured {
            true => Icon::new(IconName::Lock)
                .with_size(px(metrics::PANEL_END_ICON))
                .text_color(palette.fg_muted)
                .into_any_element(),
            false => panel::end(t!("wifi.open"), cx).into_any_element(),
        };
        row.child(end)
            .on_click(move |_, _, cx| wifi.read(cx).ask(Request::Connect(ssid.clone())))
    }
}

/// The waves of a signal over the ones of a full one.
fn signal_icon(signal: Signal, size: f32) -> Div {
    let icon = |icon| Icon::new(icon).with_size(px(size));
    let own = match signal {
        Signal::Lowest => IconName::WifiZero,
        Signal::Low => IconName::WifiLow,
        Signal::Good => IconName::WifiHigh,
        Signal::Full => IconName::Wifi,
    };
    div()
        .relative()
        .size(px(size))
        .child(
            div()
                .absolute()
                .opacity(metrics::SIGNAL_REST_OPACITY)
                .child(icon(IconName::Wifi)),
        )
        .child(div().absolute().child(icon(own)))
}

/// The icon of the bar.
pub fn status_icon(wifi: &State) -> AnyElement {
    let size = metrics::STATUS_ICON;
    match wifi.current() {
        _ if !wifi.enabled => Icon::new(IconName::WifiOff)
            .with_size(px(size))
            .into_any_element(),
        Some(network) if network.link == Link::Connected => {
            signal_icon(network.signal, size).into_any_element()
        }
        _ => div()
            .opacity(metrics::MUTED_OPACITY)
            .child(Icon::new(IconName::Wifi).with_size(px(size)))
            .into_any_element(),
    }
}

impl Render for WifiPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.wifi.read(cx).state;
        let title = t!("wifi.title").into_owned();
        let wifi = self.wifi.clone();
        let switch = panel::switch(
            title.clone(),
            state.enabled,
            state.blocked,
            cx,
            move |on, cx| {
                wifi.read(cx).ask(Request::Enable(on));
            },
        );
        let used = usize::from(state.current().is_some());
        let mut rows = state
            .networks
            .iter()
            .enumerate()
            .map(|(index, network)| self.network(index, network, cx));
        let current: Vec<_> = rows.by_ref().take(used).collect();
        let others: Vec<_> = rows.collect();
        let empty = match (state.blocked, state.enabled) {
            (true, _) => Some(t!("wifi.blocked")),
            (_, false) => Some(t!("wifi.off")),
            _ if state.networks.is_empty() => Some(t!("wifi.none")),
            _ => None,
        };
        let content = v_flex()
            .gap(px(metrics::PANEL_ROW_GAP))
            .children(current)
            .when(!others.is_empty(), |content| {
                let name = match used {
                    0 => t!("wifi.networks"),
                    _ => t!("wifi.others"),
                };
                content.child(panel::section(name, cx)).children(others)
            })
            .children(empty.map(|text| panel::note(text, cx)));
        panel::frame(title, switch, content, self.position, &self.focus, cx)
    }
}
