//! What is done with the files of the desktop, and the menus that ask for it. All of it goes in the background, and
//! what goes wrong is told in a notice.

use std::path::{Path, PathBuf};
use std::{fs, io};

use gpui_kit::*;
use horreo_core::name;
use horreo_desktop::fardo::{self, Task as Packing};
use horreo_desktop::{clipboard, open as opener, terminals};
use horreo_fs::transfer::drop_action;
use horreo_fs::{Action, Choice, Control, Request, edit, transfer, trash_bin};
use rust_i18n::t;
use vesper_core::desk::{IconSize, Order};
use vesper_system::captures;

use super::menu::{self, Row, item, more};
use super::{Desk, Then, properties};
use crate::live;
use crate::state::settings::Settings;
use crate::views::settings;
use crate::views::tasks::{FILES, start};

/// The place of `Open with` in the menu of a file, which is filled later.
const OPEN_WITH: usize = 1;
/// The templates that the menu shows.
const TEMPLATES: usize = 20;

/// The files of the folder of the templates.
fn templates() -> Vec<PathBuf> {
    let folder = dirs::template_dir().filter(|folder| Some(folder) != dirs::home_dir().as_ref());
    let entries = folder.and_then(|folder| horreo_fs::read_folder(&folder).ok());
    let entries = entries.unwrap_or_default().into_iter();
    let files = entries.filter(|entry| !entry.is_folder() && !entry.hidden);
    let mut files: Vec<PathBuf> = files.map(|entry| entry.path.clone()).collect();
    files.sort();
    files.truncate(TEMPLATES);
    files
}

/// A name that nothing in the folder has.
fn free(folder: &Path, name: &str, is_folder: bool) -> String {
    name::free(name, is_folder, |name| {
        folder.join(name).symlink_metadata().is_ok()
    })
}

/// Tells in a notice what did not work.
fn told(title: String, problem: Option<String>, cx: &mut AsyncApp) {
    if let Some(problem) = problem {
        log::warn!("{title}: {problem}");
        cx.spawn(async move |_| captures::say(&title, &problem).await)
            .detach();
    }
}

impl Desk {
    /// Does it in the background. `after` gets what it gives.
    fn work<T: Send + 'static>(
        &self,
        failed: String,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
        after: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let work = cx.background_spawn(async move { work() });
        cx.spawn(async move |desk, cx| match work.await {
            Ok(done) => {
                let _ = desk.update(cx, |desk, cx| after(desk, done, cx));
            }
            Err(problem) => told(failed, Some(problem), cx),
        })
        .detach();
    }

    /// The same for what only starts a program.
    fn launch(
        &self,
        work: impl FnOnce() -> io::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let failed = t!("desk.not_opened").into_owned();
        let work = move || work().map_err(|error| error.to_string());
        self.work(failed, work, |_, (), _| {}, cx);
    }

    pub(super) fn open_chosen(&mut self, cx: &mut Context<Self>) {
        let (folders, files): (Vec<_>, Vec<_>) = self
            .chosen()
            .into_iter()
            .partition(|entry| entry.is_folder());
        let paths = |entries: Vec<std::sync::Arc<horreo_core::Entry>>| {
            let paths = entries.into_iter().map(|entry| entry.path.clone());
            paths.collect::<Vec<_>>()
        };
        let (folders, files) = (paths(folders), paths(files));
        if !folders.is_empty() {
            self.open_in_files(folders, cx);
        }
        if !files.is_empty() {
            self.launch(
                move || match files.as_slice() {
                    [file] => opener::default(file),
                    files => opener::several(files),
                },
                cx,
            );
        }
    }

    /// Opens folders in Hórreo, and a file in its folder. Without Hórreo, in the program of the system.
    fn open_in_files(&self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let files = self.shared.tasks.read(cx).known(FILES).cloned();
        if let Some(mut files) = files {
            let paths = paths.iter().map(|path| path.to_string_lossy().into_owned());
            files.command.extend(paths);
            return start(files, cx);
        }
        for path in paths {
            let folder = match path.is_dir() {
                true => path,
                false => path.parent().map(Path::to_path_buf).unwrap_or(path),
            };
            self.launch(move || opener::default(&folder), cx);
        }
    }

    pub(super) fn show_properties(&self, cx: &mut Context<Self>) {
        let chosen = self.chosen();
        if !chosen.is_empty() {
            properties::open(chosen, self.folder_colors(cx), cx);
        }
    }

    pub(super) fn rename_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let [path] = self.chosen_paths().as_slice() {
            self.start_renaming(path.clone(), window, cx);
        }
    }

    pub(super) fn rename(&mut self, path: PathBuf, name: String, cx: &mut Context<Self>) {
        let same = path.file_name().is_some_and(|old| old == name.as_str());
        if same || name.is_empty() {
            return;
        }
        let failed = t!("desk.not_renamed").into_owned();
        let work = move || edit::rename(&path, &name).map_err(|error| error.to_string());
        let after = |desk: &mut Self, new, cx: &mut Context<Self>| {
            desk.then = Some(Then::Select(vec![new]));
            desk.read(cx);
        };
        self.work(failed, work, after, cx);
    }

    pub(super) fn trash(&mut self, cx: &mut Context<Self>) {
        let paths = self.chosen_paths();
        if paths.is_empty() {
            return;
        }
        let failed = t!("desk.not_trashed").into_owned();
        let work = move || match trash_bin::send(&paths).into_iter().next() {
            Some((path, error)) => Err(format!("{}: {error}", path.display())),
            None => Ok(()),
        };
        self.work(failed, work, |desk, (), cx| desk.read(cx), cx);
    }

    pub(super) fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        let paths = self.chosen_paths();
        if paths.is_empty() {
            return;
        }
        self.cut = if cut { paths.clone() } else { Vec::new() };
        cx.background_spawn(async move { clipboard::write(&paths) })
            .detach();
        cx.notify();
    }

    pub(super) fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let read = cx.background_spawn(async { clipboard::read() });
        cx.spawn(async move |desk, cx| {
            let paths = read.await;
            let _ = desk.update(cx, |desk, cx| {
                // Another program may have copied something since then.
                let cut = std::mem::take(&mut desk.cut);
                let action = match !cut.is_empty() && cut == paths {
                    true => Action::Move,
                    false => Action::Copy,
                };
                desk.take(paths, folder, Some(action), cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Takes files to a folder. Without an action they move inside of a disk, and are copied from another. What has a
    /// name that is taken gets another one, so nothing is lost.
    pub(super) fn take(
        &mut self,
        mut paths: Vec<PathBuf>,
        folder: PathBuf,
        action: Option<Action>,
        cx: &mut Context<Self>,
    ) {
        let moves = action != Some(Action::Copy);
        // A folder does not go into itself, nor a file to where it already is.
        paths.retain(|path| {
            !folder.starts_with(path) && !(moves && path.parent() == Some(folder.as_path()))
        });
        let Some(first) = paths.first().cloned() else {
            return;
        };
        let here = self.folder.as_ref() == Some(&folder);
        let work = move || {
            let action = action.unwrap_or_else(|| drop_action(&first, &folder));
            let request = Request {
                action,
                sources: paths,
                destination: folder,
            };
            let both = &mut |_: &horreo_fs::Conflict| Some(Choice::KeepBoth);
            Ok(transfer(&request, &Control::default(), both))
        };
        let after = move |desk: &mut Self, report: horreo_fs::Report, cx: &mut Context<Self>| {
            if here {
                let placed = report.placed.into_iter().map(|(_, new)| new);
                desk.then = Some(Then::Select(placed.collect()));
            }
            if let Some(failure) = report.failures.into_iter().next() {
                let problem = format!("{}: {}", failure.path.display(), failure.message);
                let title = t!("desk.not_taken").into_owned();
                cx.spawn(async move |_, cx| told(title, Some(problem), cx))
                    .detach();
            }
            desk.read(cx);
        };
        self.work(t!("desk.not_taken").into_owned(), work, after, cx);
    }

    /// Makes something in the folder of the desktop, and then its name can be written.
    fn make(
        &mut self,
        make: impl FnOnce(&Path) -> Result<PathBuf, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let work = move || {
            fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
            make(&folder)
        };
        let after = |desk: &mut Self, new, cx: &mut Context<Self>| {
            desk.then = Some(Then::Rename(new));
            desk.read(cx);
        };
        self.work(t!("desk.not_made").into_owned(), work, after, cx);
    }

    pub(super) fn new_folder(&mut self, cx: &mut Context<Self>) {
        let name = t!("desk.new_folder_name").into_owned();
        let make = move |folder: &Path| {
            let name = free(folder, &name, true);
            edit::create_folder(folder, &name).map_err(|error| error.to_string())
        };
        self.make(make, cx);
    }

    /// An empty one, or a copy of a template.
    fn new_document(&mut self, template: Option<PathBuf>, cx: &mut Context<Self>) {
        let empty = t!("desk.new_document_name").into_owned();
        let make = move |folder: &Path| {
            let Some(template) = template else {
                let name = free(folder, &empty, false);
                return edit::create_file(folder, &name).map_err(|error| error.to_string());
            };
            let name = template.file_name().unwrap_or_default().to_string_lossy();
            let new = folder.join(free(folder, &name, false));
            let copied = fs::copy(&template, &new).map_err(|error| error.to_string());
            copied.map(|_| new)
        };
        self.make(make, cx);
    }

    pub(super) fn file_menu(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let (chosen, paths) = (self.chosen(), self.chosen_paths());
        let single = chosen.len() == 1;
        let act = |act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let desk = cx.weak_entity();
            move |window: &mut Window, cx: &mut App| {
                let _ = desk.update(cx, |desk, cx| act(desk, window, cx));
            }
        };
        let archives = |entry: &std::sync::Arc<horreo_core::Entry>| {
            !entry.is_folder() && fardo::is_archive(&entry.name)
        };
        let mut rows: Vec<Row> = vec![
            item(t!("desk.open"), act(|desk, _, cx| desk.open_chosen(cx)))
                .hint(t!("start.enter"))
                .into(),
            more(t!("desk.open_with"), Vec::new()).disabled(true).into(),
            Row::Line,
            item(t!("desk.copy"), act(|desk, _, cx| desk.copy(false, cx)))
                .hint("Ctrl+C")
                .into(),
            item(t!("desk.cut"), act(|desk, _, cx| desk.copy(true, cx)))
                .hint("Ctrl+X")
                .into(),
            item(
                t!("desk.rename"),
                act(|desk, window, cx| desk.rename_chosen(window, cx)),
            )
            .hint("F2")
            .disabled(!single)
            .into(),
        ];
        if let Some(program) = fardo::find() {
            let pack = |name, task: fn() -> Packing| {
                let (desk, program, paths) = (cx.weak_entity(), program.clone(), paths.clone());
                item(name, move |_, cx| {
                    let (program, paths) = (program.clone(), paths.clone());
                    let _ = desk.update(cx, |desk, cx| {
                        desk.launch(move || fardo::run(&program, &task(), &paths), cx);
                    });
                })
            };
            if chosen.iter().all(archives) {
                rows.push(pack(t!("desk.extract"), || Packing::ExtractHere).into());
            }
            rows.push(pack(t!("desk.compress"), || Packing::Compress).into());
        }
        let trash = act(|desk, _, cx| desk.trash(cx));
        let show = act(|desk, _, cx| {
            let paths = desk.chosen_paths();
            desk.open_in_files(paths.into_iter().take(1).collect(), cx);
        });
        let properties = act(|desk, _, cx| desk.show_properties(cx));
        rows.extend([
            Row::Line,
            item(t!("desk.trash"), trash)
                .hint(t!("keys.delete"))
                .danger()
                .into(),
            Row::Line,
        ]);
        // Hórreo opens a folder, and shows a file in its own.
        let folder = single && chosen[0].is_folder();
        if single && !folder {
            rows.push(item(t!("desk.show"), show).into());
        }
        rows.push(
            item(t!("desk.properties"), properties)
                .hint(format!("Alt+{}", t!("start.enter")))
                .into(),
        );
        let opening = menu::open(rows, at, window.window_handle(), cx);
        // The system takes a moment to say which programs open them.
        let languages = vec![rust_i18n::locale().to_string()];
        let files = paths.clone();
        let find = cx.background_spawn(async move { opener::for_files(&files, &languages) });
        let desk = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let Ok(menu) = opening.await else {
                return;
            };
            let rows = find.await.into_iter().map(|application| {
                let (desk, paths) = (desk.clone(), paths.clone());
                let name = application.name.clone();
                let open = move |_: &mut Window, cx: &mut App| {
                    let (application, paths) = (application.clone(), paths.clone());
                    let _ = desk.update(cx, |desk, cx| {
                        desk.launch(move || opener::with(&application, &paths), cx);
                    });
                };
                item(name, open).into()
            });
            let rows = rows.collect();
            // It may be closed by now.
            let _ = menu.update(cx, |menu, _, cx| menu.fill(OPEN_WITH, rows, cx));
        })
        .detach();
    }

    pub(super) fn desk_menu(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let now = cx.global::<Settings>().desk;
        let act = |act: fn(&mut Self, &mut Context<Self>)| {
            let desk = cx.weak_entity();
            move |_: &mut Window, cx: &mut App| {
                let _ = desk.update(cx, act);
            }
        };
        let order = Order::ALL.map(|order| {
            let name = match order {
                Order::Name => t!("desk.by_name"),
                Order::Modified => t!("desk.by_date"),
                Order::Size => t!("desk.by_size"),
                Order::Kind => t!("desk.by_kind"),
            };
            item(name, move |window, cx| {
                live::change(window, cx, |settings| settings.desk.order = order);
            })
            .checked(now.order == order)
            .into()
        });
        let sizes = IconSize::ALL.map(|size| {
            let name = match size {
                IconSize::Small => t!("desk.small"),
                IconSize::Medium => t!("desk.medium"),
                IconSize::Large => t!("desk.large"),
            };
            item(name, move |window, cx| {
                live::change(window, cx, |settings| settings.desk.size = size);
            })
            .checked(now.size == size)
            .into()
        });
        let empty = act(|desk, cx| desk.new_document(None, cx));
        let mut documents = vec![Row::from(item(t!("desk.empty_document"), empty))];
        let templates = templates();
        if !templates.is_empty() {
            documents.push(Row::Line);
        }
        documents.extend(templates.into_iter().map(|template| {
            let desk = cx.weak_entity();
            let name = template.file_name().unwrap_or_default();
            let name = name.to_string_lossy().into_owned();
            item(name, move |_, cx| {
                let template = Some(template.clone());
                let _ = desk.update(cx, |desk, cx| desk.new_document(template, cx));
            })
            .into()
        }));
        let show = move |window: &mut Window, cx: &mut App| {
            live::change(window, cx, |settings| settings.desk.shown = !now.shown);
        };
        let here = act(|desk, cx| {
            let folder = desk.folder.clone();
            desk.open_in_files(folder.into_iter().collect(), cx);
        });
        let terminal = act(|desk, cx| {
            if let Some(folder) = desk.folder.clone() {
                let chosen = cx.global::<Settings>().programs.terminal.clone();
                desk.launch(move || terminals::open(&folder, &chosen), cx);
            }
        });
        let rows = vec![
            item(t!("desk.new_folder"), act(|desk, cx| desk.new_folder(cx)))
                .hint(format!("Ctrl+{}+N", t!("keys.shift")))
                .disabled(!now.shown)
                .into(),
            more(t!("desk.new_document"), documents)
                .disabled(!now.shown)
                .into(),
            item(t!("desk.paste"), act(|desk, cx| desk.paste(cx)))
                .hint("Ctrl+V")
                .disabled(!now.shown)
                .into(),
            Row::Line,
            more(t!("desk.sort_by"), order.into())
                .disabled(!now.shown)
                .into(),
            more(t!("desk.icon_size"), sizes.into())
                .disabled(!now.shown)
                .into(),
            item(t!("desk.show_files"), show).checked(now.shown).into(),
            Row::Line,
            item(t!("desk.open_in_files"), here).into(),
            item(t!("desk.terminal"), terminal).into(),
            Row::Line,
            item(t!("background.change"), |_, cx| {
                cx.defer(settings::open_background);
            })
            .into(),
            item(t!("desk.settings"), |_, cx| {
                cx.defer(settings::open);
            })
            .into(),
        ];
        menu::open(rows, at, window.window_handle(), cx).detach();
    }
}
