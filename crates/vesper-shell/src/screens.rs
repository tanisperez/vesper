//! A window on each screen, also on the ones that are plugged in later.

use std::rc::Rc;

use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::*;
use telaio_ui::ThemeChoice;

use crate::state::settings::Settings;

/// `None` is the screen that the compositor chooses.
pub type Screen = Option<DisplayId>;

/// From left to right, because gpui gives them in any order.
pub fn wanted(mut displays: Vec<Rc<dyn PlatformDisplay>>, first: bool) -> Vec<Screen> {
    displays.sort_by_key(|screen| {
        let corner = screen.bounds().origin;
        (corner.x, corner.y)
    });
    let screens: Vec<Screen> = displays.iter().map(|screen| Some(screen.id())).collect();
    // The compositor may not have named the screens yet when the shell starts.
    if screens.is_empty() && first {
        return vec![None];
    }
    screens
}

/// Covers each screen with a window, whose view knows whether its screen is the first one. It never ends.
pub async fn cover<V: Render>(
    options: impl Fn(Screen, bool) -> WindowOptions,
    build: impl Fn(bool, &mut Window, &mut Context<V>) -> V + Clone + 'static,
    cx: &mut AsyncApp,
) {
    let (sender, changes) = async_channel::unbounded();
    let _displays = cx.update(|cx| {
        cx.observe_displays(move |_, _| {
            let _ = sender.try_send(());
        })
    });
    let mut open: Vec<(Screen, WindowHandle<V>)> = Vec::new();
    let mut first = true;
    loop {
        let screens = wanted(cx.update(|cx| cx.displays()), first);
        // Only the first one has the keyboard, so another first one needs other windows.
        let moved = open.first().map(|(screen, _)| screen) != screens.first();
        let (kept, gone): (Vec<_>, Vec<_>) = open
            .into_iter()
            .partition(|(screen, _)| !moved && screens.contains(screen));
        open = kept;
        for (_, window) in gone {
            // The compositor may have closed it with its screen.
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
        for (place, screen) in screens.into_iter().enumerate() {
            if open.iter().any(|(known, _)| *known == screen) {
                continue;
            }
            let build = build.clone();
            let opened = cx.open_window(options(screen, place == 0), move |window, cx| {
                cx.global::<Settings>().theme.apply(Some(window), cx);
                telaio_app::window::follow_system_appearance(window, |cx| {
                    cx.global::<Settings>().theme == ThemeChoice::System
                });
                cx.new(|cx| build(place == 0, window, cx))
            });
            match opened.await {
                Ok(window) => open.push((screen, window)),
                Err(error) => log::warn!("a screen is not covered: {error}"),
            }
        }
        first = false;
        if changes.recv().await.is_err() {
            return;
        }
        // Only the last of several changes matters.
        while changes.try_recv().is_ok() {}
    }
}

/// A window as big as its screen, under the bars too.
pub fn covering(
    screen: Screen,
    namespace: &str,
    layer: Layer,
    keyboard_interactivity: KeyboardInteractivity,
) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        focus: keyboard_interactivity != KeyboardInteractivity::None,
        display_id: screen,
        window_bounds: Some(WindowBounds::Windowed(Bounds::default())),
        app_id: Some(vesper_cli::IDENTITY.app_id.to_string()),
        window_background: WindowBackgroundAppearance::Opaque,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: namespace.to_string(),
            layer,
            anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
            exclusive_zone: Some(px(-1.0)),
            keyboard_interactivity,
            ..Default::default()
        }),
        ..Default::default()
    }
}
