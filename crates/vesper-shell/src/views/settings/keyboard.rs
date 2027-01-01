//! The page of the keyboard: its layouts, how it repeats, and what some keys do.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::LabeledRow;
use telaio_ui::components::searchable_select::{
    SearchableSelect, SelectHandle, SelectOption, on_pick, pick, select_state, set_options,
};
use vesper_core::bar::Part;
use vesper_core::input::{Caps, Compose, Keyboard};
use vesper_core::link::Request;
use vesper_core::shortcuts::Command;
use vesper_system::layouts::{self, Layout};
use vesper_system::{brightness, power};

use super::controls::{Choice, Dial, Number, switch};
use super::{part, part_title};
use crate::state::keys::hint;
use crate::state::settings::Settings;
use crate::theme::metrics;
use crate::views::{Shared, field};
use crate::{desktop, live};

/// What the search of the settings finds here.
pub const WORDS: [&str; 9] = [
    "keyboard.layouts",
    "keyboard.change",
    "keyboard.repeat",
    "keyboard.delay",
    "keyboard.rate",
    "keyboard.num_lock",
    "keyboard.caps_lock",
    "keyboard.compose",
    "keyboard.light",
];

pub struct Page {
    /// All the ones that there are, once they are read.
    known: Rc<Vec<Layout>>,
    /// The language of their names.
    language: String,
    add: SelectHandle,
    /// The one that is being moved.
    taken: Option<String>,
    delay: Entity<Dial>,
    rate: Entity<Dial>,
    try_it: Entity<InputState>,
    caps: Entity<Choice>,
    compose: Entity<Choice>,
    /// None when the keys have no light.
    light: Option<Entity<Dial>>,
    _picking: Subscription,
}

/// A layout while it is moved. Its row moves in the list, so nothing goes under the pointer.
#[derive(Clone)]
struct Taken(String);

impl Render for Taken {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// The first row of the list to add one, which is always the chosen one.
const NONE: &str = "";

fn offered(known: &[Layout], used: &[String]) -> Vec<SelectOption> {
    let known = known.iter().filter(|layout| !used.contains(&layout.code));
    let known = known.map(|layout| SelectOption::new(layout.code.clone(), layout.name.clone()));
    [SelectOption::new(NONE, t!("keyboard.add").into_owned())]
        .into_iter()
        .chain(known)
        .collect()
}

/// Writes other layouts, which are the ones of the computer until then.
fn arrange(change: impl FnOnce(&mut Vec<String>), window: &mut Window, cx: &mut App) {
    let mut layouts = desktop::layouts(cx).0.to_vec();
    change(&mut layouts);
    live::change(window, cx, |settings| {
        settings.input.keyboard.layouts = layouts;
    });
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_global_in::<Settings>(window, |page, window, cx| {
            if page.language != *rust_i18n::locale() {
                page.read(window, cx);
            }
            cx.notify();
        })
        .detach();
        cx.observe_global_in::<desktop::Layouts>(window, |page, window, cx| {
            page.offer(window, cx);
        })
        .detach();
        cx.observe_window_activation(window, |page, window, cx| {
            if window.is_window_active() {
                page.read_light(window, cx);
            }
        })
        .detach();
        let add = select_state(offered(&[], &[]), Some(NONE), true, window, cx);
        let picking = on_pick(&add, window, cx, |page, code, window, cx| {
            if code != NONE {
                arrange(|layouts| layouts.push(code.to_string()), window, cx);
            }
            pick(&page.add, NONE, window, cx);
        });
        let placeholder = t!("keyboard.try_here").into_owned();
        let mut page = Self {
            known: Rc::default(),
            language: String::new(),
            add,
            taken: None,
            delay: Dial::new(
                || t!("keyboard.delay").into_owned(),
                |number| t!("keyboard.milliseconds", number = number).into_owned(),
                Number {
                    range: Keyboard::DELAYS.0..=Keyboard::DELAYS.1,
                    step: 10,
                    get: |settings| settings.input.keyboard.delay,
                    set: |settings, delay| settings.input.keyboard.delay = delay,
                },
                window,
                cx,
            ),
            rate: Dial::new(
                || t!("keyboard.rate").into_owned(),
                |number| t!("keyboard.times", number = number).into_owned(),
                Number {
                    range: Keyboard::RATES.0..=Keyboard::RATES.1,
                    step: 1,
                    get: |settings| settings.input.keyboard.rate,
                    set: |settings, rate| settings.input.keyboard.rate = rate,
                },
                window,
                cx,
            ),
            try_it: cx.new(|cx| InputState::new(window, cx).placeholder(placeholder)),
            caps: Choice::new(
                "caps-lock",
                || {
                    let name = |caps| match caps {
                        Caps::Caps => t!("keyboard.caps_lock"),
                        Caps::Escape => t!("keyboard.escape"),
                        Caps::Control => t!("keyboard.control"),
                        Caps::Nothing => t!("keyboard.nothing"),
                    };
                    let all = Caps::ALL.iter();
                    all.map(|caps| (caps.key(), name(*caps).into_owned()))
                        .collect()
                },
                |settings| settings.input.keyboard.caps.key(),
                |settings, key| {
                    if let Some(caps) = Caps::parse(key) {
                        settings.input.keyboard.caps = caps;
                    }
                },
                window,
                cx,
            ),
            compose: Choice::new(
                "compose",
                || {
                    let name = |compose| match compose {
                        Compose::None => t!("keyboard.none"),
                        Compose::RightControl => t!("keyboard.right_control"),
                        Compose::Menu => t!("keyboard.menu"),
                    };
                    let all = Compose::ALL.iter();
                    all.map(|compose| (compose.key(), name(*compose).into_owned()))
                        .collect()
                },
                |settings| settings.input.keyboard.compose.key(),
                |settings, key| {
                    if let Some(compose) = Compose::parse(key) {
                        settings.input.keyboard.compose = compose;
                    }
                },
                window,
                cx,
            ),
            light: None,
            _picking: picking,
        };
        page.read(window, cx);
        page.read_light(window, cx);
        page
    }

    /// Reads the layouts in the language of now.
    fn read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let language = rust_i18n::locale().to_string();
        self.language.clone_from(&language);
        let read = cx.background_spawn(async move { layouts::all(&language) });
        cx.spawn_in(window, async move |page, cx| {
            let known = read.await;
            let _ = page.update_in(cx, |page, window, cx| {
                page.known = Rc::new(known);
                page.offer(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn offer(&self, window: &mut Window, cx: &mut Context<Self>) {
        let options = offered(&self.known, desktop::layouts(cx).0);
        set_options(&self.add, options, true, window, cx);
        pick(&self.add, NONE, window, cx);
    }

    /// The keys of the computer may have changed it.
    fn read_light(&self, window: &mut Window, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async { brightness::keys() });
        cx.spawn_in(window, async move |page, cx| {
            let Some(light) = read.await else {
                return;
            };
            let _ = page.update_in(cx, |page, window, cx| {
                if let Some(dial) = &page.light {
                    return dial.update(cx, |dial, cx| dial.show(light.now.into(), window, cx));
                }
                page.light = Some(Dial::free(
                    || t!("keyboard.light").into_owned(),
                    |percent| t!("energy.percent", number = percent).into_owned(),
                    (0..=100, light.step.into(), light.now.into()),
                    Rc::new(|percent, _, cx| {
                        if let Some(shared) = cx.try_global::<Shared>() {
                            let request = power::Request::KeyLight(percent as u8);
                            shared.power.read(cx).ask(request);
                        }
                    }),
                    |_| {},
                    window,
                    cx,
                ));
                cx.notify();
            });
        })
        .detach();
    }

    fn name(&self, code: &str) -> String {
        let known = self.known.iter().find(|layout| layout.code == code);
        known.map_or_else(|| code.to_uppercase(), |layout| layout.name.clone())
    }

    fn take(&mut self, code: &str, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.taken = Some(code.to_string());
        let layouts = desktop::layouts(cx).0;
        let (from, to) = (
            layouts.iter().position(|other| other == code),
            row.min(layouts.len().saturating_sub(1)),
        );
        if let Some(from) = from.filter(|from| *from != to) {
            arrange(
                |layouts| {
                    let moved = layouts.remove(from);
                    layouts.insert(to, moved);
                },
                window,
                cx,
            );
        }
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        if self.taken.take().is_some() {
            cx.notify();
        }
    }

    fn layout(
        &self,
        place: usize,
        code: &str,
        used: bool,
        several: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let taken = self.taken.as_deref() == Some(code) && cx.has_active_drag();
        let name = self.name(code);
        let button = |id: &'static str, icon| {
            div()
                .id((id, place))
                .flex_none()
                .p(px(4.0))
                .rounded(px(metrics::RADIUS_SM))
                .text_color(palette.fg_muted)
                .hover(|style| style.bg(palette.hover))
                .active(|style| style.bg(palette.pressed))
                .child(Icon::new(icon).with_size(px(16.0)))
        };
        let remove = button("remove-layout", IconName::X)
            .role(Role::Button)
            .aria_label(t!("keyboard.remove", name = name).into_owned())
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                arrange(|layouts| drop(layouts.remove(place)), window, cx);
            });
        let grip = button("layout-grip", IconName::GripVertical)
            .cursor_grab()
            .on_drag(Taken(code.to_string()), |taken, _, _, cx| {
                cx.new(|_| taken.clone())
            });
        let in_use = div()
            .px(px(7.0))
            .rounded(px(5.0))
            .bg(palette.accent_subtle)
            .text_size(px(11.0))
            .text_color(palette.accent_text)
            .child(t!("keyboard.in_use").into_owned());
        h_flex()
            .id(("layout", place))
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_selected(used)
            .h(px(metrics::PART_ROW))
            .pl(px(16.0))
            .pr(px(12.0))
            .gap(px(10.0))
            .when(place > 0, |row| {
                row.border_t_1().border_color(palette.border)
            })
            .when(taken, |row| row.bg(palette.accent_subtle))
            .when(!used && !taken, |row| {
                row.hover(|style| style.bg(palette.hover))
                    .on_click(move |_, _, cx| desktop::ask(&Request::Layout(place), cx))
            })
            .child(
                Icon::new(IconName::Keyboard)
                    .with_size(px(metrics::SETTINGS_ICON))
                    .text_color(palette.fg_muted),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(name),
            )
            .when(used && several, |row| row.child(in_use))
            .when(several, |row| row.child(remove).child(grip))
    }

    fn layouts(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let (codes, used) = desktop::layouts(cx);
        let several = codes.len() > 1;
        let rows: Vec<_> = codes
            .iter()
            .enumerate()
            .map(|(place, code)| self.layout(place, code, place == used, several, cx))
            .collect();
        let full = codes.len() >= Keyboard::MOST_LAYOUTS;
        let list = v_flex()
            .id("layouts")
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .rounded(px(metrics::RADIUS_LG))
            .overflow_hidden()
            .children(rows)
            .on_drag_move(
                cx.listener(|page, event: &DragMoveEvent<Taken>, window, cx| {
                    let code = event.drag(cx).0.clone();
                    let down = event.event.position.y - event.bounds.top();
                    let row = (f32::from(down) / metrics::PART_ROW).floor().max(0.0);
                    page.take(&code, row as usize, window, cx);
                }),
            )
            .on_drop(cx.listener(|page, _: &Taken, _, cx| page.leave(cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|page, _, _, cx| page.leave(cx)),
            );
        let add = SearchableSelect::new("add-layout", &self.add)
            .width(metrics::SETTINGS_LIST)
            .disabled(full || self.known.is_empty());
        v_flex()
            .gap(px(8.0))
            .child(
                h_flex()
                    .justify_between()
                    .child(part_title(t!("keyboard.layouts"), cx))
                    .child(add),
            )
            .child(list)
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let settings = cx.global::<Settings>();
        let keyboard = settings.input.keyboard.clone();
        let in_bar = settings.parts.shows(Part::Keyboard);
        let keys = hint(&settings.shortcuts, Command::Layout, 0);
        let keys = keys.unwrap_or_else(|| t!("keyboard.no_keys").into_owned());
        let keys = div().text_color(palette.fg_muted).child(keys);
        let in_bar = switch(
            "layout-in-bar",
            in_bar,
            |settings, on| settings.parts.show(Part::Keyboard, on),
            cx,
        );
        let repeat = switch(
            "repeat",
            keyboard.repeat,
            |settings, on| settings.input.keyboard.repeat = on,
            cx,
        );
        let numbers = switch(
            "num-lock",
            keyboard.numbers,
            |settings, on| settings.input.keyboard.numbers = on,
            cx,
        );
        let try_it = field::plain(&self.try_it, metrics::SETTINGS_LIST, window, cx);
        let mut writing = vec![
            LabeledRow::new(t!("keyboard.change"), keys),
            LabeledRow::new(t!("keyboard.in_bar"), in_bar).description(t!("keyboard.in_bar_about")),
            LabeledRow::new(t!("keyboard.repeat"), repeat),
        ];
        if keyboard.repeat {
            writing.extend([
                LabeledRow::new(t!("keyboard.delay"), self.delay.clone()),
                LabeledRow::new(t!("keyboard.rate"), self.rate.clone()),
            ]);
        }
        writing.push(LabeledRow::new(t!("keyboard.try"), try_it));
        let light = self.light.clone();
        let light = light.map(|light| LabeledRow::new(t!("keyboard.light"), light));
        let keys = [
            LabeledRow::new(t!("keyboard.num_lock"), numbers),
            LabeledRow::new(t!("keyboard.caps_lock"), self.caps.clone()),
            LabeledRow::new(t!("keyboard.compose"), self.compose.clone())
                .description(t!("keyboard.compose_about")),
        ];
        v_flex()
            .gap(px(18.0))
            .child(self.layouts(cx))
            .child(part(t!("keyboard.writing"), writing, cx))
            .child(part(t!("keyboard.keys"), keys.into_iter().chain(light), cx))
    }
}
