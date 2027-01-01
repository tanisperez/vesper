//! How the keyboard, the touchpad and the mouse behave.

use serde::{Deserialize, Serialize};

use crate::fields::{Fields, Place, Value, put};

/// A choice with a few values, as the file writes them.
macro_rules! choice {
    ($(#[$about:meta])* $name:ident { $($(#[$first:meta])* $value:ident => $key:literal,)+ }) => {
        $(#[$about])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
        pub enum $name { $($(#[$first])* $value,)+ }

        impl $name {
            pub const ALL: &[$name] = &[$($name::$value),+];

            pub fn key(self) -> &'static str {
                match self { $($name::$value => $key,)+ }
            }

            pub fn parse(key: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|choice| choice.key() == key)
            }
        }
    };
}

choice!(
    /// What the key of the capital letters does.
    Caps {
        #[default]
        Caps => "caps",
        Escape => "escape",
        Control => "control",
        Nothing => "nothing",
    }
);

choice!(
    /// The key that joins the next ones in one letter.
    Compose {
        #[default]
        None => "none",
        RightControl => "right_control",
        Menu => "menu",
    }
);

choice!(
    /// What presses the right button of a touchpad.
    RightClick {
        #[default]
        TwoFingers => "two_fingers",
        Corner => "corner",
    }
);

choice!(
    /// How big the pointer is.
    PointerSize {
        #[default]
        Normal => "normal",
        Large => "large",
        Huge => "huge",
    }
);

impl PointerSize {
    /// How many times the one of the computer.
    pub fn times(self) -> f32 {
        match self {
            PointerSize::Normal => 1.0,
            PointerSize::Large => 1.5,
            PointerSize::Huge => 2.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keyboard {
    /// As `es` or `es(cat)`, in order. Without any, the ones of the computer.
    pub layouts: Vec<String>,
    /// Whether a key that stays down writes again.
    pub repeat: bool,
    /// In milliseconds, before the first time.
    pub delay: u16,
    /// Times in a second.
    pub rate: u16,
    /// Whether the numbers at the right write numbers when the session starts.
    pub numbers: bool,
    pub caps: Caps,
    pub compose: Compose,
}

impl Keyboard {
    pub const DELAYS: (u16, u16) = (150, 1000);
    pub const RATES: (u16, u16) = (5, 60);
    /// A keyboard cannot have more at once.
    pub const MOST_LAYOUTS: usize = 4;

    /// The options of XKB for its keys.
    pub fn options(&self) -> Vec<&'static str> {
        let caps = match self.caps {
            Caps::Caps => None,
            Caps::Escape => Some("caps:escape"),
            Caps::Control => Some("caps:ctrl_modifier"),
            Caps::Nothing => Some("caps:none"),
        };
        let compose = match self.compose {
            Compose::None => None,
            Compose::RightControl => Some("compose:rctrl"),
            Compose::Menu => Some("compose:menu"),
        };
        caps.into_iter().chain(compose).collect()
    }
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            layouts: Vec::new(),
            repeat: true,
            delay: 400,
            rate: 30,
            numbers: false,
            caps: Caps::default(),
            compose: Compose::default(),
        }
    }
}

/// The speed of a pointer: 50 is the one that it has by itself.
pub const SPEEDS: (u8, u8) = (0, 100);

/// From -1 to 1, as libinput wants it.
pub fn speed(speed: u8) -> f64 {
    (f64::from(speed) - 50.0) / 50.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Touchpad {
    pub on: bool,
    pub tap: bool,
    /// The content follows the fingers.
    pub natural: bool,
    pub right_click: RightClick,
    pub speed: u8,
    /// Whether it is off for a moment while the user writes.
    pub rest_while_typing: bool,
    /// Whether it is off while there is a mouse.
    pub off_with_mouse: bool,
}

impl Default for Touchpad {
    fn default() -> Self {
        Self {
            on: true,
            tap: true,
            natural: true,
            right_click: RightClick::default(),
            speed: 50,
            rest_while_typing: true,
            off_with_mouse: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mouse {
    pub speed: u8,
    /// Whether it goes further when it moves faster.
    pub acceleration: bool,
    pub natural: bool,
    pub left_handed: bool,
    pub size: PointerSize,
}

impl Default for Mouse {
    fn default() -> Self {
        Self {
            speed: 50,
            acceleration: true,
            natural: false,
            left_handed: false,
            size: PointerSize::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Input {
    pub keyboard: Keyboard,
    pub touchpad: Touchpad,
    pub mouse: Mouse,
}

impl Fields for Input {
    fn fields(&self) -> Vec<(Place, Value)> {
        let (keyboard, touchpad, mouse) = (&self.keyboard, &self.touchpad, &self.mouse);
        vec![
            (("keyboard", "layouts"), keyboard.layouts.as_slice().into()),
            (("keyboard", "repeat"), keyboard.repeat.into()),
            (("keyboard", "delay"), i64::from(keyboard.delay).into()),
            (("keyboard", "rate"), i64::from(keyboard.rate).into()),
            (("keyboard", "num_lock"), keyboard.numbers.into()),
            (("keyboard", "caps_lock"), keyboard.caps.key().into()),
            (("keyboard", "compose"), keyboard.compose.key().into()),
            (("touchpad", "enabled"), touchpad.on.into()),
            (("touchpad", "tap"), touchpad.tap.into()),
            (("touchpad", "natural_scroll"), touchpad.natural.into()),
            (
                ("touchpad", "right_click"),
                touchpad.right_click.key().into(),
            ),
            (("touchpad", "speed"), i64::from(touchpad.speed).into()),
            (
                ("touchpad", "off_while_typing"),
                touchpad.rest_while_typing.into(),
            ),
            (
                ("touchpad", "off_with_mouse"),
                touchpad.off_with_mouse.into(),
            ),
            (("mouse", "speed"), i64::from(mouse.speed).into()),
            (("mouse", "acceleration"), mouse.acceleration.into()),
            (("mouse", "natural_scroll"), mouse.natural.into()),
            (("mouse", "left_handed"), mouse.left_handed.into()),
            (("mouse", "pointer_size"), mouse.size.key().into()),
        ]
    }

    fn set(&mut self, place: Place, value: &Value) {
        let (keyboard, touchpad, mouse) = (&mut self.keyboard, &mut self.touchpad, &mut self.mouse);
        let within = |(from, to): (u16, u16)| {
            let number = value.number(from.into(), to.into());
            number.and_then(|number| u16::try_from(number).ok())
        };
        let speed = || {
            let number = value.number(SPEEDS.0.into(), SPEEDS.1.into());
            number.and_then(|number| u8::try_from(number).ok())
        };
        let on = value.switch();
        match place {
            ("keyboard", "layouts") => {
                let layouts = value.list().map(|layouts| {
                    let layouts = layouts.iter().filter(|layout| is_layout(layout));
                    layouts.take(Keyboard::MOST_LAYOUTS).cloned().collect()
                });
                put(&mut keyboard.layouts, layouts);
            }
            ("keyboard", "repeat") => put(&mut keyboard.repeat, on),
            ("keyboard", "delay") => put(&mut keyboard.delay, within(Keyboard::DELAYS)),
            ("keyboard", "rate") => put(&mut keyboard.rate, within(Keyboard::RATES)),
            ("keyboard", "num_lock") => put(&mut keyboard.numbers, on),
            ("keyboard", "caps_lock") => {
                put(&mut keyboard.caps, value.text().and_then(Caps::parse));
            }
            ("keyboard", "compose") => {
                put(&mut keyboard.compose, value.text().and_then(Compose::parse));
            }
            ("touchpad", "enabled") => put(&mut touchpad.on, on),
            ("touchpad", "tap") => put(&mut touchpad.tap, on),
            ("touchpad", "natural_scroll") => put(&mut touchpad.natural, on),
            ("touchpad", "right_click") => {
                let click = value.text().and_then(RightClick::parse);
                put(&mut touchpad.right_click, click);
            }
            ("touchpad", "speed") => put(&mut touchpad.speed, speed()),
            ("touchpad", "off_while_typing") => put(&mut touchpad.rest_while_typing, on),
            ("touchpad", "off_with_mouse") => put(&mut touchpad.off_with_mouse, on),
            ("mouse", "speed") => put(&mut mouse.speed, speed()),
            ("mouse", "acceleration") => put(&mut mouse.acceleration, on),
            ("mouse", "natural_scroll") => put(&mut mouse.natural, on),
            ("mouse", "left_handed") => put(&mut mouse.left_handed, on),
            ("mouse", "pointer_size") => {
                put(&mut mouse.size, value.text().and_then(PointerSize::parse));
            }
            _ => {}
        }
    }
}

/// Whether it is written as `es` or `es(cat)`. It goes to XKB, which reads files with that name.
fn is_layout(text: &str) -> bool {
    let (layout, variant) = split_layout(text);
    let plain = |name: &str| {
        name.chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "_-+".contains(letter))
    };
    !layout.is_empty() && plain(layout) && plain(variant) && text == join_layout(layout, variant)
}

/// `es(cat)` in its layout and its variant, which may be empty.
pub fn split_layout(text: &str) -> (&str, &str) {
    text.strip_suffix(')')
        .and_then(|text| text.split_once('('))
        .unwrap_or((text, ""))
}

pub fn join_layout(layout: &str, variant: &str) -> String {
    match variant {
        "" => layout.to_string(),
        variant => format!("{layout}({variant})"),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn each_field_is_written_and_read() {
        let changed = Input {
            keyboard: Keyboard {
                layouts: vec!["es(cat)".to_string(), "us".to_string()],
                repeat: false,
                delay: 300,
                rate: 50,
                numbers: true,
                caps: Caps::Escape,
                compose: Compose::Menu,
            },
            touchpad: Touchpad {
                on: false,
                tap: false,
                natural: false,
                right_click: RightClick::Corner,
                speed: 70,
                rest_while_typing: false,
                off_with_mouse: true,
            },
            mouse: Mouse {
                speed: 10,
                acceleration: false,
                natural: true,
                left_handed: true,
                size: PointerSize::Huge,
            },
        };
        let mut read = Input::default();
        for (place, value) in changed.fields() {
            read.set(place, &value);
        }
        assert_eq!(read, changed);
        let same = Input::default().fields().into_iter().zip(changed.fields());
        assert!(
            same.into_iter().all(|(old, new)| old != new),
            "one of them is not tried"
        );
    }

    #[test]
    fn what_a_field_cannot_be_changes_nothing() {
        let mut input = Input::default();
        input.set(("keyboard", "delay"), &Value::from("fast"));
        input.set(("mouse", "pointer_size"), &Value::from("tiny"));
        input.set(("mouse", "volume"), &Value::from(3));
        assert_eq!(input, Input::default());
        input.set(("keyboard", "rate"), &Value::from(900));
        assert_eq!(input.keyboard.rate, 60);
    }

    #[test]
    fn only_the_names_of_layouts_go_to_the_keyboard() {
        let mut input = Input::default();
        let layouts = ["es", "es(cat)", "../x", "us,es", "", "es(", "gb(dvorak)"];
        let layouts = layouts.map(str::to_string);
        input.set(("keyboard", "layouts"), &Value::from(layouts.as_slice()));
        assert_eq!(input.keyboard.layouts, ["es", "es(cat)", "gb(dvorak)"]);
    }

    #[test]
    fn the_speed_in_the_middle_is_the_usual_one() {
        assert_eq!([0, 50, 100].map(speed), [-1.0, 0.0, 1.0]);
    }
}
