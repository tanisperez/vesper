//! The applications of the menus, to choose which ones are always in the bar.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{edit_menu_area, input_halo, no_input_menu};
use vesper_core::bar::Position;

use super::start::{Start, picture};
use super::{Tasks, panel};
use crate::state::start;
use crate::theme::metrics;

pub struct Pick {
    position: Position,
    start: Entity<Start>,
    tasks: Entity<Tasks>,
    bar: AnyWindowHandle,
    input: Entity<InputState>,
    /// The ids of the ones that are shown, in order.
    shown: Vec<String>,
    selected: usize,
    scroll: ScrollHandle,
    focus: FocusHandle,
    _typing: Subscription,
}

impl Pick {
    pub fn new(
        position: Position,
        start: Entity<Start>,
        tasks: Entity<Tasks>,
        bar: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("pick.search").into_owned()));
        input.update(cx, |input, cx| input.focus(window, cx));
        let typing = cx.subscribe(&input, |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.selected = 0;
                this.scroll.set_offset(Point::default());
                this.list(cx);
            }
        });
        // The applications arrive after it opens.
        cx.observe(&start, |this, _, cx| this.list(cx)).detach();
        cx.observe(&tasks, |_, _, cx| cx.notify()).detach();
        start.update(cx, |start, cx| start.read(cx));
        let mut this = Self {
            position,
            start,
            tasks,
            bar,
            input,
            shown: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            _typing: typing,
        };
        this.list(cx);
        this
    }

    /// The ones that are not in the bar go first. They keep their place when one is pinned.
    fn list(&mut self, cx: &mut Context<Self>) {
        let search = self.input.read(cx).value().trim().to_string();
        let applications = self.start.read(cx).applications();
        let found = start::search(&search, applications).into_iter();
        let found: Vec<String> = found
            .map(|place| applications[place].application.id.clone())
            .collect();
        let mut same = (found.clone(), self.shown.clone());
        same.0.sort();
        same.1.sort();
        if same.0 != same.1 || !search.is_empty() {
            let pinned = self.tasks.read(cx).bar.pinned();
            let (there, mut new): (Vec<_>, Vec<_>) =
                found.into_iter().partition(|id| pinned.contains(id));
            new.extend(there);
            self.shown = new;
        }
        // Later, because this may answer a change of the same applications.
        let start = self.start.clone();
        cx.defer(move |cx| start.update(cx, |start, cx| start.draw(|_| true, cx)));
        cx.notify();
    }

    fn pin(&self, place: usize, cx: &mut Context<Self>) {
        let applications = self.start.read(cx).applications();
        let id = self.shown.get(place);
        let found = applications
            .iter()
            .find(|known| Some(&known.application.id) == id);
        let Some(application) = found.map(|found| found.application.clone()) else {
            return;
        };
        let (tasks, bar) = (self.tasks.clone(), self.bar);
        cx.defer(move |cx| {
            let _ = bar.update(cx, |_, window, cx| {
                tasks.update(cx, |tasks, cx| tasks.pin(application, window, cx));
            });
        });
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let last = self.shown.len().saturating_sub(1);
        match event.keystroke.key.as_str() {
            "down" => self.selected = (self.selected + 1).min(last),
            "up" => self.selected = self.selected.saturating_sub(1),
            "enter" => self.pin(self.selected, cx),
            _ => return,
        }
        self.scroll.scroll_to_item(self.selected);
        cx.stop_propagation();
        cx.notify();
    }

    fn row(&self, place: usize, id: &str, pinned: bool, cx: &Context<Self>) -> Option<AnyElement> {
        let palette = cx.palette();
        let applications = self.start.read(cx).applications().iter();
        let found = applications
            .into_iter()
            .find(|known| known.application.id == id)?;
        let application = &found.application;
        let selected = place == self.selected;
        let end = match pinned {
            true => panel::end(t!("pick.there").into_owned(), cx).into_any_element(),
            false => Icon::new(IconName::Pin)
                .with_size(px(metrics::MENU_ICON))
                .into_any_element(),
        };
        let row = h_flex()
            .id(("application", place))
            .role(Role::Button)
            .aria_label(application.name.clone())
            .aria_selected(pinned)
            .flex_none()
            .h(px(metrics::PANEL_ROW_TALL))
            .px(px(10.0))
            .gap(px(10.0))
            .rounded(px(metrics::RADIUS_SM))
            .when(selected, |row| row.bg(palette.accent_subtle))
            .child(
                div()
                    .flex_none()
                    .child(picture(Some(found), metrics::PICK_ICON, cx)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.0))
                    .child(div().truncate().child(application.name.clone()))
                    .children(application.about.clone().map(|about| {
                        div()
                            .truncate()
                            .text_size(px(metrics::PANEL_DETAIL_TEXT))
                            .text_color(palette.fg_muted)
                            .child(about)
                    })),
            )
            .child(end)
            .when(!pinned, |row| {
                row.when(!selected, |row| row.hover(|style| style.bg(palette.hover)))
                    .active(|style| style.bg(palette.pressed))
                    .on_click(cx.listener(move |this, _, _, cx| this.pin(place, cx)))
            });
        Some(row.into_any_element())
    }
}

impl Render for Pick {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let pinned = self.tasks.read(cx).bar.pinned();
        let rows = self.shown.iter().enumerate();
        let rows: Vec<_> = rows
            .filter_map(|(place, id)| self.row(place, id, pinned.contains(id), cx))
            .collect();
        let nothing = rows.is_empty().then(|| {
            let text = match self.input.read(cx).value().is_empty() {
                true => String::new(),
                false => t!("pick.nothing").into_owned(),
            };
            panel::note(text, cx)
        });
        let field = h_flex()
            .h(px(metrics::PICK_FIELD))
            .px(px(10.0))
            .gap(px(8.0))
            .rounded(px(metrics::RADIUS_SM))
            .border_1()
            .border_color(palette.accent)
            .bg(palette.raised)
            .shadow(input_halo(palette.focus_halo))
            .child(
                Icon::new(IconName::Search)
                    .with_size(px(15.0))
                    .text_color(palette.fg_muted),
            )
            .child(
                edit_menu_area(&self.input).flex_1().min_w_0().child(
                    Input::new(&self.input)
                        .context_menu(no_input_menu())
                        .appearance(false)
                        .text_size(px(metrics::PANEL_TEXT))
                        .p_0(),
                ),
            );
        let content = v_flex()
            .child(
                h_flex()
                    .h(px(metrics::PANEL_HEADER))
                    .px(px(14.0))
                    .border_b_1()
                    .border_color(palette.border)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("pick.title").into_owned()),
            )
            .child(div().px(px(10.0)).pt(px(10.0)).pb(px(6.0)).child(field))
            .child(
                v_flex()
                    .id("applications")
                    .max_h(px(metrics::PICK_LIST))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(6.0))
                    .pb(px(6.0))
                    .children(rows)
                    .children(nothing),
            );
        panel::window(content, self.position, &self.focus, cx)
            .capture_key_down(cx.listener(|this, event, _, cx| this.key(event, cx)))
    }
}
