//! The page of the applications that open each kind of file.

use std::sync::Arc;

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use horreo_desktop::terminals::{self, Terminal};
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::LabeledRow;
use vesper_system::defaults::{self, Default, Kind};

use super::controls::Choice;
use super::{note, part};
use crate::state::settings::Settings;

/// What the search of the settings finds here.
pub const WORDS: [&str; 11] = [
    "programs.open_with",
    "programs.folders",
    "programs.text",
    "programs.pictures",
    "programs.music",
    "programs.archives",
    "programs.terminal",
    "programs.web",
    "programs.mail",
    "programs.videos",
    "programs.pdf",
];

fn name(kind: Kind) -> String {
    match kind {
        Kind::Folders => t!("programs.folders"),
        Kind::Text => t!("programs.text"),
        Kind::Pictures => t!("programs.pictures"),
        Kind::Music => t!("programs.music"),
        Kind::Archives => t!("programs.archives"),
        Kind::Web => t!("programs.web"),
        Kind::Mail => t!("programs.mail"),
        Kind::Videos => t!("programs.videos"),
        Kind::Pdf => t!("programs.pdf"),
    }
    .into_owned()
}

pub struct Page {
    /// Empty until they are read.
    all: Arc<Vec<Default>>,
    lists: Vec<(Kind, Entity<Choice>)>,
    terminal: Entity<Choice>,
    has_terminal: bool,
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Another program may have been installed meanwhile.
        cx.observe_window_activation(window, |page, window, cx| {
            if window.is_window_active() {
                page.read(window, cx);
            }
        })
        .detach();
        let own = cx.entity().downgrade();
        let lists = Kind::ALL.map(|kind| {
            let own = own.clone();
            let change = move |id: &str, window: &mut Window, cx: &mut App| {
                let id = id.to_string();
                let _ = own.update(cx, |page, cx| page.change(kind, id, window, cx));
            };
            (kind, Choice::free(kind_id(kind), false, change, window, cx))
        });
        let page = Self {
            all: Arc::default(),
            lists: lists.to_vec(),
            terminal: Choice::free("terminal", false, change_terminal, window, cx),
            has_terminal: false,
        };
        page.read(window, cx);
        page
    }

    fn read(&self, window: &mut Window, cx: &mut Context<Self>) {
        let language = rust_i18n::locale().to_string();
        let read = cx.background_spawn(async move {
            (defaults::all(&language), terminals::installed(&[language]))
        });
        cx.spawn_in(window, async move |page, cx| {
            let (all, terminals) = read.await;
            let _ = page.update_in(cx, |page, window, cx| {
                page.show_terminals(terminals, window, cx);
                page.show(all, window, cx);
            });
        })
        .detach();
    }

    fn show_terminals(
        &mut self,
        (terminals, automatic): (Vec<Terminal>, Option<String>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.has_terminal = !terminals.is_empty();
        let automatic = match automatic {
            Some(name) => t!("programs.automatic_is", name = name),
            None => t!("programs.automatic"),
        };
        let installed = terminals.into_iter().map(|one| (one.id, one.name));
        let first = (String::new(), automatic.into_owned());
        let offered: Vec<_> = [first].into_iter().chain(installed).collect();
        let chosen = &cx.global::<Settings>().programs.terminal;
        // One that is not installed any more is as none.
        let known = offered.iter().find(|(id, _)| id == chosen);
        let now = known.map_or(String::new(), |(id, _)| id.clone());
        self.terminal
            .update(cx, |list, cx| list.show(offered, Some(&now), window, cx));
    }

    fn show(&mut self, all: Vec<Default>, window: &mut Window, cx: &mut Context<Self>) {
        for (kind, list) in &self.lists {
            if let Some(default) = all.iter().find(|default| default.kind == *kind) {
                list.update(cx, |list, cx| {
                    let offered = default.offered.clone();
                    list.show(offered, default.now.as_deref(), window, cx);
                });
            }
        }
        self.all = Arc::new(all);
        cx.notify();
    }

    fn change(&mut self, kind: Kind, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let written = cx.background_spawn(async move {
            if let Err(error) = defaults::set(kind, &id) {
                log::warn!("{id} does not open these files: {error}");
            }
        });
        cx.spawn_in(window, async move |page, cx| {
            written.await;
            let _ = page.update_in(cx, |page, window, cx| page.read(window, cx));
        })
        .detach();
    }
}

fn change_terminal(id: &str, window: &mut Window, cx: &mut App) {
    crate::live::change(window, cx, |settings| {
        settings.programs.terminal = id.to_string();
    });
}

fn kind_id(kind: Kind) -> &'static str {
    match kind {
        Kind::Folders => "folders",
        Kind::Text => "text",
        Kind::Pictures => "pictures",
        Kind::Music => "music",
        Kind::Archives => "archives",
        Kind::Web => "web",
        Kind::Mail => "mail",
        Kind::Videos => "videos",
        Kind::Pdf => "pdf",
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let rows = self.all.iter().filter_map(|default| {
            let mut lists = self.lists.iter();
            let (_, list) = lists.find(|(kind, _)| *kind == default.kind)?;
            let choice = match default.offered.is_empty() {
                true => div()
                    .text_color(palette.fg_muted)
                    .child(t!("programs.none").into_owned())
                    .into_any_element(),
                false => list.clone().into_any_element(),
            };
            Some(LabeledRow::new(name(default.kind), choice))
        });
        let mut rows: Vec<_> = rows.collect();
        if self.has_terminal {
            let terminal = LabeledRow::new(t!("programs.terminal"), self.terminal.clone())
                .description(t!("programs.terminal_about"));
            let files = self.all.iter().take_while(|one| one.kind != Kind::Web);
            rows.insert(files.count().min(rows.len()), terminal);
        }
        v_flex()
            .gap(px(14.0))
            .when(!rows.is_empty(), |page| {
                page.child(part(t!("programs.open_with"), rows, cx))
            })
            .child(note(t!("programs.note"), cx))
    }
}
