//! The page of the touchpad and the mouse.

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::LabeledRow;
use vesper_core::input::{PointerSize, RightClick, SPEEDS};

use super::controls::{Choice, Dial, Number, switch};
use super::part;
use crate::state::settings::Settings;

pub struct Page {
    right_click: Entity<Choice>,
    touchpad_speed: Entity<Dial>,
    button: Entity<Choice>,
    mouse_speed: Entity<Dial>,
    size: Entity<Choice>,
}

/// What the search of the settings finds here.
pub const WORDS: [&str; 13] = [
    "pointers.touchpad",
    "pointers.tap",
    "pointers.natural",
    "pointers.right_click",
    "pointers.speed",
    "pointers.while_typing",
    "pointers.with_mouse",
    "pointers.fingers",
    "pointers.sideways",
    "pointers.mouse",
    "pointers.acceleration",
    "pointers.button",
    "pointers.size",
];

fn speed(
    get: fn(&Settings) -> u16,
    set: fn(&mut Settings, u16),
    window: &mut Window,
    cx: &mut App,
) -> Entity<Dial> {
    let number = Number {
        range: SPEEDS.0.into()..=SPEEDS.1.into(),
        step: 5,
        get,
        set,
    };
    let percent = |number| t!("energy.percent", number = number).into_owned();
    Dial::new(
        || t!("pointers.speed").into_owned(),
        percent,
        number,
        window,
        cx,
    )
}

const LEFT: &str = "left";
const RIGHT: &str = "right";

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_global::<Settings>(|_, cx| cx.notify()).detach();
        Self {
            right_click: Choice::new(
                "right-click",
                || {
                    let name = |click| match click {
                        RightClick::TwoFingers => t!("pointers.two_fingers"),
                        RightClick::Corner => t!("pointers.corner"),
                    };
                    let all = RightClick::ALL.iter();
                    all.map(|click| (click.key(), name(*click).into_owned()))
                        .collect()
                },
                |settings| settings.input.touchpad.right_click.key(),
                |settings, key| {
                    if let Some(click) = RightClick::parse(key) {
                        settings.input.touchpad.right_click = click;
                    }
                },
                window,
                cx,
            ),
            touchpad_speed: speed(
                |settings| settings.input.touchpad.speed.into(),
                |settings, speed| settings.input.touchpad.speed = speed as u8,
                window,
                cx,
            ),
            button: Choice::new(
                "main-button",
                || {
                    vec![
                        (LEFT, t!("pointers.left").into_owned()),
                        (RIGHT, t!("pointers.right").into_owned()),
                    ]
                },
                |settings| match settings.input.mouse.left_handed {
                    true => RIGHT,
                    false => LEFT,
                },
                |settings, key| settings.input.mouse.left_handed = key == RIGHT,
                window,
                cx,
            ),
            mouse_speed: speed(
                |settings| settings.input.mouse.speed.into(),
                |settings, speed| settings.input.mouse.speed = speed as u8,
                window,
                cx,
            ),
            size: Choice::new(
                "pointer-size",
                || {
                    let name = |size| match size {
                        PointerSize::Normal => t!("pointers.normal"),
                        PointerSize::Large => t!("pointers.large"),
                        PointerSize::Huge => t!("pointers.huge"),
                    };
                    let all = PointerSize::ALL.iter();
                    all.map(|size| (size.key(), name(*size).into_owned()))
                        .collect()
                },
                |settings| settings.input.mouse.size.key(),
                |settings, key| {
                    if let Some(size) = PointerSize::parse(key) {
                        settings.input.mouse.size = size;
                    }
                },
                window,
                cx,
            ),
        }
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = cx.global::<Settings>();
        let (touchpad, mouse, gesture) = (
            settings.input.touchpad,
            settings.input.mouse,
            settings.gesture,
        );
        let on = switch(
            "touchpad",
            touchpad.on,
            |settings, on| settings.input.touchpad.on = on,
            cx,
        );
        let tap = switch(
            "tap",
            touchpad.tap,
            |settings, on| settings.input.touchpad.tap = on,
            cx,
        );
        let natural = switch(
            "touchpad-natural",
            touchpad.natural,
            |settings, on| settings.input.touchpad.natural = on,
            cx,
        );
        let typing = switch(
            "while-typing",
            touchpad.rest_while_typing,
            |settings, on| settings.input.touchpad.rest_while_typing = on,
            cx,
        );
        let with_mouse = switch(
            "with-mouse",
            touchpad.off_with_mouse,
            |settings, on| settings.input.touchpad.off_with_mouse = on,
            cx,
        );
        let sideways = switch(
            "sideways",
            gesture,
            |settings, on| settings.gesture = on,
            cx,
        );
        let acceleration = switch(
            "acceleration",
            mouse.acceleration,
            |settings, on| settings.input.mouse.acceleration = on,
            cx,
        );
        let mouse_natural = switch(
            "mouse-natural",
            mouse.natural,
            |settings, on| settings.input.mouse.natural = on,
            cx,
        );
        v_flex()
            .gap(px(18.0))
            .child(part(
                t!("pointers.touchpad"),
                [
                    LabeledRow::new(t!("pointers.touchpad"), on),
                    LabeledRow::new(t!("pointers.tap"), tap),
                    LabeledRow::new(t!("pointers.natural"), natural)
                        .description(t!("pointers.natural_about")),
                    LabeledRow::new(t!("pointers.right_click"), self.right_click.clone()),
                    LabeledRow::new(t!("pointers.speed"), self.touchpad_speed.clone()),
                    LabeledRow::new(t!("pointers.while_typing"), typing),
                    LabeledRow::new(t!("pointers.with_mouse"), with_mouse),
                ],
                cx,
            ))
            .child(part(
                t!("pointers.fingers"),
                [LabeledRow::new(t!("pointers.sideways"), sideways)
                    .description(t!("pointers.sideways_about"))],
                cx,
            ))
            .child(part(
                t!("pointers.mouse"),
                [
                    LabeledRow::new(t!("pointers.speed"), self.mouse_speed.clone()),
                    LabeledRow::new(t!("pointers.acceleration"), acceleration),
                    LabeledRow::new(t!("pointers.natural"), mouse_natural),
                    LabeledRow::new(t!("pointers.button"), self.button.clone()),
                    LabeledRow::new(t!("pointers.size"), self.size.clone()),
                ],
                cx,
            ))
    }
}
