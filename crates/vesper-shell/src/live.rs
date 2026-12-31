//! The settings while the shell runs: a change is seen at once and is written to the file.

use gpui_kit::*;

use crate::state::locale;
use crate::state::settings::{self, Settings};
use crate::theme;

/// What follows a setting reads it from here, and observes it as a global.
impl Global for Settings {}

/// Changes the settings from `window`.
pub fn change(window: &mut Window, cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let old = cx.global::<Settings>();
    let mut new = old.clone();
    change(&mut new);
    if new == *old {
        return;
    }
    if new.language != old.language {
        locale::apply(locale::resolve(new.language));
    }
    let (family, mode) = (new.color_theme != old.color_theme, new.theme != old.theme);
    if family {
        theme::change(cx, &new);
    }
    if family || mode {
        new.theme.apply(Some(window), cx);
    }
    settings::save(&new);
    cx.set_global(new);
    cx.refresh_windows();
}
