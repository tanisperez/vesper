//! The notices on the screen: a window next to the bar while there is one to show.

use std::collections::HashMap;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::components::{IconButton, PrimaryButton, SecondaryButton};
use telaio_ui::{PaletteExt as _, ThemeChoice};
use vesper_core::bar::{Position, Shape};
use vesper_core::link::TAKEN;
use vesper_core::notices::{DEFAULT, Notice, Stay};
use vesper_system::notices::Request;

use super::faces::Faces;
use super::{Notices, notices};
use crate::state::settings::Settings;
use crate::theme::metrics;

/// The name the compositor sees, for its own rules.
const NAMESPACE: &str = "vesper-notices";
/// The ones that are on the screen together. The others wait in the panel.
const TOGETHER: usize = 3;
/// How long one stays after the pointer leaves it, when its time ended meanwhile.
const AFTER_POINTER: Duration = Duration::from_secs(1);

/// Opens and closes the window, and counts the time of each notice.
pub struct Toasts {
    notices: Entity<Notices>,
    faces: Entity<Faces>,
    /// The time of each notice, with the revision that it counts.
    times: HashMap<u32, (u64, Task<()>)>,
    /// The one under the pointer, which waits.
    pointed: Option<u32>,
    window: Option<WindowHandle<ToastsView>>,
    opening: bool,
}

impl Toasts {
    pub fn new(notices: Entity<Notices>, faces: Entity<Faces>, cx: &mut Context<Self>) -> Self {
        cx.observe(&notices, |this, _, cx| this.follow(cx)).detach();
        let manners = |cx: &App| cx.global::<Settings>().notices.clone();
        let mut told = manners(cx);
        notices.read(cx).ask(Request::Manners(told.clone()));
        cx.observe_global::<Settings>(move |this, cx| {
            let now = manners(cx);
            if told != now {
                told.clone_from(&now);
                this.notices.read(cx).ask(Request::Manners(now));
            }
        })
        .detach();
        let place = |cx: &App| {
            let settings = cx.global::<Settings>();
            (settings.position, settings.shape)
        };
        let mut last = place(cx);
        cx.observe_global::<Settings>(move |this, cx| {
            let now = place(cx);
            if std::mem::replace(&mut last, now) != now {
                this.close(cx);
                this.follow(cx);
            }
        })
        .detach();
        Self {
            notices,
            faces,
            times: HashMap::new(),
            pointed: None,
            window: None,
            opening: false,
        }
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let state = self.notices.read(cx).state.clone();
        self.faces.update(cx, |faces, cx| {
            let names = state.list.iter().map(|notice| notice.application.as_str());
            faces.find(names, cx);
        });
        let shown: Vec<&Notice> = state.on_screen().collect();
        self.times
            .retain(|id, _| shown.iter().any(|notice| notice.id == *id));
        for notice in &shown {
            let known = self.times.get(&notice.id);
            if known.is_some_and(|(revision, _)| *revision == notice.revision) {
                continue;
            }
            if let Stay::For(time) = notice.stay {
                let task = self.count(notice.id, time, cx);
                self.times.insert(notice.id, (notice.revision, task));
            }
        }
        if self
            .pointed
            .is_some_and(|id| shown.iter().all(|notice| notice.id != id))
        {
            self.pointed = None;
        }
        match (shown.is_empty(), &self.window) {
            (true, Some(_)) => self.close(cx),
            (false, None) if !self.opening => self.open(cx),
            _ => {}
        }
    }

    fn count(&self, id: u32, time: Duration, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            loop {
                let waits = this.update(cx, |this, cx| this.waits(id, cx));
                match waits {
                    Ok(true) => cx.background_executor().timer(AFTER_POINTER).await,
                    Ok(false) => break,
                    Err(_) => return,
                }
            }
            let _ = this.read_with(cx, |this, cx| {
                this.notices.read(cx).ask(Request::Hide(id));
            });
        })
    }

    /// Whether the pointer is over that one. gpui does not say when it leaves the window.
    fn waits(&self, id: u32, cx: &mut App) -> bool {
        let Some(window) = self.window.filter(|_| self.pointed == Some(id)) else {
            return false;
        };
        let inside = window.update(cx, |_, window, _| window.is_window_hovered());
        inside.unwrap_or_default()
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(window) = self.window.take() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        self.opening = true;
        let (settings, toasts) = (cx.global::<Settings>().clone(), cx.entity());
        let taken = {
            let mut shown = self.notices.read(cx).state.on_screen();
            shown.all(|notice| notice.picture.is_some())
        };
        let namespace = match taken {
            true => TAKEN,
            false => NAMESPACE,
        };
        let opened = cx.open_window(options(&settings, namespace), move |window, cx| {
            settings.theme.apply(Some(window), cx);
            telaio_app::window::follow_system_appearance(window, |cx| {
                cx.global::<Settings>().theme == ThemeChoice::System
            });
            cx.new(|cx| ToastsView::new(settings.position, toasts, window, cx))
        });
        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            let _ = this.update(cx, |this, cx| {
                this.opening = false;
                match opened {
                    Ok(window) => {
                        this.window = Some(window);
                        // They may be gone already.
                        this.follow(cx);
                    }
                    Err(error) => log::warn!("could not show a notice: {error}"),
                }
            });
        })
        .detach();
    }
}

fn options(settings: &Settings, namespace: &str) -> WindowOptions {
    let edge = match settings.position {
        Position::Top => Anchor::TOP,
        Position::Bottom => Anchor::BOTTOM,
    };
    let width = metrics::TOAST_WIDTH + metrics::PANEL_GAP + metrics::PANEL_SHADOW_SIDE;
    // The place of the bar ends at its edge, and a floating one has the same space around.
    let far = match settings.shape {
        Shape::Full => 0.0,
        Shape::Floating => settings.shape.margin(),
    };
    WindowOptions {
        titlebar: None,
        focus: false,
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            Point::default(),
            size(px(width), px(metrics::TOAST_FIRST_HEIGHT)),
        ))),
        app_id: Some(vesper_cli::IDENTITY.app_id.to_string()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: namespace.to_string(),
            layer: Layer::Top,
            anchor: edge | Anchor::RIGHT,
            margin: Some((px(far), px(0.0), px(far), px(0.0))),
            keyboard_interactivity: KeyboardInteractivity::None,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub struct ToastsView {
    position: Position,
    toasts: Entity<Toasts>,
    notices: Entity<Notices>,
    faces: Entity<Faces>,
}

impl ToastsView {
    fn new(
        position: Position,
        toasts: Entity<Toasts>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Toasts { notices, faces, .. } = toasts.read(cx);
        let (notices, faces) = (notices.clone(), faces.clone());
        cx.observe(&notices, |_, _, cx| cx.notify()).detach();
        cx.observe(&faces, |_, _, cx| cx.notify()).detach();
        cx.observe_window_activation(window, |_, _, cx| cx.notify())
            .detach();
        Self {
            position,
            toasts,
            notices,
            faces,
        }
    }

    fn toast(&self, notice: &Notice, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let id = notice.id;
        let ask = |request: Request| {
            let notices = self.notices.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                notices.read(cx).ask(request.clone());
            }
        };
        let buttons = notice.buttons().enumerate().map(|(place, action)| {
            let name = action.name.clone();
            let act = ask(Request::Act(id, action.key.clone()));
            let button = ElementId::Name(format!("{id} {}", action.key).into());
            match place {
                0 => PrimaryButton::new(button, name)
                    .on_click(act)
                    .into_any_element(),
                _ => SecondaryButton::new(button, name)
                    .on_click(act)
                    .into_any_element(),
            }
        });
        let buttons: Vec<_> = buttons.take(metrics::TOAST_BUTTONS).collect();
        let toasts = self.toasts.clone();
        let picture = notice.picture.clone().map(|file| {
            let (width, height) = metrics::TOAST_PICTURE;
            div()
                .flex()
                .justify_center()
                .my(px(6.0))
                .rounded(px(metrics::RADIUS_SM))
                .border_1()
                .border_color(palette.border)
                .bg(palette.surface)
                .overflow_hidden()
                .child(
                    img(file)
                        .max_w(px(width - 2.0))
                        .max_h(px(height))
                        .object_fit(ObjectFit::ScaleDown),
                )
        });
        h_flex()
            .id(("toast", id as usize))
            .role(Role::Alert)
            .aria_label(notice.title.clone())
            .flex_none()
            .w(px(metrics::TOAST_WIDTH))
            .items_start()
            .gap(px(12.0))
            .p(px(14.0))
            .border_1()
            .border_color(palette.border_strong)
            .rounded(px(metrics::RADIUS_LG))
            .bg(palette.overlay)
            .shadow(palette.shadow.clone())
            .on_hover(move |over, _, cx| {
                let over = *over;
                toasts.update(cx, |toasts, _| {
                    if over {
                        toasts.pointed = Some(id);
                    } else if toasts.pointed == Some(id) {
                        toasts.pointed = None;
                    }
                });
            })
            .when(notice.opens(), |toast| {
                toast
                    .cursor_pointer()
                    .on_click(ask(Request::Act(id, DEFAULT.to_string())))
            })
            // A picture takes the place of the icon.
            .when(notice.picture.is_none(), |toast| {
                toast.child(notices::face(notice, metrics::TOAST_ICON, &self.faces, cx))
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .child(
                        h_flex().h(px(20.0)).child(notices::title(notice)).child(
                            IconButton::new(("close", id as usize), IconName::X)
                                .box_size(24.0)
                                .icon_size(14.0)
                                .on_click(ask(Request::Dismiss(id))),
                        ),
                    )
                    .children(picture)
                    .children(notices::body(notice, cx))
                    .when(!buttons.is_empty(), |toast| {
                        toast.child(
                            h_flex()
                                .flex_wrap()
                                .gap(px(8.0))
                                .pt(px(8.0))
                                .children(buttons),
                        )
                    }),
            )
    }
}

impl Render for ToastsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let fonts = telaio_ui::Fonts::default();
        let state = &self.notices.read(cx).state;
        let mut toasts: Vec<_> = state
            .on_screen()
            .take(TOGETHER)
            .map(|notice| self.toast(notice, cx))
            .collect();
        // The newest one is always next to the bar.
        if self.position == Position::Bottom {
            toasts.reverse();
        }
        let near = px(metrics::PANEL_GAP);
        let far = px(metrics::PANEL_SHADOW_FAR);
        let stack = v_flex()
            .relative()
            .flex_none()
            .gap(px(metrics::PANEL_GAP))
            .pr(near)
            .pl(px(metrics::PANEL_SHADOW_SIDE))
            .map(|stack| match self.position {
                Position::Top => stack.pt(near).pb(far),
                Position::Bottom => stack.pt(far).pb(near),
            })
            .children(toasts)
            // The height is only known once it is drawn.
            .child(
                canvas(
                    |bounds, window, _| {
                        let current = window.viewport_size();
                        if (current.height - bounds.size.height).abs() > px(1.0) {
                            window.resize(size(current.width, bounds.size.height.ceil()));
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            );
        v_flex()
            .size_full()
            .when(self.position == Position::Bottom, |space| {
                space.justify_end()
            })
            .font_family(fonts.ui_family)
            .text_size(px(metrics::PANEL_TEXT))
            .text_color(palette.fg)
            .child(stack)
    }
}
