//! The lock and the login. The first screen has everything, and the others only the wallpaper and the time.

use std::time::Duration;

use chrono::{DateTime, Local, Timelike as _};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{IconButton, edit_menu_area, input_halo, no_input_menu};
use vesper_core::clock;
use vesper_core::entry::{Refused, User};
use vesper_core::link::Waiting;
use vesper_core::wifi::Link;
use vesper_system::session::{self, Request};
use vesper_system::{login, password};

use super::wallpaper::wallpaper;
use super::{Faces, Power, Wifi, bar, hinted, wifi};
use crate::state::gate::{self, Gate, Kind, Step};
use crate::state::settings::Settings;
use crate::state::{date, locale};
use crate::theme::metrics;

/// The password goes away when nobody has touched it for this long.
const FORGOTTEN: Duration = Duration::from_secs(30);
/// The applications whose notices are on the lock.
const APPLICATIONS: usize = 4;

/// Somebody may enter.
pub struct Entered;

/// What all the screens share.
pub struct State {
    pub gate: Gate,
    pub waiting: Vec<Waiting>,
    pub keyboard: Option<String>,
    pub faces: Option<Entity<Faces>>,
    wifi: Entity<Wifi>,
    power: Entity<Power>,
    now: DateTime<Local>,
    _time: Task<()>,
}

impl EventEmitter<Entered> for State {}

impl State {
    pub fn new(
        gate: Gate,
        wifi: Entity<Wifi>,
        power: Entity<Power>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&wifi, |_, _, cx| cx.notify()).detach();
        cx.observe(&power, |_, _, cx| cx.notify()).detach();
        let time = cx.spawn(async move |this, cx| {
            loop {
                let now = Local::now();
                let wait = clock::until_next_minute(now.second(), now.nanosecond());
                cx.background_executor().timer(wait).await;
                let updated = this.update(cx, |this, cx| {
                    this.now = Local::now();
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        });
        Self {
            gate,
            waiting: Vec::new(),
            keyboard: None,
            faces: None,
            wifi,
            power,
            now: Local::now(),
            _time: time,
        }
    }

    pub fn wait(&mut self, waiting: Vec<Waiting>, cx: &mut Context<Self>) {
        self.waiting = waiting;
        self.find_faces(cx);
        cx.notify();
    }

    pub fn find_faces(&mut self, cx: &mut Context<Self>) {
        if let Some(faces) = &self.faces {
            let names = self
                .waiting
                .iter()
                .map(|waiting| waiting.application.as_str());
            faces.update(cx, |faces, cx| faces.find(names, cx));
        }
    }

    /// Looks at the password out of the window's thread, as it takes some seconds when it is wrong.
    fn check(&mut self, password: String, cx: &mut Context<Self>) {
        if !self.gate.check(&password) {
            return;
        }
        cx.notify();
        let user = self.gate.users[self.gate.user].clone();
        let session = self.gate.sessions.get(self.gate.session).cloned();
        let checked = cx.background_executor().spawn(async move {
            match session {
                Some(session) => login::enter(&user, &password, &session),
                None => password::check(&user.login, &password),
            }
        });
        cx.spawn(async move |this, cx| {
            let checked = checked.await;
            let _ = this.update(cx, |this, cx| {
                match checked {
                    Ok(()) => cx.emit(Entered),
                    Err(why) => this.gate.refuse(why),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

pub struct GateView {
    state: Entity<State>,
    /// Only on the first screen.
    asks: Option<Asks>,
}

struct Asks {
    input: Entity<InputState>,
    focus: FocusHandle,
    /// Whether the password can be read.
    shown: bool,
    /// The list of the sessions is open.
    choosing: bool,
    forget: Option<Task<()>>,
    _typing: Subscription,
}

impl GateView {
    pub fn new(
        state: Entity<State>,
        first: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&state, window, |this, state, window, cx| {
            let gate = &state.read(cx).gate;
            let (wrong, asking) = (gate.refused.is_some(), gate.step == Step::Asking);
            if let Some(asks) = this.asks.as_ref().filter(|_| wrong && asking) {
                let input = asks.input.clone();
                if !input.read(cx).value().is_empty() && this.was_refused(cx) {
                    this.clear(window, cx);
                }
                input.update(cx, |input, cx| input.focus(window, cx));
            }
            cx.notify();
        })
        .detach();
        let asks = first.then(|| {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(t!("gate.password").into_owned())
            });
            let typing =
                cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                    InputEvent::Change => this.typed(window, cx),
                    InputEvent::PressEnter { .. } => this.enter(cx),
                    _ => {}
                });
            let focus = cx.focus_handle();
            // A click out of the field does not take the keys from it.
            cx.on_focus(&focus, window, |this, window, cx| {
                let resting = this.state.read(cx).gate.step == Step::Resting;
                if let Some(asks) = this.asks.as_ref().filter(|_| !resting) {
                    asks.input.update(cx, |input, cx| input.focus(window, cx));
                }
            })
            .detach();
            if state.read(cx).gate.step == Step::Resting {
                focus.focus(window, cx);
            } else {
                input.update(cx, |input, cx| input.focus(window, cx));
            }
            Asks {
                input,
                focus,
                shown: false,
                choosing: false,
                forget: None,
                _typing: typing,
            }
        });
        Self { state, asks }
    }

    fn was_refused(&self, cx: &App) -> bool {
        self.state.read(cx).gate.refused.is_some()
    }

    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self
            .password(cx)
            .is_some_and(|password| !password.is_empty());
        if typed && self.was_refused(cx) {
            self.state.update(cx, |state, cx| {
                state.gate.refused = None;
                cx.notify();
            });
        }
        self.forget_later(window, cx);
        cx.notify();
    }

    fn password(&self, cx: &App) -> Option<String> {
        Some(self.asks.as_ref()?.input.read(cx).value().to_string())
    }

    fn enter(&mut self, cx: &mut Context<Self>) {
        if let Some(password) = self.password(cx) {
            self.state.update(cx, |state, cx| state.check(password, cx));
        }
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(asks) = &mut self.asks {
            asks.shown = false;
            asks.input.update(cx, |input, cx| {
                input.set_masked(true, window, cx);
                input.set_value("", window, cx);
            });
        }
    }

    /// The lock asks for the password, and what was typed already is part of it.
    fn wake(&mut self, typed: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let woke = self.state.update(cx, |state, cx| {
            cx.notify();
            state.gate.wake()
        });
        if let Some(asks) = self.asks.as_ref().filter(|_| woke) {
            asks.input.update(cx, |input, cx| {
                input.set_value(typed.unwrap_or_default(), window, cx);
                input.focus(window, cx);
            });
            self.forget_later(window, cx);
        }
    }

    fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear(window, cx);
        let rests = self.state.update(cx, |state, cx| {
            cx.notify();
            state.gate.rest()
        });
        if let Some(asks) = self.asks.as_ref().filter(|_| rests) {
            asks.focus.focus(window, cx);
        }
    }

    fn forget_later(&mut self, window: &Window, cx: &mut Context<Self>) {
        let later = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(FORGOTTEN).await;
            let _ = this.update_in(cx, |this, window, cx| this.rest(window, cx));
        });
        if let Some(asks) = &mut self.asks {
            asks.forget = Some(later);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let resting = self.state.read(cx).gate.step == Step::Resting;
        match key.key.as_str() {
            "escape" if !resting => {
                let choosing = self.asks.as_mut().map(|asks| &mut asks.choosing);
                if choosing.is_some_and(std::mem::take) {
                    cx.notify();
                } else {
                    self.rest(window, cx);
                }
                cx.stop_propagation();
            }
            _ if resting => {
                let typed = key.key_char.clone().filter(|typed| {
                    let modified =
                        key.modifiers.control || key.modifiers.alt || key.modifiers.platform;
                    !modified && !typed.trim().is_empty() && !typed.chars().any(char::is_control)
                });
                self.wake(typed, window, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    fn time(&self, cx: &App) -> impl IntoElement + use<> {
        let now = self.state.read(cx).now;
        v_flex()
            .absolute()
            .left_0()
            .right_0()
            .top(relative(metrics::GATE_TIME_TOP))
            .items_center()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(metrics::GATE_DATE))
                    .font_weight(FontWeight::MEDIUM)
                    .child(date::whole_date(&now, &rust_i18n::locale())),
            )
            .child(
                div()
                    .text_size(px(metrics::GATE_TIME))
                    .line_height(px(metrics::GATE_TIME_LINE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(date::time(&now)),
            )
    }

    fn notices(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let palette = cx.palette();
        let state = self.state.read(cx);
        if state.waiting.is_empty() {
            return None;
        }
        let rows = state.waiting.iter().take(APPLICATIONS).enumerate();
        let rows = rows.map(|(place, waiting)| {
            let faces = state.faces.as_ref().map(|faces| faces.read(cx));
            let face = faces.and_then(|faces| faces.get(&waiting.application));
            let name = faces.and_then(|faces| faces.name(&waiting.application));
            let icon = match face {
                Some(face) => img(face).size(px(metrics::NOTICE_ICON)).into_any_element(),
                None => Icon::new(IconName::Bell)
                    .with_size(px(metrics::NOTICE_ICON))
                    .text_color(palette.fg_muted)
                    .into_any_element(),
            };
            let at = DateTime::from_timestamp(waiting.at, 0);
            h_flex()
                .h(px(metrics::GATE_NOTICE))
                .px(px(metrics::PANEL_PADDING))
                .gap(px(12.0))
                .when(place > 0, |row| {
                    row.border_t_1().border_color(palette.border)
                })
                .child(icon)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(name.unwrap_or_else(|| waiting.application.clone())),
                        )
                        .child(
                            div()
                                .text_size(px(metrics::KEYS_TEXT))
                                .text_color(palette.fg_muted)
                                .truncate()
                                .child(match &waiting.title {
                                    Some(title) if !title.is_empty() => title.clone(),
                                    _ => locale::plural("gate.notice", waiting.count),
                                }),
                        ),
                )
                .children(at.map(|at| {
                    div()
                        .text_size(px(metrics::KEYS_TEXT))
                        .text_color(palette.fg_muted)
                        .child(date::time(&at.with_timezone(&Local)))
                }))
        });
        let list = v_flex()
            .id("notices")
            .role(Role::List)
            .aria_label(t!("gate.notices").into_owned())
            .w(px(metrics::GATE_NOTICES))
            .rounded(px(metrics::RADIUS_LG))
            .border_1()
            .border_color(palette.border_strong)
            .bg(palette.overlay)
            .shadow(palette.shadow.clone())
            .overflow_hidden()
            .children(rows);
        Some(list)
    }

    fn resting(&self, cx: &App) -> Div {
        let palette = cx.palette();
        let wake = h_flex()
            .h(px(30.0))
            .px(px(12.0))
            .gap(px(8.0))
            .rounded(px(metrics::RADIUS_MD))
            .bg(palette.surface.opacity(0.86))
            .text_size(px(12.5))
            .child(Icon::new(IconName::Lock).with_size(px(14.0)))
            .child(t!("gate.wake").into_owned());
        v_flex()
            .items_center()
            .gap(px(32.0))
            .children(self.notices(cx))
            .child(wake)
    }

    fn users(&self, cx: &Context<Self>) -> Div {
        let gate = &self.state.read(cx).gate;
        let users = gate.users.iter().enumerate().map(|(place, user)| {
            if place == gate.user {
                return v_flex()
                    .items_center()
                    .gap(px(14.0))
                    .child(face(user, metrics::GATE_FACE, true, cx))
                    .child(
                        div()
                            .text_size(px(metrics::GATE_NAME))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(user.name.clone()),
                    )
                    .into_any_element();
            }
            v_flex()
                .id(("user", place))
                .role(Role::Button)
                .aria_label(user.name.clone())
                .w(px(120.0))
                .items_center()
                .gap(px(12.0))
                .text_size(px(14.0))
                .child(face(user, metrics::GATE_OTHER_FACE, false, cx))
                .child(div().max_w_full().truncate().child(user.name.clone()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let chosen = this.state.update(cx, |state, cx| {
                        cx.notify();
                        state.gate.choose_user(place)
                    });
                    if chosen {
                        this.clear(window, cx);
                    }
                }))
                .into_any_element()
        });
        h_flex()
            .flex_wrap()
            .justify_center()
            .gap(px(32.0))
            .children(users)
    }

    fn field(&self, asks: &Asks, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let gate = &self.state.read(cx).gate;
        let wrong = matches!(gate.refused, Some(Refused::Password(_)));
        let checking = gate.step == Step::Checking;
        let (edge, halo) = match wrong {
            true => (palette.danger, palette.error_halo),
            false => (palette.accent, palette.focus_halo),
        };
        let empty = asks.input.read(cx).value().is_empty();
        let (eye, label) = match asks.shown {
            true => (IconName::EyeOff, t!("gate.hide")),
            false => (IconName::Eye, t!("gate.show")),
        };
        let eye = IconButton::new("button", eye)
            .box_size(metrics::GATE_BUTTON)
            .icon_size(16.0)
            .on_click(cx.listener(|this, _, window, cx| {
                if let Some(asks) = &mut this.asks {
                    asks.shown = !asks.shown;
                    let masked = !asks.shown;
                    asks.input.update(cx, |input, cx| {
                        input.set_masked(masked, window, cx);
                        input.focus(window, cx);
                    });
                    cx.notify();
                }
            }));
        let eye = hinted::button("eye", eye, label);
        let (bg, fg) = match empty {
            true => (palette.hover, palette.fg_muted),
            false => (palette.accent, palette.accent_fg),
        };
        let enter = div()
            .id("enter")
            .role(Role::Button)
            .aria_label(match checking {
                true => t!("gate.checking").into_owned(),
                false => t!("gate.enter").into_owned(),
            })
            .flex_none()
            .size(px(metrics::GATE_BUTTON))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(metrics::RADIUS_SM))
            .bg(bg)
            .text_color(fg)
            .child(Icon::new(IconName::ArrowRight).with_size(px(16.0)))
            .on_click(cx.listener(|this, _, _, cx| this.enter(cx)));
        h_flex()
            .w(px(metrics::GATE_FIELD))
            .h(px(metrics::GATE_FIELD_HEIGHT))
            .pl(px(14.0))
            .pr(px(4.0))
            .gap(px(4.0))
            .rounded(px(metrics::RADIUS_MD))
            .border_1()
            .border_color(edge)
            .bg(palette.bg)
            .shadow(input_halo(halo))
            .when(checking, |field| field.opacity(metrics::GATE_CHECKING))
            .child(
                edit_menu_area(&asks.input).flex_1().min_w_0().child(
                    Input::new(&asks.input)
                        .context_menu(no_input_menu())
                        .appearance(false)
                        .disabled(checking)
                        .text_size(px(14.0))
                        .p_0(),
                ),
            )
            .children((!empty).then_some(eye))
            .child(enter)
    }

    fn asking(&self, asks: &Asks, window: &Window, cx: &Context<Self>) -> Div {
        let palette = cx.palette();
        let gate = &self.state.read(cx).gate;
        let say = |icon: IconName, text: String, color: Hsla| {
            h_flex()
                .min_h(px(30.0))
                .max_w(px(metrics::GATE_SAID))
                .px(px(12.0))
                .py(px(5.0))
                .gap(px(8.0))
                .rounded(px(metrics::RADIUS_MD))
                .border_1()
                .border_color(palette.border_strong)
                .bg(palette.overlay)
                .text_size(px(12.5))
                .text_color(color)
                .child(Icon::new(icon).with_size(px(14.0)))
                .child(div().min_w_0().child(text))
        };
        let problem = gate.problem(&rust_i18n::locale());
        let problem = problem.map(|text| {
            say(IconName::CircleAlert, text, palette.danger)
                .id("problem")
                .role(Role::Alert)
        });
        let caps = window.capslock().on.then(|| {
            say(
                IconName::TriangleAlert,
                t!("gate.caps").into_owned(),
                palette.warning,
            )
            .id("caps")
            .role(Role::Status)
        });
        v_flex()
            .items_center()
            .gap(px(18.0))
            .child(self.users(cx))
            .child(self.field(asks, cx))
            .child(h_flex().gap(px(8.0)).children(problem).children(caps))
    }

    fn status(&self, cx: &App) -> Option<Div> {
        let state = self.state.read(cx);
        let wifi = &state.wifi.read(cx).state;
        let mut items = Vec::new();
        if let Some(keyboard) = &state.keyboard {
            let icon = Icon::new(IconName::Keyboard).with_size(px(metrics::STATUS_ICON));
            items.push(item(icon.into_any_element(), keyboard.clone()));
        }
        let network = wifi
            .current()
            .filter(|network| network.link == Link::Connected);
        if let Some(network) = network {
            items.push(item(
                wifi::status_icon(wifi, metrics::STATUS_ICON),
                network.name(),
            ));
        }
        if let Some(battery) = state.power.read(cx).state.battery {
            let icon = bar::battery_icon(battery, cx);
            items.push(item(
                icon.into_any_element(),
                format!("{} %", battery.percent),
            ));
        }
        (!items.is_empty()).then(|| cluster(cx).children(items))
    }

    fn action(&self, request: Request, cx: &App) -> Stateful<Div> {
        let (id, icon, name) = match request {
            Request::Suspend => ("suspend", IconName::Moon, t!("gate.suspend")),
            Request::Restart => ("restart", IconName::RotateCcw, t!("gate.restart")),
            Request::TurnOff | Request::Lock | Request::LogOut => {
                ("turn-off", IconName::Power, t!("gate.turn_off"))
            }
        };
        let icon = Icon::new(icon).with_size(px(metrics::STATUS_ICON));
        button(id, item(icon.into_any_element(), name.into_owned()), cx).on_click(
            move |_, _, cx| {
                cx.stop_propagation();
                cx.background_executor()
                    .spawn(session::ask(request))
                    .detach();
            },
        )
    }

    fn sessions(&self, choosing: bool, cx: &Context<Self>) -> Option<Div> {
        let palette = cx.palette();
        let gate = &self.state.read(cx).gate;
        let chosen = gate.sessions.get(gate.session)?;
        let icon = Icon::new(IconName::AppWindow).with_size(px(metrics::STATUS_ICON));
        let current = item(icon.into_any_element(), chosen.name.clone())
            .child(Icon::new(IconName::ChevronDown).with_size(px(14.0)));
        let toggle = button("session", current, cx)
            .aria_label(format!("{}: {}", t!("gate.session"), chosen.name))
            .when(choosing, |button| button.bg(palette.hover))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(asks) = &mut this.asks {
                    asks.choosing = !asks.choosing;
                }
                cx.notify();
            }));
        let rows = gate.sessions.iter().enumerate().map(|(place, session)| {
            let used = place == gate.session;
            h_flex()
                .id(("session", place))
                .role(Role::MenuItemRadio)
                .aria_label(session.name.clone())
                .min_h(px(metrics::GATE_SESSION))
                .px(px(10.0))
                .gap(px(10.0))
                .rounded(px(metrics::RADIUS_SM))
                .map(|row| match used {
                    true => row.bg(palette.accent_subtle),
                    false => row.hover(|style| style.bg(palette.hover)),
                })
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(div().truncate().child(session.name.clone()))
                        .children(session.about.clone().map(|about| {
                            div()
                                .truncate()
                                .text_size(px(11.5))
                                .text_color(palette.fg_muted)
                                .child(about)
                        })),
                )
                .children(used.then(|| {
                    Icon::new(IconName::Check)
                        .with_size(px(16.0))
                        .text_color(palette.accent_text)
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.state.update(cx, |state, cx| {
                        state.gate.session = place;
                        cx.notify();
                    });
                    if let Some(asks) = &mut this.asks {
                        asks.choosing = false;
                        asks.input.update(cx, |input, cx| input.focus(window, cx));
                    }
                    cx.notify();
                }))
        });
        let menu = choosing.then(|| {
            v_flex()
                .id("sessions")
                .role(Role::Menu)
                .absolute()
                .left_0()
                .bottom(px(metrics::GATE_CLUSTER + 8.0))
                .w(px(metrics::GATE_SESSIONS))
                .max_h(px(6.5 * metrics::GATE_SESSION))
                .overflow_y_scroll()
                .p(px(6.0))
                .gap(px(2.0))
                .rounded(px(metrics::RADIUS_LG))
                .border_1()
                .border_color(palette.border_strong)
                .bg(palette.overlay)
                .shadow(palette.shadow.clone())
                .children(rows)
        });
        Some(
            div()
                .relative()
                .child(cluster(cx).child(toggle))
                .children(menu),
        )
    }
}

/// Some things together, as in a bar.
fn cluster(cx: &App) -> Div {
    let palette = cx.palette();
    h_flex()
        .h(px(metrics::GATE_CLUSTER))
        .px(px(4.0))
        .gap(px(2.0))
        .rounded(px(metrics::RADIUS_LG))
        .border_1()
        .border_color(palette.border_strong)
        .bg(palette.chrome)
        .shadow(palette.shadow.clone())
}

fn item(icon: AnyElement, text: String) -> Div {
    h_flex()
        .h(px(34.0))
        .px(px(12.0))
        .gap(px(8.0))
        .rounded(px(7.0))
        .child(icon)
        .child(text)
}

/// The picture of a user, or else the first letter of the name.
pub fn face(user: &User, size: f32, chosen: bool, cx: &App) -> Div {
    let palette = cx.palette();
    let (bg, fg, edge) = match chosen {
        true => (palette.accent_subtle, palette.accent_text, palette.accent),
        false => (palette.overlay, palette.fg_muted, palette.border_strong),
    };
    let initial: String = user
        .name
        .chars()
        .take(1)
        .flat_map(char::to_uppercase)
        .collect();
    div()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_2()
        .border_color(edge)
        .bg(bg)
        .text_color(fg)
        .text_size(px(size * metrics::GATE_INITIAL))
        .font_weight(FontWeight::SEMIBOLD)
        .map(|face| match &user.picture {
            Some(picture) => face.child(
                img(picture.clone())
                    .size_full()
                    .rounded_full()
                    .object_fit(ObjectFit::Cover),
            ),
            None => face.child(initial),
        })
}

fn button(id: &'static str, content: Div, cx: &App) -> Stateful<Div> {
    let hover = cx.palette().hover;
    content
        .id(id)
        .role(Role::Button)
        .hover(move |style| style.bg(hover))
}

impl Render for GateView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette().clone();
        let base = div()
            .size_full()
            .relative()
            .font_family(telaio_ui::Fonts::default().ui_family)
            .text_size(px(metrics::PANEL_TEXT))
            .text_color(palette.fg)
            .child(wallpaper(cx.global::<Settings>().background.of_lock(), cx))
            .child(self.time(cx));
        let Some(asks) = &self.asks else {
            return base.into_any_element();
        };
        let gate = &self.state.read(cx).gate;
        let (kind, resting) = (gate.kind, gate.step == Step::Resting);
        let middle = match resting {
            true => self.resting(cx),
            false => self.asking(asks, window, cx),
        };
        let actions: &[Request] = match kind {
            Kind::Lock if resting => &[],
            Kind::Lock => &[Request::Suspend],
            Kind::Login => &[Request::Suspend, Request::Restart, Request::TurnOff],
        };
        let actions = (!actions.is_empty()).then(|| {
            let buttons = actions.iter().map(|request| self.action(*request, cx));
            cluster(cx).children(buttons)
        });
        let edge = px(metrics::GATE_EDGE);
        base.id("gate")
            .track_focus(&asks.focus)
            .capture_key_down(cx.listener(Self::key))
            .on_modifiers_changed(cx.listener(|_, _, _, cx| cx.notify()))
            .when(resting, |base| {
                base.on_click(cx.listener(|this, _, window, cx| this.wake(None, window, cx)))
            })
            .child(
                h_flex()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(relative(metrics::GATE_MIDDLE))
                    .justify_center()
                    .child(middle),
            )
            .child(
                div()
                    .absolute()
                    .top(edge)
                    .right(edge)
                    .children(self.status(cx)),
            )
            .child(
                h_flex()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(metrics::GATE_BOTTOM))
                    .justify_center()
                    .children(actions),
            )
            .child(
                div()
                    .absolute()
                    .left(edge)
                    .bottom(px(metrics::GATE_BOTTOM))
                    .children(self.sessions(asks.choosing, cx)),
            )
            .into_any_element()
    }
}

/// The layouts as the compositor names them.
pub fn keyboard(layouts: &str) -> Option<String> {
    gate::keyboard(layouts)
}
