//! The panel of the Wi-Fi: its switch and the networks around.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{
    IconButton, PrimaryButton, SecondaryButton, edit_menu_area, input_halo, no_input_menu,
};
use vesper_core::bar::Position;
use vesper_core::wifi::{Ask, Band, Link, Network, Security, Signal, Wifi as State};
use vesper_system::wifi::{Password, Request};

use super::{Wifi, hinted, panel};
use crate::theme::metrics;

pub struct WifiPanel {
    position: Position,
    networks: Entity<Networks>,
}

/// The networks around, each one in its row, and the question for a password. The panel and the settings have it.
pub struct Networks {
    wifi: Entity<Wifi>,
    focus: FocusHandle,
    question: Option<Question>,
    /// What was already answered, until the state asks another thing.
    answered: Option<Ask>,
}

/// The password of a network, in its own row.
struct Question {
    ssid: Vec<u8>,
    /// What the state asks. `None` when the network was only chosen here, and nothing was tried yet.
    ask: Option<Ask>,
    input: Entity<InputState>,
    /// Whether the password can be read.
    shown: bool,
    _typing: Subscription,
}

impl WifiPanel {
    pub fn new(
        position: Position,
        wifi: Entity<Wifi>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let networks = cx.new(|cx| Networks::new(wifi, window, cx));
        let focus = networks.read(cx).focus.clone();
        focus.focus(window, cx);
        cx.observe(&networks, |_, _, cx| cx.notify()).detach();
        Self { position, networks }
    }
}

impl Networks {
    pub fn new(wifi: Entity<Wifi>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        cx.observe_in(&wifi, window, |this, _, window, cx| {
            this.follow(window, cx);
            cx.notify();
        })
        .detach();
        wifi.read(cx).ask(Request::Scan);
        let mut this = Self {
            wifi,
            focus,
            question: None,
            answered: None,
        };
        this.follow(window, cx);
        this
    }

    /// Shows the question of the state, or takes it away.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ask = self.wifi.read(cx).state.asks.clone();
        if ask.is_some() && ask == self.answered {
            return;
        }
        self.answered = None;
        let shown = self.question.as_ref().map(|question| &question.ask);
        match (ask, shown) {
            (Some(ask), shown) if shown != Some(&Some(ask.clone())) => {
                self.open(ask.ssid.clone(), Some(ask), window, cx);
            }
            (None, Some(Some(_))) => self.close(window, cx),
            _ => {}
        }
    }

    fn open(
        &mut self,
        ssid: Vec<u8>,
        ask: Option<Ask>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(t!("wifi.password").into_owned())
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        let typing = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => this.connect(window, cx),
            _ => {}
        });
        self.question = Some(Question {
            ssid,
            ask,
            input,
            shown: false,
            _typing: typing,
        });
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.question = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// The network was chosen.
    fn choose(&mut self, network: &Network, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel(window, cx);
        let ssid = network.ssid.clone();
        // Before anything else, so the network in use is not left for nothing.
        if network.needs_password() {
            return self.open(ssid, None, window, cx);
        }
        self.wifi.read(cx).ask(Request::Connect(ssid, None));
    }

    /// The password as it is now, when it may be the one of its network.
    fn password(&self, cx: &App) -> Option<Password> {
        let question = self.question.as_ref()?;
        let networks = &self.wifi.read(cx).state.networks;
        let network = networks.iter().find(|one| one.ssid == question.ssid)?;
        let password = question.input.read(cx).value();
        let password = (!password.is_empty()).then_some(password)?;
        let fits = network.may_be(&password);
        fits.then(|| Password(password.to_string()))
    }

    fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(password) = self.password(cx) else {
            return;
        };
        let Some(question) = self.question.take() else {
            return;
        };
        self.answered = question.ask.clone();
        self.wifi.read(cx).ask(match question.ask {
            Some(_) => Request::Give(password),
            None => Request::Connect(question.ssid, Some(password)),
        });
        self.close(window, cx);
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self.question.take() else {
            return;
        };
        if question.ask.is_some() {
            self.answered = question.ask;
            self.wifi.read(cx).ask(Request::Cancel);
        }
        self.close(window, cx);
    }

    /// The row of a network with the field for its password.
    fn question(
        &self,
        question: &Question,
        network: &Network,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let wrong = question.ask.as_ref().is_some_and(|ask| ask.wrong > 0);
        let (edge, halo) = match wrong {
            true => (palette.danger, palette.error_halo),
            false => (palette.accent, palette.focus_halo),
        };
        let (eye, label) = match question.shown {
            true => (IconName::EyeOff, t!("wifi.hide")),
            false => (IconName::Eye, t!("wifi.show")),
        };
        let field = h_flex()
            .h(px(metrics::PASSWORD_FIELD))
            .pl(px(10.0))
            .pr(px(3.0))
            .gap(px(4.0))
            .rounded(px(metrics::RADIUS_SM))
            .border_1()
            .border_color(edge)
            .bg(palette.bg)
            .shadow(input_halo(halo))
            .child(
                edit_menu_area(&question.input).flex_1().min_w_0().child(
                    Input::new(&question.input)
                        .context_menu(no_input_menu())
                        .appearance(false)
                        .text_size(px(metrics::PANEL_TEXT))
                        .p_0(),
                ),
            )
            .child(hinted::button(
                "eye",
                IconButton::new("button", eye)
                    .box_size(28.0)
                    .icon_size(16.0)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(question) = &mut this.question {
                            question.shown = !question.shown;
                            let masked = !question.shown;
                            question.input.update(cx, |input, cx| {
                                input.set_masked(masked, window, cx);
                                input.focus(window, cx);
                            });
                            cx.notify();
                        }
                    })),
                label,
            ));
        let buttons = h_flex()
            .justify_end()
            .gap(px(8.0))
            .child(
                SecondaryButton::new("cancel", t!("wifi.cancel").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| this.cancel(window, cx))),
            )
            .child(
                PrimaryButton::new("connect", t!("wifi.connect").into_owned())
                    .disabled(self.password(cx).is_none())
                    .on_click(cx.listener(|this, _, window, cx| this.connect(window, cx))),
            );
        let error = wrong.then(|| {
            div()
                .id("wrong")
                .role(Role::Alert)
                .text_size(px(metrics::PANEL_SECTION_TEXT))
                .text_color(palette.danger)
                .child(t!("wifi.wrong").into_owned())
        });
        v_flex()
            .border_1()
            .border_color(palette.border)
            .rounded(px(metrics::RADIUS_MD))
            .bg(palette.raised)
            .child(
                h_flex()
                    .h(px(metrics::PANEL_ROW))
                    .px(px(metrics::PANEL_PADDING))
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_none()
                            .text_color(palette.fg_muted)
                            .child(signal_icon(network.signal, metrics::PANEL_ICON)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(network.name()))
                    .child(lock(cx)),
            )
            .child(
                v_flex()
                    .px(px(10.0))
                    .pt(px(4.0))
                    .pb(px(10.0))
                    .gap(px(10.0))
                    .child(field)
                    .children(error)
                    .child(buttons),
            )
    }

    fn network(&self, index: usize, network: &Network, cx: &Context<Self>) -> AnyElement {
        let question = self.question.as_ref();
        if let Some(question) = question.filter(|question| question.ssid == network.ssid) {
            return self.question(question, network, cx).into_any_element();
        }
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
            return row.into_any_element();
        }
        let end = match network.security {
            Security::Open => panel::end(t!("wifi.open"), cx).into_any_element(),
            Security::Password(_) | Security::Account => lock(cx).into_any_element(),
        };
        let network = network.clone();
        let choose = cx.listener(move |this, _, window, cx| this.choose(&network, window, cx));
        row.child(end).on_click(choose).into_any_element()
    }
}

fn lock(cx: &App) -> Icon {
    Icon::new(IconName::Lock)
        .with_size(px(metrics::PANEL_END_ICON))
        .text_color(cx.palette().fg_muted)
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
pub fn status_icon(wifi: &State, size: f32) -> AnyElement {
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

/// Why there are no networks, when there are none.
fn empty(state: &State) -> Option<String> {
    let text = match (state.blocked, state.enabled) {
        (true, _) => t!("wifi.blocked"),
        (_, false) => t!("wifi.off"),
        _ if state.networks.is_empty() => t!("wifi.none"),
        _ => return None,
    };
    Some(text.into_owned())
}

/// The switch of the Wi-Fi.
pub fn switch(wifi: &Entity<Wifi>, cx: &App) -> AnyElement {
    let (state, wifi) = (&wifi.read(cx).state, wifi.clone());
    let change = move |on, cx: &mut App| wifi.read(cx).ask(Request::Enable(on));
    let title = t!("wifi.title").into_owned();
    panel::switch(title, state.enabled, state.blocked, cx, change).into_any_element()
}

impl Networks {
    /// The network in use, and then `most` of the others. It also says whether there are more.
    pub fn list(&self, most: usize, cx: &Context<Self>) -> (AnyElement, bool) {
        let state = &self.wifi.read(cx).state;
        let used = usize::from(state.current().is_some());
        let more = state.networks.len() > used + most;
        let mut rows = state
            .networks
            .iter()
            .enumerate()
            .map(|(index, network)| self.network(index, network, cx));
        let current: Vec<_> = rows.by_ref().take(used).collect();
        let others: Vec<_> = rows.take(most).collect();
        let list = v_flex()
            .gap(px(metrics::PANEL_ROW_GAP))
            .children(current)
            .when(!others.is_empty(), |content| {
                let name = match used {
                    0 => t!("wifi.networks"),
                    _ => t!("wifi.others"),
                };
                content.child(panel::section(name, cx)).children(others)
            })
            .children(empty(state).map(|text| panel::note(text, cx)));
        (list.into_any_element(), more)
    }
}

impl Render for WifiPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = t!("wifi.title").into_owned();
        let switch = switch(&self.networks.read(cx).wifi, cx);
        let focus = self.networks.read(cx).focus.clone();
        let networks = &self.networks;
        let (list, _) = networks.update(cx, |networks, cx| networks.list(usize::from(u8::MAX), cx));
        panel::frame(title, switch, list, self.position, &focus, cx)
    }
}
