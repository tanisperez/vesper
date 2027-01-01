//! The page of the applications that start with the session.

use std::collections::HashSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{IconButton, LabeledRow};
use vesper_system::applications;
use vesper_system::startup::{self, Starter};

use super::controls::Choice;
use super::{note, part, thing};
use crate::theme::metrics;
use crate::views::{Faces, Shared, hinted};

/// What the search of the settings finds here.
pub const WORDS: [&str; 2] = ["startup.applications", "startup.add"];

pub struct Page {
    all: Vec<Starter>,
    faces: Entity<Faces>,
    add: Entity<Choice>,
}

/// What is there, and the applications that may be added.
type Found = (Vec<Starter>, Vec<(String, String)>);

fn find(language: &str) -> Found {
    let all = startup::all(language);
    let known: HashSet<&str> = all.iter().map(|one| one.id.as_str()).collect();
    let others = applications::all(language).into_iter();
    let others = others
        .filter(|application| !known.contains(application.id.as_str()))
        .map(|application| (application.id, application.name))
        .collect();
    (all, others)
}

impl Page {
    /// None without the services of the bar.
    pub fn new(window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let faces = cx.try_global::<Shared>()?.faces.clone();
        Some(cx.new(|cx| {
            cx.observe(&faces, |_, _, cx| cx.notify()).detach();
            let own = cx.entity().downgrade();
            let add = move |id: &str, window: &mut Window, cx: &mut App| {
                let id = id.to_string();
                let _ = own.update(cx, |page: &mut Self, cx| {
                    page.change(move || startup::add(&id), window, cx);
                });
            };
            let page = Self {
                all: Vec::new(),
                faces,
                add: Choice::free("add-starter", true, add, window, cx),
            };
            page.read(window, cx);
            page
        }))
    }

    fn read(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(|| Ok(()), window, cx);
    }

    /// Changes something, and then shows what there is.
    fn change(
        &self,
        change: impl FnOnce() -> std::io::Result<()> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let language = rust_i18n::locale().to_string();
        let found = cx.background_spawn(async move {
            if let Err(error) = change() {
                log::warn!("could not change what starts with the session: {error}");
            }
            find(&language)
        });
        cx.spawn_in(window, async move |page, cx| {
            let (all, others) = found.await;
            let _ = page.update_in(cx, |page: &mut Self, window, cx| {
                let ids = all.iter().map(|one| one.id.as_str());
                page.faces.update(cx, |faces, cx| faces.find(ids, cx));
                page.add
                    .update(cx, |add, cx| add.show(others, None, window, cx));
                page.all = all;
                cx.notify();
            });
        })
        .detach();
    }

    fn starter(&self, place: usize, one: &Starter, cx: &Context<Self>) -> AnyElement {
        let icon = match self.faces.read(cx).get(&one.id) {
            Some(face) => img(face).size(px(metrics::NOTICE_ICON)).into_any_element(),
            None => Icon::new(IconName::AppWindow)
                .with_size(px(metrics::NOTICE_ICON))
                .into_any_element(),
        };
        let id = one.id.clone();
        let switch = Switch::new(("starts", place))
            .checked(one.on)
            .on_click(cx.listener(move |page, on: &bool, window, cx| {
                let (id, on) = (id.clone(), *on);
                page.change(move || startup::turn(&id, on), window, cx);
            }));
        let id = one.id.clone();
        let remove = one.own.then(|| {
            let button = IconButton::new("button", IconName::Trash).on_click(cx.listener(
                move |page, _, window, cx| {
                    let id = id.clone();
                    page.change(move || startup::remove(&id), window, cx);
                },
            ));
            hinted::button(("remove", place), button, t!("startup.remove"))
        });
        let end = h_flex().gap(px(10.0)).children(remove).child(switch);
        thing(icon, one.name.clone(), None, end, cx)
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let add = LabeledRow::new(t!("startup.add"), self.add.clone())
            .description(t!("startup.add_about"))
            .into_any_element();
        let all = self.all.iter().enumerate();
        let all = all.map(|(place, one)| self.starter(place, one, cx));
        let lines: Vec<_> = all.chain([add]).collect();
        v_flex()
            .gap(px(14.0))
            .child(part(t!("startup.applications"), lines, cx))
            .child(note(t!("startup.note"), cx))
    }
}
