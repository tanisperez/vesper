//! A window on each screen, also on the ones that are plugged in later.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::*;
use telaio_ui::ThemeChoice;
use uuid::Uuid;
use vesper_core::screens::Shows;

use crate::state::settings::Settings;

/// The screens that are on, as the compositor of Vesper knows them.
pub struct Known(pub Vec<vesper_core::screens::Screen>);

impl Global for Known {}

/// What the compositor knows of a screen. Nothing over another one.
pub fn known<'a>(
    screen: &dyn PlatformDisplay,
    cx: &'a App,
) -> Option<&'a vesper_core::screens::Screen> {
    let id = screen.uuid().ok()?;
    // As gpui makes it, from the plug of the screen.
    let own = |plug: &str| Uuid::new_v5(&Uuid::NAMESPACE_DNS, plug.as_bytes());
    let known = cx.try_global::<Known>()?;
    known.0.iter().find(|known| own(&known.plug) == id)
}

/// The screen with the icons of the system and the files.
fn main(cx: &App) -> Option<&vesper_core::screens::Screen> {
    let chosen = cx.global::<Settings>().screens.main.as_deref();
    vesper_core::screens::main(&cx.try_global::<Known>()?.0, chosen)
}

/// Whether a window is on the main screen, which is the only one that there is when nothing is known.
pub fn is_main(window: &Window, cx: &App) -> bool {
    let own = |known: &Known| {
        let own = known.0.iter().filter(|screen| screen.shows == Shows::Own);
        own.count()
    };
    if cx.try_global::<Known>().map_or(0, own) < 2 {
        return true;
    }
    let here = window.display(cx);
    let here = here.as_ref().and_then(|screen| known(&**screen, cx));
    here.zip(main(cx))
        .is_none_or(|(here, main)| here.plug == main.plug)
}

/// Where a screen is among the others. gpui only understands whole scales, and would say that one of 125 % is
/// half as big as it is.
pub fn area(screen: &dyn PlatformDisplay, cx: &App) -> Bounds<Pixels> {
    known(screen, cx).map_or(screen.bounds(), |known| {
        let area = known.area;
        Bounds::new(
            point(px(area.x as f32), px(area.y as f32)),
            size(px(area.width as f32), px(area.height as f32)),
        )
    })
}

/// `None` is the screen that the compositor chooses.
pub type Screen = Option<DisplayId>;

/// The main one first, and the others from left to right, because gpui gives them in any order.
pub fn wanted(first: bool, cx: &App) -> Vec<Screen> {
    let mut displays = cx.displays();
    let main = main(cx).map(|main| main.plug.clone());
    displays.sort_by_key(|screen| {
        let corner = screen.bounds().origin;
        let plug = known(&**screen, cx).map(|known| known.plug.clone());
        (main.is_none() || plug != main, corner.x, corner.y)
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
    let _changes = cx.update(|cx| {
        let other = sender.clone();
        let mut last = main(cx).map(|main| main.plug.clone());
        let mut look = move |cx: &mut App| {
            let now = main(cx).map(|main| main.plug.clone());
            if last != now {
                last = now;
                let _ = other.try_send(());
            }
        };
        let (known, settings) = {
            let look = Rc::new(RefCell::new(move |cx: &mut App| look(cx)));
            let same = look.clone();
            (
                cx.observe_global::<Known>(move |cx| (look.borrow_mut())(cx)),
                cx.observe_global::<Settings>(move |cx| (same.borrow_mut())(cx)),
            )
        };
        let displays = cx.observe_displays(move |_, _| {
            let _ = sender.try_send(());
        });
        (known, settings, displays)
    });
    let mut open: Vec<(Screen, WindowHandle<V>)> = Vec::new();
    let mut first = true;
    loop {
        let screens = cx.update(|cx| wanted(first, cx));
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
