//! Tells the other applications the colors of the shell each time they change.

use gpui_kit::component::Theme;
use gpui_kit::*;
use telaio_ui::PaletteExt as _;
use vesper_system::looks;

use crate::state::looks::{is, look};
use crate::state::settings::Settings;

pub fn keep(settings: &Settings, cx: &mut App) {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let (sender, receiver) = async_channel::unbounded();
    let kde = is(&desktops, "KDE");
    cx.background_executor()
        .spawn(looks::run(receiver, kde))
        .detach();
    if !settings.applications_theme.applies(&desktops) {
        let _ = sender.try_send(None);
        return;
    }
    let theme = settings.color_theme;
    let mut last = None;
    let mut tell = move |cx: &mut App| {
        let dark = cx.palette().dark;
        if last != Some(dark) {
            last = Some(dark);
            let _ = sender.try_send(look(theme, dark));
        }
    };
    tell(cx);
    cx.observe_global::<Theme>(tell).detach();
}
