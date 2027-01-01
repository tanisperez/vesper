//! The settings while the shell runs: a change is seen at once and is written to the file.

use gpui_kit::*;

use crate::state::settings::{self, Settings};
use crate::state::{date, locale};
use crate::theme;

/// What follows a setting reads it from here, and observes it as a global.
impl Global for Settings {}

/// Changes the settings from `window`.
pub fn change(window: &mut Window, cx: &mut App, change: impl FnOnce(&mut Settings)) {
    if try_out(window, cx, change) {
        save(cx);
    }
}

/// Writes what was only tried.
pub fn save(cx: &App) {
    settings::save(cx.global::<Settings>());
}

/// The same without writing it, for what changes many times until the user leaves it. Gives whether it
/// changed.
pub fn try_out(window: &mut Window, cx: &mut App, change: impl FnOnce(&mut Settings)) -> bool {
    let old = cx.global::<Settings>();
    let mut new = old.clone();
    change(&mut new);
    if new == *old {
        return false;
    }
    if new.language != old.language {
        locale::apply(locale::resolve(new.language));
    }
    date::use_twelve_hours(new.region.twelve_hours);
    let (family, mode) = (new.color_theme != old.color_theme, new.theme != old.theme);
    if family {
        theme::change(cx, &new);
    }
    if family || mode {
        new.theme.apply(Some(window), cx);
    }
    cx.set_global(new);
    cx.refresh_windows();
    true
}
