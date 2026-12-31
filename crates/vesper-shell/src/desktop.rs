//! What the shell only does over the compositor of Vesper: the windows to choose from, the key of the start menu,
//! and the colors of the title bars.

use gpui_kit::component::Theme;
use gpui_kit::*;
use telaio_ui::PaletteExt as _;
use vesper_core::link::{Colors, Event, Request};
use vesper_system::desktop::{self, Desktop};

use crate::bars;
use crate::views::{Choices, Faces};

struct Link(Desktop);

impl Global for Link {}

/// Asks the compositor for something. The other ones do not have it.
pub fn ask(request: &Request, cx: &App) {
    if let Some(link) = cx.try_global::<Link>() {
        link.0.ask(request);
    }
}

pub fn keep(faces: Entity<Faces>, cx: &mut App) {
    let Some((desktop, events)) = desktop::connect() else {
        return;
    };
    log::info!("over the compositor of Vesper");
    cx.set_global(Link(desktop));
    tell_colors(cx);
    let choices = cx.new(|_| Choices::new(faces));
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
                Event::Menu { x, y } => bars::toggle_start(point(px(x as f32), px(y as f32)), cx),
            });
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
