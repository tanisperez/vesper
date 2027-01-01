//! The page that says which computer and which Vesper this is.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{LabeledRow, SecondaryButton};
use vesper_system::computer::{self, Computer};

use super::{not_changed, part};
use crate::theme::metrics;
use crate::views::field;

/// What the search of the settings finds here.
pub const WORDS: [&str; 6] = [
    "about.version",
    "about.system",
    "about.kernel",
    "about.name",
    "about.processor",
    "about.memory",
];

pub struct Page {
    /// None until it is read.
    computer: Option<Computer>,
    name: Entity<InputState>,
    /// The administrator is being asked.
    renaming: bool,
    /// The last name was not accepted.
    failed: bool,
}

/// `16 GB`, with one decimal when it is small.
fn bytes(bytes: u64) -> String {
    let gigabytes = bytes as f64 / f64::from(1 << 30);
    match gigabytes < 10.0 {
        true => format!("{gigabytes:.1} GB"),
        false => format!("{gigabytes:.0} GB"),
    }
}

/// What the page says, line by line, in the language of now.
fn facts(computer: &Computer) -> Vec<(String, String)> {
    let disk = computer
        .disk
        .map(|(size, free)| t!("about.free", size = bytes(size), free = bytes(free)).into_owned());
    let facts = [
        (t!("about.system"), computer.system.clone()),
        (t!("about.kernel"), computer.kernel.clone()),
        (t!("about.processor"), computer.processor.clone()),
        (t!("about.memory"), bytes(computer.memory)),
        (t!("about.disk"), disk.unwrap_or_default()),
    ];
    let facts = facts.into_iter().filter(|(_, value)| !value.is_empty());
    facts
        .map(|(name, value)| (name.into_owned(), value))
        .collect()
}

fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(&name, window, |page, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => page.rename(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        })
        .detach();
        let page = Self {
            computer: None,
            name,
            renaming: false,
            failed: false,
        };
        page.read(window, cx);
        page
    }

    fn read(&self, window: &mut Window, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async { computer::read() });
        cx.spawn_in(window, async move |page, cx| {
            let computer = read.await;
            let _ = page.update_in(cx, |page: &mut Self, window, cx| {
                let name = computer.name.clone();
                page.name
                    .update(cx, |input, cx| input.set_value(name, window, cx));
                page.computer = Some(computer);
                page.renaming = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// The name that the user wrote, when it is another one that a computer can have.
    fn new_name(&self, cx: &App) -> Option<String> {
        let name = self.name.read(cx).value().trim().to_string();
        let old = self.computer.as_ref().map(|computer| &computer.name);
        let other = old.is_some_and(|old| *old != name);
        (other && !self.renaming && computer::is_name(&name)).then_some(name)
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.new_name(cx) else {
            return;
        };
        self.renaming = true;
        cx.notify();
        let done = cx.background_spawn(async move { computer::rename(&name).await });
        cx.spawn_in(window, async move |page, cx| {
            let done = done.await;
            if let Err(error) = &done {
                log::warn!("the computer keeps its name: {error}");
            }
            let _ = page.update_in(cx, |page, window, cx| {
                page.failed = done.is_err();
                page.read(window, cx);
            });
        })
        .detach();
    }

    /// Everything as a text, to tell a problem.
    pub fn copy_button(&self) -> SecondaryButton {
        let computer = self.computer.clone();
        SecondaryButton::new("copy-about", t!("about.copy"))
            .icon(Icon::new(IconName::Copy))
            .disabled(computer.is_none())
            .on_click(move |_, _, cx| {
                let facts = computer.as_ref().map(facts).unwrap_or_default();
                let lines = facts
                    .into_iter()
                    .map(|(name, value)| format!("{name}: {value}"));
                let first = format!("Vesper: {}", version());
                let lines: Vec<_> = [first].into_iter().chain(lines).collect();
                cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
            })
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let said = |name: String, value: String| {
            let value = div()
                .max_w(px(metrics::ABOUT_VALUE))
                .truncate()
                .text_color(palette.fg_muted)
                .child(value);
            LabeledRow::new(name, value)
        };
        let vesper = said(t!("about.version").into_owned(), version().to_string());
        let rename = SecondaryButton::new("rename", t!("about.rename"))
            .disabled(self.new_name(cx).is_none())
            .on_click(cx.listener(|page, _, window, cx| page.rename(window, cx)));
        let name = h_flex()
            .gap(px(8.0))
            .child(field::plain(&self.name, metrics::SETTINGS_LIST, window, cx))
            .child(rename);
        let name = LabeledRow::new(t!("about.name"), name).description(t!("about.name_about"));
        let facts = self.computer.as_ref().map(facts).unwrap_or_default();
        let facts = facts.into_iter().map(|(name, value)| said(name, value));
        v_flex()
            .gap(px(18.0))
            .child(part("Vesper", [vesper], cx))
            .when(self.computer.is_some(), |page| {
                page.child(part(
                    t!("about.computer"),
                    [name].into_iter().chain(facts),
                    cx,
                ))
            })
            .children(self.failed.then(|| not_changed(cx)))
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::{Computer, bytes, facts};

    #[test]
    fn the_sizes_are_short() {
        assert_eq!(bytes(1 << 30), "1.0 GB");
        assert_eq!(bytes(31 << 30), "31 GB");
        assert_eq!(bytes(0), "0.0 GB");
    }

    #[test]
    fn what_is_not_known_is_not_said() {
        let computer = Computer {
            kernel: "7.4".to_string(),
            memory: 1 << 34,
            ..Computer::default()
        };
        let facts = facts(&computer);
        let values: Vec<_> = facts.iter().map(|(_, value)| value.as_str()).collect();
        assert_eq!(values, ["7.4", "16 GB"]);
    }
}
