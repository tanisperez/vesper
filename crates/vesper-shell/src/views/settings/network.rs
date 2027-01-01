//! The page of the network: the Wi-Fi, the cable, the connection in use and the private networks.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{IconButton, LabeledRow, PrimaryButton, SecondaryButton, StatusBadge};
use telaio_ui::{PaletteExt as _, Tone};
use vesper_core::network::{self, Current};
use vesper_system::network::{Change, Request};
use vesper_system::wifi::{Password, Request as WifiRequest};
use vesper_system::{bluetooth, network as service};

use super::controls::{Choice, halo};
use super::{note, part, part_title, thing};
use crate::theme::metrics;
use crate::views::wifi::{self, Networks};
use crate::views::{Bluetooth, Network, Shared, Wifi, field, hinted};

/// What the search of the settings finds here.
pub const WORDS: [&str; 9] = [
    "wifi.title",
    "network.hidden",
    "network.cable",
    "network.automatic",
    "network.metered",
    "network.address",
    "network.servers",
    "network.vpn",
    "network.airplane",
];

/// How many networks are there before the button that shows the rest.
const FEW: usize = 5;

const BY_ITSELF: &str = "automatic";
const BY_HAND: &str = "manual";

/// A network that does not say its name.
struct Hidden {
    name: Entity<InputState>,
    password: Entity<InputState>,
}

pub struct Page {
    wifi: Entity<Wifi>,
    bluetooth: Entity<Bluetooth>,
    networks: Entity<Networks>,
    /// Only while the page lives.
    network: Entity<Network>,
    all: bool,
    hidden: Option<Hidden>,
    /// The connection that the fields show.
    shown: Option<Current>,
    address_choice: Entity<Choice>,
    servers_choice: Entity<Choice>,
    /// What the lists say, which is not done until the fields are right.
    address_by_hand: bool,
    servers_by_hand: bool,
    address: Entity<InputState>,
    gateway: Entity<InputState>,
    servers: Entity<InputState>,
}

impl Page {
    /// None without the services of the bar.
    pub fn new(window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let shared = cx.try_global::<Shared>()?.clone();
        Some(cx.new(|cx| {
            let (wifi, bluetooth) = (shared.wifi, shared.bluetooth);
            let network = cx.new(|cx| Network::new(service::run, cx));
            let networks = cx.new(|cx| Networks::new(wifi.clone(), window, cx));
            cx.observe(&wifi, |_, _, cx| cx.notify()).detach();
            cx.observe(&bluetooth, |_, _, cx| cx.notify()).detach();
            cx.observe(&networks, |_, _, cx| cx.notify()).detach();
            cx.observe_in(&network, window, |page: &mut Self, _, window, cx| {
                page.follow(window, cx);
                cx.notify();
            })
            .detach();
            let own = cx.entity().downgrade();
            let choice = |id,
                          change: fn(&mut Self, bool, &mut Context<Self>),
                          window: &mut _,
                          cx: &mut App| {
                let own = own.clone();
                let change = move |value: &str, _: &mut Window, cx: &mut App| {
                    let by_hand = value == BY_HAND;
                    let _ = own.update(cx, |page, cx| change(page, by_hand, cx));
                };
                Choice::free(id, false, change, window, cx)
            };
            let mut input = || {
                let input = cx.new(|cx| InputState::new(window, cx));
                cx.subscribe_in(&input, window, |_, _, event, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
                .detach();
                input
            };
            let (address, gateway, servers) = (input(), input(), input());
            Self {
                address_choice: choice("address", Self::address_by, window, cx),
                servers_choice: choice("servers", Self::servers_by, window, cx),
                wifi,
                bluetooth,
                networks,
                network,
                all: false,
                hidden: None,
                shown: None,
                address_by_hand: false,
                servers_by_hand: false,
                address,
                gateway,
                servers,
            }
        }))
    }

    /// Writes the fields again when the connection is another.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.network.read(cx).state.current.clone() else {
            self.shown = None;
            return;
        };
        // The switches do not clear what the user is writing.
        let same = |old: &Current| {
            let other = Current {
                automatic: current.automatic,
                metered: current.metered,
                ..old.clone()
            };
            other == current
        };
        if self.shown.as_ref().is_some_and(same) {
            return;
        }
        for (input, text) in [
            (&self.address, current.address.clone()),
            (&self.gateway, current.gateway.clone()),
            (&self.servers, current.servers.join(", ")),
        ] {
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
        self.address_by_hand = current.fixed;
        self.servers_by_hand = current.own_servers;
        for (choice, by_hand) in [
            (&self.address_choice, current.fixed),
            (&self.servers_choice, current.own_servers),
        ] {
            let offered = vec![
                (BY_ITSELF.to_string(), t!("network.by_itself").into_owned()),
                (BY_HAND.to_string(), t!("network.by_hand").into_owned()),
            ];
            let now = if by_hand { BY_HAND } else { BY_ITSELF };
            choice.update(cx, |choice, cx| choice.show(offered, Some(now), window, cx));
        }
        self.shown = Some(current);
    }

    fn change(&self, change: Change, cx: &App) {
        let network = self.network.read(cx);
        if let Some(current) = &network.state.current {
            network.ask(Request::Change {
                id: current.id.clone(),
                card: current.card.clone(),
                change,
            });
        }
    }

    fn address_by(&mut self, by_hand: bool, cx: &mut Context<Self>) {
        self.address_by_hand = by_hand;
        let fixed = self.shown.as_ref().is_some_and(|current| current.fixed);
        if !by_hand && fixed {
            self.change(Change::Address(None), cx);
        }
        cx.notify();
    }

    fn servers_by(&mut self, by_hand: bool, cx: &mut Context<Self>) {
        self.servers_by_hand = by_hand;
        let own = self
            .shown
            .as_ref()
            .is_some_and(|current| current.own_servers);
        if !by_hand && own {
            self.change(Change::Servers(Vec::new()), cx);
        }
        cx.notify();
    }

    /// The address and the gateway of the fields, when they are right and others than now.
    fn new_address(&self, cx: &App) -> Option<(String, String)> {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let (address, gateway) = (text(&self.address), text(&self.gateway));
        let shown = self.shown.as_ref()?;
        let same = shown.fixed && shown.address == address && shown.gateway == gateway;
        let right = network::is_address(&address) && network::is_gateway(&gateway);
        (right && !same).then_some((address, gateway))
    }

    fn new_servers(&self, cx: &App) -> Option<Vec<std::net::IpAddr>> {
        let servers = network::servers(&self.servers.read(cx).value())?;
        let shown = self.shown.as_ref()?;
        let names: Vec<_> = servers.iter().map(ToString::to_string).collect();
        let same = shown.own_servers && shown.servers == names;
        (!servers.is_empty() && !same).then_some(servers)
    }

    fn apply_address(&mut self, cx: &mut Context<Self>) {
        let Some(address) = self.new_address(cx) else {
            return;
        };
        // With a fixed address the network says no servers, and then no name is found.
        let own = self
            .shown
            .as_ref()
            .is_some_and(|current| current.own_servers);
        if !own && let Some(servers) = network::servers(&self.servers.read(cx).value()) {
            self.change(Change::Servers(servers), cx);
        }
        self.change(Change::Address(Some(address)), cx);
    }

    fn open_hidden(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("network.hidden_name").into_owned())
        });
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(t!("network.hidden_password").into_owned())
        });
        for input in [&name, &password] {
            cx.subscribe_in(input, window, |page, _, event, _, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => page.enter_hidden(cx),
                _ => {}
            })
            .detach();
        }
        name.update(cx, |input, cx| input.focus(window, cx));
        self.hidden = Some(Hidden { name, password });
        cx.notify();
    }

    /// The name and the password of the hidden network, when they can be.
    fn hidden_network(&self, cx: &App) -> Option<(Vec<u8>, Option<Password>)> {
        let hidden = self.hidden.as_ref()?;
        let name = hidden.name.read(cx).value().to_string().into_bytes();
        let password = hidden.password.read(cx).value().to_string();
        let right = password.is_empty() || password.chars().count() >= 8;
        let password = (!password.is_empty()).then_some(Password(password));
        (right && (1..=32).contains(&name.len())).then_some((name, password))
    }

    fn enter_hidden(&mut self, cx: &mut Context<Self>) {
        if let Some((name, password)) = self.hidden_network(cx) {
            self.wifi.read(cx).ask(WifiRequest::Hidden(name, password));
            self.hidden = None;
            cx.notify();
        }
    }

    fn add_vpn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |page, cx| {
            let file = match asked.await {
                Ok(Ok(Some(files))) => files.into_iter().next(),
                Ok(Err(error)) => {
                    log::warn!("the file cannot be chosen: {error}");
                    None
                }
                _ => None,
            };
            if let Some(file) = file {
                let _ = page.update(cx, |page, cx| {
                    page.network.read(cx).ask(Request::Add(file));
                });
            }
        })
        .detach();
    }

    fn wifi_part(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let most = if self.all { usize::from(u8::MAX) } else { FEW };
        let (list, more) = self
            .networks
            .update(cx, |networks, cx| networks.list(most, cx));
        let enabled = self.wifi.read(cx).state.enabled;
        let edge = || div().border_t_1().border_color(palette.border);
        let more = more.then(|| {
            div()
                .pt(px(8.0))
                .child(
                    SecondaryButton::new("more", t!("network.more")).on_click(cx.listener(
                        |page, _, _, cx| {
                            page.all = true;
                            cx.notify();
                        },
                    )),
                )
        });
        let hidden = match &self.hidden {
            None => {
                let open = SecondaryButton::new("hidden", t!("wifi.connect"))
                    .on_click(cx.listener(|page, _, window, cx| page.open_hidden(window, cx)));
                LabeledRow::new(t!("network.hidden"), open)
                    .description(t!("network.hidden_about"))
                    .into_any_element()
            }
            Some(hidden) => {
                let width = metrics::SETTINGS_LIST;
                h_flex()
                    .gap(px(8.0))
                    .child(field::plain(&hidden.name, width, window, cx))
                    .child(field::plain(&hidden.password, width, window, cx))
                    .child(div().flex_1())
                    .child(
                        SecondaryButton::new("not-hidden", t!("wifi.cancel")).on_click(
                            cx.listener(|page, _, _, cx| {
                                page.hidden = None;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        PrimaryButton::new("enter-hidden", t!("wifi.connect"))
                            .disabled(self.hidden_network(cx).is_none())
                            .on_click(cx.listener(|page, _, _, cx| page.enter_hidden(cx))),
                    )
                    .into_any_element()
            }
        };
        let row = || {
            v_flex()
                .min_h(px(metrics::SETTINGS_ROW))
                .justify_center()
                .px(px(16.0))
                .py(px(8.0))
        };
        let switch = LabeledRow::new(t!("wifi.title"), wifi::switch(&self.wifi, cx));
        v_flex()
            .gap(px(6.0))
            .child(part_title(t!("wifi.title"), cx))
            .child(
                v_flex()
                    .bg(palette.raised)
                    .border_1()
                    .border_color(palette.border)
                    .rounded(px(metrics::RADIUS_LG))
                    .child(row().child(switch))
                    .child(edge().p(px(8.0)).child(list).children(more))
                    .when(enabled, |card| {
                        card.child(
                            row()
                                .border_t_1()
                                .border_color(palette.border)
                                .child(hidden),
                        )
                    }),
            )
            .into_any_element()
    }

    fn current_part(
        &self,
        current: &Current,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let switch = |id: &'static str, on: bool, change: fn(bool) -> Change| {
            let switch = Switch::new(id)
                .checked(on)
                .on_click(cx.listener(move |page, on, _, cx| page.change(change(*on), cx)));
            halo(id, switch, cx)
        };
        let apply = |id: &'static str, ready: bool| {
            SecondaryButton::new(id, t!("network.apply")).disabled(!ready)
        };
        let width = metrics::SETTINGS_LIST;
        let mut lines = vec![
            LabeledRow::new(
                t!("network.automatic"),
                switch("automatic", current.automatic, Change::Automatic),
            ),
            LabeledRow::new(
                t!("network.metered"),
                switch("metered", current.metered, Change::Metered),
            )
            .description(t!("network.metered_about")),
            LabeledRow::new(t!("network.address"), self.address_choice.clone())
                .description(current.address.clone()),
        ];
        if self.address_by_hand {
            let ready = self.new_address(cx).is_some();
            let button = apply("apply-address", ready)
                .on_click(cx.listener(|page, _, _, cx| page.apply_address(cx)));
            let gateway = h_flex().gap(px(8.0)).child(button).child(field::plain(
                &self.gateway,
                width,
                window,
                cx,
            ));
            lines.extend([
                LabeledRow::new(
                    t!("network.own_address"),
                    field::plain(&self.address, width, window, cx),
                )
                .description(t!("network.own_address_about")),
                LabeledRow::new(t!("network.gateway"), gateway),
            ]);
        }
        lines.push(
            LabeledRow::new(t!("network.servers"), self.servers_choice.clone())
                .description(current.servers.join(", ")),
        );
        if self.servers_by_hand {
            let servers = self.new_servers(cx);
            let button = apply("apply-servers", servers.is_some()).on_click(cx.listener(
                |page, _, _, cx| {
                    if let Some(servers) = page.new_servers(cx) {
                        page.change(Change::Servers(servers), cx);
                    }
                },
            ));
            let servers = h_flex().gap(px(8.0)).child(button).child(field::plain(
                &self.servers,
                width,
                window,
                cx,
            ));
            lines.push(
                LabeledRow::new(t!("network.own_servers"), servers)
                    .description(t!("network.own_servers_about")),
            );
        }
        part(current.name.clone(), lines, cx)
    }

    fn more_part(&self, cx: &mut Context<Self>) -> AnyElement {
        let icon = |icon| Icon::new(icon).with_size(px(metrics::PANEL_ICON));
        let add = SecondaryButton::new("add-vpn", t!("network.add"))
            .on_click(cx.listener(|page, _, window, cx| page.add_vpn(window, cx)));
        let mut lines = vec![
            LabeledRow::new(t!("network.vpn"), add)
                .description(t!("network.vpn_about"))
                .into_any_element(),
        ];
        for (place, vpn) in self.network.read(cx).state.vpns.iter().enumerate() {
            let (id, network) = (vpn.id.clone(), self.network.clone());
            let switch = Switch::new(("vpn", place))
                .checked(vpn.on || vpn.busy)
                .disabled(vpn.busy)
                .on_click(move |on, _, cx| network.read(cx).ask(Request::Turn(id.clone(), *on)));
            let (id, network) = (vpn.id.clone(), self.network.clone());
            let delete = IconButton::new("button", IconName::Trash)
                .on_click(move |_, _, cx| network.read(cx).ask(Request::Delete(id.clone())));
            let end = h_flex()
                .gap(px(10.0))
                .child(hinted::button(
                    ("delete-vpn", place),
                    delete,
                    t!("network.delete"),
                ))
                .child(switch);
            let detail = vpn.busy.then(|| t!("wifi.connecting").into_owned());
            lines.push(thing(
                icon(IconName::Lock),
                vpn.name.clone(),
                detail,
                end,
                cx,
            ));
        }
        let (wifi, bluetooth) = (&self.wifi.read(cx).state, &self.bluetooth.read(cx).state);
        if wifi.present && !wifi.blocked {
            let off = !wifi.enabled && !bluetooth.enabled;
            let switch = Switch::new("airplane").checked(off).on_click(cx.listener(
                |page, on: &bool, _, cx| {
                    page.wifi.read(cx).ask(WifiRequest::Enable(!on));
                    let request = bluetooth::Request::Enable(!on);
                    page.bluetooth.read(cx).ask(request);
                },
            ));
            lines.push(
                LabeledRow::new(t!("network.airplane"), halo("airplane", switch, cx))
                    .description(t!("network.airplane_about"))
                    .into_any_element(),
            );
        }
        part(t!("network.others"), lines, cx)
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let has_wifi = self.wifi.read(cx).state.present;
        let state = self.network.read(cx).state.clone();
        let cables = state.cables.iter().map(|cable| {
            let badge = match cable.connected {
                true => StatusBadge::new(t!("network.connected")).tone(Tone::Success),
                false => StatusBadge::new(t!("network.not_connected")),
            };
            let detail = match &cable.address {
                Some(address) => format!("{}, {address}", cable.card),
                None => cable.card.clone(),
            };
            let icon = Icon::new(IconName::Cable).with_size(px(metrics::PANEL_ICON));
            thing(icon, t!("network.cable"), Some(detail), badge, cx)
        });
        let cables: Vec<_> = cables.collect();
        v_flex()
            .gap(px(18.0))
            .when(has_wifi, |page| page.child(self.wifi_part(window, cx)))
            .when(!cables.is_empty(), |page| {
                page.child(part(t!("network.cable"), cables, cx))
            })
            .children(
                state
                    .current
                    .as_ref()
                    .map(|current| self.current_part(current, window, cx)),
            )
            .child(self.more_part(cx))
            .children(state.problem.map(|problem| {
                div()
                    .id("problem")
                    .role(Role::Alert)
                    .text_size(px(metrics::PANEL_SECTION_TEXT))
                    .text_color(palette.danger)
                    .child(problem)
            }))
            .when(!has_wifi && state.current.is_none(), |page| {
                page.child(note(t!("network.none"), cx))
            })
    }
}
