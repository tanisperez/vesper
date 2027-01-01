//! The panel of the clock: a month, with today marked.

use chrono::{Datelike as _, Local, NaiveDate};
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::IconButton;
use vesper_core::bar::Position;
use vesper_core::calendar::{Month, WEEK};

use super::{hinted, panel};
use crate::state::date;
use crate::state::settings::Settings;
use crate::theme::metrics;

pub struct Calendar {
    position: Position,
    today: NaiveDate,
    month: Month,
    focus: FocusHandle,
}

impl Calendar {
    pub fn new(position: Position, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let today = Local::now().date_naive();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            position,
            today,
            month: Month::of(today),
            focus,
        }
    }

    fn show(&mut self, month: Month, cx: &mut Context<Self>) {
        self.month = month;
        cx.notify();
    }

    fn day(&self, day: NaiveDate, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let cell = cell(metrics::CALENDAR_DAY_HEIGHT)
            .text_size(px(12.5))
            .child(day.day().to_string());
        if day == self.today {
            cell.rounded(px(metrics::RADIUS_MD))
                .bg(palette.accent)
                .text_color(palette.accent_fg)
                .font_weight(FontWeight::SEMIBOLD)
        } else if self.month.contains(day) {
            cell
        } else {
            cell.text_color(palette.fg_muted)
        }
    }
}

/// One of the seven of a row.
fn cell(height: f32) -> Div {
    div()
        .flex_1()
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
}

fn row() -> Div {
    h_flex().w_full().gap(px(metrics::CALENDAR_GAP))
}

impl Render for Calendar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let locale = rust_i18n::locale();
        let arrow = |id: &'static str, icon, label: String, to: fn(Month) -> Month| {
            let button = IconButton::new("button", icon)
                .box_size(metrics::ICON_BUTTON_LG)
                .icon_size(16.0)
                .on_click(cx.listener(move |this, _, _, cx| this.show(to(this.month), cx)));
            hinted::button(id, button, label)
        };
        let actions = h_flex()
            .gap(px(metrics::CALENDAR_GAP))
            .child(arrow(
                "previous",
                IconName::ChevronLeft,
                t!("calendar.previous").into_owned(),
                |month| month.previous(),
            ))
            .child(arrow(
                "next",
                IconName::ChevronRight,
                t!("calendar.next").into_owned(),
                |month| month.next(),
            ));
        let from_sunday = cx.global::<Settings>().region.from_sunday;
        let order = (0..WEEK).map(|place| match from_sunday {
            true => (place + WEEK - 1) % WEEK + 1,
            false => place + 1,
        });
        let weekdays = order.map(|day| {
            cell(metrics::CALENDAR_WEEKDAY_HEIGHT)
                .text_size(px(11.5))
                .text_color(cx.palette().fg_muted)
                .child(date::initial(day, &locale))
        });
        let days = self.month.days(from_sunday);
        let weeks = days.chunks(WEEK);
        let content = v_flex()
            .gap(px(metrics::CALENDAR_GAP))
            .child(row().children(weekdays))
            .children(weeks.map(|week| row().children(week.iter().map(|day| self.day(*day, cx)))));
        let title = date::month(self.month, &locale);
        panel::frame(title, actions, content, self.position, &self.focus, cx).on_key_down(
            cx.listener(
                |this, event: &KeyDownEvent, _, cx| match event.keystroke.key.as_str() {
                    "left" | "pageup" => this.show(this.month.previous(), cx),
                    "right" | "pagedown" => this.show(this.month.next(), cx),
                    "home" => this.show(Month::of(this.today), cx),
                    _ => {}
                },
            ),
        )
    }
}
