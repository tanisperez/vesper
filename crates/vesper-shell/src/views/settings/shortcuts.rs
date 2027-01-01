//! The page of the shortcuts: each combination of keys, and a click to change it for the next ones pressed.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{KeyCap, SecondaryButton};
use vesper_core::search;
use vesper_core::shortcuts::{Command, Group, Keys, Shortcuts};

use super::note;
use crate::state::keys::{Cap, caps};
use crate::state::settings::Settings;
use crate::theme::metrics;
use crate::views::field;
use crate::{desktop, live};

/// What is being changed.
enum Changing {
    /// The next keys are for it. `refused` when the last ones were of no use.
    Waiting { refused: bool },
    /// Those keys belong to others.
    Taken { keys: Keys, from: Vec<Command> },
}

pub struct Keyboard {
    search: Entity<InputState>,
    /// The command, and which one of its combinations.
    changing: Option<(Command, usize, Changing)>,
    window: AnyWindowHandle,
}

fn name(command: Command) -> String {
    match command {
        Command::Menu => t!("shortcuts.menu"),
        Command::Launcher => t!("launcher.title"),
        Command::App => t!("shortcuts.application"),
        Command::Another => t!("shortcuts.another_window"),
        Command::Monitor => t!("menu.monitor"),
        Command::Files => t!("shortcuts.files"),
        Command::Clipboard => t!("clipboard.title"),
        Command::Beside => t!("shortcuts.desktop_beside"),
        Command::Desktop => t!("shortcuts.desktop"),
        Command::MoveBeside => t!("shortcuts.move_beside"),
        Command::MoveToDesktop => t!("shortcuts.move_to_desktop"),
        Command::Switch => t!("shortcuts.switch"),
        Command::SwitchSame => t!("shortcuts.switch_same"),
        Command::Snap => t!("shortcuts.snap"),
        Command::Center => t!("shortcuts.center"),
        Command::FullScreen => t!("shortcuts.full_screen"),
        Command::Close => t!("shortcuts.close"),
        Command::Lock => t!("shortcuts.lock"),
        Command::Layout => t!("shortcuts.keyboard_layout"),
        Command::CaptureRegion => t!("shortcuts.capture_region"),
        Command::CaptureWindow => t!("shortcuts.capture_window"),
        Command::Capture => t!("shortcuts.capture"),
    }
    .into_owned()
}

fn group_name(group: Group) -> String {
    match group {
        Group::Bar => t!("settings.bar"),
        Group::Desktops => t!("settings.desktops"),
        Group::Windows => t!("shortcuts.windows"),
        Group::Session => t!("shortcuts.session"),
    }
    .into_owned()
}

pub fn initial_button(cx: &App) -> SecondaryButton {
    let initial = cx.global::<Settings>().shortcuts == Shortcuts::default();
    SecondaryButton::new("initial-shortcuts", t!("shortcuts.initial"))
        .icon(Icon::new(IconName::Undo2))
        .disabled(initial)
        .on_click(|_, window, cx| {
            desktop::stop_listening(cx);
            live::change(window, cx, |settings| {
                settings.shortcuts = Shortcuts::default();
            });
        })
}

impl Keyboard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx
            .new(|cx| InputState::new(window, cx).placeholder(t!("shortcuts.search").into_owned()));
        cx.subscribe(&search, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        // Another window would not get its keys.
        cx.observe_window_activation(window, |page, window, cx| {
            if !window.is_window_active() {
                page.leave(cx);
            }
        })
        .detach();
        cx.observe_global::<Settings>(|page, cx| page.leave(cx))
            .detach();
        cx.on_release(|_, cx| desktop::stop_listening(cx)).detach();
        Self {
            search,
            changing: None,
            window: window.window_handle(),
        }
    }

    /// Leaves everything as it was.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        if self.changing.take().is_some() {
            desktop::stop_listening(cx);
        }
        cx.notify();
    }

    fn wait(&mut self, command: Command, slot: usize, cx: &mut Context<Self>) {
        self.changing = Some((command, slot, Changing::Waiting { refused: false }));
        let (page, window) = (cx.weak_entity(), self.window);
        desktop::listen(
            move |keys, cx| {
                let _ = window.update(cx, |_, window, cx| {
                    page.update(cx, |page, cx| page.heard(keys, window, cx))
                });
            },
            cx,
        );
        cx.notify();
    }

    fn heard(&mut self, keys: Option<Keys>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((command, slot, Changing::Waiting { refused })) = &mut self.changing else {
            return;
        };
        let (command, slot) = (*command, *slot);
        let Some(keys) = keys else {
            return self.leave(cx);
        };
        let Some(keys) = keys.fitting(command) else {
            *refused = true;
            return cx.notify();
        };
        let from = cx.global::<Settings>().shortcuts.taken(command, &keys);
        if from.is_empty() {
            return self.take(command, slot, keys, window, cx);
        }
        // The keys of the question are for the window.
        desktop::stop_listening(cx);
        self.changing = Some((command, slot, Changing::Taken { keys, from }));
        cx.notify();
    }

    fn take(
        &mut self,
        command: Command,
        slot: usize,
        keys: Keys,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave(cx);
        live::change(window, cx, |settings| {
            settings.shortcuts.change(command, slot, keys);
        });
    }

    /// The keys of a combination, or what it waits for.
    fn keys(&self, command: Command, slot: usize, keys: Option<&Keys>, cx: &App) -> AnyElement {
        let palette = cx.palette();
        if let Some((_, _, Changing::Waiting { refused })) = self
            .changing
            .as_ref()
            .filter(|(own, place, _)| (*own, *place) == (command, slot))
        {
            let text = match refused {
                true => t!("shortcuts.refused"),
                false => t!("shortcuts.press"),
            };
            return h_flex()
                .h(px(metrics::SHORTCUT_WAIT))
                .px(px(10.0))
                .rounded(px(metrics::RADIUS_SM))
                .border_1()
                .border_color(palette.accent)
                .text_size(px(metrics::PANEL_SECTION_TEXT))
                .text_color(palette.accent_text)
                .child(text.into_owned())
                .into_any_element();
        }
        let Some(keys) = keys else {
            return div()
                .text_size(px(metrics::PANEL_SECTION_TEXT))
                .text_color(palette.fg_muted)
                .child(t!("shortcuts.none").into_owned())
                .into_any_element();
        };
        let caps = caps(keys, desktop::above_tab(cx)).into_iter();
        let caps = caps.map(|cap| match cap {
            Cap::Key(key) => KeyCap::new(key).into_any_element(),
            Cap::To(to) => div()
                .text_size(px(metrics::PANEL_DETAIL_TEXT))
                .text_color(palette.fg_muted)
                .child(to)
                .into_any_element(),
        });
        h_flex().gap(px(4.0)).children(caps).into_any_element()
    }

    fn row(
        &self,
        command: Command,
        first: bool,
        settings: &Settings,
        cx: &Context<Self>,
    ) -> AnyElement {
        let palette = cx.palette();
        let own: Vec<&Keys> = settings.shortcuts.of(command).collect();
        let several = own.len() > 1;
        let slots = (0..own.len().max(1)).map(|slot| {
            let keys = self.keys(command, slot, own.get(slot).copied(), cx);
            div()
                .id(("slot", slot))
                .p(px(3.0))
                .rounded(px(metrics::RADIUS_SM))
                // With a single one, the whole row is its button.
                .when(several, |keys| {
                    keys.role(Role::Button)
                        .aria_label(name(command))
                        .hover(|style| style.bg(palette.hover))
                        .active(|style| style.bg(palette.pressed))
                        .on_click(cx.listener(move |page, _, _, cx| {
                            cx.stop_propagation();
                            page.wait(command, slot, cx);
                        }))
                })
                .child(keys)
        });
        let slots: Vec<_> = slots.collect();
        let line = h_flex()
            .id(("shortcut", command as usize))
            .role(Role::Button)
            .aria_label(name(command))
            .min_h(px(metrics::SHORTCUT_ROW))
            .pl(px(14.0))
            .pr(px(11.0))
            .gap(px(10.0))
            .hover(|style| style.bg(palette.hover))
            .active(|style| style.bg(palette.pressed))
            .child(div().flex_1().min_w_0().truncate().child(name(command)))
            .children(slots)
            .on_click(cx.listener(move |page, _, _, cx| page.wait(command, 0, cx)));
        v_flex()
            .when(!first, |row| row.border_t_1().border_color(palette.border))
            .child(line)
            .children(self.question(command, settings, cx))
            .into_any_element()
    }

    /// Whether to take the keys of another command.
    fn question(
        &self,
        command: Command,
        settings: &Settings,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let (own, slot, Changing::Taken { keys, from }) = self.changing.as_ref()? else {
            return None;
        };
        let (slot, keys) = (*slot, keys.clone());
        if *own != command {
            return None;
        }
        let palette = cx.palette();
        let names: Vec<String> = from.iter().map(|other| name(*other)).collect();
        let names = names.join(", ");
        let mut after = settings.shortcuts.clone();
        after.change(command, slot, keys.clone());
        let text = match from.iter().all(|other| after.of(*other).next().is_none()) {
            true => t!("shortcuts.taken", name = names),
            false => t!("shortcuts.taken_some", name = names),
        };
        let height = metrics::SHORTCUT_BUTTON;
        let question = h_flex()
            .id("question")
            .role(Role::Alert)
            .px(px(14.0))
            .py(px(8.0))
            .gap(px(10.0))
            .bg(palette.danger_subtle)
            .child(
                Icon::new(IconName::TriangleAlert)
                    .with_size(px(16.0))
                    .text_color(palette.danger),
            )
            .child(div().flex_1().min_w_0().child(text.into_owned()))
            .child(
                SecondaryButton::new("cancel", t!("shortcuts.cancel"))
                    .height(height)
                    .on_click(cx.listener(|page, _, _, cx| page.leave(cx))),
            )
            .child(
                SecondaryButton::new("use", t!("shortcuts.use"))
                    .height(height)
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.take(command, slot, keys.clone(), window, cx);
                    })),
            );
        Some(question)
    }

    /// Whether a search finds it, by its name or its keys.
    fn is_found(command: Command, looked: &str, settings: &Settings, cx: &App) -> bool {
        let mut text = format!("{} {}", group_name(command.group()), name(command));
        for keys in settings.shortcuts.of(command) {
            for cap in caps(keys, desktop::above_tab(cx)) {
                if let Cap::Key(key) = cap {
                    text.push(' ');
                    text.push_str(&key);
                }
            }
        }
        looked.is_empty() || search::find(&text, looked).is_some()
    }
}

impl Render for Keyboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let settings = cx.global::<Settings>().clone();
        let looked = self.search.read(cx).value().replace('+', " ");
        let looked = looked.trim();
        let groups = Group::ALL.into_iter().filter_map(|group| {
            let commands = Command::ALL.into_iter().filter(|command| {
                command.group() == group && Self::is_found(*command, looked, &settings, cx)
            });
            let rows: Vec<_> = commands
                .enumerate()
                .map(|(index, command)| self.row(command, index == 0, &settings, cx))
                .collect();
            (!rows.is_empty()).then(|| {
                v_flex()
                    .gap(px(7.0))
                    .child(
                        div()
                            .text_size(px(metrics::PANEL_SECTION_TEXT))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.fg_muted)
                            .child(group_name(group)),
                    )
                    .child(
                        v_flex()
                            .bg(palette.raised)
                            .border_1()
                            .border_color(palette.border)
                            .rounded(px(metrics::RADIUS_LG))
                            .overflow_hidden()
                            .children(rows),
                    )
            })
        });
        let groups: Vec<_> = groups.collect();
        let nothing = groups
            .is_empty()
            .then(|| note(t!("shortcuts.nothing").into_owned(), cx));
        v_flex()
            .gap(px(18.0))
            // A click on any other place. The one on a row comes later, when the button goes up.
            .on_any_mouse_down(cx.listener(|page, _, _, cx| {
                if let Some((_, _, Changing::Waiting { .. })) = page.changing {
                    page.leave(cx);
                }
            }))
            .child(field::search(
                &self.search,
                metrics::SHORTCUT_SEARCH,
                window,
                cx,
            ))
            .children(groups)
            .children(nothing)
    }
}
