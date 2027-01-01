//! How the keyboard, the touchpads and the mice behave, as the user wants them.

use smithay::input::keyboard::{Layout as Index, ModifiersState, XkbConfig};
use smithay::reexports::input::{
    AccelProfile, ClickMethod, Device, DeviceCapability, SendEventsMode,
};
use vesper_core::input::{Input, Keyboard, RightClick, speed, split_layout};
use vesper_core::link::Event;

use crate::keys::{self, Layout};
use crate::state::Vesper;

/// The layouts of the user, or the ones of the computer, each one as `es` or `es(cat)`.
fn layouts(own: &Keyboard, computer: &Layout) -> Vec<String> {
    if !own.layouts.is_empty() {
        return own.layouts.clone();
    }
    let mut variants = computer.variant.split(',');
    let layouts = computer
        .layout
        .split(',')
        .filter(|layout| !layout.is_empty());
    layouts
        .map(|layout| vesper_core::input::join_layout(layout, variants.next().unwrap_or_default()))
        .collect()
}

/// What XKB makes the keyboard with.
pub fn layout(own: &Keyboard) -> Layout {
    let computer = keys::layout();
    let mut layout = Layout::default();
    if own.layouts.is_empty() {
        layout.layout.clone_from(&computer.layout);
        layout.variant.clone_from(&computer.variant);
    } else {
        let (layouts, variants): (Vec<_>, Vec<_>) =
            own.layouts.iter().map(|text| split_layout(text)).unzip();
        layout.layout = layouts.join(",");
        layout.variant = variants.join(",");
    }
    layout.model = computer.model;
    let options = computer.options.split(',').filter(|text| !text.is_empty());
    layout.options = options.chain(own.options()).collect::<Vec<_>>().join(",");
    layout
}

impl Layout {
    pub fn config(&self) -> XkbConfig<'_> {
        XkbConfig {
            layout: &self.layout,
            variant: &self.variant,
            model: &self.model,
            options: (!self.options.is_empty()).then(|| self.options.clone()),
            ..XkbConfig::default()
        }
    }
}

/// Sets a device up. What it cannot do stays as it is.
pub fn set_up(device: &mut Device, input: &Input) {
    // Only a touchpad hears taps.
    if device.config_tap_finger_count() > 0 {
        let touchpad = &input.touchpad;
        let mode = match (touchpad.on, touchpad.off_with_mouse) {
            (false, _) => SendEventsMode::DISABLED,
            (true, true) => SendEventsMode::DISABLED_ON_EXTERNAL_MOUSE,
            (true, false) => SendEventsMode::ENABLED,
        };
        let click = match touchpad.right_click {
            RightClick::TwoFingers => ClickMethod::Clickfinger,
            RightClick::Corner => ClickMethod::ButtonAreas,
        };
        let _ = device.config_send_events_set_mode(mode);
        let _ = device.config_tap_set_enabled(touchpad.tap);
        let _ = device.config_scroll_set_natural_scroll_enabled(touchpad.natural);
        let _ = device.config_click_set_method(click);
        let _ = device.config_accel_set_speed(speed(touchpad.speed));
        let _ = device.config_dwt_set_enabled(touchpad.rest_while_typing);
    } else if device.has_capability(DeviceCapability::Pointer) {
        let mouse = &input.mouse;
        let profile = match mouse.acceleration {
            true => AccelProfile::Adaptive,
            false => AccelProfile::Flat,
        };
        let _ = device.config_accel_set_profile(profile);
        let _ = device.config_accel_set_speed(speed(mouse.speed));
        let _ = device.config_scroll_set_natural_scroll_enabled(mouse.natural);
        let _ = device.config_left_handed_set(mouse.left_handed);
    }
}

impl Vesper {
    pub fn set_input(&mut self, input: Input) {
        let used = self.layouts_known().get(self.layout_told).cloned();
        let old = std::mem::replace(&mut self.input, input);
        let (before, now) = (&old.keyboard, self.input.keyboard.clone());
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let keys = |keyboard: &Keyboard| (keyboard.layouts.clone(), keyboard.options());
        if keys(before) != keys(&now) {
            let layout = layout(&now);
            if let Err(error) = keyboard.set_xkb_config(self, layout.config()) {
                log::warn!("the keyboard {:?} does not work: {error}", layout.layout);
            }
            // The one in use stays, in its new place.
            let place = self
                .layouts_known()
                .iter()
                .position(|layout| Some(layout) == used.as_ref());
            if let Some(place) = place.filter(|place| *place > 0) {
                keyboard.with_xkb_state(self, |mut context| {
                    context.set_layout(Index(place as u32));
                });
            }
        }
        // Without a rate nothing repeats.
        let rate = if now.repeat { i32::from(now.rate) } else { 0 };
        keyboard.change_repeat_info(rate, i32::from(now.delay));
        // Only when the session starts: then it is of the key.
        let started = std::mem::replace(&mut self.numbers_set, true);
        if now.numbers && !started {
            let held = keyboard.modifier_state();
            keyboard.set_modifier_state(ModifiersState {
                num_lock: true,
                ..held
            });
        }
        if old.mouse.size != self.input.mouse.size {
            self.cursors.grow(self.input.mouse.size.times());
        }
        let input = self.input.clone();
        if let Some(backend) = &mut self.backend {
            backend.set_devices_up(&input);
        }
        self.tell_layouts();
        self.changed();
    }

    fn layouts_known(&self) -> Vec<String> {
        layouts(&self.input.keyboard, &keys::layout())
    }

    /// Tells the shell which layouts there are, and the one in use.
    pub fn tell_layouts(&mut self) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let active = keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().ok()?;
            Some(xkb.active_layout().0 as usize)
        });
        let active = active.unwrap_or_default();
        self.layout_told = active;
        let layouts = self.layouts_known();
        self.link.tell(Event::Layouts(layouts, active));
    }

    /// The keys of the keyboard itself may change of layout too.
    pub fn follow_layout(&mut self) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let active = keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().ok()?;
            Some(xkb.active_layout().0 as usize)
        });
        if active.is_some_and(|active| active != self.layout_told) {
            self.tell_layouts();
        }
    }

    /// The layout in that place, or the next one.
    pub fn use_layout(&mut self, place: Option<usize>) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        keyboard.with_xkb_state(self, |mut context| match place {
            Some(place) => {
                let known = context
                    .xkb()
                    .lock()
                    .is_ok_and(|xkb| xkb.layouts().count() > place);
                if known {
                    context.set_layout(Index(place as u32));
                }
            }
            None => context.cycle_next_layout(),
        });
        self.tell_layouts();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layouts_of_the_computer_stay_until_the_user_has_some() {
        let computer = Layout {
            layout: "es,us".to_string(),
            variant: "cat,".to_string(),
            ..Layout::default()
        };
        let mut own = Keyboard::default();
        assert_eq!(layouts(&own, &computer), ["es(cat)", "us"]);
        own.layouts = vec!["gb".to_string()];
        assert_eq!(layouts(&own, &computer), ["gb"]);
        assert!(layouts(&Keyboard::default(), &Layout::default()).is_empty());
    }

    #[test]
    fn the_variants_go_with_their_layouts() {
        let own = Keyboard {
            layouts: vec!["es".to_string(), "us(intl)".to_string()],
            ..Keyboard::default()
        };
        let layout = layout(&own);
        assert_eq!(
            (layout.layout.as_str(), layout.variant.as_str()),
            ("es,us", ",intl")
        );
    }
}
