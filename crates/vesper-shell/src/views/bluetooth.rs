//! The panel of the Bluetooth: its switch and the paired devices.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use vesper_core::bar::Position;
use vesper_core::bluetooth::{Device, Kind};
use vesper_system::bluetooth::Request;

use super::{Bluetooth, panel};
use crate::theme::metrics;

pub struct BluetoothPanel {
    position: Position,
    bluetooth: Entity<Bluetooth>,
    focus: FocusHandle,
}

pub fn icon(kind: Kind) -> IconName {
    match kind {
        Kind::Headphones => IconName::Headphones,
        Kind::Speaker => IconName::Speaker,
        Kind::Mouse => IconName::Mouse,
        Kind::Keyboard => IconName::Keyboard,
        Kind::Gamepad => IconName::Gamepad2,
        Kind::Phone => IconName::Smartphone,
        Kind::Computer => IconName::Laptop,
        Kind::Other => IconName::Bluetooth,
    }
}

impl BluetoothPanel {
    pub fn new(
        position: Position,
        bluetooth: Entity<Bluetooth>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.observe(&bluetooth, |_, _, cx| cx.notify()).detach();
        Self {
            position,
            bluetooth,
            focus,
        }
    }

    fn device(&self, device: &Device, cx: &App) -> impl IntoElement + use<> {
        let icon = icon(device.kind);
        let detail = match (device.connected, device.battery) {
            (true, _) if device.busy => Some(t!("bluetooth.disconnecting")),
            (true, Some(battery)) => Some(t!("bluetooth.battery", percent = battery)),
            (true, None) => Some(t!("bluetooth.connected")),
            (false, _) => None,
        };
        let id = SharedString::from(device.id.clone());
        let icon = Icon::new(icon).with_size(px(metrics::PANEL_ICON));
        let detail = detail.map(|detail| detail.into_owned());
        let row = panel::row(id, icon, &device.name, detail, device.connected, cx);
        let row = match (device.connected, device.busy) {
            (false, true) => row.child(panel::end(t!("bluetooth.connecting"), cx)),
            (false, false) => row.child(panel::end(t!("bluetooth.connect"), cx)),
            (true, _) => row,
        };
        if device.busy {
            return row;
        }
        let bluetooth = self.bluetooth.clone();
        let request = match device.connected {
            true => Request::Disconnect(device.id.clone()),
            false => Request::Connect(device.id.clone()),
        };
        row.on_click(move |_, _, cx| bluetooth.read(cx).ask(request.clone()))
    }
}

impl Render for BluetoothPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.bluetooth.read(cx).state;
        let title = t!("bluetooth.title").into_owned();
        let bluetooth = self.bluetooth.clone();
        let switch = panel::switch(title.clone(), state.enabled, false, cx, move |on, cx| {
            bluetooth.read(cx).ask(Request::Enable(on));
        });
        let connected = state.connected().map(|device| self.device(device, cx));
        let others: Vec<_> = state
            .devices
            .iter()
            .filter(|device| !device.connected)
            .map(|device| self.device(device, cx))
            .collect();
        let empty = match state.enabled {
            false => Some(t!("bluetooth.off")),
            true if state.devices.is_empty() => Some(t!("bluetooth.none")),
            true => None,
        };
        let content = v_flex()
            .gap(px(metrics::PANEL_ROW_GAP))
            .children(connected)
            .when(!others.is_empty(), |content| {
                content
                    .child(panel::section(t!("bluetooth.paired"), cx))
                    .children(others)
            })
            .children(empty.map(|text| panel::note(text, cx)));
        panel::frame(title, switch, content, self.position, &self.focus, cx)
    }
}
