//! The window of what was copied lately: a list, and the whole of what is selected at its side.

use std::sync::Arc;

use chrono::{DateTime, Local};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use vesper_core::clips::{Clip, Clips, Content, Kind};
use vesper_core::link::Request;

use super::{Shared, finder, start};
use crate::clipboard::{self, History};
use crate::desktop;
use crate::state::clips::{self, Line, List, Title};
use crate::state::finder::Row;
use crate::state::settings::Settings;
use crate::theme::metrics;

const NAMESPACE: &str = "vesper-clipboard";
/// The letters of a long text that are shown.
const SHOWN: usize = 4000;

/// Opens and closes its window.
pub struct ClipsWindow {
    shared: Shared,
    history: Entity<History>,
    window: Option<WindowHandle<ClipsView>>,
    opening: bool,
}

impl ClipsWindow {
    pub fn new(shared: Shared, history: Entity<History>) -> Self {
        Self {
            shared,
            history,
            window: None,
            opening: false,
        }
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.window.is_some() {
            self.close(cx);
        } else if !self.opening {
            self.open(cx);
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(window) = self.window.take() {
            // Later, because a window cannot be reached while it answers its own key.
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            });
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        self.opening = true;
        let (shared, history, own) = (self.shared.clone(), self.history.clone(), cx.entity());
        let build = move |window: &mut Window, cx: &mut Context<ClipsView>| {
            ClipsView::new(shared, history, own, window, cx)
        };
        let opened = finder::open(NAMESPACE, build, cx);
        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            let _ = this.update(cx, |this, _| {
                this.opening = false;
                match opened {
                    Ok(window) => this.window = Some(window),
                    Err(error) => log::warn!("could not open what was copied: {error}"),
                }
            });
        })
        .detach();
    }
}

/// What can be done with something that was copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Paste,
    Plain,
    Copy,
    Pin,
    Open,
    Forget,
    ForgetAll,
}

impl Act {
    fn keys(self) -> Vec<String> {
        let (ctrl, enter) = ("Ctrl".to_string(), t!("start.enter").into_owned());
        let shift = t!("keys.shift").into_owned();
        let delete = t!("keys.delete").into_owned();
        match self {
            Act::Paste => vec![enter],
            Act::Plain => vec![shift, enter],
            Act::Copy => vec![ctrl, "C".to_string()],
            Act::Pin => vec![ctrl, "P".to_string()],
            Act::Open => vec![ctrl, "O".to_string()],
            Act::Forget => vec![ctrl, delete],
            Act::ForgetAll => vec![ctrl, shift, delete],
        }
    }
}

struct ClipsView {
    shared: Shared,
    history: Entity<History>,
    owner: Entity<ClipsWindow>,
    input: Entity<InputState>,
    /// What is written, without the spaces around.
    search: String,
    list: List,
    /// When it opened, so the days do not change while it is read.
    now: DateTime<Local>,
    language: String,
    /// The line of the menu of actions that is selected, while it is open.
    menu: Option<usize>,
    /// The picture that is selected, once it is drawn.
    picture: Option<(u64, Option<Arc<RenderImage>>)>,
    _drawing: Option<Task<()>>,
    /// Where the pointer was when it opened, or with the last key. Until it moves from there it marks nothing.
    pointer: Option<Point<Pixels>>,
    points: bool,
    scroll: ScrollHandle,
    text_scroll: ScrollHandle,
    _typing: Subscription,
}

impl ClipsView {
    fn new(
        shared: Shared,
        history: Entity<History>,
        owner: Entity<ClipsWindow>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder(t!("clipboard.search").into_owned()));
        input.update(cx, |input, cx| input.focus(window, cx));
        let typing = cx.subscribe(&input, |this: &mut Self, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let search = input.read(cx).value().trim().to_string();
                if this.search != search {
                    this.search = search;
                    this.find(cx);
                }
            }
        });
        cx.observe(&history, |this, _, cx| this.find_again(cx))
            .detach();
        let mut this = Self {
            shared,
            history,
            owner,
            input,
            search: String::new(),
            list: List::default(),
            now: Local::now(),
            language: rust_i18n::locale().to_string(),
            menu: None,
            picture: None,
            _drawing: None,
            pointer: None,
            points: false,
            scroll: ScrollHandle::new(),
            text_scroll: ScrollHandle::new(),
            _typing: typing,
        };
        this.find(cx);
        // The last thing that was copied, and not what is pinned over it.
        let clips = &this.history.read(cx).clips;
        let last = clips.all().iter().find(|clip| !clip.pinned);
        let last = last.map(|clip| clip.id);
        this.select(last, cx);
        this
    }

    fn listed(&self, cx: &App) -> List {
        let clips = &self.history.read(cx).clips;
        clips::list(clips, &self.search, &self.now, &self.language)
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        self.list = self.listed(cx);
        self.menu = None;
        self.scroll.set_offset(Point::default());
        self.selected(cx);
    }

    /// The same search, when something was copied or forgotten. What was selected stays.
    fn find_again(&mut self, cx: &mut Context<Self>) {
        let (chosen, place) = (self.list.chosen(), self.list.selected);
        self.list = self.listed(cx);
        self.select(chosen, cx);
        if self.list.chosen() != chosen {
            // It was forgotten, and the next one is in its place.
            self.list.stay(place);
            self.selected(cx);
        }
    }

    fn select(&mut self, clip: Option<u64>, cx: &mut Context<Self>) {
        self.list.select(clip);
        self.selected(cx);
    }

    /// Another line is selected.
    fn selected(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let chosen = self.chosen(cx).map(|clip| (clip.id, clip.content.clone()));
        let Some((id, Content::Picture { bytes, .. })) = chosen else {
            self.picture = None;
            self._drawing = None;
            return;
        };
        if self.picture.as_ref().is_some_and(|(drawn, _)| *drawn == id) {
            return;
        }
        self.picture = Some((id, None));
        let (width, height) = metrics::CLIP_PICTURE;
        let room = (2 * width as u32, 2 * height as u32);
        let drawing = cx
            .background_executor()
            .spawn(async move { clipboard::fitted(&bytes, room) });
        // The one before is not drawn anymore.
        self._drawing = Some(cx.spawn(async move |this, cx| {
            let picture = drawing.await;
            let _ = this.update(cx, |this, cx| {
                this.picture = Some((id, picture));
                cx.notify();
            });
        }));
    }

    fn chosen<'a>(&self, cx: &'a App) -> Option<&'a Clip> {
        self.history.read(cx).clips.get(self.list.chosen()?)
    }

    fn close(&self, cx: &mut App) {
        self.owner.update(cx, ClipsWindow::close);
    }

    fn acts(&self, cx: &App) -> Vec<Act> {
        let Some(clip) = self.chosen(cx) else {
            return Vec::new();
        };
        let rich = matches!(&clip.content, Content::Text { html: Some(_), .. });
        let opens = matches!(clip.content.kind(), Kind::Link | Kind::Files);
        let acts = [
            Some(Act::Paste),
            rich.then_some(Act::Plain),
            Some(Act::Copy),
            Some(Act::Pin),
            opens.then_some(Act::Open),
            Some(Act::Forget),
            Some(Act::ForgetAll),
        ];
        acts.into_iter().flatten().collect()
    }

    fn act_name(&self, act: Act, cx: &App) -> String {
        let clip = self.chosen(cx);
        match act {
            Act::Paste => t!("clipboard.paste"),
            Act::Plain => t!("clipboard.plain"),
            Act::Copy => t!("clipboard.copy"),
            Act::Pin if clip.is_some_and(|clip| clip.pinned) => t!("clipboard.unpin"),
            Act::Pin => t!("clipboard.pin"),
            Act::Open if clip.is_some_and(|clip| clip.content.kind() == Kind::Link) => {
                t!("clipboard.open_link")
            }
            Act::Open => t!("clipboard.open_files"),
            Act::Forget => t!("clipboard.forget"),
            Act::ForgetAll => t!("clipboard.forget_all"),
        }
        .into_owned()
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        let Some(clip) = self.chosen(cx) else {
            return;
        };
        let (id, content) = (clip.id, clip.content.clone());
        self.menu = None;
        let change = |change: fn(&mut Clips, u64), cx: &mut Context<Self>| {
            self.history.update(cx, |history, cx| {
                history.change(|clips| change(clips, id), cx);
            });
        };
        match act {
            Act::Paste | Act::Plain => {
                let plain = act == Act::Plain;
                self.history
                    .update(cx, |history, cx| history.copy(id, plain, cx));
                let active = self.shared.tasks.read(cx).bar.active();
                let terminal = active.is_some_and(|application| application.terminal);
                // It waits until this window is closed.
                desktop::ask(&Request::Paste { terminal }, cx);
            }
            Act::Copy => self
                .history
                .update(cx, |history, cx| history.copy(id, false, cx)),
            Act::Pin => return change(Clips::toggle_pin, cx),
            Act::Forget => return change(Clips::forget, cx),
            Act::ForgetAll => return change(|clips, _| clips.forget_all(), cx),
            Act::Open => match (content.kind(), &content) {
                (Kind::Link, Content::Text { text, .. }) => cx.open_url(text.trim()),
                (_, Content::Files(files)) => {
                    for file in files {
                        cx.open_with_system(file);
                    }
                }
                _ => return,
            },
        }
        self.close(cx);
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        (self.pointer, self.points) = (None, false);
        let held = event.keystroke.modifiers;
        let (ctrl, shift) = (held.control, held.shift);
        if held.alt || held.platform {
            return;
        }
        let acts = self.acts(cx);
        match event.keystroke.key.as_str() {
            "escape" if self.menu.is_some() => self.menu = None,
            "escape" if !self.search.is_empty() => {
                self.input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.search.clear();
                self.find(cx);
            }
            "escape" => self.close(cx),
            // One that is still down from before would paste something that nobody chose.
            "enter" if event.is_held => {}
            "enter" if shift => self.act(Act::Plain, cx),
            "enter" => {
                let act = self.menu.and_then(|place| acts.get(place));
                self.act(act.copied().unwrap_or(Act::Paste), cx);
            }
            arrow @ ("up" | "down") => {
                let down = arrow == "down";
                match &mut self.menu {
                    Some(place) => {
                        let count = acts.len().max(1);
                        *place = (*place + if down { 1 } else { count - 1 }) % count;
                    }
                    None => {
                        self.list.step(down);
                        finder::reveal(&self.list, &self.scroll);
                        self.selected(cx);
                    }
                }
            }
            "k" if ctrl => self.toggle_menu(cx),
            "p" if ctrl => self.act(Act::Pin, cx),
            "o" if ctrl && acts.contains(&Act::Open) => self.act(Act::Open, cx),
            "delete" if ctrl && shift => self.act(Act::ForgetAll, cx),
            "delete" if ctrl => self.act(Act::Forget, cx),
            // What is selected in the field is copied as in any other.
            "c" if ctrl && !finder::has_selection(&self.input, window, cx) => {
                self.act(Act::Copy, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn point(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.points && *self.pointer.get_or_insert(at) != at {
            self.points = true;
            cx.notify();
        }
    }

    fn toggle_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = match self.menu {
            None if !self.list.is_empty() => Some(0),
            _ => None,
        };
        cx.notify();
    }

    fn picture(&self, clip: &Clip, cx: &App) -> AnyElement {
        let sign = |icon| start::sign(icon, metrics::LAUNCHER_SIGN, cx);
        match clip.content.kind() {
            Kind::Text => sign(IconName::TextAlignStart),
            Kind::Link => sign(IconName::Link),
            Kind::Files => sign(IconName::Files),
            Kind::Color(color) => div()
                .size(px(metrics::CLIP_COLOR))
                .rounded(px(metrics::RADIUS_SM))
                .border_1()
                .border_color(cx.palette().border)
                .bg(shown(color))
                .into_any_element(),
            Kind::Picture => match self.history.read(cx).small(clip.id) {
                Some(picture) => img(picture)
                    .size(px(metrics::LAUNCHER_ICON))
                    .rounded(px(metrics::RADIUS_SM))
                    .into_any_element(),
                None => sign(IconName::Image),
            },
        }
    }

    fn line(&self, place: usize, line: &Line, cx: &Context<Self>) -> AnyElement {
        let Some(clip) = self.history.read(cx).clips.get(line.item) else {
            return div().h(px(metrics::LAUNCHER_LINE)).into_any_element();
        };
        let name = clips::name(&clip.content, &self.language);
        let selected = self.list.selected == place;
        finder::line(place, name.clone(), selected, self.points, cx)
            .child(
                h_flex()
                    .flex_none()
                    .size(px(metrics::LAUNCHER_ICON))
                    .justify_center()
                    .child(self.picture(clip, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.0))
                    .child(start::marked(name.into(), &line.marks, cx)),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.list.selected = place;
                this.menu = None;
                this.selected(cx);
                // The first one shows what it is.
                if event.click_count() > 1 {
                    this.act(Act::Paste, cx);
                }
            }))
            .into_any_element()
    }

    /// All of it, or as much as fits.
    fn whole(&self, clip: &Clip, cx: &App) -> AnyElement {
        let fonts = telaio_ui::Fonts::default();
        let text = |text: String, mono: bool| {
            div()
                .line_height(px(20.0))
                .when(mono, |text| text.font_family(fonts.mono_family.clone()))
                .child(text)
                .into_any_element()
        };
        match &clip.content {
            Content::Text { text: whole, .. } => {
                let end = whole.char_indices().nth(SHOWN).map(|(end, _)| end);
                let start = whole[..end.unwrap_or(whole.len())].to_string();
                match clip.content.kind() {
                    Kind::Color(color) => v_flex()
                        .gap(px(12.0))
                        .child(
                            div()
                                .h(px(metrics::CLIP_WHOLE_COLOR))
                                .rounded(px(metrics::RADIUS_MD))
                                .bg(shown(color)),
                        )
                        .child(text(start, true))
                        .into_any_element(),
                    Kind::Link => text(start, true),
                    _ => text(start, self.is_from_terminal(clip, cx)),
                }
            }
            Content::Files(files) => {
                let names = files.iter().map(|file| clips::file_name(file));
                text(names.collect::<Vec<_>>().join("\n"), false)
            }
            Content::Picture { .. } => {
                let drawn = self.picture.as_ref().filter(|(id, _)| *id == clip.id);
                let drawn = drawn.and_then(|(_, picture)| picture.clone());
                let (width, height) = metrics::CLIP_PICTURE;
                h_flex()
                    .h(px(height))
                    .justify_center()
                    .children(drawn.map(|picture| {
                        img(picture)
                            .max_w(px(width))
                            .max_h(px(height))
                            .object_fit(ObjectFit::ScaleDown)
                            .rounded(px(metrics::RADIUS_SM))
                    }))
                    .into_any_element()
            }
        }
    }

    fn is_from_terminal(&self, clip: &Clip, cx: &App) -> bool {
        let from = clip.from.as_deref().unwrap_or_default();
        let applications = self.shared.start.read(cx).applications().iter();
        let mut applications = applications.map(|known| &known.application);
        applications.any(|known| known.terminal && known.name == from)
    }

    fn side(&self, clip: &Clip, cx: &App) -> Div {
        let palette = cx.palette();
        let about = |name: String, value: String| {
            h_flex()
                .h(px(metrics::CLIP_DETAIL))
                .gap(px(16.0))
                .justify_between()
                .child(div().flex_none().text_color(palette.fg_muted).child(name))
                .child(div().min_w_0().truncate().child(value))
        };
        let from = clip.from.clone();
        let from = from.map(|from| about(t!("clipboard.from").into_owned(), from));
        let when = clips::when(clip, &self.now, &self.language);
        let kind = clips::kind(clip.content.kind(), &self.language);
        let amount = clips::amount(&clip.content, &self.language);
        v_flex()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .id("whole")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.text_scroll)
                    .px(px(16.0))
                    .py(px(14.0))
                    .child(self.whole(clip, cx)),
            )
            .child(
                v_flex()
                    .flex_none()
                    .px(px(16.0))
                    .py(px(8.0))
                    .border_t_1()
                    .border_color(palette.border)
                    .text_size(px(metrics::PANEL_SECTION_TEXT))
                    .children(from)
                    .child(about(t!("clipboard.when").into_owned(), when))
                    .child(about(kind, amount)),
            )
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        let clip = self.chosen(cx);
        let kind = clip.map(|clip| clips::kind(clip.content.kind(), &self.language));
        let more = cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_menu(cx));
        let verb = clip.map(|_| t!("clipboard.paste").into_owned());
        let more = clip.is_some().then_some(more);
        finder::footer(kind.unwrap_or_default(), verb, more, cx)
    }

    fn menu(&self, selected: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let acts = self.acts(cx).into_iter().enumerate().map(|(place, act)| {
            let name = self.act_name(act, cx);
            let act_row = finder::act(place, place == selected, name, act.keys(), cx)
                .on_click(cx.listener(move |this, _, _, cx| this.act(act, cx)));
            // Apart from the others, because it cannot be undone.
            let apart = (act == Act::ForgetAll).then(|| {
                div()
                    .h(px(1.0))
                    .mx(px(10.0))
                    .my(px(5.0))
                    .bg(cx.palette().border)
            });
            v_flex().children(apart).child(act_row).into_any_element()
        });
        finder::menu(None, acts, cx)
    }

    fn empty(&self, cx: &App) -> String {
        let clips = &self.history.read(cx).clips;
        if !clips.all().is_empty() {
            t!("clipboard.nothing")
        } else if cx.global::<Settings>().clipboard.on {
            t!("clipboard.empty")
        } else {
            t!("clipboard.off")
        }
        .into_owned()
    }
}

fn shown([red, green, blue]: [u8; 3]) -> Rgba {
    rgb(u32::from_be_bytes([0, red, green, blue]))
}

fn title_name(title: Title) -> String {
    match title {
        Title::Pinned => t!("clipboard.pinned"),
        Title::Today => t!("clipboard.today"),
        Title::Yesterday => t!("clipboard.yesterday"),
        Title::Before => t!("clipboard.before"),
    }
    .into_owned()
}

impl Render for ClipsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.chosen(cx) {
            None => finder::nothing(self.empty(cx), cx).flex_1(),
            Some(clip) => {
                let rows = finder::rows(&self.list, &self.scroll, |place, row| match row {
                    Row::Title(title) => finder::title(title_name(*title), cx).into_any_element(),
                    Row::Line(line) => self.line(place, line, cx),
                });
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(
                        finder::scrolled(rows, &self.scroll)
                            .flex_none()
                            .w(px(metrics::CLIPS_LIST))
                            .border_r_1()
                            .border_color(cx.palette().border),
                    )
                    .child(self.side(clip, cx))
            }
        };
        let frame = finder::frame("clipboard", t!("clipboard.title").into_owned(), cx)
            .child(finder::field(&self.input, IconName::Clipboard, cx))
            .child(content)
            .child(self.footer(cx))
            .children(self.menu.map(|selected| self.menu(selected, cx)));
        finder::placed(frame, window, cx)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.point(event.position, cx);
            }))
            .capture_key_down(cx.listener(|this, event, window, cx| this.key(event, window, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close(cx)),
            )
    }
}
