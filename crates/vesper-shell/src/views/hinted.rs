//! The hints of the buttons. gpui-component draws its own only in windows with a `Root`, which the ones of the shell do
//! not have, so these are the ones of gpui.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::components::IconButton;

/// An element that says what it is when the pointer rests on it.
pub fn hinted(element: Stateful<Div>, hint: impl Into<SharedString>) -> Stateful<Div> {
    let hint = hint.into();
    element.tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
}

/// The same for a button with only an icon. `id` is not the one of the button.
pub fn button(
    id: impl Into<ElementId>,
    button: IconButton,
    hint: impl Into<SharedString>,
) -> Stateful<Div> {
    let hint = hint.into();
    // The button keeps it too, for the screen readers.
    let button = button.tooltip(hint.clone());
    hinted(div().id(id).flex_none().child(button), hint)
}
