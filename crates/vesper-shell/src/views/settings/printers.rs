//! The page of the printers: the ones that there are, and the ones that say that they are near.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{IconButton, SecondaryButton, StatusBadge};
use telaio_ui::{PaletteExt as _, Tone};
use vesper_system::printers::{self, Found, Printer};

use super::{note, part, thing};
use crate::theme::metrics;
use crate::views::hinted;

/// What the search of the settings finds here.
pub const WORDS: [&str; 2] = ["printers.title", "printers.add"];

pub struct Page {
    /// None until they are known.
    all: Option<Vec<Printer>>,
    found: Option<Vec<Found>>,
    /// Looking for more, or doing what was asked.
    looking: bool,
    busy: bool,
    problem: Option<String>,
}

fn icon() -> Icon {
    Icon::new(IconName::Printer).with_size(px(metrics::NOTICE_ICON))
}

impl Page {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            all: None,
            found: None,
            looking: false,
            busy: false,
            problem: None,
        };
        page.change(|| Ok(()), cx);
        page
    }

    /// Changes something, and then shows what there is.
    fn change(
        &mut self,
        change: impl FnOnce() -> std::io::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        self.problem = None;
        cx.notify();
        let work = cx.background_spawn(async move {
            let problem = change().err().map(|error| error.to_string());
            (problem, printers::all())
        });
        cx.spawn(async move |page, cx| {
            let (problem, all) = work.await;
            let _ = page.update(cx, |page: &mut Self, cx| {
                let known = |found: &Found| all.iter().any(|one| one.address == found.address);
                if let Some(found) = &mut page.found {
                    found.retain(|found| !known(found));
                    // The last one that was near is added, so there is nothing more to say.
                    if found.is_empty() {
                        page.found = None;
                    }
                }
                page.all = Some(all);
                page.problem = problem;
                page.busy = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        self.looking = true;
        cx.notify();
        let heard = cx.background_spawn(async { printers::find() });
        cx.spawn(async move |page, cx| {
            let found = heard.await;
            let _ = page.update(cx, |page: &mut Self, cx| {
                page.found = Some(found);
                page.looking = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn printer(&self, place: usize, one: &Printer, cx: &Context<Self>) -> AnyElement {
        let id = one.id.clone();
        let usual = match one.usual {
            true => StatusBadge::new(t!("printers.usual").into_owned())
                .tone(Tone::Success)
                .into_any_element(),
            false => SecondaryButton::new(("usual", place), t!("printers.prefer"))
                .disabled(self.busy)
                .on_click(cx.listener(move |page, _, _, cx| {
                    let id = id.clone();
                    page.change(move || printers::prefer(&id), cx);
                }))
                .into_any_element(),
        };
        let id = one.id.clone();
        let remove = IconButton::new("button", IconName::Trash).on_click(cx.listener(
            move |page, _, _, cx| {
                let id = id.clone();
                page.change(move || printers::remove(&id), cx);
            },
        ));
        let remove = hinted::button(("remove", place), remove, t!("printers.remove"));
        let state = match one.on {
            true => one.address.clone(),
            false => t!("printers.off").into_owned(),
        };
        let end = h_flex().gap(px(10.0)).child(usual).child(remove);
        thing(icon(), one.id.replace('_', " "), Some(state), end, cx)
    }

    fn near(&self, place: usize, found: &Found, cx: &Context<Self>) -> AnyElement {
        let (one, name) = (found.clone(), found.name.clone());
        let add = SecondaryButton::new(("add", place), t!("printers.add_this"))
            .disabled(self.busy)
            .on_click(cx.listener(move |page, _, _, cx| {
                let one = one.clone();
                page.change(move || printers::add(&one), cx);
            }));
        thing(icon(), name, Some(found.address.clone()), add, cx)
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let add = SecondaryButton::new("look", t!("printers.add"))
            .disabled(self.looking)
            .on_click(cx.listener(|page, _, _, cx| page.look(cx)));
        let all = self.all.iter().flatten().enumerate();
        let mut lines: Vec<_> = all
            .map(|(place, one)| self.printer(place, one, cx))
            .collect();
        let name = match (&self.all, lines.is_empty()) {
            (Some(_), true) => t!("printers.none"),
            _ => t!("printers.another"),
        };
        let about = t!("printers.add_about").into_owned();
        let looking = self.looking.then(|| {
            let looking = t!("printers.looking").into_owned();
            StatusBadge::new(looking).tone(Tone::Info).busy(true)
        });
        let end = h_flex().gap(px(10.0)).children(looking).child(add);
        lines.push(thing(icon(), name, Some(about), end, cx));
        let near = self.found.as_ref().map(|found| {
            let near: Vec<_> = found.iter().enumerate().collect();
            let near = near
                .into_iter()
                .map(|(place, one)| self.near(place, one, cx));
            let mut near: Vec<_> = near.collect();
            if near.is_empty() {
                let nothing = div().text_color(cx.palette().fg_muted);
                let nothing = nothing.child(t!("printers.nothing").into_owned());
                near.push(nothing.into_any_element());
            }
            part(t!("printers.near"), near, cx)
        });
        v_flex()
            .gap(px(18.0))
            .child(part(t!("printers.title"), lines, cx))
            .children(near)
            .children(self.problem.as_ref().map(|problem| {
                div()
                    .text_color(cx.palette().danger)
                    .child(t!("printers.problem", problem = problem).into_owned())
            }))
            .child(note(t!("printers.note"), cx))
    }
}
