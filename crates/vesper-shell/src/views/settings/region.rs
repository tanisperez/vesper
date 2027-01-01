//! The page of the date, the language and the ways to write the time.

use gpui_kit::component::switch::Switch;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::LabeledRow;
use vesper_system::computer::{self, Answer, Time};

use super::controls::{Choice, halo};
use super::{not_changed, part};
use crate::state::settings::Settings;

/// What the search of the settings finds here.
pub const WORDS: [&str; 5] = [
    "region.automatic",
    "region.zone",
    "settings.language",
    "region.clock",
    "region.week",
];

const FIRST: &str = "first";
const SECOND: &str = "second";

pub struct Page {
    /// None until it is read, and without its service.
    time: Option<Time>,
    /// The last change was not accepted.
    failed: bool,
    zone: Entity<Choice>,
    hours: Entity<Choice>,
    week: Entity<Choice>,
}

/// `America/Argentina/Buenos_Aires` as `Buenos Aires, America/Argentina`, so the search finds the place first.
fn named(zone: String) -> (String, String) {
    let plain = zone.replace('_', " ");
    let name = match plain.rsplit_once('/') {
        Some((place, city)) => format!("{city}, {place}"),
        None => plain,
    };
    (zone, name)
}

/// A setting with two values.
fn pair(
    id: &'static str,
    names: fn() -> [String; 2],
    get: fn(&Settings) -> bool,
    set: fn(&mut Settings, bool),
    window: &mut Window,
    cx: &mut App,
) -> Entity<Choice> {
    let change = move |value: &str, window: &mut Window, cx: &mut App| {
        crate::live::change(window, cx, |settings| set(settings, value == SECOND));
    };
    let choice = Choice::free(id, false, change, window, cx);
    let show = move |choice: &mut Choice, window: &mut Window, cx: &mut Context<Choice>| {
        let now = match get(cx.global::<Settings>()) {
            true => SECOND,
            false => FIRST,
        };
        let [first, second] = names();
        let offered = vec![(FIRST.to_string(), first), (SECOND.to_string(), second)];
        choice.show(offered, Some(now), window, cx);
    };
    choice.update(cx, |choice, cx| {
        show(choice, window, cx);
        cx.observe_global_in::<Settings>(window, show).detach();
    });
    choice
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let own = cx.entity().downgrade();
        let change = move |zone: &str, window: &mut Window, cx: &mut App| {
            let zone = zone.to_string();
            let _ = own.update(cx, |page: &mut Self, cx| {
                let set = async move { computer::set_zone(&zone).await };
                page.change(set, window, cx);
            });
        };
        let page = Self {
            time: None,
            failed: false,
            zone: Choice::free("zone", true, change, window, cx),
            hours: pair(
                "clock-hours",
                || [24, 12].map(|number| t!("region.hours", number = number).into_owned()),
                |settings| settings.region.twelve_hours,
                |settings, twelve| settings.region.twelve_hours = twelve,
                window,
                cx,
            ),
            week: pair(
                "week",
                || {
                    [
                        t!("region.monday").into_owned(),
                        t!("region.sunday").into_owned(),
                    ]
                },
                |settings| settings.region.from_sunday,
                |settings, sunday| settings.region.from_sunday = sunday,
                window,
                cx,
            ),
        };
        page.read(window, cx);
        page
    }

    fn read(&self, window: &mut Window, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async { (computer::time().await, computer::zones()) });
        cx.spawn_in(window, async move |page, cx| {
            let (time, mut zones) = read.await;
            let _ = page.update_in(cx, |page: &mut Self, window, cx| {
                if let Some(time) = &time {
                    if !zones.contains(&time.zone) {
                        zones.insert(0, time.zone.clone());
                    }
                    let mut zones: Vec<_> = zones.into_iter().map(named).collect();
                    zones.sort_by(|a, b| a.1.cmp(&b.1));
                    page.zone.update(cx, |list, cx| {
                        list.show(zones, Some(&time.zone), window, cx);
                    });
                }
                page.time = time;
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks for a change, and then shows what there is: the administrator may not have said yes.
    fn change(
        &self,
        set: impl Future<Output = Answer> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let done = cx.background_spawn(set);
        cx.spawn_in(window, async move |page, cx| {
            let done = done.await;
            if let Err(error) = &done {
                log::warn!("the clock of the computer stays as it was: {error}");
            }
            let _ = page.update_in(cx, |page, window, cx| {
                page.failed = done.is_err();
                page.read(window, cx);
            });
        })
        .detach();
    }

    /// `language` is the list of the languages, which changes the window too.
    pub fn show(&self, language: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let time = self.time.as_ref().map(|time| {
            let automatic = time.automatic.map(|on| {
                let switch = Switch::new("automatic").checked(on).on_click(cx.listener(
                    |page, on: &bool, window, cx| {
                        let on = *on;
                        page.change(computer::set_automatic(on), window, cx);
                    },
                ));
                let switch = halo("automatic", switch, cx);
                LabeledRow::new(t!("region.automatic"), switch)
                    .description(t!("region.automatic_about"))
            });
            let zone = LabeledRow::new(t!("region.zone"), self.zone.clone());
            part(t!("region.time"), automatic.into_iter().chain([zone]), cx)
        });
        v_flex()
            .gap(px(18.0))
            .children(time)
            .children(self.failed.then(|| not_changed(cx)))
            .child(part(
                t!("region.region"),
                [
                    LabeledRow::new(t!("settings.language"), language)
                        .description(t!("settings.language_about")),
                    LabeledRow::new(t!("region.clock"), self.hours.clone()),
                    LabeledRow::new(t!("region.week"), self.week.clone()),
                ],
                cx,
            ))
            .into_any_element()
    }
}
