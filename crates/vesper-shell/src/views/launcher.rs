//! The launcher: what is written finds applications, windows, files, pages of the settings and what the session does,
//! and makes sums. Everything that it shows is in memory before it opens, so it opens at once.

use std::path::PathBuf;
use std::time::Instant;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{KeyCap, ScrollbarOverlay, edit_menu_area, no_input_menu};
use telaio_ui::{PaletteExt as _, ThemeChoice};
use vesper_core::sum::{self, Writing};
use vesper_system::applications;
use vesper_system::session::Request;

use super::settings::{self, Page};
use super::start::{self, Start};
use super::{FILES, Shared, Tasks, panel, tasks};
use crate::desktop;
use crate::state::launcher::{Item, Line, List, Named, Row, Sources, Title};
use crate::state::locale;
use crate::state::settings::Settings;
use crate::state::taskbar::Shortcut;
use crate::state::uses;
use crate::theme::metrics;

const NAMESPACE: &str = "vesper-launcher";
/// The actions that show before searching: lock, suspend and turn off.
const FIRST_ACTIONS: [Request; 3] = [Request::Lock, Request::Suspend, Request::TurnOff];

/// Opens and closes its window.
pub struct Launcher {
    shared: Shared,
    window: Option<WindowHandle<LauncherView>>,
    opening: bool,
}

impl Launcher {
    /// Reads everything now, so the first time is as quick as the others.
    pub fn new(shared: Shared, cx: &mut Context<Self>) -> Self {
        let start = shared.start.clone();
        cx.observe(&start, |_, start, cx| {
            // Later, because it may be changing now.
            cx.defer(move |cx| start.update(cx, |start, cx| start.draw(|_| true, cx)));
        })
        .detach();
        start.update(cx, |start, cx| start.read(cx));
        Self {
            shared,
            window: None,
            opening: false,
        }
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.toggle_for(false, cx);
    }

    /// Only with what ends or stops the session, for the button of the computer.
    pub fn ask_to_leave(&mut self, cx: &mut Context<Self>) {
        self.toggle_for(true, cx);
    }

    fn toggle_for(&mut self, leaving: bool, cx: &mut Context<Self>) {
        if self.window.is_some() {
            self.close(cx);
        } else if !self.opening {
            self.open(leaving, cx);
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

    fn open(&mut self, leaving: bool, cx: &mut Context<Self>) {
        let asked = Instant::now();
        panel::close(cx);
        self.opening = true;
        let (shared, launcher) = (self.shared.clone(), cx.entity());
        let choice = cx.global::<Settings>().theme;
        let opened = cx.open_window(options(), move |window, cx| {
            choice.apply(Some(window), cx);
            telaio_app::window::follow_system_appearance(window, |cx| {
                cx.global::<Settings>().theme == ThemeChoice::System
            });
            window.on_next_frame(move |_, _| {
                log::debug!("the launcher opened in {:?}", asked.elapsed());
            });
            cx.new(|cx| LauncherView::new(shared, launcher, leaving, window, cx))
        });
        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            let _ = this.update(cx, |this, cx| {
                this.opening = false;
                match opened {
                    Ok(window) => this.window = Some(window),
                    Err(error) => log::warn!("could not open the launcher: {error}"),
                }
                // What was installed since the last time. It shows when it arrives.
                let start = this.shared.start.clone();
                start.update(cx, |start, cx| start.read(cx));
            });
        })
        .detach();
    }
}

/// Over the whole screen, so a click out of the launcher is of this window too, and closes it.
fn options() -> WindowOptions {
    WindowOptions {
        titlebar: None,
        focus: true,
        window_bounds: Some(WindowBounds::Windowed(Bounds::default())),
        app_id: Some(vesper_cli::IDENTITY.app_id.to_string()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: NAMESPACE.to_string(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
            exclusive_zone: Some(px(-1.0)),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// What can be done with a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Open,
    Another,
    Pin,
    Show,
    Copy,
    Forget,
}

impl Act {
    fn keys(self) -> Vec<String> {
        let (ctrl, enter) = ("Ctrl".to_string(), t!("start.enter").into_owned());
        match self {
            Act::Open => vec![enter],
            Act::Another => vec![t!("keys.shift").into_owned(), enter],
            Act::Pin => vec![ctrl, "P".to_string()],
            Act::Show => vec![ctrl, "O".to_string()],
            Act::Copy => vec![ctrl, "C".to_string()],
            Act::Forget => vec![ctrl, t!("keys.delete").into_owned()],
        }
    }
}

struct LauncherView {
    launcher: Entity<Launcher>,
    start: Entity<Start>,
    tasks: Entity<Tasks>,
    input: Entity<InputState>,
    /// What is written, without the spaces around.
    search: String,
    list: List,
    /// The open windows, with their titles of when it opened.
    windows: Vec<(u64, Shortcut)>,
    window_names: Vec<Named>,
    pages: Vec<Page>,
    page_names: Vec<Named>,
    actions: Vec<(Request, String)>,
    /// The result of a sum, which shows in place of the list.
    sum: Option<f64>,
    /// The line of the menu of actions that is selected, while it is open.
    menu: Option<usize>,
    /// It was opened to choose how to leave, so it has nothing else until something is written.
    leaving: bool,
    /// What waits for an answer, because it closes everything.
    asking: Option<Request>,
    /// Where the pointer was when it opened, or with the last key. Until it moves from there it marks nothing.
    pointer: Option<Point<Pixels>>,
    points: bool,
    scroll: ScrollHandle,
    _typing: Subscription,
}

impl LauncherView {
    fn new(
        shared: Shared,
        launcher: Entity<Launcher>,
        leaving: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder(t!("launcher.search").into_owned()));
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
        let Shared { start, tasks, .. } = shared;
        cx.observe(&start, |this, _, cx| this.find_again(cx))
            .detach();
        let vesper = desktop::is_vesper(cx);
        let pages = Page::ALL.into_iter();
        let pages: Vec<Page> = pages
            .filter(|page| vesper || !page.only_in_vesper())
            .collect();
        let mut actions: Vec<Request> = start::session_actions(cx).collect();
        actions.sort_by_key(|request| !FIRST_ACTIONS.contains(request));
        if leaving {
            actions.reverse();
            actions.sort_by_key(|request| *request != Request::TurnOff);
        }
        let named = |request| (request, start::action_name(request));
        let mut this = Self {
            launcher,
            start,
            tasks,
            input,
            search: String::new(),
            list: List::default(),
            windows: Vec::new(),
            window_names: Vec::new(),
            page_names: pages
                .iter()
                .map(|page| (page.name(), page.about()))
                .collect(),
            pages,
            actions: actions.into_iter().map(named).collect(),
            sum: None,
            menu: None,
            leaving,
            asking: None,
            pointer: None,
            points: false,
            scroll: ScrollHandle::new(),
            _typing: typing,
        };
        this.look_at_windows(cx);
        this.find(cx);
        this
    }

    fn look_at_windows(&mut self, cx: &App) {
        let tasks = self.tasks.read(cx);
        self.windows = tasks.bar.all_windows();
        let named = |(window, shortcut): &(u64, Shortcut)| {
            let name = shortcut.application.name.clone();
            match tasks.title(*window) {
                title if title.is_empty() => (name.clone(), name),
                title => (title, name),
            }
        };
        self.window_names = self.windows.iter().map(named).collect();
    }

    /// What is written now finds other things.
    fn find(&mut self, cx: &mut Context<Self>) {
        self.sum = sum::solve(&self.search);
        self.list = self.listed(cx);
        self.menu = None;
        self.asking = None;
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    /// The same search, over other things. What was selected stays.
    fn find_again(&mut self, cx: &mut Context<Self>) {
        let chosen = self.chosen_id(cx);
        self.list = self.listed(cx);
        // The places of the applications may be others.
        let item = match &chosen {
            Some((Item::Application(_), id)) => {
                let applications = self.start.read(cx).applications().iter();
                let mut ids = applications.map(|known| &known.application.id);
                ids.position(|known| known == id).map(Item::Application)
            }
            other => other.as_ref().map(|(item, _)| *item),
        };
        self.list.select(item);
        cx.notify();
    }

    fn chosen_id(&self, cx: &App) -> Option<(Item, String)> {
        let item = self.list.chosen()?;
        let application = self.application(item, cx);
        let id = application.map(|found| found.application.id.clone());
        Some((item, id.unwrap_or_default()))
    }

    fn listed(&self, cx: &App) -> List {
        if self.sum.is_some() {
            return List::default();
        }
        let start = self.start.read(cx);
        let score = uses::score(cx);
        if self.leaving && self.search.is_empty() {
            return List::of_actions(&self.actions);
        }
        let sources = Sources {
            applications: start.applications(),
            pinned: &cx.global::<Settings>().pinned,
            used: &score,
            windows: &self.window_names,
            files: start.files(),
            pages: &self.page_names,
            actions: &self.actions,
            first_actions: FIRST_ACTIONS.len(),
        };
        List::new(&self.search, &sources)
    }

    fn application<'a>(&'a self, item: Item, cx: &'a App) -> Option<&'a Shortcut> {
        match item {
            Item::Application(place) => self.start.read(cx).applications().get(place),
            Item::Window(place) => self.windows.get(place).map(|(_, shortcut)| shortcut),
            _ => None,
        }
    }

    /// The name of an item and what goes with it.
    fn words(&self, item: Item, cx: &App) -> Named {
        match item {
            Item::Application(_) => {
                let application = self.application(item, cx).map(|found| &found.application);
                let words = application.map(|found| (found.name.clone(), found.about.clone()));
                let (name, about) = words.unwrap_or_default();
                (name, about.unwrap_or_default())
            }
            Item::Window(place) => self.window_names.get(place).cloned().unwrap_or_default(),
            Item::Page(place) => self.page_names.get(place).cloned().unwrap_or_default(),
            Item::Action(request) => (start::action_name(request), String::new()),
            Item::File(place) => {
                let Some(file) = self.start.read(cx).files().get(place) else {
                    return Named::default();
                };
                let name = file.path.file_name().unwrap_or_default().to_string_lossy();
                let folder = file.path.parent().map(start::folder).unwrap_or_default();
                (name.into_owned(), folder)
            }
        }
    }

    fn close(&self, cx: &mut App) {
        self.launcher.update(cx, Launcher::close);
    }

    /// What can be done with the selected line, in the order of its menu.
    fn acts(&self, cx: &App) -> Vec<Act> {
        let Some(item) = self.list.chosen() else {
            return Vec::new();
        };
        let explorer = self.tasks.read(cx).knows(FILES);
        let acts = match item {
            Item::Application(_) => {
                let id = self
                    .application(item, cx)
                    .map(|found| &found.application.id);
                let used = id.is_some_and(|id| uses::score(cx)(id) > 0.0);
                vec![
                    Some(Act::Open),
                    Some(Act::Another),
                    Some(Act::Pin),
                    explorer.then_some(Act::Show),
                    Some(Act::Copy),
                    used.then_some(Act::Forget),
                ]
            }
            Item::File(_) => vec![
                Some(Act::Open),
                explorer.then_some(Act::Show),
                Some(Act::Copy),
            ],
            Item::Window(_) => vec![Some(Act::Open), Some(Act::Copy)],
            Item::Page(_) | Item::Action(_) => vec![Some(Act::Open)],
        };
        acts.into_iter().flatten().collect()
    }

    fn is_pinned(&self, cx: &App) -> bool {
        let chosen = self.chosen_id(cx);
        let pinned = self.tasks.read(cx).bar.pinned();
        chosen.is_some_and(|(_, id)| pinned.contains(&id))
    }

    fn act_name(&self, act: Act, cx: &App) -> String {
        match act {
            Act::Open => verb(self.list.chosen()),
            Act::Another => t!("launcher.another").into_owned(),
            Act::Pin if self.is_pinned(cx) => t!("launcher.unpin").into_owned(),
            Act::Pin => t!("launcher.pin").into_owned(),
            Act::Show => t!("launcher.show").into_owned(),
            Act::Copy => t!("launcher.copy_name").into_owned(),
            Act::Forget => t!("launcher.forget").into_owned(),
        }
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.list.chosen().filter(|_| self.acts(cx).contains(&act)) else {
            return;
        };
        let application = self.application(item, cx).map(|found| &found.application);
        let application = application.cloned();
        match (act, application) {
            (Act::Open, _) => return self.open(item, cx),
            (Act::Another, Some(application)) => tasks::start(application, cx),
            (Act::Pin, Some(application)) => {
                let pinned = self.is_pinned(cx);
                self.tasks.update(cx, |tasks, cx| match pinned {
                    true => tasks.arrange(|bar| bar.toggle_pin(&application.id), window, cx),
                    false => tasks.pin(application, window, cx),
                });
                self.menu = None;
                return cx.notify();
            }
            (Act::Show, application) => {
                let file = match item {
                    Item::File(place) => self.start.read(cx).files().get(place),
                    _ => None,
                };
                let file = file.map(|file| file.path.clone());
                self.show_in_explorer(file, application, cx);
            }
            (Act::Copy, _) => copy(self.words(item, cx).0, cx),
            (Act::Forget, Some(application)) => {
                uses::forget(&application.id, cx);
                return self.find(cx);
            }
            _ => return,
        }
        self.close(cx);
    }

    /// A file, or the program of an application, in its folder.
    fn show_in_explorer(
        &self,
        file: Option<PathBuf>,
        application: Option<applications::Application>,
        cx: &App,
    ) {
        let Some(mut explorer) = self.tasks.read(cx).known(FILES).cloned() else {
            return;
        };
        let showing = async move {
            let program = || application.and_then(|application| application.path());
            let Some(file) = file.or_else(program) else {
                return;
            };
            // Hórreo opens its folder with the file selected.
            explorer.command.push(file.to_string_lossy().into_owned());
            if let Err(error) = explorer.launch() {
                log::warn!("could not show {}: {error}", file.display());
            }
        };
        cx.background_executor().spawn(showing).detach();
    }

    fn open(&mut self, item: Item, cx: &mut Context<Self>) {
        match item {
            Item::Application(_) => {
                if let Some(shortcut) = self.application(item, cx) {
                    self.tasks.read(cx).show_or_start(&shortcut.application, cx);
                }
            }
            Item::Window(place) => {
                if let Some((window, _)) = self.windows.get(place) {
                    self.tasks.read(cx).activate(*window);
                }
            }
            Item::File(place) => {
                if let Some(file) = self.start.read(cx).files().get(place) {
                    cx.open_with_system(&file.path);
                }
            }
            Item::Page(place) => {
                if let Some(page) = self.pages.get(place).copied() {
                    // After the launcher, which has the keyboard.
                    cx.defer(move |cx| settings::open_page(page, cx));
                }
            }
            Item::Action(request) => {
                let closes = matches!(
                    request,
                    Request::LogOut | Request::Restart | Request::TurnOff
                );
                // Who pressed the button already said that they want to leave.
                if closes && !self.leaving && self.asking != Some(request) {
                    self.asking = Some(request);
                    self.menu = None;
                    return cx.notify();
                }
                start::ask(request, cx);
            }
        }
        self.close(cx);
    }

    fn copy_sum(&self, cx: &mut Context<Self>) {
        if let Some(sum) = self.sum {
            copy(writing(cx).plain().write(sum), cx);
            self.close(cx);
        }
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
            "escape" if self.asking.is_some() => self.asking = None,
            "escape" if self.menu.is_some() => self.menu = None,
            "escape" if !self.search.is_empty() => {
                self.input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.search.clear();
                self.find(cx);
            }
            "escape" => self.close(cx),
            // One that is still down from before would answer a question that nobody read.
            "enter" if event.is_held => {}
            "enter" if self.sum.is_some() => self.copy_sum(cx),
            "enter" if shift => self.act(Act::Another, window, cx),
            "enter" => {
                let act = self.menu.and_then(|place| acts.get(place));
                self.act(act.copied().unwrap_or(Act::Open), window, cx);
            }
            arrow @ ("up" | "down") => {
                let down = arrow == "down";
                self.asking = None;
                match &mut self.menu {
                    Some(place) => {
                        let count = acts.len().max(1);
                        *place = (*place + if down { 1 } else { count - 1 }) % count;
                    }
                    None => self.step(down),
                }
            }
            "k" if ctrl => self.toggle_menu(cx),
            "p" if ctrl => self.act(Act::Pin, window, cx),
            "o" if ctrl => self.act(Act::Show, window, cx),
            "delete" if ctrl => self.act(Act::Forget, window, cx),
            // What is selected in the field is copied as in any other.
            "c" if ctrl && !self.has_selection(window, cx) => match self.sum {
                Some(_) => self.copy_sum(cx),
                None => self.act(Act::Copy, window, cx),
            },
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn has_selection(&self, window: &mut Window, cx: &mut App) -> bool {
        self.input.update(cx, |input, cx| {
            let selection = input.selected_text_range(true, window, cx);
            selection.is_some_and(|selection| !selection.range.is_empty())
        })
    }

    fn point(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.points && *self.pointer.get_or_insert(at) != at {
            self.points = true;
            cx.notify();
        }
    }

    fn step(&mut self, down: bool) {
        self.list.step(down);
        let from = -f32::from(self.scroll.offset().y);
        if let Some(from) = self.list.reveal(from, metrics::LAUNCHER_LIST) {
            self.scroll.set_offset(point(px(0.0), px(-from)));
        }
    }

    fn toggle_menu(&mut self, cx: &mut Context<Self>) {
        self.asking = None;
        self.menu = match self.menu {
            None if !self.list.is_empty() => Some(0),
            _ => None,
        };
        cx.notify();
    }

    fn field(&self, cx: &App) -> Div {
        let palette = cx.palette();
        h_flex()
            .flex_none()
            .h(px(metrics::LAUNCHER_FIELD))
            .px(px(18.0))
            .gap(px(12.0))
            .border_b_1()
            .border_color(palette.border)
            .child(
                Icon::new(IconName::Search)
                    .with_size(px(19.0))
                    .text_color(palette.fg_muted),
            )
            .child(
                edit_menu_area(&self.input).flex_1().min_w_0().child(
                    Input::new(&self.input)
                        .context_menu(no_input_menu())
                        .appearance(false)
                        .text_size(px(metrics::LAUNCHER_FIELD_TEXT))
                        .p_0(),
                ),
            )
    }

    fn picture(&self, item: Item, cx: &App) -> AnyElement {
        let size = metrics::LAUNCHER_ICON;
        let small = metrics::LAUNCHER_SIGN;
        match item {
            Item::Application(_) | Item::Window(_) => {
                start::picture(self.application(item, cx), size, cx)
            }
            Item::File(place) => {
                let file = self.start.read(cx).files().get(place);
                let icon = file.map_or(IconName::File, |file| start::file_icon(&file.path));
                start::sign(icon, small, cx)
            }
            Item::Page(place) => {
                let page = self.pages.get(place);
                start::sign(
                    page.map_or(IconName::Settings2, |page| page.icon()),
                    small,
                    cx,
                )
            }
            Item::Action(request) => start::sign(start::action_icon(request), small, cx),
        }
    }

    fn line(&self, place: usize, line: &Line, cx: &Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let (name, about) = self.words(line.item, cx);
        let selected = self.list.selected == place;
        let item = line.item;
        h_flex()
            .id(("line", place))
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_selected(selected)
            .flex_none()
            .h(px(metrics::LAUNCHER_LINE))
            .px(px(10.0))
            .gap(px(12.0))
            .rounded(px(metrics::RADIUS_MD))
            .map(|row| match selected {
                true => row.bg(palette.accent_subtle),
                false if self.points => row
                    .hover(|style| style.bg(palette.hover))
                    .active(|style| style.bg(palette.pressed)),
                false => row,
            })
            .child(
                h_flex()
                    .flex_none()
                    .size(px(metrics::LAUNCHER_ICON))
                    .justify_center()
                    .child(self.picture(item, cx)),
            )
            .child(
                div()
                    .flex_shrink(1.0)
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.0))
                    .child(start::marked(name.into(), &line.marks, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(60.0))
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(palette.fg_muted)
                    .child(about),
            )
            .child(panel::end(kind(item), cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.list.selected != place {
                    this.asking = None;
                }
                this.list.selected = place;
                this.open(item, cx);
            }))
            .into_any_element()
    }

    /// Only the rows that are seen, in the place that they have in the whole list.
    fn rows(&self, cx: &Context<Self>) -> Div {
        let palette = cx.palette();
        let from = -f32::from(self.scroll.offset().y);
        // The list may be shorter than before, and gpui moves it back after this.
        let last = (self.list.height() - metrics::LAUNCHER_LIST).max(0.0);
        let (rows, top) = self
            .list
            .seen(from.clamp(0.0, last), metrics::LAUNCHER_LIST);
        let rows = rows.map(|row| match self.list.row(row) {
            Row::Title(title) => h_flex()
                .flex_none()
                .h(px(metrics::LAUNCHER_TITLE))
                .px(px(10.0))
                .text_size(px(metrics::PANEL_SECTION_TEXT))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.fg_muted)
                .child(title_name(*title))
                .into_any_element(),
            Row::Line(line) => self.line(self.list.line_at(row).unwrap_or_default(), line, cx),
        });
        div()
            .relative()
            .h(px(self.list.height()))
            .child(v_flex().absolute().top(px(top)).w_full().children(rows))
    }

    fn sum(&self, sum: f64, cx: &App) -> Div {
        let palette = cx.palette();
        let side = |text: String, size: f32, weight| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_center()
                .text_size(px(size))
                .font_weight(weight)
                .child(text)
        };
        v_flex()
            .child(
                h_flex()
                    .h(px(metrics::LAUNCHER_TITLE))
                    .px(px(10.0))
                    .text_size(px(metrics::PANEL_SECTION_TEXT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.fg_muted)
                    .child(t!("launcher.sum").into_owned()),
            )
            .child(
                h_flex()
                    .h(px(metrics::LAUNCHER_SUM))
                    .px(px(16.0))
                    .gap(px(10.0))
                    .rounded(px(metrics::RADIUS_MD))
                    .bg(palette.accent_subtle)
                    .child(side(self.search.clone(), 24.0, FontWeight::MEDIUM))
                    .child(
                        Icon::new(IconName::ArrowRight)
                            .with_size(px(20.0))
                            .text_color(palette.fg_muted),
                    )
                    .child(side(writing(cx).write(sum), 28.0, FontWeight::SEMIBOLD)),
            )
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        let palette = cx.palette();
        let chosen = self.list.chosen();
        let (left, verb) = match (self.asking, self.sum) {
            (Some(request), _) => (
                t!("start.sure").into_owned(),
                Some(start::action_name(request)),
            ),
            (_, Some(_)) => (
                t!("launcher.sum").into_owned(),
                Some(t!("launcher.copy_sum").into_owned()),
            ),
            _ => (
                chosen.map(kind).unwrap_or_default(),
                chosen.map(|item| verb(Some(item))),
            ),
        };
        let verb = verb.map(|verb| {
            h_flex()
                .gap(px(8.0))
                .child(
                    div()
                        .text_color(palette.fg)
                        .font_weight(FontWeight::MEDIUM)
                        .child(verb),
                )
                .child(KeyCap::new(t!("start.enter").into_owned()).small())
        });
        let more = (!self.list.is_empty()).then(|| {
            h_flex()
                .gap(px(8.0))
                .child(div().w(px(1.0)).h(px(16.0)).bg(palette.border_strong))
                .child(
                    h_flex()
                        .id("actions")
                        .role(Role::Button)
                        .px(px(6.0))
                        .h(px(26.0))
                        .gap(px(6.0))
                        .rounded(px(metrics::RADIUS_SM))
                        .hover(|style| style.bg(palette.hover))
                        .child(t!("launcher.actions").into_owned())
                        .child(KeyCap::new("Ctrl").small())
                        .child(KeyCap::new("K").small())
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_menu(cx))),
                )
        });
        h_flex()
            .flex_none()
            .h(px(metrics::LAUNCHER_FOOTER))
            .px(px(14.0))
            .gap(px(8.0))
            .bg(palette.surface)
            .border_t_1()
            .border_color(palette.border)
            .rounded_b(px(metrics::RADIUS_LG))
            .text_size(px(metrics::PANEL_SECTION_TEXT))
            .text_color(palette.fg_muted)
            .child(start::star(16.0, palette.accent_text))
            .child(div().flex_1().min_w_0().truncate().child(left))
            .children(verb)
            .children(more)
    }

    fn menu(&self, selected: usize, cx: &Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let chosen = self.list.chosen();
        let name = chosen.map(|item| self.words(item, cx).0);
        let acts = self.acts(cx).into_iter().enumerate().map(|(place, act)| {
            let keys = act.keys().into_iter().map(|key| KeyCap::new(key).small());
            h_flex()
                .id(("act", place))
                .role(Role::MenuItem)
                .h(px(metrics::PANEL_ROW))
                .px(px(10.0))
                .justify_between()
                .rounded(px(metrics::RADIUS_SM))
                .map(|row| match place == selected {
                    true => row.bg(palette.accent_subtle),
                    false => row.hover(|style| style.bg(palette.hover)),
                })
                .child(self.act_name(act, cx))
                .child(h_flex().gap(px(3.0)).children(keys))
                .on_click(cx.listener(move |this, _, window, cx| this.act(act, window, cx)))
        });
        v_flex()
            .id("menu")
            .role(Role::Menu)
            .occlude()
            .absolute()
            .right(px(10.0))
            .bottom(px(metrics::LAUNCHER_FOOTER + 10.0))
            .w(px(metrics::LAUNCHER_MENU))
            .p(px(6.0))
            .rounded(px(metrics::RADIUS_LG))
            .border_1()
            .border_color(palette.border_strong)
            .bg(palette.overlay)
            .shadow(palette.shadow.clone())
            .child(
                h_flex()
                    .h(px(28.0))
                    .px(px(10.0))
                    .text_size(px(metrics::PANEL_SECTION_TEXT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.fg_muted)
                    .child(div().truncate().child(name.unwrap_or_default())),
            )
            .children(acts)
            .into_any_element()
    }
}

impl Render for LauncherView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette().clone();
        let content = match self.sum {
            Some(sum) => self.sum(sum, cx).into_any_element(),
            None if self.list.is_empty() => h_flex()
                .h(px(metrics::LAUNCHER_LIST))
                .justify_center()
                .text_size(px(14.0))
                .text_color(palette.fg_muted)
                .child(t!("launcher.nothing").into_owned())
                .into_any_element(),
            None => self.rows(cx).into_any_element(),
        };
        let list = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("list")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        div()
                            .pl(px(metrics::PANEL_PADDING))
                            .pr(px(metrics::SCROLLBAR_GUTTER))
                            .child(content),
                    ),
            )
            .child(ScrollbarOverlay::new(&self.scroll));
        let (width, height) = metrics::LAUNCHER;
        let panel = v_flex()
            .id("launcher")
            .role(Role::Dialog)
            .aria_label(t!("launcher.title").into_owned())
            .relative()
            .w(px(width))
            .h(px(height))
            .rounded(px(metrics::RADIUS_LG))
            .border_1()
            .border_color(palette.border_strong)
            .bg(palette.overlay)
            .shadow(palette.shadow.clone())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.field(cx))
            .child(list)
            .child(self.footer(cx))
            .children(self.menu.map(|selected| self.menu(selected, cx)));
        // A little over the middle, and whole in a low screen.
        let free = (f32::from(window.viewport_size().height) - height).max(0.0);
        div()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px((free * metrics::LAUNCHER_TOP).round()))
            .font_family(telaio_ui::Fonts::default().ui_family)
            .text_size(px(metrics::PANEL_TEXT))
            .text_color(palette.fg)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.point(event.position, cx);
            }))
            .capture_key_down(cx.listener(|this, event, window, cx| this.key(event, window, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close(cx)),
            )
            .child(panel)
    }
}

fn copy(text: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
}

fn writing(cx: &App) -> Writing {
    let language = locale::resolve(cx.global::<Settings>().language);
    Writing::of(language.code())
}

fn title_name(title: Title) -> String {
    match title {
        Title::Suggestions => t!("launcher.suggestions"),
        Title::Applications => t!("start.applications"),
        Title::Windows => t!("launcher.windows"),
        Title::Files => t!("start.files"),
        Title::Settings => t!("settings.title"),
        Title::Actions => t!("launcher.orders"),
    }
    .into_owned()
}

/// What an item is, at the end of its line.
fn kind(item: Item) -> String {
    match item {
        Item::Application(_) => t!("launcher.application"),
        Item::Window(_) => t!("launcher.window"),
        Item::File(_) => t!("launcher.file"),
        Item::Page(_) => t!("settings.title"),
        Item::Action(_) => t!("launcher.order"),
    }
    .into_owned()
}

/// What Enter does with it.
fn verb(item: Option<Item>) -> String {
    match item {
        Some(Item::Window(_)) => t!("launcher.go"),
        Some(Item::Action(_)) => t!("launcher.do"),
        _ => t!("start.open"),
    }
    .into_owned()
}
