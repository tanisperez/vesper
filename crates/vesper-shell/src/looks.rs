//! Tells the other applications the colors of the shell each time they change.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::Theme;
use gpui_kit::*;
use telaio_ui::PaletteExt as _;
use vesper_system::looks;

use crate::state::looks::{is, look};
use crate::state::settings::Settings;

pub fn keep(cx: &mut App) {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let (sender, receiver) = async_channel::unbounded();
    let kde = is(&desktops, "KDE");
    cx.background_executor()
        .spawn(looks::run(receiver, kde))
        .detach();
    // `None` until the first time, which also has to tell that there is no look.
    let last = RefCell::new(None);
    let tell = Rc::new(move |cx: &App| {
        let settings = cx.global::<Settings>();
        let applies = settings.applications_theme.applies(&desktops);
        let wanted = applies.then(|| (settings.color_theme, cx.palette().dark));
        if last.replace(Some(wanted)) != Some(wanted) {
            let _ = sender.try_send(wanted.and_then(|(theme, dark)| look(theme, dark)));
        }
    });
    tell(cx);
    let again = tell.clone();
    cx.observe_global::<Theme>(move |cx| again(cx)).detach();
    cx.observe_global::<Settings>(move |cx| tell(cx)).detach();
}
