//! The page of the user and of the lock.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{LabeledRow, PrimaryButton, SecondaryButton};
use vesper_core::energy::{Field, Source, Value};
use vesper_core::entry::User;
use vesper_system::{account, password, session};

use super::controls::{Choice, switch};
use super::{backgrounds, part};
use crate::state::energy as words;
use crate::state::settings::Settings;
use crate::theme::metrics;
use crate::views::{face, field};

/// What the search of the settings finds here.
pub const WORDS: [&str; 6] = [
    "user.name",
    "user.picture",
    "user.password",
    "user.lock_after",
    "user.lock_sleep",
    "user.lock_background",
];

/// How the last change of the password ended.
enum Outcome {
    Changed,
    Failed(String),
}

/// The three fields: the one of now, the new one and the new one again.
struct Changing {
    fields: [Entity<InputState>; 3],
    /// The computer is checking it.
    busy: bool,
}

pub struct Page {
    user: User,
    /// Enters without a password.
    missing: bool,
    name: Entity<InputState>,
    lock_after: Entity<Choice>,
    changing: Option<Changing>,
    outcome: Option<Outcome>,
}

fn read() -> (User, bool) {
    let login = session::login();
    let user = User {
        name: session::user_name(),
        picture: account::picture(&login),
        login,
    };
    (user, password::is_missing())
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
        cx.observe_global::<Settings>(|_, cx| cx.notify()).detach();
        let lock_after = Choice::free(
            "lock-after",
            false,
            |minutes, window, cx| {
                if let Some(value) = Field::LockAfter.parse(minutes) {
                    crate::live::change(window, cx, |settings| {
                        let source = Source::Plugged;
                        settings.energy.set(source, Field::LockAfter, value);
                    });
                }
            },
            window,
            cx,
        );
        let show = |choice: &mut Choice, window: &mut Window, cx: &mut Context<Choice>| {
            let energy = &cx.global::<Settings>().energy;
            let now = energy.get(Source::Plugged, Field::LockAfter);
            let mut values = Field::LockAfter.choices();
            if !values.contains(&now) {
                values.push(now);
            }
            let locale = rust_i18n::locale();
            let text = |value: &Value| words::value(Field::LockAfter, *value, &locale);
            let offered = values.iter().map(|value| (value.text(), text(value)));
            choice.show(offered.collect(), Some(&now.text()), window, cx);
        };
        lock_after.update(cx, |choice, cx| {
            show(choice, window, cx);
            cx.observe_global_in::<Settings>(window, show).detach();
        });
        let page = Self {
            user: User {
                login: String::new(),
                name: String::new(),
                picture: None,
            },
            missing: false,
            name,
            lock_after,
            changing: None,
            outcome: None,
        };
        page.read(window, cx);
        page
    }

    fn read(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.then_read(async {}, window, cx);
    }

    /// Does something, and then shows what there is.
    fn then_read(
        &self,
        change: impl Future<Output = ()> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = cx.background_spawn(async move {
            change.await;
            read()
        });
        cx.spawn_in(window, async move |page, cx| {
            let (user, missing) = found.await;
            let _ = page.update_in(cx, |page: &mut Self, window, cx| {
                // The file has the same name when its picture is another.
                if let Some(picture) = page.user.picture.take() {
                    ImageSource::from(picture).remove_asset(cx);
                }
                let name = user.name.clone();
                page.name
                    .update(cx, |input, cx| input.set_value(name, window, cx));
                (page.user, page.missing) = (user, missing);
                cx.notify();
            });
        })
        .detach();
    }

    fn new_name(&self, cx: &App) -> Option<String> {
        let name = self.name.read(cx).value().trim().to_string();
        // The file of the users has these signs between its parts.
        let right = !name.is_empty() && !name.contains([':', ',', '=']);
        (right && name != self.user.name && !self.user.login.is_empty()).then_some(name)
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.new_name(cx) else {
            return;
        };
        let login = self.user.login.clone();
        let rename = async move {
            if let Err(error) = account::rename(&login, &name).await {
                log::warn!("the user keeps the name: {error}");
            }
        };
        self.then_read(rename, window, cx);
    }

    fn set_picture(
        &mut self,
        file: Option<std::path::PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let login = self.user.login.clone();
        let set = async move {
            if let Err(error) = account::set_picture(&login, file.as_deref()).await {
                log::warn!("the user keeps the picture: {error}");
            }
        };
        self.then_read(set, window, cx);
    }

    fn open_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let names = [
            t!("user.password_old"),
            t!("user.password_new"),
            t!("user.password_again"),
        ];
        let fields = names.map(|name| {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(name.into_owned())
            });
            cx.subscribe_in(&input, window, |page, _, event, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => page.change_password(window, cx),
                _ => {}
            })
            .detach();
            input
        });
        let first = &fields[usize::from(self.missing)];
        first.update(cx, |input, cx| input.focus(window, cx));
        self.outcome = None;
        self.changing = Some(Changing {
            fields,
            busy: false,
        });
        cx.notify();
    }

    /// The old and the new one, when they can be.
    fn passwords(&self, cx: &App) -> Option<(String, String)> {
        let changing = self.changing.as_ref().filter(|changing| !changing.busy)?;
        let [old, new, again] = changing
            .fields
            .each_ref()
            .map(|field| field.read(cx).value().to_string());
        let right = (self.missing || !old.is_empty()) && !new.is_empty() && new == again;
        // A password is a line for the program that changes it.
        (right && !new.contains('\n')).then_some((old, new))
    }

    fn change_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((old, new)) = self.passwords(cx) else {
            return;
        };
        if let Some(changing) = &mut self.changing {
            changing.busy = true;
        }
        self.outcome = None;
        let changed = cx.background_spawn(async move { account::set_password(&old, &new) });
        cx.spawn_in(window, async move |page, cx| {
            let changed = changed.await;
            let _ = page.update_in(cx, |page, window, cx| {
                page.outcome = Some(match changed {
                    Ok(()) => Outcome::Changed,
                    Err(why) => Outcome::Failed(why),
                });
                match (&page.outcome, &mut page.changing) {
                    (Some(Outcome::Changed), _) => page.changing = None,
                    (_, Some(changing)) => changing.busy = false,
                    _ => {}
                }
                page.read(window, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn password_row(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let Some(changing) = &self.changing else {
            let change = SecondaryButton::new("change-password", t!("user.change"))
                .on_click(cx.listener(|page, _, window, cx| page.open_password(window, cx)));
            let row = LabeledRow::new(t!("user.password"), change);
            return match (&self.outcome, self.missing) {
                (Some(Outcome::Changed), _) => row.description(t!("user.password_changed")),
                (_, true) => row.description(t!("user.password_missing")),
                _ => row,
            }
            .into_any_element();
        };
        let shown = changing.fields.iter().skip(usize::from(self.missing));
        let fields = h_flex()
            .gap(px(8.0))
            .children(shown.map(|input| field::plain(input, metrics::SETTINGS_LIST, window, cx)));
        let buttons = h_flex()
            .justify_end()
            .gap(px(8.0))
            .child(
                SecondaryButton::new("keep-password", t!("wifi.cancel")).on_click(cx.listener(
                    |page, _, _, cx| {
                        (page.changing, page.outcome) = (None, None);
                        cx.notify();
                    },
                )),
            )
            .child(
                PrimaryButton::new("new-password", t!("user.change"))
                    .disabled(self.passwords(cx).is_none())
                    .on_click(cx.listener(|page, _, window, cx| page.change_password(window, cx))),
            );
        let failed = match &self.outcome {
            Some(Outcome::Failed(why)) => Some(why.clone()),
            _ => None,
        };
        v_flex()
            .gap(px(10.0))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(t!("user.password").into_owned()),
            )
            .child(fields)
            .children(failed.map(|why| {
                div()
                    .id("not-changed")
                    .role(Role::Alert)
                    .text_size(px(metrics::PANEL_SECTION_TEXT))
                    .text_color(palette.danger)
                    .child(why)
            }))
            .child(buttons)
            .into_any_element()
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rename = SecondaryButton::new("rename-user", t!("about.rename"))
            .disabled(self.new_name(cx).is_none())
            .on_click(cx.listener(|page, _, window, cx| page.rename(window, cx)));
        let name = h_flex()
            .gap(px(8.0))
            .child(field::plain(&self.name, metrics::SETTINGS_LIST, window, cx))
            .child(rename);
        let own = cx.entity().downgrade();
        let choose = SecondaryButton::new("choose-picture", t!("background.choose")).on_click(
            move |_, window, cx| {
                let own = own.clone();
                let done = move |file, window: &mut Window, cx: &mut App| {
                    let _ = own.update(cx, |page, cx| page.set_picture(Some(file), window, cx));
                };
                backgrounds::choose(done, window, cx);
            },
        );
        let remove = self.user.picture.is_some().then(|| {
            SecondaryButton::new("no-picture", t!("user.no_picture"))
                .on_click(cx.listener(|page, _, window, cx| page.set_picture(None, window, cx)))
        });
        let picture = h_flex()
            .gap(px(8.0))
            .child(face(&self.user, metrics::SETTINGS_FACE, true, cx))
            .children(remove)
            .child(choose);
        let user = [
            LabeledRow::new(t!("user.name"), name).into_any_element(),
            LabeledRow::new(t!("user.picture"), picture)
                .description(t!("user.picture_about"))
                .into_any_element(),
            self.password_row(window, cx),
        ];
        let lock = [
            LabeledRow::new(t!("user.lock_after"), self.lock_after.clone()),
            LabeledRow::new(
                t!("user.lock_sleep"),
                switch(
                    "lock-sleep",
                    cx.global::<Settings>().energy.lock,
                    |settings, on| settings.energy.lock = on,
                    cx,
                ),
            ),
            backgrounds::row(
                "lock-background",
                t!("user.lock_background"),
                t!("background.as_desktop").into_owned(),
                |settings| &mut settings.background.lock,
                cx,
            ),
        ];
        v_flex()
            .gap(px(18.0))
            .child(part(t!("user.user"), user, cx))
            .child(part(t!("user.lock"), lock, cx))
    }
}
