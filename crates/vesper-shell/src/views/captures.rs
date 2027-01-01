//! A frozen screen, where the user chooses what to take and draws over it.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use image::Frame;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{IconButton, PrimaryButton, SecondaryButton, no_input_menu};
use vesper_core::captures::{
    End, Handle, Ink, Mark, NUMBER, NUMBER_TEXT, Part, STROKE, TEXT, TEXT_LINE, Tool, next_wait,
};

use super::hinted;
use crate::captures::{Captures, Frozen};
use crate::state::capture::{Capture, Mode, Next};
use crate::state::picture;
use crate::state::settings::Settings;
use crate::theme::metrics;

/// What goes over the screen, the same with any theme: before something is chosen, around it, and the lines of the
/// mouse.
const VEIL: u32 = 0x0809_126b;
const AROUND: u32 = 0x0809_1294;
const CROSS: u32 = 0xffff_ff66;

/// The text that the user types, and the place of its mark.
struct Typing {
    place: usize,
    input: Entity<InputState>,
    _changes: Subscription,
}

pub struct CaptureView {
    /// Which one of the frozen screens it is.
    place: usize,
    captures: Entity<Captures>,
    focus: FocusHandle,
    typing: Option<Typing>,
    /// What is blurred, in few pixels.
    blurs: Vec<(Part, Arc<RenderImage>)>,
}

impl CaptureView {
    pub fn new(
        place: usize,
        captures: Entity<Captures>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.observe_in(&captures, window, |this, _, window, cx| {
            this.blur(window, cx);
            cx.notify();
        })
        .detach();
        Self {
            place,
            captures,
            focus,
            typing: None,
            blurs: Vec::new(),
        }
    }

    fn frozen<'a>(&self, cx: &'a App) -> Option<&'a Frozen> {
        self.captures.read(cx).frozen.get(self.place)
    }

    /// Draws again only the blurs that are others.
    fn blur(&mut self, window: &mut Window, cx: &App) {
        let captures = self.captures.read(cx);
        let Some((frozen, state)) = captures.frozen.get(self.place).zip(captures.state.as_ref())
        else {
            return;
        };
        let wanted = state.marks.blurred();
        let wanted: Vec<Part> = wanted
            .filter_map(|part| part.shared(&frozen.area))
            .collect();
        if wanted.iter().eq(self.blurs.iter().map(|(part, _)| part)) {
            return;
        }
        let mut old = std::mem::take(&mut self.blurs);
        for part in wanted {
            if let Some(known) = old.iter().position(|(known, _)| *known == part) {
                self.blurs.push(old.swap_remove(known));
                continue;
            }
            let (area, scale) = (frozen.area, frozen.scale());
            let square = part.shifted(-area.x, -area.y).pixels(scale, frozen.size);
            let pixels = frozen.picture.as_bytes(0).unwrap_or_default();
            let small = picture::shrink(pixels, frozen.size.0, square, scale);
            let small = Arc::new(RenderImage::new(vec![Frame::new(small)]));
            self.blurs.push((part, small));
        }
        for (_, gone) in old {
            let _ = window.drop_image(gone);
        }
    }

    /// Does something to what is being taken, and what comes after it.
    fn act(
        &mut self,
        act: impl FnOnce(&mut Capture) -> Next,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.typing.take().is_some() {
            self.focus.focus(window, cx);
        }
        let place = self
            .captures
            .update(cx, |captures, cx| captures.act(act, cx));
        if let Some(place) = place {
            self.type_at(place, window, cx);
        }
    }

    fn type_at(&mut self, place: usize, window: &mut Window, cx: &mut Context<Self>) {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("captures.type").into_owned()));
        input.update(cx, |input, cx| input.focus(window, cx));
        let changes = cx.subscribe(&input, move |this: &mut Self, input, event, cx| {
            if matches!(event, InputEvent::Change) {
                let text = input.read(cx).value().to_string();
                this.captures.update(cx, |captures, cx| {
                    let write = |state: &mut Capture| {
                        state.write(place, text);
                        Next::Stay
                    };
                    captures.act(write, cx);
                });
            }
        });
        self.typing = Some(Typing {
            place,
            input,
            _changes: changes,
        });
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        let typing = self.typing.is_some();
        match event.keystroke.key.as_str() {
            // The first one only ends the text.
            "escape" | "enter" if typing => self.act(
                |state| {
                    state.marks.tidy();
                    Next::Stay
                },
                window,
                cx,
            ),
            "escape" => self.captures.update(cx, Captures::close),
            "enter" => self.act(Capture::enter, window, cx),
            "z" if held.control && !typing => self.undo(window, cx),
            "c" if held.control && !typing => self.captures.update(cx, Captures::copy),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let undo = |state: &mut Capture| {
            state.undo();
            Next::Stay
        };
        self.act(undo, window, cx);
    }

    /// A button that changes something and leaves the rest as it is.
    fn change(
        change: impl Fn(&mut Capture) + 'static,
        cx: &Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _, window, cx| {
            let act = |state: &mut Capture| {
                change(state);
                Next::Stay
            };
            this.act(act, window, cx);
        })
    }

    fn cancel(&self, cx: &Context<Self>) -> Stateful<Div> {
        let button = IconButton::new("button", IconName::X)
            .box_size(metrics::CAPTURE_BUTTON)
            .icon_size(metrics::PANEL_ICON)
            .on_click(cx.listener(|this, _, _, cx| {
                this.captures.update(cx, Captures::close);
            }));
        hinted::button("cancel", button, t!("captures.cancel"))
    }

    /// What to take, before it is chosen.
    fn choices(&self, state: &Capture, cx: &Context<Self>) -> impl IntoElement + use<> {
        let modes = state.modes().map(|mode| {
            let (icon, name) = match mode {
                Mode::Region => (IconName::Scan, t!("captures.region")),
                Mode::Window => (IconName::AppWindow, t!("captures.window")),
                Mode::Screen => (IconName::Monitor, t!("captures.screen")),
                Mode::All => (IconName::Columns2, t!("captures.all")),
            };
            let pick = Self::change(move |state| state.set_mode(mode), cx);
            option(("mode", mode as usize), icon, name, state.mode == mode, cx).on_click(pick)
        });
        let pointer = Self::change(|state| state.pointer = !state.pointer, cx);
        let pointer = option(
            "pointer",
            IconName::MousePointer2,
            t!("captures.pointer"),
            state.pointer,
            cx,
        )
        .on_click(pointer);
        let wait = match state.wait {
            0 => t!("captures.no_wait"),
            seconds => t!("captures.wait", seconds = seconds),
        };
        let wait = option("wait", IconName::Clock, wait, state.wait > 0, cx)
            .on_click(Self::change(|state| state.wait = next_wait(state.wait), cx));
        let bar = toolbar("choices", t!("captures.what"), cx)
            .gap(px(2.0))
            .children(modes)
            .child(line(cx))
            .child(pointer)
            .child(wait)
            .child(line(cx))
            .child(self.cancel(cx));
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(metrics::CAPTURE_EDGE))
            .flex()
            .justify_center()
            .child(bar.occlude())
    }

    /// What can be done with what was chosen.
    fn tools(&self, state: &Capture, at: (f32, f32), cx: &Context<Self>) -> Stateful<Div> {
        let palette = cx.palette();
        let tools = Tool::ALL.map(|tool| {
            let (icon, name) = match tool {
                Tool::Rectangle => (IconName::Square, t!("captures.rectangle")),
                Tool::Arrow => (IconName::MoveUpRight, t!("captures.arrow")),
                Tool::Pencil => (IconName::Pencil, t!("captures.pencil")),
                Tool::Text => (IconName::Type, t!("captures.text")),
                Tool::Number => (IconName::Hash, t!("captures.number")),
                Tool::Blur => (IconName::Grid2x2, t!("captures.blur")),
            };
            let button = IconButton::new("button", icon)
                .box_size(metrics::CAPTURE_BUTTON)
                .icon_size(metrics::PANEL_ICON)
                .selected(state.tool == Some(tool))
                .on_click(Self::change(move |state| state.take_tool(tool), cx));
            hinted::button(("tool", tool as usize), button, name)
        });
        let inks = Ink::ALL.map(|ink| {
            let name = match ink {
                Ink::Red => t!("captures.red"),
                Ink::Yellow => t!("captures.yellow"),
                Ink::Indigo => t!("captures.indigo"),
                Ink::White => t!("captures.white"),
            };
            let chosen = state.ink == ink;
            let circle = div()
                .size(px(metrics::CAPTURE_INK))
                .rounded_full()
                .border_1()
                .border_color(palette.border_strong)
                .bg(rgb(ink.rgb()));
            let ring = div()
                .rounded_full()
                .p(px(2.0))
                .border_2()
                .border_color(match chosen {
                    true => palette.accent_text,
                    false => transparent_black(),
                })
                .child(circle);
            hinted::hinted(div().id(("ink", ink as usize)), name.clone())
                .role(Role::Button)
                .aria_label(name.into_owned())
                .aria_selected(chosen)
                .w(px(28.0))
                .h(px(metrics::CAPTURE_BUTTON))
                .flex()
                .items_center()
                .justify_center()
                .child(ring)
                .on_click(Self::change(move |state| state.ink = ink, cx))
        });
        let undo = IconButton::new("button", IconName::Undo2)
            .box_size(metrics::CAPTURE_BUTTON)
            .icon_size(metrics::PANEL_ICON)
            .disabled(state.marks.0.is_empty())
            .on_click(cx.listener(|this, _, window, cx| this.undo(window, cx)));
        let undo = hinted::button("undo", undo, t!("captures.undo"));
        let (icon, name) = match cx.global::<Settings>().captures.end {
            End::Both => (IconName::Check, t!("captures.copy_and_save")),
            End::Copy => (IconName::Copy, t!("captures.copy")),
            End::Save => (IconName::Download, t!("captures.save")),
        };
        let finish = PrimaryButton::new("finish", name.into_owned())
            .icon(icon)
            .key_hint(t!("start.enter").into_owned())
            .height(metrics::CAPTURE_BUTTON)
            .on_click(cx.listener(|this, _, window, cx| {
                this.act(Capture::enter, window, cx);
            }));
        // Not when Enter does the same.
        let copy = copies_apart(cx).then(|| {
            let copy = SecondaryButton::new("copy-button", t!("captures.copy").into_owned())
                .icon(Icon::new(IconName::Copy))
                .key_hint(t!("captures.copy_keys").into_owned())
                .height(metrics::CAPTURE_BUTTON)
                .on_click(cx.listener(|this, _, _, cx| this.captures.update(cx, Captures::copy)));
            hinted::hinted(div().id("copy").child(copy), t!("captures.copy_only"))
        });
        let save = SecondaryButton::new("save-as", t!("captures.save_as").into_owned())
            .icon(Icon::new(IconName::Download))
            .height(metrics::CAPTURE_BUTTON)
            .on_click(cx.listener(|this, _, window, cx| {
                this.act(
                    |state| {
                        state.marks.tidy();
                        Next::Stay
                    },
                    window,
                    cx,
                );
                this.captures.update(cx, Captures::save_as);
            }));
        toolbar("tools", t!("captures.tools"), cx)
            .absolute()
            .left(px(at.0))
            .top(px(at.1))
            .w(px(tools_size(cx).0))
            .justify_between()
            .child(
                h_flex()
                    .gap(px(2.0))
                    .children(tools)
                    .child(line(cx))
                    .children(inks)
                    .child(line(cx))
                    .child(undo),
            )
            .child(
                h_flex()
                    .gap(px(6.0))
                    .child(self.cancel(cx))
                    .child(save)
                    .children(copy)
                    .child(finish),
            )
    }

    /// What was drawn, inside of the part. `here` is the part on this screen, and `corner` the one of the screen.
    fn marks(&self, state: &Capture, here: Part, corner: (f32, f32)) -> Div {
        let (x, y) = (corner.0 + here.x, corner.1 + here.y);
        let blurs = self.blurs.iter().map(|(part, picture)| {
            let part = part.shifted(-x, -y);
            placed(part).child(img(picture.clone()).size_full().object_fit(ObjectFit::Fill))
        });
        let lines: Vec<_> = state
            .marks
            .0
            .iter()
            .map(|mark| (mark.ink, mark.lines()))
            .collect();
        let lines = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                for (ink, lines) in lines {
                    for line in lines {
                        paint_line(&line, bounds.origin - point(px(x), px(y)), ink, window);
                    }
                }
            },
        );
        let typed = self.typing.as_ref();
        let words = state.marks.0.iter().enumerate();
        let words = words.filter_map(|(place, mark)| match mark.tool {
            Tool::Number => {
                Some(number(mark, state.marks.number(place), (x, y)).into_any_element())
            }
            Tool::Text => {
                let input = typed.filter(|typing| typing.place == place);
                let input = input.map(|typing| typing.input.clone());
                Some(text(mark, input, (x, y), here.width).into_any_element())
            }
            _ => None,
        });
        placed(here)
            .overflow_hidden()
            .children(blurs)
            .child(lines.absolute().size_full())
            .children(words)
    }
}

/// Something in its place of the screen.
fn placed(part: Part) -> Div {
    div()
        .absolute()
        .left(px(part.x))
        .top(px(part.y))
        .w(px(part.width))
        .h(px(part.height))
}

fn paint_line(line: &[(f32, f32)], origin: Point<Pixels>, ink: Ink, window: &mut Window) {
    let style = StrokeOptions {
        line_width: STROKE,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..StrokeOptions::default()
    };
    let mut path = PathBuilder::default().with_style(PathStyle::Stroke(style));
    for (place, (x, y)) in line.iter().enumerate() {
        let at = origin + point(px(*x), px(*y));
        match place {
            0 => path.move_to(at),
            _ => path.line_to(at),
        }
    }
    if line.len() > 1
        && let Ok(path) = path.build()
    {
        window.paint_path(path, rgb(ink.rgb()));
    }
}

fn number(mark: &Mark, number: usize, corner: (f32, f32)) -> Div {
    let (x, y) = mark.first();
    let side = NUMBER / 2.0;
    let part = Part::new(x - corner.0 - side, y - corner.1 - side, NUMBER, NUMBER);
    placed(part)
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(rgb(mark.ink.rgb()))
        .text_color(rgb(mark.ink.over()))
        .text_size(px(NUMBER_TEXT))
        .font_weight(FontWeight::SEMIBOLD)
        .child(number.to_string())
}

fn text(mark: &Mark, input: Option<Entity<InputState>>, corner: (f32, f32), width: f32) -> Div {
    let (x, y) = mark.first();
    let x = x - corner.0;
    let top = y - corner.1 - TEXT_LINE / 2.0;
    let line = placed(Part::new(x, top, (width - x).max(1.0), TEXT_LINE))
        .line_height(px(TEXT_LINE))
        .text_size(px(TEXT))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(mark.ink.rgb()));
    match input {
        Some(input) => line.child(
            Input::new(&input)
                .context_menu(no_input_menu())
                .appearance(false)
                .text_size(px(TEXT))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(mark.ink.rgb()))
                .h(px(TEXT_LINE))
                .p_0(),
        ),
        None => line.whitespace_nowrap().child(mark.text.clone()),
    }
}

/// Whether the button that only copies is another one.
fn copies_apart(cx: &App) -> bool {
    cx.global::<Settings>().captures.end != End::Copy
}

fn tools_size(cx: &App) -> (f32, f32) {
    let (width, height) = metrics::CAPTURE_TOOLS;
    match copies_apart(cx) {
        true => (width + metrics::CAPTURE_COPY, height),
        false => (width, height),
    }
}

/// A group of buttons over the frozen screen.
fn toolbar(id: &'static str, name: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    h_flex()
        .id(id)
        .role(Role::Toolbar)
        .aria_label(name)
        .flex_none()
        .h(px(metrics::CAPTURE_TOOLS.1))
        .px(px(5.0))
        .border_1()
        .border_color(palette.border_strong)
        .rounded(px(metrics::RADIUS_LG))
        .bg(palette.overlay)
        .shadow(palette.shadow.clone())
        .cursor_default()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

fn line(cx: &App) -> Div {
    div()
        .flex_none()
        .w(px(1.0))
        .h(px(20.0))
        .mx(px(5.0))
        .bg(cx.palette().border_strong)
}

/// A button with its name, that can be on.
fn option(
    id: impl Into<ElementId>,
    icon: IconName,
    name: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_selected(on)
        .flex_none()
        .h(px(metrics::CAPTURE_BUTTON))
        .pl(px(10.0))
        .pr(px(12.0))
        .gap(px(7.0))
        .rounded(px(metrics::RADIUS_SM))
        .map(|button| match on {
            true => button
                .bg(palette.accent_subtle)
                .text_color(palette.accent_text),
            false => button
                .text_color(palette.fg_muted)
                .hover(|style| style.bg(palette.hover))
                .active(|style| style.bg(palette.pressed)),
        })
        .child(Icon::new(icon).with_size(px(metrics::PANEL_ICON)))
        .child(name.into())
}

/// Everything but a part of the screen, darker.
fn around(part: Option<Part>, (width, height): (f32, f32)) -> Vec<Div> {
    let Some(part) = part else {
        let all = Part::whole((width, height));
        return vec![placed(all).bg(rgba(AROUND))];
    };
    let (right, bottom) = (part.right(), part.bottom());
    let sides = [
        Part::new(0.0, 0.0, width, part.y),
        Part::new(0.0, bottom, width, height - bottom),
        Part::new(0.0, part.y, part.x, part.height),
        Part::new(right, part.y, width - right, part.height),
    ];
    let sides = sides
        .into_iter()
        .filter(|side| side.width > 0.0 && side.height > 0.0);
    sides.map(|side| placed(side).bg(rgba(AROUND))).collect()
}

fn cursor(handle: Handle) -> CursorStyle {
    match (handle.x == 0.5, handle.y == 0.5) {
        (true, _) => CursorStyle::ResizeUpDown,
        (_, true) => CursorStyle::ResizeLeftRight,
        _ if handle.x == handle.y => CursorStyle::ResizeUpLeftDownRight,
        _ => CursorStyle::ResizeUpRightDownLeft,
    }
}

fn handles(part: Part, cx: &App) -> Vec<Div> {
    let palette = cx.palette();
    let handle = |handle: Handle| {
        let (x, y) = part.at(handle);
        let side = metrics::CAPTURE_HANDLE_AREA;
        placed(Part::new(x - side / 2.0, y - side / 2.0, side, side))
            .flex()
            .items_center()
            .justify_center()
            .cursor(cursor(handle))
            .child(
                div()
                    .size(px(metrics::CAPTURE_HANDLE + 4.0))
                    .rounded_full()
                    .border_2()
                    .border_color(palette.accent)
                    .bg(white()),
            )
    };
    Handle::ALL.map(handle).into()
}

fn label(part: Part, text: String, cx: &App) -> Div {
    let palette = cx.palette();
    let (x, y) = part.label();
    h_flex()
        .absolute()
        .left(px(x))
        .top(px(y))
        .h(px(metrics::CAPTURE_LABEL))
        .px(px(8.0))
        .rounded(px(metrics::RADIUS_SM))
        .bg(palette.surface)
        .text_size(px(12.0))
        .whitespace_nowrap()
        .child(text)
}

impl Render for CaptureView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette().clone();
        let base = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(black())
            .font_family(telaio_ui::Fonts::default().ui_family)
            .text_size(px(metrics::PANEL_TEXT))
            .text_color(palette.fg);
        let captures = self.captures.read(cx);
        let Some((frozen, state)) = self.frozen(cx).zip(captures.state.as_ref()) else {
            return base.into_any_element();
        };
        let corner = (frozen.area.x, frozen.area.y);
        let screen = (frozen.area.width, frozen.area.height);
        let local = |part: Part| part.shifted(-corner.0, -corner.1);
        let home = state.home() == self.place;
        let seen = state.seen();
        let here = seen.and_then(|(part, _)| local(part).on(screen));
        let pointer = frozen.pointer.as_ref().filter(|_| state.pointer);
        let pointer = pointer.map(|(patch, picture)| {
            let side = |pixels: u32| pixels as f32 / frozen.scale();
            let (width, height) = (side(patch.width), side(patch.height));
            let part = Part::new(side(patch.x), side(patch.y), width, height);
            placed(part).child(img(picture.clone()).size_full())
        });
        let veils = match seen {
            None => vec![placed(Part::whole(screen)).bg(rgba(VEIL))],
            Some(_) => around(here, screen),
        };
        let edge = here.map(|part| {
            let line = metrics::CAPTURE_LINE;
            let part = Part::new(
                part.x - line,
                part.y - line,
                part.width + 2.0 * line,
                part.height + 2.0 * line,
            );
            placed(part)
                .border(px(line))
                .border_color(match palette.dark {
                    true => palette.accent_text,
                    false => palette.accent,
                })
        });
        let size = seen.map(|(part, name)| {
            let screens = captures.frozen.iter();
            let screens = screens.map(|frozen| (frozen.area, frozen.size));
            let (width, height) = picture::size(screens, part);
            let size = format!("{width} × {height}");
            match name.filter(|name| !name.is_empty()) {
                Some(name) => format!("{name}, {size}"),
                None => size,
            }
        });
        let size = here.zip(size).filter(|_| home);
        let cross = state.cross().filter(|_| home).map(|(x, y)| {
            let (x, y) = (x - corner.0, y - corner.1);
            [
                placed(Part::new(x, 0.0, 1.0, screen.1)).bg(rgba(CROSS)),
                placed(Part::new(0.0, y, screen.0, 1.0)).bg(rgba(CROSS)),
            ]
        });
        let grips = state.handles().filter(|_| home);
        let grips = grips.map(|part| handles(local(part), cx));
        let tools = (home && state.has_tools()).then(|| {
            let part = here.unwrap_or(Part::whole(screen));
            let at = part.tools(tools_size(cx), screen);
            // While something is drawn the mouse goes through them.
            let tools = self.tools(state, at, cx);
            tools.when(!state.is_dragging(), |tools| tools.occlude())
        });
        let choices = home && !state.chosen && !state.is_dragging();
        let choices = choices.then(|| self.choices(state, cx));
        let at = move |position: Point<Pixels>| {
            (
                f32::from(position.x) + corner.0,
                f32::from(position.y) + corner.1,
            )
        };
        let pointed = match (state.chosen, state.mode) {
            (false, Mode::Region) => CursorStyle::Crosshair,
            (false, _) => CursorStyle::PointingHand,
            (true, _) => CursorStyle::Arrow,
        };
        let drawing = here.filter(|_| state.tool.is_some() && state.chosen);
        let drawing = drawing.map(|part| placed(part).cursor(CursorStyle::Crosshair));
        let marks = here.filter(|_| state.chosen);
        let marks = marks.map(|part| self.marks(state, part, corner));
        base.id("frozen")
            .track_focus(&self.focus)
            .cursor(pointed)
            .capture_key_down(cx.listener(|this, event, window, cx| this.key(event, window, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    let (at, twice) = (at(event.position), event.click_count == 2);
                    this.act(|state| state.press(at, twice), window, cx);
                    // Or the press would take the keyboard from a text that starts.
                    window.prevent_default();
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                let at = at(event.position);
                this.captures.update(cx, |captures, cx| {
                    let moved = |state: &mut Capture| {
                        state.move_to(at);
                        Next::Stay
                    };
                    captures.act(moved, cx);
                });
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.captures.update(cx, |captures, cx| {
                        captures.act(Capture::release, cx);
                    });
                }),
            )
            .child(
                img(frozen.picture.clone())
                    .absolute()
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            )
            .children(pointer)
            .children(marks)
            .children(veils)
            .children(edge)
            .children(drawing)
            .children(cross.into_iter().flatten())
            .children(size.map(|(part, text)| label(part, text, cx)))
            .children(grips.into_iter().flatten())
            .children(tools)
            .children(choices)
            .into_any_element()
    }
}
