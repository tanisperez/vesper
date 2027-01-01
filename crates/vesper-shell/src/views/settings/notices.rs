//! The page of the notifications: when they stay quiet, how they come, and which applications can send them.

use std::collections::BTreeSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::LabeledRow;
use telaio_ui::components::switch_halo::switch_halo;
use vesper_core::notices::{InLock, Manners};
use vesper_system::notices::Request;

use super::controls::{Choice, halo, switch};
use super::{note, part, part_title};
use crate::live;
use crate::state::settings::Settings;
use crate::theme::metrics;
use crate::views::{Faces, Notices, Shared};

/// What the search of the settings finds here.
pub const WORDS: [&str; 6] = [
    "notices.silence",
    "notices.by_hours",
    "notices.not_over_full",
    "notices.time",
    "notices.in_lock",
    "notices.applications",
];

/// How the lists call the hours.
const HOURS: [&str; 24] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23",
];

pub struct Page {
    notices: Entity<Notices>,
    faces: Entity<Faces>,
    from: Entity<Choice>,
    to: Entity<Choice>,
    time: Entity<Choice>,
    in_lock: Entity<Choice>,
}

fn hour(
    id: &'static str,
    get: fn(&Settings) -> &'static str,
    set: fn(&mut Settings, &str),
    window: &mut Window,
    cx: &mut App,
) -> Entity<Choice> {
    let hours = || HOURS.map(|hour| (hour, format!("{hour}:00"))).to_vec();
    Choice::new(id, hours, get, set, window, cx)
}

impl Page {
    /// None without the services of the bar.
    pub fn new(window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let shared = cx.try_global::<Shared>()?;
        let (notices, faces) = (shared.notices.clone(), shared.faces.clone());
        let from = hour(
            "quiet-from",
            |settings| HOURS[usize::from(settings.notices.from) % HOURS.len()],
            |settings, hour| settings.notices.from = hour.parse().unwrap_or_default(),
            window,
            cx,
        );
        let to = hour(
            "quiet-to",
            |settings| HOURS[usize::from(settings.notices.to) % HOURS.len()],
            |settings, hour| settings.notices.to = hour.parse().unwrap_or_default(),
            window,
            cx,
        );
        let time = Choice::new(
            "notice-time",
            || {
                let seconds = Manners::SECONDS.into_iter();
                let name = |number| t!("notices.seconds", number = number).into_owned();
                let named = seconds.map(|number| (HOURS[usize::from(number)], name(number)));
                named.collect()
            },
            |settings| {
                // The file may have another one.
                let seconds = usize::from(settings.notices.seconds);
                HOURS.get(seconds).copied().unwrap_or_default()
            },
            |settings, seconds| {
                if let Ok(seconds) = seconds.parse() {
                    settings.notices.seconds = seconds;
                }
            },
            window,
            cx,
        );
        let in_lock = Choice::new(
            "notices-in-lock",
            || {
                let name = |choice| match choice {
                    InLock::Whole => t!("notices.lock_whole"),
                    InLock::Names => t!("notices.lock_names"),
                    InLock::Nothing => t!("notices.lock_nothing"),
                };
                let all = InLock::ALL.iter();
                all.map(|choice| (choice.key(), name(*choice).into_owned()))
                    .collect()
            },
            |settings| settings.notices.in_lock.key(),
            |settings, key| {
                if let Some(choice) = InLock::parse(key) {
                    settings.notices.in_lock = choice;
                }
            },
            window,
            cx,
        );
        Some(cx.new(|cx| {
            cx.observe_global::<Settings>(|_, cx| cx.notify()).detach();
            cx.observe(&notices, |page: &mut Self, _, cx| {
                page.find_faces(cx);
                cx.notify();
            })
            .detach();
            cx.observe(&faces, |_, _, cx| cx.notify()).detach();
            let page = Self {
                notices,
                faces,
                from,
                to,
                time,
                in_lock,
            };
            page.find_faces(cx);
            page
        }))
    }

    /// The ones that notified, and the ones that cannot.
    fn applications(&self, cx: &App) -> BTreeSet<String> {
        let off = cx.global::<Settings>().notices.off.iter().cloned();
        let list = self.notices.read(cx).state.list.iter();
        let notified = list.map(|notice| notice.application.clone());
        let all = off.chain(notified);
        all.filter(|name| !name.is_empty()).collect()
    }

    fn find_faces(&self, cx: &mut App) {
        let all = self.applications(cx);
        self.faces.update(cx, |faces, cx| {
            faces.find(all.iter().map(String::as_str), cx);
        });
    }

    fn application(
        &self,
        place: usize,
        id: String,
        manners: &Manners,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let faces = self.faces.read(cx);
        let name = faces.name(&id).unwrap_or_else(|| id.clone());
        let icon = match faces.get(&id) {
            Some(face) => img(face).size(px(metrics::NOTICE_ICON)).into_any_element(),
            None => Icon::new(IconName::AppWindow)
                .with_size(px(metrics::NOTICE_ICON))
                .text_color(palette.fg_muted)
                .into_any_element(),
        };
        let switch = Switch::new(("notifies", place))
            .checked(!manners.off.contains(&id))
            .on_click(move |on, window, cx| {
                live::change(window, cx, |settings| {
                    let off = &mut settings.notices.off;
                    off.retain(|other| *other != id);
                    if !*on {
                        off.push(id.clone());
                    }
                });
            });
        h_flex()
            .h(px(metrics::PART_ROW))
            .px(px(16.0))
            .gap(px(14.0))
            .when(place > 0, |row| {
                row.border_t_1().border_color(palette.border)
            })
            .child(icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(name),
            )
            .child(switch_halo(("notifies-halo", place), switch, &palette))
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let manners = cx.global::<Settings>().notices.clone();
        let notices = self.notices.clone();
        let silence = Switch::new("silence")
            .checked(self.notices.read(cx).state.silent)
            .on_click(move |on, _, cx| notices.read(cx).ask(Request::Silence(*on)));
        let silence = halo("silence", silence, cx);
        let by_hours = switch(
            "quiet-hours",
            manners.by_hours,
            |settings, on| settings.notices.by_hours = on,
            cx,
        );
        let not_over_full = switch(
            "not-over-full",
            manners.not_over_full,
            |settings, on| settings.notices.not_over_full = on,
            cx,
        );
        let mut quiet = vec![
            LabeledRow::new(t!("notices.silence"), silence)
                .description(t!("notices.silence_about")),
            LabeledRow::new(t!("notices.by_hours"), by_hours),
        ];
        if manners.by_hours {
            quiet.extend([
                LabeledRow::new(t!("notices.from"), self.from.clone()),
                LabeledRow::new(t!("notices.to"), self.to.clone()),
            ]);
        }
        quiet.push(LabeledRow::new(t!("notices.not_over_full"), not_over_full));
        let rows: Vec<_> = self
            .applications(cx)
            .into_iter()
            .enumerate()
            .map(|(place, id)| self.application(place, id, &manners, cx))
            .collect();
        let applications = match rows.is_empty() {
            true => note(t!("notices.applications_none"), cx),
            false => v_flex()
                .bg(palette.raised)
                .border_1()
                .border_color(palette.border)
                .rounded(px(metrics::RADIUS_LG))
                .children(rows)
                .into_any_element(),
        };
        v_flex()
            .gap(px(18.0))
            .child(part(t!("notices.silence"), quiet, cx))
            .child(part(
                t!("notices.how"),
                [
                    LabeledRow::new(t!("notices.time"), self.time.clone()),
                    LabeledRow::new(t!("notices.in_lock"), self.in_lock.clone()),
                ],
                cx,
            ))
            .child(
                v_flex()
                    .gap(px(6.0))
                    .child(part_title(t!("notices.applications"), cx))
                    .child(applications),
            )
    }
}
