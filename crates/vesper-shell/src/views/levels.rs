//! The volume or the light of the screen, for a moment in the middle of the screen when it changes from
//! outside of its panel, as with a key.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::{PaletteExt as _, ThemeChoice};
use vesper_core::bar::{Position, Shape};
use vesper_core::sound::Volume;
use vesper_system::brightness;

use super::Sound;
use super::panel::{self, Kind};
use super::settings::{self, Page};
use super::sound::volume_icon;
use crate::energy;
use crate::state::settings::Settings;
use crate::theme::metrics;

/// The name the compositor sees, for its own rules.
const NAMESPACE: &str = "vesper-level";
/// How long it stays after the last change.
const STAY: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Sound(Volume),
    Light(u8),
}

impl Level {
    /// The panel that already shows it.
    fn panel(self) -> Kind {
        match self {
            Level::Sound(_) => Kind::Sound,
            Level::Light(_) => Kind::Battery,
        }
    }
}

/// Opens and closes the window.
pub struct Levels {
    /// The output of the sound and its volume. Another output is not a change of the volume.
    sound: Option<(String, Volume)>,
    light: Option<u8>,
    shown: Level,
    window: Option<WindowHandle<LevelView>>,
    opening: bool,
    hiding: Task<()>,
    _light: Task<()>,
}

impl Levels {
    pub fn new(sound: &Entity<Sound>, cx: &mut Context<Self>) -> Self {
        cx.observe(sound, |this, sound, cx| {
            let output = sound.read(cx).state.output.as_ref();
            let now = output.map(|output| (output.id.clone(), output.volume));
            let old = std::mem::replace(&mut this.sound, now.clone());
            if let (Some((old, before)), Some((id, volume))) = (old, now)
                && old == id
                && before != volume
            {
                this.show(Level::Sound(volume), cx);
            }
        })
        .detach();
        let (sender, changes) = async_channel::unbounded();
        let following = cx.background_executor().spawn(brightness::follow(sender));
        let light = cx.spawn(async move |this, cx| {
            let _following = following;
            while let Ok(percent) = changes.recv().await {
                let updated = this.update(cx, |this, cx| {
                    // The first one is the light that there was.
                    let own = energy::made_light(percent, cx);
                    if this.light.replace(percent).is_some() && !own {
                        this.show(Level::Light(percent), cx);
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        });
        Self {
            sound: None,
            light: None,
            shown: Level::Light(0),
            window: None,
            opening: false,
            hiding: Task::ready(()),
            _light: light,
        }
    }

    fn show(&mut self, level: Level, cx: &mut Context<Self>) {
        let in_page = matches!(level, Level::Sound(_)) && settings::shows(Page::Sound, cx);
        if in_page || panel::shows(level.panel(), cx) {
            return;
        }
        self.shown = level;
        self.hiding = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STAY).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(window) = this.window.take() {
                    let _ = window.update(cx, |_, window, _| window.remove_window());
                }
            });
        });
        cx.notify();
        if self.window.is_none() && !self.opening {
            self.open(cx);
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        self.opening = true;
        let (settings, levels) = (cx.global::<Settings>().clone(), cx.entity());
        let opened = cx.open_window(options(&settings), move |window, cx| {
            settings.theme.apply(Some(window), cx);
            telaio_app::window::follow_system_appearance(window, |cx| {
                cx.global::<Settings>().theme == ThemeChoice::System
            });
            cx.new(|cx| {
                cx.observe(&levels, |_, _, cx| cx.notify()).detach();
                LevelView {
                    position: settings.position,
                    levels,
                }
            })
        });
        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            let _ = this.update(cx, |this, _| {
                this.opening = false;
                match opened {
                    Ok(window) => this.window = Some(window),
                    Err(error) => log::warn!("could not show the level: {error}"),
                }
            });
        })
        .detach();
    }
}

fn options(settings: &Settings) -> WindowOptions {
    let edge = match settings.position {
        Position::Top => Anchor::TOP,
        Position::Bottom => Anchor::BOTTOM,
    };
    // The place of the bar ends at its edge, and a floating one has the same space around.
    let far = match settings.shape {
        Shape::Full => 0.0,
        Shape::Floating => settings.shape.margin(),
    };
    let (width, height) = metrics::LEVEL;
    WindowOptions {
        titlebar: None,
        focus: false,
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            Point::default(),
            size(
                px(width + 2.0 * metrics::PANEL_SHADOW_SIDE),
                px(height + metrics::LEVEL_GAP + metrics::PANEL_SHADOW_FAR),
            ),
        ))),
        app_id: Some(vesper_cli::IDENTITY.app_id.to_string()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: NAMESPACE.to_string(),
            // Also over a full screen film.
            layer: Layer::Overlay,
            anchor: edge,
            margin: Some((px(far), px(0.0), px(far), px(0.0))),
            keyboard_interactivity: KeyboardInteractivity::None,
            ..Default::default()
        }),
        ..Default::default()
    }
}

struct LevelView {
    position: Position,
    levels: Entity<Levels>,
}

impl Render for LevelView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let (icon, name, percent, off) = match self.levels.read(cx).shown {
            Level::Sound(volume) => (
                volume_icon(volume),
                t!("sound.volume"),
                volume.percent,
                volume.muted,
            ),
            Level::Light(percent) => (IconName::Sun, t!("battery.brightness"), percent, false),
        };
        let (text, fill) = match off {
            true => (palette.fg_muted, palette.fg_subtle),
            false => (palette.fg, palette.accent),
        };
        let (near, far) = (px(metrics::LEVEL_GAP), px(metrics::PANEL_SHADOW_FAR));
        let track = div()
            .flex_1()
            .h(px(metrics::LEVEL_TRACK))
            .rounded_full()
            .bg(palette.border_strong)
            .child(
                div()
                    .h_full()
                    .w(relative(f32::from(percent.min(100)) / 100.0))
                    .rounded_full()
                    .bg(fill),
            );
        let level = h_flex()
            .id("level")
            .role(Role::Status)
            .aria_label(format!("{name}: {percent} %"))
            .size_full()
            .gap(px(12.0))
            .px(px(16.0))
            .border_1()
            .border_color(palette.border_strong)
            .rounded(px(metrics::RADIUS_LG))
            .bg(palette.overlay)
            .shadow(palette.shadow.clone())
            .text_color(text)
            .child(Icon::new(icon).with_size(px(19.0)))
            .child(track)
            .child(
                div()
                    .w(px(metrics::LEVEL_NUMBER))
                    .text_right()
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{percent} %")),
            );
        v_flex()
            .size_full()
            .px(px(metrics::PANEL_SHADOW_SIDE))
            .map(|space| match self.position {
                Position::Top => space.pt(near).pb(far),
                Position::Bottom => space.pt(far).pb(near),
            })
            .font_family(telaio_ui::Fonts::default().ui_family)
            .text_size(px(metrics::PANEL_TEXT))
            .child(level)
    }
}
