//! What is behind the windows: the wallpaper, and the files of the folder of the desktop over it.

mod icon;
mod menu;
mod pictures;
mod properties;
mod work;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use horreo_core::sort::{SortKey, Sorting, sort_entries};
use horreo_core::{Entry, name};
use horreo_fs::watch::FolderWatcher;
use rust_i18n::t;
use telaio_ui::PaletteExt as _;
use telaio_ui::components::no_input_menu;
use vesper_core::bar::{FLOATING_MARGIN, Position, Shape};
use vesper_core::desk::{Grid, IconSize, Order, Way};

use super::wallpaper::wallpaper;
use super::{Shared, panel};
use crate::state::locale;
use crate::state::settings::Settings;
use crate::theme::metrics;
use icon::{FolderColors, file_icon, folder_colors};
use pictures::Pictures;

/// A press that moves less than this is a click.
const THRESHOLD: f32 = 4.0;
/// A program that writes a file changes it many times.
const CALM: Duration = Duration::from_millis(80);

/// A rectangle that selects, while it is drawn.
struct Band {
    start: Point<Pixels>,
    end: Point<Pixels>,
    /// What was selected before it, kept with Ctrl or Shift.
    kept: BTreeSet<PathBuf>,
}

/// The name that is being written.
struct Renaming {
    path: PathBuf,
    input: Entity<InputState>,
    _heard: Subscription,
}

/// What to do with a file as soon as it is listed.
enum Then {
    Select(Vec<PathBuf>),
    Rename(PathBuf),
}

/// The files that are dragged, which the view knows.
#[derive(Clone)]
struct Dragged {
    path: PathBuf,
    name: SharedString,
}

struct DragLabel(SharedString);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(metrics::RADIUS_SM))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border_strong)
            .text_color(palette.fg)
            .text_size(px(metrics::MENU_HINT))
            .child(self.0.clone())
    }
}

pub struct Desk {
    shared: Shared,
    /// `None` in the screens without files, and when the desktop has no folder.
    folder: Option<PathBuf>,
    /// In the order of the settings.
    entries: Vec<Arc<Entry>>,
    order: Order,
    selected: BTreeSet<PathBuf>,
    /// The last one that was chosen, where the arrows and Shift start from.
    last: Option<PathBuf>,
    band: Option<Band>,
    renaming: Option<Renaming>,
    then: Option<Then>,
    /// What was cut, which moves when it is pasted.
    cut: Vec<PathBuf>,
    dragging: Vec<PathBuf>,
    pictures: Pictures,
    focus: FocusHandle,
    _watcher: Option<FolderWatcher>,
}

impl Desk {
    /// Only the first screen has the files.
    pub fn new(shared: Shared, first: bool, cx: &mut Context<Self>) -> Self {
        // A user without a folder for the desktop has the one of the user there.
        let folder =
            dirs::desktop_dir().filter(|folder| first && Some(folder) != dirs::home_dir().as_ref());
        let (changed, changes) = async_channel::unbounded();
        let watcher = folder.as_ref().map(|folder| {
            let watcher = FolderWatcher::new(move |path| {
                let _ = changed.try_send(path);
            });
            watcher.watch([folder.clone()]);
            watcher
        });
        cx.spawn(async move |desk, cx| {
            while changes.recv().await.is_ok() {
                cx.background_executor().timer(CALM).await;
                while changes.try_recv().is_ok() {}
                if desk.update(cx, |desk, cx| desk.read(cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.observe_global::<Settings>(|desk, cx| {
            let order = cx.global::<Settings>().desk.order;
            if std::mem::replace(&mut desk.order, order) != order {
                sort(&mut desk.entries, order);
            }
            cx.notify();
        })
        .detach();
        let mut desk = Self {
            shared,
            folder,
            entries: Vec::new(),
            order: cx.global::<Settings>().desk.order,
            selected: BTreeSet::new(),
            last: None,
            band: None,
            renaming: None,
            then: None,
            cut: Vec::new(),
            dragging: Vec::new(),
            pictures: Pictures::default(),
            focus: cx.focus_handle(),
            _watcher: watcher,
        };
        desk.read(cx);
        desk
    }

    /// Lists the folder again.
    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let read = cx.background_spawn(async move { horreo_fs::read_folder(&folder) });
        cx.spawn(async move |desk, cx| {
            let entries = read.await.unwrap_or_else(|error| {
                log::info!("the folder of the desktop is not read: {error}");
                Vec::new()
            });
            let _ = desk.update(cx, |desk, cx| desk.listed(entries, cx));
        })
        .detach();
    }

    fn listed(&mut self, mut entries: Vec<Arc<Entry>>, cx: &mut Context<Self>) {
        entries.retain(|entry| !entry.hidden);
        sort(&mut entries, self.order);
        let here = |path: &PathBuf| entries.iter().any(|entry| entry.path == *path);
        self.selected.retain(|path| here(path));
        self.last = self.last.take().filter(|path| here(path));
        self.renaming = self.renaming.take().filter(|now| here(&now.path));
        if let Some(Then::Select(paths)) = &self.then
            && paths.iter().any(here)
        {
            self.selected = paths.iter().filter(|path| here(path)).cloned().collect();
            self.last = self.selected.first().cloned();
            self.then = None;
        }
        self.entries = entries;
        self.pictures
            .follow(&self.entries, |desk: &mut Self| &mut desk.pictures, cx);
        cx.notify();
    }

    fn shown(&self, cx: &App) -> bool {
        self.folder.is_some() && cx.global::<Settings>().desk.shown
    }

    /// Where the files go, out of the bar.
    fn grid(&self, window: &Window, cx: &App) -> Grid {
        let settings = cx.global::<Settings>();
        let bar = f32::from(settings.bar_sizes.height());
        let bar = match settings.shape {
            Shape::Full => bar,
            Shape::Floating => bar + FLOATING_MARGIN,
        };
        let (left, edge) = metrics::DESK_EDGE;
        let top = match settings.position {
            Position::Top => edge + bar,
            Position::Bottom => edge,
        };
        let height = f32::from(window.viewport_size().height) - bar - 2.0 * edge;
        let side = settings.desk.size.pixels() + metrics::DESK_CELL_ROOM;
        Grid::new((left, top), side, metrics::DESK_GAP, height)
    }

    fn place(&self, path: &Path) -> Option<usize> {
        self.entries.iter().position(|entry| entry.path == path)
    }

    /// The ones that are selected, in order.
    fn chosen(&self) -> Vec<Arc<Entry>> {
        let chosen = self.entries.iter();
        let chosen = chosen.filter(|entry| self.selected.contains(&entry.path));
        chosen.cloned().collect()
    }

    fn chosen_paths(&self) -> Vec<PathBuf> {
        let chosen = self.chosen().into_iter();
        chosen.map(|entry| entry.path.clone()).collect()
    }

    /// Selects one. With `toggle` the others stay, and with `extend` all from the last one.
    fn select(&mut self, path: &Path, toggle: bool, extend: bool, cx: &mut Context<Self>) {
        let last = self.last.as_ref().and_then(|last| self.place(last));
        let to = self.place(path);
        if let (true, Some(from), Some(to)) = (extend, last, to) {
            let range = &self.entries[from.min(to)..=from.max(to)];
            self.selected = range.iter().map(|entry| entry.path.clone()).collect();
            return cx.notify();
        }
        if !toggle {
            self.selected.clear();
        }
        if !toggle || !self.selected.remove(path) {
            self.selected.insert(path.to_path_buf());
        }
        self.last = Some(path.to_path_buf());
        cx.notify();
    }

    fn select_none(&mut self, cx: &mut Context<Self>) {
        self.selected.clear();
        self.last = None;
        cx.notify();
    }

    fn start_band(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        panel::close(cx);
        self.focus.focus(window, cx);
        let keeps = event.modifiers.control || event.modifiers.shift;
        if !keeps {
            self.select_none(cx);
        }
        if self.shown(cx) {
            self.band = Some(Band {
                start: event.position,
                end: event.position,
                kept: self.selected.clone(),
            });
        }
    }

    fn move_band(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        let grid = self.grid(window, cx);
        let Some(band) = &mut self.band else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.band = None;
            return cx.notify();
        }
        band.end = event.position;
        let moved = band.end - band.start;
        if f32::from(moved.x.abs().max(moved.y.abs())) < THRESHOLD {
            return;
        }
        let corner = |at: Point<Pixels>| (at.x.into(), at.y.into());
        let touched = grid.touched(corner(band.start), corner(band.end), self.entries.len());
        let touched = touched.into_iter();
        let touched = touched.map(|place| self.entries[place].path.clone());
        self.selected = band.kept.iter().cloned().chain(touched).collect();
        cx.notify();
    }

    fn start_renaming(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = self.place(&path) else {
            return;
        };
        let entry = &self.entries[place];
        let name = entry.name.clone();
        // The extension is not selected, so it stays when something else is written.
        let stem = match entry.is_folder() {
            true => name.len(),
            false => name::split(&name).0.len(),
        };
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_value(name, window, cx);
            input.set_selected_range(0..stem, cx);
            input
        });
        let heard = cx.subscribe_in(&input, window, |desk, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => desk.end_renaming(window, cx),
            // A click in another place keeps the name. In another window it is not one.
            InputEvent::Blur if window.is_window_active() => desk.end_renaming(window, cx),
            _ => {}
        });
        let typing = input.clone();
        window.defer(cx, move |window, cx| {
            typing.update(cx, |input, cx| input.focus(window, cx));
        });
        self.renaming = Some(Renaming {
            path,
            input,
            _heard: heard,
        });
        cx.notify();
    }

    fn end_renaming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(renaming) = self.renaming.take() else {
            return;
        };
        self.focus.focus(window, cx);
        let name = renaming.input.read(cx).value().trim().to_string();
        self.rename(renaming.path, name, cx);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.is_some() || !self.shown(cx) {
            return;
        }
        let keys = event.keystroke.modifiers;
        let way = match event.keystroke.key.as_str() {
            "up" => Some(Way::Up),
            "down" => Some(Way::Down),
            "left" => Some(Way::Left),
            "right" => Some(Way::Right),
            _ => None,
        };
        let count = self.entries.len();
        if let Some(way) = way
            && count > 0
        {
            let grid = self.grid(window, cx);
            let last = self.last.as_ref().and_then(|last| self.place(last));
            let to = last.map_or(0, |last| grid.next(last, way, count));
            let path = self.entries[to].path.clone();
            self.select(&path, false, keys.shift, cx);
            self.last = Some(path);
            return cx.stop_propagation();
        }
        match (event.keystroke.key.as_str(), keys.control, keys.shift) {
            ("enter", false, false) if keys.alt => self.show_properties(cx),
            ("enter", false, false) => self.open_chosen(cx),
            ("f2", false, false) => self.rename_chosen(window, cx),
            ("delete", false, false) => self.trash(cx),
            ("escape", ..) => self.select_none(cx),
            ("a", true, false) => {
                let all = self.entries.iter().map(|entry| entry.path.clone());
                self.selected = all.collect();
                cx.notify();
            }
            ("c", true, false) => self.copy(false, cx),
            ("x", true, false) => self.copy(true, cx),
            ("v", true, false) => self.paste(cx),
            ("n", true, true) => self.new_folder(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn folder_colors(&self, cx: &App) -> FolderColors {
        folder_colors(cx.global::<Settings>().color_theme, cx.theme().is_dark())
    }

    fn name(&self, entry: &Entry, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let renaming = self.renaming.as_ref();
        if let Some(renaming) = renaming.filter(|renaming| renaming.path == entry.path) {
            return div()
                .id("renaming")
                .w_full()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .capture_key_down(cx.listener(|desk, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        desk.renaming = None;
                        desk.focus.focus(window, cx);
                        cx.notify();
                    }
                }))
                .child(
                    Input::new(&renaming.input)
                        .context_menu(no_input_menu())
                        .h(px(metrics::DESK_FIELD))
                        .py_0()
                        .px(px(4.0))
                        .rounded(px(metrics::RADIUS_SM))
                        .text_size(px(metrics::DESK_NAME)),
                )
                .into_any_element();
        }
        div()
            .max_w_full()
            .px(px(6.0))
            .py(px(1.0))
            .rounded(px(metrics::RADIUS_SM))
            .when(!selected, |name| name.bg(palette.surface.opacity(0.72)))
            .line_clamp(2)
            .text_ellipsis()
            .child(entry.name.clone())
            .into_any_element()
    }

    fn file(
        &self,
        place: usize,
        entry: &Arc<Entry>,
        grid: &Grid,
        size: IconSize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = cx.palette();
        let selected = self.selected.contains(&entry.path);
        let (left, top) = grid.at(place);
        let size = size.pixels();
        let picture = self.pictures.of(entry);
        let drawing = file_icon(entry, picture, self.folder_colors(cx), size);
        let name = self.name(entry, selected, cx);
        let (press, menu, click) = (entry.path.clone(), entry.path.clone(), entry.path.clone());
        let file = v_flex()
            .id(ElementId::Name(
                entry.path.to_string_lossy().into_owned().into(),
            ))
            .role(Role::Button)
            .aria_label(entry.name.clone())
            .aria_selected(selected)
            .absolute()
            .left(px(left))
            .top(px(top))
            .size(px(grid.side))
            .px(px(3.0))
            .pt(px(8.0))
            .gap(px(6.0))
            .items_center()
            .rounded(px(metrics::RADIUS_MD))
            .border_1()
            .border_color(transparent_black())
            .text_size(px(metrics::DESK_NAME))
            .line_height(px(1.25 * metrics::DESK_NAME))
            .text_center()
            .text_color(palette.fg)
            .when(self.cut.contains(&entry.path), |file| file.opacity(0.5))
            .map(|file| match selected {
                true => file
                    .bg(palette.accent.opacity(0.35))
                    .border_color(palette.accent_text)
                    .text_color(white()),
                false => file.hover(|style| style.bg(palette.accent.opacity(0.15))),
            })
            .child(
                h_flex()
                    .flex_none()
                    .h(px(0.92 * size))
                    .items_end()
                    .justify_center()
                    .child(drawing),
            )
            .child(name)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |desk, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    panel::close(cx);
                    desk.focus.focus(window, cx);
                    let (toggle, extend) = (event.modifiers.control, event.modifiers.shift);
                    // One that is selected waits, so several can be dragged.
                    if toggle || extend || !desk.selected.contains(&press) {
                        desk.select(&press, toggle, extend, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |desk, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if !desk.selected.contains(&menu) {
                        desk.select(&menu, false, false, cx);
                    }
                    desk.file_menu(event.position, window, cx);
                }),
            )
            .on_click(cx.listener(move |desk, event: &ClickEvent, _, cx| {
                let modifiers = event.modifiers();
                if event.click_count() == 2 {
                    desk.open_chosen(cx);
                } else if !modifiers.control && !modifiers.shift {
                    desk.select(&click, false, false, cx);
                }
            }));
        let file = self.draggable(file, entry, cx);
        match entry.is_folder() {
            true => self.takes(file, entry.path.clone(), cx).into_any_element(),
            false => file.into_any_element(),
        }
    }

    /// Lets a file be dragged, also to other programs.
    fn draggable(
        &self,
        file: Stateful<Div>,
        entry: &Entry,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (start, leave) = (cx.weak_entity(), cx.weak_entity());
        let dragged = Dragged {
            path: entry.path.clone(),
            name: entry.name.clone().into(),
        };
        file.on_drag(dragged, move |dragged, _, _, cx| {
            let count = start.update(cx, |desk, _| {
                desk.dragging = desk.chosen_paths();
                if !desk.dragging.contains(&dragged.path) {
                    desk.dragging = vec![dragged.path.clone()];
                }
                desk.dragging.len()
            });
            let label = match count.unwrap_or(1) {
                1 => dragged.name.clone(),
                count => locale::plural("desk.items", count).into(),
            };
            cx.new(|_| DragLabel(label))
        })
        .external_drag_payload(move |_: &Dragged, _, cx| {
            let desk = leave.upgrade()?;
            let desk = desk.read(cx);
            let files = desk.dragging.iter().map(|path| {
                let folder = desk.place(path);
                let folder = folder.is_some_and(|place| desk.entries[place].is_folder());
                (path.clone(), folder)
            });
            Some(ExternalDragPayload::Files(FileDragPaths::new(files)))
        })
    }

    /// Takes what is dropped on it to a folder.
    fn takes(
        &self,
        element: Stateful<Div>,
        folder: PathBuf,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let lit = cx.palette().accent.opacity(0.35);
        let (own, other, over) = (folder.clone(), folder.clone(), folder);
        element
            .drag_over::<Dragged>(move |style, dragged, _, _| match dragged.path == over {
                true => style,
                false => style.bg(lit),
            })
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(lit))
            .on_drop(cx.listener(move |desk, _: &Dragged, _, cx| {
                cx.stop_propagation();
                let paths = std::mem::take(&mut desk.dragging);
                desk.take(paths, own.clone(), None, cx);
            }))
            .on_drop(cx.listener(move |desk, paths: &ExternalPaths, _, cx| {
                cx.stop_propagation();
                desk.take(paths.paths().to_vec(), other.clone(), None, cx);
            }))
    }
}

fn sort(entries: &mut Vec<Arc<Entry>>, order: Order) {
    let key = match order {
        Order::Name => SortKey::Name,
        Order::Modified => SortKey::Modified,
        Order::Size => SortKey::Size,
        Order::Kind => SortKey::Kind,
    };
    // By its name it is already sorted, and this would turn it around.
    let sorting = match key {
        SortKey::Name => Sorting::default(),
        key => Sorting::default().toggled(key),
    };
    sort_entries(entries, sorting);
}

impl Render for Desk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A new one has to be listed before its name can be written.
        if let Some(Then::Rename(path)) = &self.then
            && self.place(path).is_some()
        {
            let path = path.clone();
            self.then = None;
            self.select(&path, false, false, cx);
            self.start_renaming(path, window, cx);
        }
        let palette = cx.palette();
        let shown = self.shown(cx);
        let files = shown.then(|| {
            let grid = self.grid(window, cx);
            let size = cx.global::<Settings>().desk.size;
            let entries = self.entries.clone().into_iter().enumerate();
            entries
                .map(|(place, entry)| self.file(place, &entry, &grid, size, cx))
                .collect::<Vec<_>>()
        });
        let band = self.band.as_ref().map(|band| {
            let area = Bounds::from_corners(band.start.min(&band.end), band.start.max(&band.end));
            div()
                .absolute()
                .left(area.left())
                .top(area.top())
                .w(area.size.width)
                .h(area.size.height)
                .border_1()
                .border_color(palette.accent)
                .bg(palette.accent.opacity(0.15))
        });
        let desk = div()
            .id("desk")
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family(telaio_ui::Fonts::default().ui_family)
            .child(wallpaper(&cx.global::<Settings>().background.desktop, cx));
        let Some(folder) = self.folder.clone() else {
            return desk;
        };
        desk.track_focus(&self.focus)
            .aria_label(t!("desk.name").into_owned())
            .on_key_down(cx.listener(|desk, event, window, cx| desk.key(event, window, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|desk, event, window, cx| desk.start_band(event, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|desk, event: &MouseDownEvent, window, cx| {
                    desk.select_none(cx);
                    desk.desk_menu(event.position, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(|desk, event, window, cx| desk.move_band(event, window, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|desk, _, _, cx| {
                    if desk.band.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .when(shown, |desk| {
                desk.on_drop(cx.listener({
                    let folder = folder.clone();
                    move |desk, paths: &ExternalPaths, _, cx| {
                        desk.take(paths.paths().to_vec(), folder.clone(), None, cx);
                    }
                }))
            })
            .children(files.into_iter().flatten())
            .children(band)
    }
}
