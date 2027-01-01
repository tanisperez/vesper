//! The start menu: the pinned applications, the recent files, the search and the session.

use std::collections::HashSet;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_app::program_icons::ProgramIcons;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::{
    IconButton, KeyCap, PrimaryButton, ScrollbarOverlay, SecondaryButton, edit_menu_area,
    input_halo, no_input_menu,
};
use vesper_core::bar::Position;
use vesper_core::link;
use vesper_system::applications;
use vesper_system::recents::{self, Recent};
use vesper_system::session::{self, Request};

use super::{hinted, panel, settings, tasks};
use crate::desktop;
use crate::state::settings::Settings;
use crate::state::start::{self, Entry, Line, Section, Step, Title};
use crate::state::taskbar::Shortcut;
use crate::state::{date, locale};
use crate::theme::metrics;

/// The files that a search looks into.
const FILES: usize = 200;
/// The icons are drawn at twice their size, for the screens with a scale.
const ICON_PIXELS: u32 = 2 * metrics::START_ICON as u32;

/// What the menu knows, which stays while it is closed.
pub struct Start {
    applications: Vec<Shortcut>,
    files: Vec<Recent>,
    user: String,
    pinned: Vec<String>,
    icons: Option<Arc<ProgramIcons>>,
    /// The applications whose icon was looked for.
    drawn: HashSet<String>,
}

impl Start {
    pub fn new(pinned: Vec<String>) -> Self {
        Self {
            applications: Vec::new(),
            files: Vec::new(),
            user: String::new(),
            pinned,
            icons: None,
            drawn: HashSet::new(),
        }
    }

    pub fn applications(&self) -> &[Shortcut] {
        &self.applications
    }

    /// The last files, the newest first.
    pub fn files(&self) -> &[Recent] {
        &self.files
    }

    /// Reads everything again, each time that the menu opens.
    pub fn read(&mut self, cx: &mut Context<Self>) {
        let language = locale::resolve(cx.global::<Settings>().language).code();
        let read = cx.background_executor().spawn(async move {
            let files = recents::read(FILES);
            let mut applications = applications::all(language);
            let own = settings::application();
            let name = own.name.to_lowercase();
            let place = applications.partition_point(|known| known.name.to_lowercase() < name);
            applications.insert(place, own);
            (applications, files, session::user_name())
        });
        cx.spawn(async move |this, cx| {
            let (applications, files, user) = read.await;
            let _ = this.update(cx, |this, cx| {
                let mut old = std::mem::take(&mut this.applications);
                let mut new = false;
                let with_icon = |application: applications::Application| {
                    let known = |old: &Shortcut| old.application.id == application.id;
                    let icon = match old.iter().position(known) {
                        Some(place) => old.swap_remove(place).icon,
                        None => {
                            new = true;
                            None
                        }
                    };
                    Shortcut {
                        application,
                        icon,
                        big: None,
                    }
                };
                this.applications = applications.into_iter().map(with_icon).collect();
                if new {
                    // The icons are of the applications that there were when it was made.
                    this.icons = None;
                }
                this.files = files;
                this.user = user;
                let pinned = this.pinned.clone();
                this.draw(|id| pinned.iter().any(|pinned| pinned == id), cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Looks for the icons that are still missing of some applications.
    pub fn draw(&mut self, wanted: impl Fn(&str) -> bool, cx: &mut Context<Self>) {
        let wanted: Vec<_> = self
            .applications
            .iter()
            .map(|shortcut| &shortcut.application)
            .filter(|application| wanted(&application.id))
            .filter(|application| self.drawn.insert(application.id.clone()))
            .cloned()
            .collect();
        if wanted.is_empty() {
            return;
        }
        let (icons, renderer) = (self.icons.clone(), cx.svg_renderer());
        let drawn = cx.background_executor().spawn(async move {
            let icons = icons
                .unwrap_or_else(|| Arc::new(ProgramIcons::load(renderer.clone(), ICON_PIXELS)));
            let shortcut = |application| tasks::shortcut(application, &icons, &renderer);
            let shortcuts: Vec<_> = wanted.into_iter().map(shortcut).collect();
            (icons, shortcuts)
        });
        cx.spawn(async move |this, cx| {
            let (icons, shortcuts) = drawn.await;
            let _ = this.update(cx, |this, cx| {
                this.icons.get_or_insert(icons);
                for found in shortcuts {
                    let id = &found.application.id;
                    let mut known = this.applications.iter_mut();
                    if let Some(known) = known.find(|known| &known.application.id == id) {
                        known.icon = found.icon;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

pub struct StartPanel {
    position: Position,
    start: Entity<Start>,
    input: Entity<InputState>,
    /// The search, without the spaces around.
    search: String,
    /// Whether it shows every application.
    all: bool,
    sections: Vec<Section>,
    selected: Option<usize>,
    /// What waits for an answer, because it closes everything.
    asking: Option<Request>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    _typing: Subscription,
}

impl StartPanel {
    pub fn new(
        position: Position,
        start: Entity<Start>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("start.search").into_owned()));
        input.update(cx, |input, cx| input.focus(window, cx));
        let typing = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.search = input.read(cx).value().trim().to_string();
                this.asking = None;
                this.list(cx);
            }
        });
        cx.observe(&start, |this, _, cx| {
            let selected = this.selected;
            this.list(cx);
            this.selected = selected;
        })
        .detach();
        start.update(cx, |start, cx| start.read(cx));
        let mut this = Self {
            position,
            start,
            input,
            search: String::new(),
            all: false,
            sections: Vec::new(),
            selected: None,
            asking: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            _typing: typing,
        };
        this.list(cx);
        this
    }

    /// Decides again what it shows.
    fn list(&mut self, cx: &mut Context<Self>) {
        let start = self.start.read(cx);
        let searching = !self.search.is_empty();
        self.sections = if searching {
            let named = |request| (Entry::Action(request), action_name(request));
            let actions: Vec<_> = session_actions(cx).map(named).collect();
            start::results(&self.search, &start.applications, &start.files, &actions)
        } else if self.all {
            start::all(&start.applications)
        } else {
            start::home(&start.applications, &start.pinned, start.files.len())
        };
        self.selected = searching.then_some(0);
        self.scroll.set_offset(Point::default());
        if searching || self.all {
            // Later, because this may answer a change of the same menu.
            let start = self.start.clone();
            cx.defer(move |cx| start.update(cx, |start, cx| start.draw(|_| true, cx)));
        }
        cx.notify();
    }

    fn show_all(&mut self, all: bool, cx: &mut Context<Self>) {
        self.all = all;
        self.list(cx);
    }

    fn open(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let start = self.start.read(cx);
        match entry {
            Entry::Application(place) => {
                if let Some(shortcut) = start.applications.get(place) {
                    tasks::start(shortcut.application.clone(), cx);
                }
            }
            Entry::File(place) => {
                if let Some(file) = start.files.get(place) {
                    cx.open_with_system(&file.path);
                }
            }
            Entry::Action(request @ (Request::LogOut | Request::Restart | Request::TurnOff)) => {
                self.asking = Some(request);
                return cx.notify();
            }
            Entry::Action(request) => ask(request, cx),
            // After the panel, which would take the keyboard from it.
            Entry::Settings => cx.defer(settings::open),
        }
        panel::close(cx);
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let step = match event.keystroke.key.as_str() {
            "escape" if self.asking.is_some() => {
                self.asking = None;
                cx.stop_propagation();
                return cx.notify();
            }
            "enter" => {
                cx.stop_propagation();
                if let Some(request) = self.asking {
                    ask(request, cx);
                    return panel::close(cx);
                }
                let entry = self.selected;
                if let Some(entry) = entry.and_then(|at| start::entry(&self.sections, at)) {
                    self.open(entry, cx);
                }
                return;
            }
            "up" => Step::Up,
            "down" => Step::Down,
            // With something written they move inside of the text.
            "left" if self.search.is_empty() => Step::Left,
            "right" if self.search.is_empty() => Step::Right,
            _ => return,
        };
        cx.stop_propagation();
        self.selected = start::step(&self.sections, self.selected, step);
        cx.notify();
    }

    fn field(&self, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        h_flex()
            .flex_none()
            .h(px(metrics::START_FIELD))
            .px(px(12.0))
            .gap(px(9.0))
            .rounded(px(metrics::RADIUS_MD))
            .border_1()
            .border_color(palette.accent)
            .bg(palette.bg)
            .shadow(input_halo(palette.focus_halo))
            .child(
                Icon::new(IconName::Search)
                    .with_size(px(metrics::PANEL_ICON))
                    .text_color(palette.fg_muted),
            )
            .child(
                edit_menu_area(&self.input).flex_1().min_w_0().child(
                    Input::new(&self.input)
                        .context_menu(no_input_menu())
                        .appearance(false)
                        .text_size(px(metrics::START_FIELD_TEXT))
                        .p_0(),
                ),
            )
    }

    fn title(&self, title: Title, cx: &Context<Self>) -> Div {
        let palette = cx.palette();
        let name = match title {
            Title::Pinned => t!("start.pinned"),
            Title::All => t!("start.all"),
            Title::Recent => t!("start.recent"),
            Title::Best => t!("start.best"),
            Title::Applications => t!("start.applications"),
            Title::Files => t!("start.files"),
            Title::Actions => t!("start.actions"),
        };
        let link = match title {
            Title::Pinned => Some((t!("start.show_all"), true)),
            Title::All => Some((t!("start.back"), false)),
            _ => None,
        };
        h_flex()
            .h(px(metrics::START_TITLE))
            .justify_between()
            .child(
                div()
                    .text_size(px(metrics::PANEL_SECTION_TEXT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.fg_muted)
                    .child(name.into_owned()),
            )
            .children(link.map(|(name, all)| {
                h_flex()
                    .id("link")
                    .role(Role::Button)
                    .h_full()
                    .px(px(metrics::PANEL_PADDING))
                    .rounded(px(metrics::RADIUS_SM))
                    .text_size(px(metrics::PANEL_SECTION_TEXT))
                    .text_color(palette.accent_text)
                    .hover(|style| style.bg(palette.hover))
                    .child(name.into_owned())
                    .on_click(cx.listener(move |this, _, _, cx| this.show_all(all, cx)))
            }))
    }

    /// An entry, as its section shows them.
    fn entry(&self, title: Title, at: usize, line: &Line, cx: &Context<Self>) -> Stateful<Div> {
        let palette = cx.palette();
        let start = self.start.read(cx);
        let (name, detail) = self.words(line.entry, cx);
        let selected = self.selected == Some(at);
        let entry = line.entry;
        let button = div()
            .id(("entry", at))
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_selected(selected)
            .rounded(px(metrics::RADIUS_MD))
            .active(|style| style.bg(palette.pressed))
            .on_click(cx.listener(move |this, _, _, cx| this.open(entry, cx)));
        let picture = |size: f32| match line.entry {
            Entry::Application(place) => picture(start.applications.get(place), size, cx),
            Entry::File(place) => {
                let path = start.files.get(place).map(|file| file.path.as_path());
                sign(path.map_or(IconName::File, file_icon), size, cx)
            }
            Entry::Action(request) => sign(action_icon(request), size, cx),
            Entry::Settings => sign(IconName::Settings2, size, cx),
        };
        let own = if selected {
            palette.pressed
        } else {
            palette.hover
        };
        let button = button.hover(move |style| style.bg(own));
        match title {
            Title::Pinned | Title::All => button
                .when(selected, |button| button.bg(palette.pressed))
                .flex_1()
                .min_w_0()
                .h(px(metrics::START_CELL))
                .px(px(4.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .text_size(px(12.5))
                .child(picture(metrics::START_ICON))
                .child(div().max_w_full().truncate().child(name)),
            Title::Recent => button
                .when(selected, |button| button.bg(palette.pressed))
                .flex_1()
                .min_w_0()
                .h(px(metrics::START_FILE))
                .px(px(10.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(picture(metrics::PANEL_PICTURE))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(name))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(metrics::PANEL_DETAIL_TEXT))
                                .text_color(palette.fg_muted)
                                .child(detail),
                        ),
                ),
            Title::Best | Title::Applications | Title::Files | Title::Actions => {
                let best = title == Title::Best;
                let (height, size, text) = match (best, line.entry) {
                    (true, _) => (metrics::START_BEST, metrics::START_BEST_ICON, 14.0),
                    (_, Entry::Application(_)) => (metrics::START_LINE, 24.0, 13.0),
                    _ => (metrics::START_LINE, metrics::STATUS_ICON, 13.0),
                };
                button
                    .when(selected, |button| button.bg(palette.accent_subtle))
                    .flex_1()
                    .min_w_0()
                    .h(px(height))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        h_flex()
                            .flex_none()
                            .w(px(metrics::START_BEST_ICON))
                            .justify_center()
                            .child(picture(size)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text))
                            .child(marked(name, &line.marks, cx)),
                    )
                    .child(
                        div()
                            .max_w(relative(0.5))
                            .truncate()
                            .text_size(px(metrics::PANEL_SECTION_TEXT))
                            .text_color(palette.fg_muted)
                            .child(detail),
                    )
                    .when(selected, |button| {
                        button.child(KeyCap::new(t!("start.enter").into_owned()).small())
                    })
            }
        }
    }

    /// The name of an entry and what goes with it.
    fn words(&self, entry: Entry, cx: &App) -> (SharedString, SharedString) {
        let start = self.start.read(cx);
        match entry {
            Entry::Application(place) => {
                let application = start
                    .applications
                    .get(place)
                    .map(|found| &found.application);
                let name = application.map(|found| found.name.clone());
                let about = application.and_then(|found| found.about.clone());
                (
                    name.unwrap_or_default().into(),
                    about.unwrap_or_default().into(),
                )
            }
            Entry::File(place) => {
                let Some(file) = start.files.get(place) else {
                    return Default::default();
                };
                let name = file.path.file_name().unwrap_or_default().to_string_lossy();
                let folder = file.path.parent().map(folder).unwrap_or_default();
                let detail = match self.search.is_empty() {
                    true => {
                        let when = date::ago(&file.at, &Local::now(), &rust_i18n::locale());
                        format!("{folder}, {when}")
                    }
                    false => folder,
                };
                (name.into_owned().into(), detail.into())
            }
            Entry::Action(request) => (action_name(request).into(), SharedString::default()),
            Entry::Settings => (t!("settings.title").into(), SharedString::default()),
        }
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        let palette = cx.palette();
        let foot = h_flex()
            .flex_none()
            .bg(palette.surface)
            .border_t_1()
            .border_color(palette.border);
        if let Some(asked) = self.asking {
            return foot
                .h(px(metrics::START_FOOTER))
                .px(px(metrics::START_PADDING))
                .gap(px(8.0))
                .child(div().flex_1().child(t!("start.sure").into_owned()))
                .child(
                    SecondaryButton::new("cancel", t!("start.cancel").into_owned()).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.asking = None;
                            cx.notify();
                        }),
                    ),
                )
                .child(PrimaryButton::new("sure", action_name(asked)).on_click(
                    move |_, _, cx| {
                        ask(asked, cx);
                        panel::close(cx);
                    },
                ));
        }
        if !self.search.is_empty() {
            let hint = |keys: &[String], text: String| {
                h_flex()
                    .gap(px(6.0))
                    .children(keys.iter().map(|key| KeyCap::new(key.clone()).small()))
                    .child(text)
            };
            return foot
                .h(px(metrics::START_HINTS))
                .px(px(metrics::START_PADDING))
                .gap(px(16.0))
                .text_size(px(metrics::PANEL_SECTION_TEXT))
                .text_color(palette.fg_muted)
                .child(hint(
                    &["↑".into(), "↓".into()],
                    t!("start.move").into_owned(),
                ))
                .child(hint(
                    &[t!("start.enter").into_owned()],
                    t!("start.open").into_owned(),
                ))
                .child(hint(&["Esc".into()], t!("start.close").into_owned()));
        }
        let user = self.start.read(cx).user.clone();
        let initial: String = user.chars().take(1).flat_map(char::to_uppercase).collect();
        let button = |request: Request| {
            let button = IconButton::new("button", action_icon(request))
                .box_size(32.0)
                .icon_size(metrics::PANEL_ICON)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open(Entry::Action(request), cx);
                }));
            let id = ("session", request as usize);
            hinted::button(id, button, action_name(request))
        };
        let settings = IconButton::new("button", IconName::Settings2)
            .box_size(32.0)
            .icon_size(metrics::PANEL_ICON)
            .on_click(cx.listener(|this, _, _, cx| this.open(Entry::Settings, cx)));
        foot.h(px(metrics::START_FOOTER))
            .pl(px(metrics::START_PADDING))
            .pr(px(12.0))
            .gap(px(4.0))
            .child(
                h_flex()
                    .size(px(26.0))
                    .justify_center()
                    .rounded_full()
                    .bg(palette.accent_subtle)
                    .text_color(palette.accent_text)
                    .text_size(px(metrics::PANEL_SECTION_TEXT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(initial),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .pl(px(6.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(user),
            )
            .child(hinted::button("settings", settings, t!("settings.title")))
            .children(session_actions(cx).map(button))
    }

    /// The sections, as the rows that scroll.
    fn rows(&self, cx: &Context<Self>) -> Vec<Div> {
        let mut rows = Vec::new();
        let mut at = 0;
        for (index, section) in self.sections.iter().enumerate() {
            let title = self.title(section.title, cx);
            rows.push(title.mb(px(4.0)).when(index > 0, |title| title.mt(px(8.0))));
            let columns = section.title.columns();
            for lines in section.lines.chunks(columns) {
                if self
                    .selected
                    .is_some_and(|place| (at..at + lines.len()).contains(&place))
                {
                    self.scroll.scroll_to_item(rows.len());
                }
                let entries: Vec<_> = lines
                    .iter()
                    .enumerate()
                    .map(|(place, line)| self.entry(section.title, at + place, line, cx))
                    .collect();
                at += lines.len();
                let gap = if columns == 1 { 0.0 } else { 4.0 };
                let empty = (lines.len()..columns).map(|_| div().flex_1());
                rows.push(h_flex().gap(px(gap)).children(entries).children(empty));
            }
        }
        if rows.is_empty() && !self.search.is_empty() {
            let palette = cx.palette();
            let text = t!("start.nothing").into_owned();
            rows.push(div().py(px(8.0)).text_color(palette.fg_muted).child(text));
        }
        rows
    }
}

impl Render for StartPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows(cx).into_iter().map(|row| row.flex_none());
        let content = v_flex()
            .capture_key_down(cx.listener(|this, event, _, cx| this.key(event, cx)))
            .child(
                v_flex()
                    .px(px(metrics::START_PADDING))
                    .pt(px(16.0))
                    .pb(px(14.0))
                    .gap(px(8.0))
                    .child(self.field(cx))
                    .child(
                        // The scrollbar goes in the space at the side.
                        div()
                            .relative()
                            .mr(px(-metrics::START_PADDING))
                            .child(
                                v_flex()
                                    .id("content")
                                    .max_h(px(metrics::START_MAX_CONTENT))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .pr(px(metrics::START_PADDING))
                                    .gap(px(4.0))
                                    .children(rows),
                            )
                            .child(ScrollbarOverlay::new(&self.scroll)),
                    ),
            )
            .child(self.footer(cx));
        panel::window(content, self.position, &self.focus, cx)
    }
}

/// Another desktop has its own way to end its session.
pub fn session_actions(cx: &App) -> impl Iterator<Item = Request> + use<> {
    let vesper = desktop::is_vesper(cx);
    let all = [
        Request::Lock,
        Request::LogOut,
        Request::Suspend,
        Request::Restart,
        Request::TurnOff,
    ];
    all.into_iter()
        .filter(move |request| vesper || *request != Request::LogOut)
}

pub fn ask(request: Request, cx: &App) {
    let own = match request {
        Request::Lock => Some(link::Request::Lock),
        Request::LogOut => Some(link::Request::LogOut),
        _ => None,
    };
    if let Some(own) = own.filter(|_| desktop::is_vesper(cx)) {
        return desktop::ask(&own, cx);
    }
    cx.background_executor()
        .spawn(session::ask(request))
        .detach();
}

pub fn action_name(request: Request) -> String {
    match request {
        Request::Lock => t!("start.lock"),
        Request::LogOut => t!("start.log_out"),
        Request::Suspend => t!("start.suspend"),
        Request::Restart => t!("start.restart"),
        Request::TurnOff => t!("start.turn_off"),
    }
    .into_owned()
}

pub fn action_icon(request: Request) -> IconName {
    match request {
        Request::Lock => IconName::Lock,
        Request::LogOut => IconName::LogOut,
        Request::Suspend => IconName::Moon,
        Request::Restart => IconName::RotateCcw,
        Request::TurnOff => IconName::Power,
    }
}

pub fn picture(shortcut: Option<&Shortcut>, size: f32, cx: &App) -> AnyElement {
    match shortcut.and_then(|shortcut| shortcut.icon.clone()) {
        Some(picture) => img(picture).flex_none().size(px(size)).into_any_element(),
        None => sign(IconName::AppWindow, size, cx),
    }
}

pub fn sign(icon: IconName, size: f32, cx: &App) -> AnyElement {
    Icon::new(icon)
        .with_size(px(size))
        .text_color(cx.palette().fg_muted)
        .into_any_element()
}

pub fn file_icon(path: &Path) -> IconName {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    match extension.to_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "heic" | "bmp" | "tiff"
        | "ico" => IconName::Image,
        "flac" | "mp3" | "ogg" | "opus" | "wav" | "m4a" | "aac" => IconName::Music,
        "mp4" | "mkv" | "webm" | "avi" | "mov" => IconName::Film,
        "zip" | "gz" | "xz" | "zst" | "bz2" | "7z" | "rar" | "tar" => IconName::FileArchive,
        "pdf" | "txt" | "md" | "odt" | "doc" | "docx" => IconName::FileText,
        _ => IconName::File,
    }
}

/// The end of a folder, `dev/horreo`, from the one of the user when it is inside.
pub fn folder(path: &Path) -> String {
    let home = dirs::home_dir().unwrap_or_default();
    let inside = path.strip_prefix(&home).unwrap_or(path);
    if inside.as_os_str().is_empty() {
        return "~".to_string();
    }
    let parts: Vec<_> = inside.components().collect();
    let end: std::path::PathBuf = parts[parts.len().saturating_sub(2)..].iter().collect();
    end.to_string_lossy().into_owned()
}

/// A name with what was searched in another color.
pub fn marked(name: SharedString, marks: &[Range<usize>], cx: &App) -> StyledText {
    let style = HighlightStyle {
        color: Some(cx.palette().accent_text),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let marks = marks.iter().map(|mark| (mark.clone(), style));
    StyledText::new(name).with_highlights(marks.collect::<Vec<_>>())
}

/// The star of Vesper, in the button of the menu.
pub fn star(size: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            // The drawing of the design, over 24 units.
            let at = |x: f32, y: f32| {
                let unit = bounds.size.width / 24.0;
                bounds.origin + point(unit * x, unit * y)
            };
            let mut path = PathBuilder::fill();
            path.move_to(at(12.0, 1.5));
            path.cubic_bezier_to(at(21.6, 11.1), at(12.9, 7.5), at(15.6, 10.2));
            path.cubic_bezier_to(at(12.0, 20.7), at(15.6, 12.0), at(12.9, 14.7));
            path.cubic_bezier_to(at(2.4, 11.1), at(11.1, 14.7), at(8.4, 12.0));
            path.cubic_bezier_to(at(12.0, 1.5), at(8.4, 10.2), at(11.1, 7.5));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_none()
    .size(px(size))
}
