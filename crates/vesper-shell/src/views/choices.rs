//! The windows to choose from, over the others: with Alt+Tab, or to fill the other half of the screen. The compositor
//! has the keyboard and says which one is selected.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::prelude::*;
use gpui_kit::*;
use image::{Frame, RgbaImage};
use rust_i18n::t;
use telaio_ui::components::IconButton;
use telaio_ui::{PaletteExt as _, ThemeChoice};
use vesper_core::choosing::{self, Card};
use vesper_core::link::{Choice, Chooser, Reason, Request};

use super::{Faces, hinted};
use crate::desktop;
use crate::state::settings::Settings;
use crate::theme::metrics;

/// The compositor knows it by this name.
const NAMESPACE: &str = "vesper-choose";

/// Opens and closes the window that shows them.
pub struct Choices {
    faces: Entity<Faces>,
    shown: Option<Chooser>,
    pictures: HashMap<u32, Arc<RenderImage>>,
    window: Option<WindowHandle<ChoicesView>>,
    opening: bool,
}

impl Choices {
    pub fn new(faces: Entity<Faces>) -> Self {
        Self {
            faces,
            shown: None,
            pictures: HashMap::new(),
            window: None,
            opening: false,
        }
    }

    /// Shows others, or none.
    pub fn show(&mut self, chooser: Option<Chooser>, cx: &mut Context<Self>) {
        let place = |chooser: &Option<Chooser>| match chooser.as_ref().map(|shown| &shown.reason) {
            Some(Reason::Fill(area)) => Some(*area),
            _ => None,
        };
        let moved = place(&self.shown) != place(&chooser);
        self.shown = chooser;
        if let Some(chooser) = &self.shown {
            let names: Vec<String> = chooser
                .choices
                .iter()
                .map(|choice| choice.app_id.clone())
                .collect();
            self.faces.update(cx, |faces, cx| {
                faces.find(names.iter().map(String::as_str), cx)
            });
        } else {
            self.pictures.clear();
        }
        if self.shown.is_none() || moved {
            self.close(cx);
        }
        if self.shown.is_some() && self.window.is_none() && !self.opening {
            self.open(cx);
        }
        cx.notify();
    }

    /// How one of them looks. The pixels are in the order of the screen, as gpui wants them.
    pub fn picture(
        &mut self,
        id: u32,
        (width, height): (u32, u32),
        pixels: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let Some(picture) = RgbaImage::from_raw(width, height, pixels) else {
            return log::warn!("the picture of a window is not whole");
        };
        let picture = Arc::new(RenderImage::new(vec![Frame::new(picture)]));
        self.pictures.insert(id, picture);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(window) = self.window.take() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        self.opening = true;
        let (choices, choice) = (cx.entity(), cx.global::<Settings>().theme);
        let opened = cx.open_window(self.options(), move |window, cx| {
            choice.apply(Some(window), cx);
            telaio_app::window::follow_system_appearance(window, |cx| {
                cx.global::<Settings>().theme == ThemeChoice::System
            });
            cx.new(|cx| {
                cx.observe(&choices, |_, _, cx| cx.notify()).detach();
                ChoicesView { choices }
            })
        });
        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            let _ = this.update(cx, |this, cx| {
                this.opening = false;
                match opened {
                    Ok(window) => this.window = Some(window),
                    Err(error) => log::warn!("could not show the windows to choose from: {error}"),
                }
                // The user may have chosen while it opened.
                if this.shown.is_none() {
                    this.close(cx);
                }
            });
        })
        .detach();
    }

    fn options(&self) -> WindowOptions {
        let all = Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT;
        // Over the whole screen, so a click anywhere else is of this window too, or only over the free half.
        let (anchor, margin, room) = match self.shown.as_ref().map(|shown| &shown.reason) {
            Some(Reason::Fill(area)) => {
                let side = |length: i32| px(length as f32);
                let margin = (side(area.y), px(0.0), px(0.0), side(area.x));
                let room = size(side(area.width), side(area.height));
                (Anchor::TOP | Anchor::LEFT, margin, room)
            }
            _ => (all, (px(0.0), px(0.0), px(0.0), px(0.0)), Size::default()),
        };
        WindowOptions {
            titlebar: None,
            focus: false,
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(Point::default(), room))),
            app_id: Some(vesper_cli::IDENTITY.app_id.to_string()),
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: NAMESPACE.to_string(),
                layer: Layer::Overlay,
                anchor,
                margin: Some(margin),
                // It ignores the place of the bar.
                exclusive_zone: Some(px(-1.0)),
                keyboard_interactivity: KeyboardInteractivity::None,
                ..Default::default()
            }),
            ..Default::default()
        }
    }
}

struct ChoicesView {
    choices: Entity<Choices>,
}

/// The parts of the look that change with the reason.
struct Look {
    tall: f32,
    /// The selected one has a button to close it.
    closes: bool,
}

impl ChoicesView {
    fn card(
        &self,
        choice: &Choice,
        selected: bool,
        look: &Look,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let shown = self.choices.read(cx);
        let id = choice.id;
        let wide = choosing::width((choice.width, choice.height), look.tall);
        let face = shown.faces.read(cx).get(&choice.app_id);
        let icon = match face {
            Some(face) => img(face).size(px(metrics::CHOICE_ICON)).into_any_element(),
            None => Icon::new(IconName::AppWindow)
                .with_size(px(metrics::CHOICE_ICON))
                .into_any_element(),
        };
        let desktop = choice.desktop.map(|number| {
            div()
                .flex_none()
                .px(px(7.0))
                .py(px(2.0))
                .rounded(px(metrics::RADIUS_SM))
                .bg(palette.keycap)
                .text_size(px(11.5))
                .font_weight(FontWeight::NORMAL)
                .text_color(palette.fg_muted)
                .child(t!("choices.desktop", number = number).into_owned())
        });
        let cross = (selected && look.closes).then(|| {
            let cross = IconButton::new("button", IconName::X)
                .box_size(metrics::CHOICE_TITLE)
                .icon_size(metrics::CHOICE_CROSS)
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    desktop::ask(&Request::Close(id), cx);
                });
            hinted::button(("close", id as usize), cross, t!("choices.close"))
        });
        let title = if choice.title.is_empty() {
            &choice.app_id
        } else {
            &choice.title
        };
        let frame = div()
            .w(px(wide))
            .h(px(look.tall))
            .rounded(px(metrics::RADIUS_SM))
            .border_1()
            .border_color(palette.border_strong)
            .overflow_hidden();
        let picture = shown.pictures.get(&id).cloned();
        v_flex()
            .id(("choice", id as usize))
            .role(Role::Button)
            .aria_label(title.clone())
            .flex_none()
            .p(px(metrics::CHOICE_PADDING))
            .gap(px(metrics::CHOICE_PADDING))
            .rounded(px(metrics::RADIUS_LG))
            .border_2()
            .border_color(transparent_black())
            .map(|card| match selected {
                true => card.bg(palette.accent_subtle).border_color(palette.accent),
                false => card.hover(|style| style.bg(palette.hover)),
            })
            .child(
                h_flex()
                    .w(px(wide))
                    .h(px(metrics::CHOICE_TITLE))
                    .gap(px(8.0))
                    .font_weight(match selected {
                        true => FontWeight::SEMIBOLD,
                        false => FontWeight::MEDIUM,
                    })
                    .child(icon)
                    .child(div().flex_1().min_w_0().truncate().child(title.clone()))
                    .children(desktop)
                    .children(cross),
            )
            .child(frame.children(
                picture.map(|picture| img(picture).size_full().object_fit(ObjectFit::Contain)),
            ))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                desktop::ask(&Request::Take(id), cx);
            })
    }

    fn cards(
        &self,
        chooser: &Chooser,
        room: (f32, f32),
        tallest: f32,
        closes: bool,
        cx: &App,
    ) -> Div {
        let sizes: Vec<_> = chooser
            .choices
            .iter()
            .map(|choice| (choice.width, choice.height))
            .collect();
        // Its padding, and the line that marks the selected one.
        let around = 2.0 * metrics::CHOICE_PADDING + 4.0;
        let card = Card {
            width: around,
            height: around + metrics::CHOICE_PADDING + metrics::CHOICE_TITLE,
            gap: metrics::CHOICE_GAP,
        };
        let look = Look {
            tall: choosing::height(&sizes, card, room, tallest),
            closes,
        };
        let cards = chooser.choices.iter().enumerate();
        let cards =
            cards.map(|(place, choice)| self.card(choice, place == chooser.selected, &look, cx));
        div()
            .flex()
            .flex_wrap()
            .justify_center()
            .max_w(px(room.0))
            .gap(px(metrics::CHOICE_GAP))
            .children(cards)
    }
}

/// A key as it is on the keyboard.
fn key(name: impl Into<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    h_flex()
        .flex_none()
        .justify_center()
        .min_w(px(metrics::KEY))
        .h(px(metrics::KEY))
        .px(px(5.0))
        .rounded(px(metrics::RADIUS_SM))
        .bg(palette.keycap)
        .border_b_1()
        .border_color(palette.keycap_edge)
        .text_size(px(metrics::KEY_TEXT))
        .text_color(palette.fg)
        .child(name.into())
}

fn hint(keys: &[&str], does: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .gap(px(6.0))
        .children(keys.iter().map(|name| key((*name).to_string(), cx)))
        .child(does.into())
}

impl Render for ChoicesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette().clone();
        let base = div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .font_family(telaio_ui::Fonts::default().ui_family)
            .text_size(px(metrics::PANEL_TEXT))
            .text_color(palette.fg);
        let Some(chooser) = self.choices.read(cx).shown.clone() else {
            return base.into_any_element();
        };
        let space = window.viewport_size();
        let (width, height) = (f32::from(space.width), f32::from(space.height));
        let faces = |name: String| (name, t!("choices.shift").into_owned());
        let next = match &chooser.reason {
            Reason::Fill(_) => {
                let room = (
                    width - 2.0 * metrics::CHOICES_PADDING,
                    height - 2.0 * metrics::CHOICES_MARGIN,
                );
                let cards = self.cards(&chooser, room, metrics::REST_HIGHEST, false, cx);
                let leave = hint(&["Esc"], t!("choices.leave").into_owned(), cx);
                return base
                    .flex_col()
                    .gap(px(metrics::REST_GAP))
                    .rounded(px(metrics::RADIUS_LG))
                    .border_1()
                    .border_color(palette.border_strong)
                    .bg(palette.surface.opacity(0.82))
                    .child(
                        div()
                            .text_size(px(metrics::REST_TITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("choices.rest").into_owned()),
                    )
                    .child(cards)
                    .child(
                        leave
                            .text_size(px(metrics::KEYS_TEXT))
                            .text_color(palette.fg_muted),
                    )
                    .into_any_element();
            }
            Reason::Switch => faces("Tab".to_string()),
            Reason::SwitchSame(name) => faces(name.clone()),
        };
        let (name, shift) = next;
        let room = (
            width - 2.0 * (metrics::CHOICES_MARGIN + metrics::CHOICES_PADDING),
            height
                - 2.0 * (metrics::CHOICES_MARGIN + metrics::CHOICES_PADDING)
                - metrics::CHOICES_KEYS,
        );
        let cards = self.cards(&chooser, room, metrics::CHOICES_HIGHEST, true, cx);
        let keys = h_flex()
            .h(px(metrics::CHOICES_KEYS))
            .px(px(metrics::CHOICES_PADDING))
            .justify_center()
            .gap(px(20.0))
            .bg(palette.surface)
            .border_t_1()
            .border_color(palette.border)
            .rounded_b(px(metrics::RADIUS_LG))
            .text_size(px(metrics::KEYS_TEXT))
            .text_color(palette.fg_muted)
            .child(hint(&[&name], t!("choices.next").into_owned(), cx))
            .child(hint(
                &[&shift, &name],
                t!("choices.previous").into_owned(),
                cx,
            ))
            .child(hint(&["Q"], t!("choices.close").into_owned(), cx))
            .child(hint(&["Esc"], t!("choices.cancel").into_owned(), cx));
        let panel = v_flex()
            .id("choices")
            .role(Role::Dialog)
            .aria_label(t!("choices.switch").into_owned())
            .border_1()
            .border_color(palette.border_strong)
            .rounded(px(metrics::RADIUS_LG))
            .bg(palette.overlay)
            .shadow(palette.shadow.clone())
            .child(div().p(px(metrics::CHOICES_PADDING)).child(cards))
            .child(keys)
            .on_click(|_, _, cx| cx.stop_propagation());
        base.id("around")
            .child(panel)
            .on_click(|_, _, cx| desktop::ask(&Request::Cancel, cx))
            .into_any_element()
    }
}
