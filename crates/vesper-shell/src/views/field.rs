//! The field of a search, with its icon.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{edit_menu_area, input_halo, no_input_menu};

use crate::theme::metrics;

pub fn search(input: &Entity<InputState>, height: f32, window: &Window, cx: &App) -> Div {
    let palette = cx.palette();
    let focused = input.focus_handle(cx).is_focused(window);
    h_flex()
        .flex_none()
        .h(px(height))
        .px(px(10.0))
        .gap(px(8.0))
        .rounded(px(metrics::RADIUS_SM))
        .border_1()
        .bg(palette.raised)
        .map(|field| match focused {
            true => field
                .border_color(palette.accent)
                .shadow(input_halo(palette.focus_halo)),
            false => field
                .border_color(palette.border_strong)
                .hover(|style| style.border_color(palette.border_hover)),
        })
        .child(
            Icon::new(IconName::Search)
                .with_size(px(metrics::SEARCH_ICON))
                .text_color(palette.fg_muted),
        )
        .child(
            edit_menu_area(input).flex_1().min_w_0().child(
                Input::new(input)
                    .context_menu(no_input_menu())
                    .appearance(false)
                    .text_size(px(metrics::PANEL_TEXT))
                    .p_0(),
            ),
        )
}

/// One that only takes text.
pub fn plain(input: &Entity<InputState>, width: f32, window: &Window, cx: &App) -> Div {
    let palette = cx.palette();
    let focused = input.focus_handle(cx).is_focused(window);
    h_flex()
        .w(px(width))
        .h(px(metrics::SETTINGS_FIELD))
        .px(px(10.0))
        .rounded(px(metrics::RADIUS_SM))
        .border_1()
        .bg(palette.bg)
        .map(|field| match focused {
            true => field
                .border_color(palette.accent)
                .shadow(input_halo(palette.focus_halo)),
            false => field
                .border_color(palette.border_strong)
                .hover(|style| style.border_color(palette.border_hover)),
        })
        .child(
            edit_menu_area(input).flex_1().min_w_0().child(
                Input::new(input)
                    .context_menu(no_input_menu())
                    .appearance(false)
                    .text_size(px(metrics::PANEL_TEXT))
                    .p_0(),
            ),
        )
}
