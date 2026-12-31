//! What the shell only does over the compositor of Vesper: the windows to choose from, the key of the start menu,
//! and the colors of the title bars.

use std::time::Duration;

use gpui_kit::component::Theme;
use gpui_kit::layer_shell::{KeyboardInteractivity, Layer};
use gpui_kit::*;
use telaio_ui::PaletteExt as _;
use vesper_core::link::{Colors, Event, Request};
use vesper_system::desktop::{self, Desktop};
use vesper_system::session::{self, Told};

use crate::views::{Choices, Faces, Notices, Wallpaper};
use crate::{bars, screens};

/// The name of the wallpaper for the compositor.
const WALLPAPER: &str = "vesper-wallpaper";
/// What the compositor needs to put the lock on the screens, before the computer sleeps.
const LOCKING: Duration = Duration::from_millis(400);

struct Link(Desktop);

impl Global for Link {}

/// Asks the compositor for something. The other ones do not have it.
pub fn ask(request: &Request, cx: &App) {
    if let Some(link) = cx.try_global::<Link>() {
        link.0.ask(request);
    }
}

pub fn is_vesper(cx: &App) -> bool {
    cx.has_global::<Link>()
}

pub fn keep(faces: Entity<Faces>, notices: Entity<Notices>, cx: &mut App) {
    let Some((desktop, events)) = desktop::connect() else {
        return;
    };
    log::info!("over the compositor of Vesper");
    cx.set_global(Link(desktop));
    tell_colors(cx);
    let choices = cx.new(|_| Choices::new(faces));
    tell_notices(&notices, cx);
    follow_session(cx);
    cx.spawn(async move |cx| {
        let options = |screen, _| {
            let keyboard = KeyboardInteractivity::None;
            screens::covering(screen, WALLPAPER, Layer::Background, keyboard)
        };
        screens::cover(options, |_, _, _| Wallpaper, cx).await;
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok((event, pixels)) = events.recv().await {
            cx.update(|cx| match event {
                Event::Choose(chooser) => {
                    choices.update(cx, |choices, cx| choices.show(chooser, cx))
                }
                Event::Picture { id, width, height } => {
                    let size = (width, height);
                    choices.update(cx, |choices, cx| choices.picture(id, size, pixels, cx));
                }
                Event::Locked(locked) => locked_now(locked, cx),
                // They are for the lock.
                Event::Waiting(_) | Event::Keyboard(_) => {}
                Event::Menu { x, y } => bars::toggle_start(point(px(x as f32), px(y as f32)), cx),
            });
        }
    })
    .detach();
}

/// Locks it when logind asks, and before the computer sleeps.
fn follow_session(cx: &mut App) {
    let (sender, told) = async_channel::unbounded();
    let following = cx.background_executor().spawn(session::follow(sender));
    cx.spawn(async move |cx| {
        while let Ok(told) = told.recv().await {
            cx.update(|cx| match told {
                Told::Lock => ask(&Request::Lock, cx),
                Told::Unlock => ask(&Request::Unlock, cx),
                Told::Sleep(waits) => {
                    ask(&Request::Lock, cx);
                    let locked = cx.background_executor().timer(LOCKING);
                    cx.background_executor()
                        .spawn(async move {
                            locked.await;
                            drop(waits);
                        })
                        .detach();
                }
            });
        }
        drop(following);
    })
    .detach();
}

fn locked_now(locked: bool, cx: &App) {
    cx.background_executor()
        .spawn(session::tell_locked(locked))
        .detach();
}

/// The lock says which applications notified, and not what.
fn tell_notices(notices: &Entity<Notices>, cx: &mut App) {
    let mut last = Vec::new();
    cx.observe(notices, move |notices, cx| {
        let now = notices.read(cx).state.waiting();
        if last != now {
            last.clone_from(&now);
            ask(&Request::Waiting(now), cx);
        }
    })
    .detach();
}

/// Now, and each time that they are others.
fn tell_colors(cx: &mut App) {
    let mut last = colors(cx);
    ask(&Request::Colors(last), cx);
    cx.observe_global::<Theme>(move |cx| {
        let now = colors(cx);
        if std::mem::replace(&mut last, now) != now {
            ask(&Request::Colors(now), cx);
        }
    })
    .detach();
}

fn colors(cx: &App) -> Colors {
    let palette = cx.palette();
    let solid = |color: Hsla| {
        // Some are a tint of what is under them.
        let color = palette.chrome.opacity(1.0).blend(color).to_rgb();
        [color.r, color.g, color.b].map(|part| (part * 255.0).round() as u8)
    };
    Colors {
        bar: solid(palette.chrome),
        text: solid(palette.fg),
        faint: solid(palette.fg_muted),
        hover: solid(palette.hover),
        danger: solid(palette.danger),
        border: solid(palette.border_strong),
        accent: solid(palette.accent),
    }
}
