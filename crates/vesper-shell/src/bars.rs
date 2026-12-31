//! A bar on each screen, also on the ones that are plugged in later.

use std::collections::HashMap;

use gpui_kit::*;
use telaio_app::window;
use telaio_ui::ThemeChoice;

use crate::state::settings::Settings;
use crate::views::{self, Bar, Shared};

/// `None` is the screen that the compositor chooses.
type Screen = Option<DisplayId>;

/// Opens and closes the bars as the screens come and go. It only ends when the first ones cannot open.
pub async fn keep(settings: &Settings, shared: &Shared, cx: &mut AsyncApp) -> Result<()> {
    let (sender, changes) = async_channel::unbounded();
    let _changes = cx.update(|cx| {
        cx.observe_displays(move |_, _| {
            let _ = sender.try_send(());
        })
    });
    let mut bars: HashMap<Screen, AnyWindowHandle> = HashMap::new();
    let mut first = true;
    loop {
        let screens = wanted(cx.update(|cx| cx.displays()), first);
        log::info!("{} screens", screens.len());
        for (screen, bar) in &bars {
            if !screens.contains(screen) {
                // The compositor may have closed it with its screen.
                let _ = bar.update(cx, |_, window, _| window.remove_window());
            }
        }
        bars.retain(|screen, _| screens.contains(screen));
        for screen in screens {
            if bars.contains_key(&screen) {
                continue;
            }
            match open(settings, screen, shared.clone(), cx).await {
                Ok(bar) => drop(bars.insert(screen, bar)),
                Err(error) if first => return Err(error),
                // It may be gone already.
                Err(error) => log::warn!("no bar on a new screen: {error}"),
            }
        }
        first = false;
        if changes.recv().await.is_err() {
            return Ok(());
        }
        // Only the last of several changes matters.
        while changes.try_recv().is_ok() {}
    }
}

fn wanted(displays: Vec<std::rc::Rc<dyn PlatformDisplay>>, first: bool) -> Vec<Screen> {
    let screens: Vec<Screen> = displays.iter().map(|screen| Some(screen.id())).collect();
    // The compositor may not have named the screens yet when the shell starts.
    if screens.is_empty() && first {
        return vec![None];
    }
    screens
}

async fn open(
    settings: &Settings,
    screen: Screen,
    shared: Shared,
    cx: &mut AsyncApp,
) -> Result<AnyWindowHandle> {
    let apps = shared.tasks.read_with(cx, |tasks, _| tasks.bar.len());
    let options = views::window_options(settings, screen, apps);
    let settings = settings.clone();
    let opened = cx.open_window(options, move |window, cx| {
        settings.theme.apply(Some(window), cx);
        let follows = settings.theme == ThemeChoice::System;
        window::follow_system_appearance(window, move |_| follows);
        cx.new(|cx| Bar::new(&settings, shared, window, cx))
    });
    Ok(opened.await?.into())
}
