//! The page of the screens: where each one is, its size, how it is turned, and the light of the night.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{LabeledRow, PrimaryButton, SecondaryButton};
use vesper_core::night::When;
use vesper_core::screens::{self, Mode, Screen, Shows, Together, Turn, Wanted, offered};
use vesper_system::{brightness, power};

use super::controls::{Choice, Dial, halo};
use super::{part, rows};
use crate::energy::keeper;
use crate::live;
use crate::screens::{Known, known};
use crate::state::settings::Settings;
use crate::theme::metrics;

/// What the search of the settings finds here.
pub const WORDS: [&str; 7] = [
    "settings.scale",
    "screens.resolution",
    "screens.rate",
    "screens.turn",
    "screens.light",
    "screens.together",
    "screens.night",
];

const EXTEND: &str = "extend";
const MIRROR: &str = "mirror";
/// Who cannot see the new size does nothing, and the one before comes back after these seconds.
const SECONDS: u8 = 15;

/// A size that is only tried. It lives out of the page, whose window may be closed in the meantime.
struct Trying {
    before: Wanted,
    left: u8,
    _counting: Task<()>,
}

#[derive(Default)]
struct Tried(Option<Trying>);

impl Global for Tried {}

/// The key of the screen that is being moved.
struct Held(String);

/// What goes with the pointer in the meantime, which is nothing: the screen itself moves.
struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

pub struct Page {
    /// The key of the screen whose settings are seen.
    picked: Option<String>,
    /// Where the pointer was when it took one.
    from: Point<Pixels>,
    /// How far the one that is held went, in what the programs count as pixels.
    moved: Option<(String, (i32, i32))>,
    size: Entity<Choice>,
    rate: Entity<Choice>,
    scale: Entity<Choice>,
    turn: Entity<Choice>,
    together: Entity<Choice>,
    night: Entity<Choice>,
    /// Only the screen of a laptop has it.
    light: Option<Entity<Dial>>,
}

/// The screens that are plugged in, in the order of their numbers.
fn all(cx: &App) -> &[Screen] {
    let known = cx.try_global::<Known>();
    known.map_or(&[], |known| known.0.as_slice())
}

fn name(screen: &Screen) -> String {
    match screen.own {
        true => t!("screens.own").into_owned(),
        false => screen.name.clone(),
    }
}

fn size_key(mode: Mode) -> String {
    format!("{}x{}", mode.width, mode.height)
}

/// As the screens say it, `59.95 Hz` and `60 Hz`.
fn hertz(refresh: i32) -> String {
    let hertz = format!("{:.2}", f64::from(refresh) / 1000.0);
    let hertz = hertz.trim_end_matches('0').trim_end_matches('.');
    t!("screens.hertz", number = hertz).into_owned()
}

fn change_screen(
    key: &str,
    window: &mut Window,
    cx: &mut App,
    to: impl FnOnce(&mut screens::Chosen),
) {
    live::change(window, cx, |settings| settings.screens.change(key, to));
}

/// Changes the size of a screen until the user says that it is right.
fn try_mode(key: &str, mode: Mode, window: &mut Window, cx: &mut App) {
    let tried = cx.default_global::<Tried>().0.take();
    let now = cx.global::<Settings>().screens.clone();
    let before = tried.map_or(now, |tried| tried.before);
    live::try_out(window, cx, |settings| {
        settings
            .screens
            .change(key, |screen| screen.mode = Some(mode));
    });
    let counting = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let ends = cx.update(|cx| {
                let mut ends = false;
                if let Some(trying) = &mut cx.default_global::<Tried>().0 {
                    trying.left = trying.left.saturating_sub(1);
                    ends = trying.left == 0;
                }
                if ends {
                    go_back(cx);
                }
                ends
            });
            if ends {
                return;
            }
        }
    });
    cx.set_global(Tried(Some(Trying {
        before,
        left: SECONDS,
        _counting: counting,
    })));
}

fn go_back(cx: &mut App) {
    if let Some(Trying {
        before, _counting, ..
    }) = cx.default_global::<Tried>().0.take()
    {
        // It may be the one that calls this.
        _counting.detach();
        cx.global_mut::<Settings>().screens = before;
        live::save(cx);
        cx.refresh_windows();
    }
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let here = window.display(cx).and_then(|screen| known(&*screen, cx));
        let here = here.map(|screen| screen.key.clone());
        let own = cx.entity().downgrade();
        // What a list does to the screen that is seen.
        let changes = move |change: fn(&Screen, &str, &mut Window, &mut App)| {
            let own = own.clone();
            move |value: &str, window: &mut Window, cx: &mut App| {
                let screen = own
                    .upgrade()
                    .and_then(|page| page.read(cx).seen(cx).cloned());
                if let Some(screen) = screen {
                    change(&screen, value, window, cx);
                }
            }
        };
        let size = changes(|screen, size, window, cx| {
            let same = screen.modes.iter().filter(|mode| size_key(**mode) == size);
            let near = same.min_by_key(|mode| (mode.refresh - screen.mode.refresh).abs());
            if let Some(mode) = near.filter(|mode| **mode != screen.mode) {
                try_mode(&screen.key, *mode, window, cx);
            }
        });
        let rate = changes(|screen, mode, window, cx| {
            if let Some(mode) = Mode::parse(mode).filter(|mode| *mode != screen.mode) {
                try_mode(&screen.key, mode, window, cx);
            }
        });
        let scale = changes(|screen, scale, window, cx| {
            let scale = scale.parse().ok();
            change_screen(&screen.key, window, cx, |screen| screen.scale = scale);
        });
        let turn = changes(|screen, turn, window, cx| {
            let turn = Turn::parse(turn).unwrap_or_default();
            change_screen(&screen.key, window, cx, |screen| screen.turn = turn);
        });
        let together = |value: &str, window: &mut Window, cx: &mut App| {
            let together = match value {
                EXTEND => Together::Extend,
                MIRROR => Together::Mirror,
                key => Together::Only(key.to_string()),
            };
            live::change(window, cx, |settings| settings.screens.together = together);
        };
        let night = |value: &str, window: &mut Window, cx: &mut App| {
            let when = When::parse(value).unwrap_or_default();
            live::change(window, cx, |settings| settings.night = when);
        };
        let page = Self {
            picked: here,
            from: Point::default(),
            moved: None,
            size: Choice::free("screen-size", false, size, window, cx),
            rate: Choice::free("screen-rate", false, rate, window, cx),
            scale: Choice::free("screen-scale", false, scale, window, cx),
            turn: Choice::free("screen-turn", false, turn, window, cx),
            together: Choice::free("screens-together", false, together, window, cx),
            night: Choice::free("night-light", false, night, window, cx),
            light: None,
        };
        page.offer(window, cx);
        cx.observe_global_in::<Known>(window, |page, window, cx| page.offer(window, cx))
            .detach();
        cx.observe_global_in::<Settings>(window, |page, window, cx| page.offer(window, cx))
            .detach();
        cx.default_global::<Tried>();
        cx.observe_global::<Tried>(|_, cx| cx.notify()).detach();
        let read = cx.background_executor().spawn(async { brightness::read() });
        cx.spawn_in(window, async move |page, cx| {
            let Some(percent) = read.await else { return };
            let _ = page.update_in(cx, |page, window, cx| {
                page.light = light(percent, window, cx);
                cx.notify();
            });
        })
        .detach();
        page
    }

    /// The screen whose settings are seen.
    fn seen<'a>(&self, cx: &'a App) -> Option<&'a Screen> {
        let all = all(cx);
        let picked = self.picked.as_ref();
        let picked = all.iter().find(|screen| Some(&screen.key) == picked);
        picked.or(all.first())
    }

    /// Gives the lists what the screens offer now.
    fn offer(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let settings = cx.global::<Settings>();
        let (wanted, night) = (settings.screens.clone(), settings.night);
        let nights = When::ALL.iter().map(|when| {
            let name = match when {
                When::Never => t!("screens.never"),
                When::Sun => t!("screens.sun"),
                When::Always => t!("screens.always"),
            };
            (when.key().to_string(), name.into_owned())
        });
        show(&self.night, nights.collect(), night.key(), window, cx);
        let mut ways = vec![
            (EXTEND.to_string(), t!("screens.extend").into_owned()),
            (MIRROR.to_string(), t!("screens.mirror").into_owned()),
        ];
        ways.extend(all(cx).iter().enumerate().map(|(place, screen)| {
            let name = t!("screens.only", number = place + 1);
            (screen.key.clone(), name.into_owned())
        }));
        let way = match &wanted.together {
            Together::Mirror => MIRROR,
            // While the other one is not plugged in, this one is on.
            Together::Only(key) if ways.iter().any(|(way, _)| way == key) => key,
            Together::Extend | Together::Only(_) => EXTEND,
        };
        show(&self.together, ways, way, window, cx);
        let Some(screen) = self.seen(cx).cloned() else {
            return;
        };
        let mut sizes: Vec<(String, String)> = Vec::new();
        for mode in &screen.modes {
            let (key, (width, height)) = (size_key(*mode), mode.size());
            if sizes.iter().all(|(other, _)| *other != key) {
                let name = t!("settings.screen_size", width = width, height = height);
                sizes.push((key, name.into_owned()));
            }
        }
        show(&self.size, sizes, &size_key(screen.mode), window, cx);
        let rates = screen.modes.iter();
        let rates = rates.filter(|mode| mode.size() == screen.mode.size());
        let rates = rates.map(|mode| (mode.key(), hertz(mode.refresh)));
        show(&self.rate, rates.collect(), &screen.mode.key(), window, cx);
        let scales = offered(screen.pixels).map(|scale| {
            let name = t!("settings.percent", number = scale);
            (scale.to_string(), name.into_owned())
        });
        show(
            &self.scale,
            scales.collect(),
            &screen.scale.to_string(),
            window,
            cx,
        );
        let turns = Turn::ALL.iter().map(|turn| {
            let name = match turn {
                Turn::None => t!("screens.no_turn"),
                _ => t!("screens.degrees", number = turn.key()),
            };
            (turn.key().to_string(), name.into_owned())
        });
        show(&self.turn, turns.collect(), screen.turn.key(), window, cx);
    }

    fn pick(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.picked = Some(key.to_string());
        self.offer(window, cx);
    }

    /// The screens as they are on the table, and how many of their pixels are one of the page.
    fn lying(&self, cx: &App) -> (Vec<(usize, Screen)>, f32) {
        let on = all(cx).iter().enumerate();
        let on = on.filter(|(_, screen)| screen.shows == Shows::Own);
        let on: Vec<(usize, Screen)> = on.map(|(place, screen)| (place, screen.clone())).collect();
        let (wide, high) = spread(&on);
        let (width, height) = metrics::SCREENS_TABLE;
        let scale = (wide / width).max(high / height).max(1.0);
        (on, scale)
    }

    fn drag(&mut self, key: String, to: Point<Pixels>, cx: &mut Context<Self>) {
        let (_, scale) = self.lying(cx);
        let gone = to - self.from;
        let far = |pixels: Pixels| (f32::from(pixels) * scale).round() as i32;
        let moved = (key, (far(gone.x), far(gone.y)));
        if self.moved.as_ref() != Some(&moved) {
            self.moved = Some(moved);
            cx.notify();
        }
    }

    /// The screen that was held stays where it touches another one.
    fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, (x, y))) = self.moved.take() else {
            return;
        };
        cx.notify();
        let (mut on, _) = self.lying(cx);
        // The others keep their places.
        on.sort_by_key(|(_, screen)| screen.key == key);
        let asked = on.iter().map(|(_, screen)| {
            let (area, held) = (screen.area, screen.key == key);
            let far = if held { (x, y) } else { (0, 0) };
            let corner = (area.x + far.0, area.y + far.1);
            (Some(corner), (area.width, area.height))
        });
        let corners = screens::arrange(&asked.collect::<Vec<_>>());
        live::change(window, cx, |settings| {
            for ((_, screen), corner) in on.iter().zip(corners) {
                settings
                    .screens
                    .change(&screen.key, |screen| screen.place = Some(corner));
            }
        });
    }

    /// The small screens, to take one and put it in another place.
    fn table(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let (on, scale) = self.lying(cx);
        let (wide, high) = spread(&on);
        let seen = self.seen(cx).map(|screen| screen.key.clone());
        let several = on.len() > 1;
        let small = on.into_iter().map(|(place, screen)| {
            let (area, key) = (screen.area, screen.key.clone());
            let chosen = seen.as_ref() == Some(&key);
            let moved = self.moved.as_ref().filter(|(other, _)| *other == key);
            let far = moved.map_or((0, 0), |(_, far)| *far);
            let side = |pixels: i32| px(pixels as f32 / scale);
            let held = Held(key.clone());
            let name = name(&screen);
            v_flex()
                .id(("screen", place))
                .absolute()
                .left(side(area.x + far.0) + px(2.0))
                .top(side(area.y + far.1) + px(2.0))
                .w(side(area.width) - px(4.0))
                .h(side(area.height) - px(4.0))
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(px(metrics::RADIUS_SM))
                .border_2()
                .map(|small| match chosen {
                    true => small.bg(palette.accent_subtle).border_color(palette.accent),
                    false => small.bg(palette.raised).border_color(palette.border_strong),
                })
                .child((place + 1).to_string())
                .child(div().max_w_full().truncate().child(name))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |page, event: &MouseDownEvent, window, cx| {
                        page.from = event.position;
                        page.pick(&key, window, cx);
                    }),
                )
                .when(several, |small| {
                    small
                        .cursor_grab()
                        .on_drag(held, |_, _, _, cx| cx.new(|_| Nothing))
                })
        });
        let small = div()
            .relative()
            .w(px(wide / scale))
            .h(px(high / scale))
            .children(small);
        v_flex()
            .py(px(18.0))
            .gap(px(12.0))
            .items_center()
            .bg(palette.surface)
            .border_1()
            .border_color(palette.border)
            .rounded(px(metrics::RADIUS_LG))
            .child(small)
            .when(several, |table| {
                table.child(
                    div()
                        .text_size(px(metrics::PANEL_SECTION_TEXT))
                        .text_color(palette.fg_muted)
                        .child(t!("screens.drag").into_owned()),
                )
            })
            .into_any_element()
    }

    /// Whether the new size is right.
    fn question(&self, cx: &App) -> Option<AnyElement> {
        let left = cx.try_global::<Tried>()?.0.as_ref()?.left;
        let buttons = h_flex()
            .gap(px(8.0))
            .child(
                SecondaryButton::new("back", t!("screens.back")).on_click(|_, _, cx| go_back(cx)),
            )
            .child(
                PrimaryButton::new("keep", t!("screens.keep")).on_click(|_, _, cx| {
                    cx.default_global::<Tried>().0 = None;
                    live::save(cx);
                }),
            );
        let row = LabeledRow::new(t!("screens.seen"), buttons)
            .description(t!("screens.goes_back", number = left));
        Some(rows([row], cx))
    }

    fn about(&self, place: usize, screen: &Screen, cx: &App) -> AnyElement {
        let own = all(cx).iter().filter(|screen| screen.shows == Shows::Own);
        let several = own.count() > 1;
        let wanted = &cx.global::<Settings>().screens;
        let title = t!("screens.title", number = place + 1, name = name(screen)).into_owned();
        if screen.shows == Shows::Nothing {
            let nothing = div().text_color(cx.palette().fg_muted);
            return part(
                title,
                [nothing.child(t!("screens.nothing").into_owned())],
                cx,
            );
        }
        let mut lines: Vec<AnyElement> = Vec::new();
        if screen.shows == Shows::Same {
            let same = div().text_color(cx.palette().fg_muted);
            let same = same.child(t!("screens.same").into_owned());
            lines.push(same.into_any_element());
        } else if several {
            let main = screens::main(all(cx), wanted.main.as_deref());
            let is_main = main.is_some_and(|main| main.key == screen.key);
            let key = screen.key.clone();
            // It is turned off by turning on the one of another screen.
            let switch = Switch::new("main-screen")
                .checked(is_main)
                .disabled(is_main)
                .on_click(move |_, window, cx| {
                    live::change(window, cx, |settings| {
                        settings.screens.main = Some(key.clone());
                    });
                });
            let switch = halo("main-screen", switch, cx);
            let row = LabeledRow::new(t!("screens.main"), switch);
            lines.push(row.description(t!("screens.main_about")).into_any_element());
        }
        let mut row = |name: String, control: AnyElement| {
            lines.push(LabeledRow::new(name, control).into_any_element());
        };
        let list = |choice: &Entity<Choice>| choice.clone().into_any_element();
        // A window of another desktop has the size that it is given.
        if !screen.modes.is_empty() {
            row(t!("screens.resolution").into_owned(), list(&self.size));
            row(t!("screens.rate").into_owned(), list(&self.rate));
        }
        if screen.shows == Shows::Own {
            row(t!("settings.scale").into_owned(), list(&self.scale));
        }
        if !screen.modes.is_empty() {
            row(t!("screens.turn").into_owned(), list(&self.turn));
        }
        if let Some(light) = self.light.as_ref().filter(|_| screen.own) {
            row(
                t!("screens.light").into_owned(),
                light.clone().into_any_element(),
            );
        }
        part(title, lines, cx)
    }

    fn together(&self, cx: &App) -> Option<AnyElement> {
        let count = all(cx).len();
        let mut lines = Vec::new();
        if count > 1 {
            lines.push(LabeledRow::new(
                t!("screens.together"),
                self.together.clone(),
            ));
        }
        if all(cx).iter().any(|screen| screen.warms) {
            let night = LabeledRow::new(t!("screens.night"), self.night.clone());
            lines.push(night.description(t!("screens.night_about")));
        }
        match (lines.is_empty(), count) {
            (true, _) => None,
            (_, ..2) => Some(rows(lines, cx)),
            (_, 2) => Some(part(t!("screens.both").into_owned(), lines, cx)),
            _ => Some(part(t!("screens.all").into_owned(), lines, cx)),
        }
    }
}

/// How much room all of them take.
fn spread(on: &[(usize, Screen)]) -> (f32, f32) {
    let wide = on
        .iter()
        .map(|(_, screen)| screen.area.x + screen.area.width);
    let high = on
        .iter()
        .map(|(_, screen)| screen.area.y + screen.area.height);
    (
        wide.max().unwrap_or_default() as f32,
        high.max().unwrap_or_default() as f32,
    )
}

fn show(
    list: &Entity<Choice>,
    offered: Vec<(String, String)>,
    now: &str,
    window: &mut Window,
    cx: &mut App,
) {
    list.update(cx, |list, cx| list.show(offered, Some(now), window, cx));
}

/// Zero turns some screens off.
fn light(percent: u8, window: &mut Window, cx: &mut App) -> Option<Entity<Dial>> {
    let power = keeper(cx)?.read(cx).power.clone();
    let dial = Dial::free(
        || t!("screens.light").into_owned(),
        |number| t!("settings.percent", number = number).into_owned(),
        (1..=100, 1, percent.max(1).into()),
        Rc::new(move |percent, _, cx| {
            power
                .read(cx)
                .ask(power::Request::Brightness(percent as u8));
        }),
        |_| {},
        window,
        cx,
    );
    Some(dial)
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let seen = self.seen(cx).cloned();
        let place = all(cx)
            .iter()
            .position(|screen| Some(screen) == seen.as_ref());
        let others = all(cx).iter().enumerate();
        let others = others.filter(|(_, screen)| screen.shows != Shows::Own);
        // The ones that are not on the table have a button to see what they do.
        let others: Vec<_> = others
            .map(|(place, screen)| {
                let key = screen.key.clone();
                let text = t!("screens.title", number = place + 1, name = name(screen));
                SecondaryButton::new(("other", place), text.into_owned())
                    .on_click(cx.listener(move |page, _, window, cx| page.pick(&key, window, cx)))
            })
            .collect();
        v_flex()
            .gap(px(18.0))
            .children(self.question(cx))
            .child(self.table(cx))
            .when(!others.is_empty(), |page| {
                page.child(h_flex().gap(px(8.0)).children(others))
            })
            .children(
                seen.zip(place)
                    .map(|(screen, place)| self.about(place, &screen, cx)),
            )
            .children(self.together(cx))
            .on_drag_move(cx.listener(|page, event: &DragMoveEvent<Held>, _, cx| {
                let Held(key) = event.drag(cx);
                page.drag(key.clone(), event.event.position, cx);
            }))
            .on_drop(cx.listener(|page, _: &Held, window, cx| page.let_go(window, cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|page, _, window, cx| page.let_go(window, cx)),
            )
    }
}
