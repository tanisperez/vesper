//! The panel of the bell: the notices of the applications and Do not disturb.

use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use vesper_core::bar::Position;
use vesper_core::notices::{DEFAULT, Notice};
use vesper_system::notices::Request;

use super::faces::Faces;
use super::{Notices, panel};
use crate::state::date;
use crate::theme::metrics;

pub struct NoticesPanel {
    position: Position,
    notices: Entity<Notices>,
    faces: Entity<Faces>,
    focus: FocusHandle,
}

impl NoticesPanel {
    pub fn new(
        position: Position,
        notices: Entity<Notices>,
        faces: Entity<Faces>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.observe(&notices, |this, notices, cx| {
            this.see(&notices, cx);
            cx.notify();
        })
        .detach();
        cx.observe(&faces, |_, _, cx| cx.notify()).detach();
        let this = Self {
            position,
            notices,
            faces,
            focus,
        };
        this.see(&this.notices, cx);
        this
    }

    /// What is in the open panel is already seen.
    fn see(&self, notices: &Entity<Notices>, cx: &App) {
        let notices = notices.read(cx);
        if notices.state.unseen() > 0 {
            notices.ask(Request::See);
        }
    }

    fn card(&self, notice: &Notice, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let when = match notice.at.date_naive() == Local::now().date_naive() {
            true => date::time(&notice.at),
            false => date::ago(&notice.at, &Local::now(), &rust_i18n::locale()),
        };
        let links = notice.buttons().map(|action| {
            let (notices, id, key) = (self.notices.clone(), notice.id, action.key.clone());
            h_flex()
                .id(ElementId::Name(format!("{id} {key}").into()))
                .role(Role::Button)
                .h(px(metrics::NOTICE_LINK))
                .px(px(metrics::PANEL_PADDING))
                .rounded(px(metrics::RADIUS_SM))
                .text_size(px(metrics::PANEL_SECTION_TEXT))
                .text_color(palette.accent_text)
                .hover(|style| style.bg(palette.hover))
                .child(action.name.clone())
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    notices.read(cx).ask(Request::Act(id, key.clone()));
                    panel::close(cx);
                })
        });
        let links: Vec<_> = links.collect();
        let (notices, id) = (self.notices.clone(), notice.id);
        h_flex()
            .id(("notice", notice.id as usize))
            .flex_none()
            .items_start()
            .gap(px(12.0))
            .p(px(12.0))
            .border_1()
            .border_color(palette.border)
            .rounded(px(metrics::RADIUS_LG))
            .bg(palette.raised)
            .when(notice.opens(), |card| {
                card.cursor_pointer()
                    .hover(|style| style.border_color(palette.border_hover))
                    .on_click(move |_, _, cx| {
                        let act = Request::Act(id, DEFAULT.to_string());
                        notices.read(cx).ask(act);
                        panel::close(cx);
                    })
            })
            .child(face(notice, metrics::NOTICE_ICON, &self.faces, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .child(
                        h_flex().gap(px(8.0)).child(title(notice)).child(
                            div()
                                .flex_none()
                                .text_size(px(metrics::PANEL_DETAIL_TEXT))
                                .text_color(palette.fg_muted)
                                .child(when),
                        ),
                    )
                    .children(body(notice, cx))
                    .when(!links.is_empty(), |card| {
                        card.child(h_flex().flex_wrap().ml(px(-8.0)).children(links))
                    }),
            )
    }
}

/// The icon of the application of a notice.
pub fn face(notice: &Notice, size: f32, faces: &Entity<Faces>, cx: &App) -> AnyElement {
    match faces.read(cx).get(&notice.application) {
        Some(face) => img(face).flex_none().size(px(size)).into_any_element(),
        None => Icon::new(IconName::Bell)
            .with_size(px(size * 0.7))
            .text_color(cx.palette().fg_muted)
            .into_any_element(),
    }
}

pub fn title(notice: &Notice) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .font_weight(FontWeight::SEMIBOLD)
        .child(notice.title.clone())
}

/// `None` when it only has a title.
pub fn body(notice: &Notice, cx: &App) -> Option<Div> {
    (!notice.body.is_empty()).then(|| {
        div()
            .text_size(px(metrics::NOTICE_TEXT))
            .text_color(cx.palette().fg_muted)
            .line_clamp(metrics::NOTICE_LINES)
            .child(notice.body.clone())
    })
}

impl Render for NoticesPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let state = &self.notices.read(cx).state;
        let label = t!("notices.silence").into_owned();
        let notices = self.notices.clone();
        let switch = panel::switch(label.clone(), state.silent, false, cx, move |on, cx| {
            notices.read(cx).ask(Request::Silence(on));
        });
        let silence = h_flex()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(metrics::PANEL_SECTION_TEXT))
                    .text_color(palette.fg_muted)
                    .child(label),
            )
            .child(switch);
        let cards: Vec<_> = state
            .list
            .iter()
            .map(|notice| self.card(notice, cx))
            .collect();
        let empty = cards.is_empty();
        let notices = self.notices.clone();
        let content = v_flex()
            .gap(px(8.0))
            .children(cards)
            .when(empty, |content| {
                content.child(panel::note(t!("notices.none"), cx))
            })
            .when(!empty, |content| {
                content.child(
                    h_flex().justify_end().child(
                        h_flex()
                            .id("clear")
                            .role(Role::Button)
                            .h(px(metrics::NOTICE_LINK))
                            .px(px(metrics::PANEL_PADDING))
                            .rounded(px(metrics::RADIUS_SM))
                            .text_size(px(metrics::PANEL_SECTION_TEXT))
                            .text_color(palette.accent_text)
                            .hover(|style| style.bg(palette.hover))
                            .child(t!("notices.clear").into_owned())
                            .on_click(move |_, _, cx| {
                                notices.read(cx).ask(Request::DismissAll);
                            }),
                    ),
                )
            });
        let title = t!("notices.title").into_owned();
        panel::frame(title, silence, content, self.position, &self.focus, cx)
    }
}
