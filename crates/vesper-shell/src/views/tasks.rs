//! The applications and their windows, shared by the bars of all the screens.

use std::sync::Arc;

use gpui_kit::*;
use rust_i18n::t;
use telaio_app::program_icons::{Program, ProgramIcons};
use vesper_core::windows::{Click, Desktop, Session};
use vesper_system::applications::{self, Application};
use vesper_windows::Windows;

use super::settings;
use crate::state::locale;
use crate::state::settings::Settings;
use crate::state::taskbar::{Shortcut, Taskbar};
use crate::theme::metrics;

pub struct Tasks {
    pub bar: Taskbar,
    /// The virtual desktops, in their order.
    pub desktops: Vec<Desktop>,
    pub icons: Arc<ProgramIcons>,
    /// The code of the language of the names.
    language: &'static str,
    /// `None` when the compositor does not tell the windows: the bar then only starts applications.
    windows: Option<Windows>,
    _changes: Option<Task<()>>,
}

impl Tasks {
    pub fn new(
        pinned: Vec<Shortcut>,
        icons: Arc<ProgramIcons>,
        language: &'static str,
        cx: &mut Context<Self>,
    ) -> Self {
        let (sender, changes) = async_channel::unbounded();
        let watched = vesper_windows::watch(move |session| sender.send_blocking(session).is_ok());
        let windows = match watched {
            Ok(windows) => Some(windows),
            Err(error) => {
                log::warn!("the bar does not show the windows: {error}");
                None
            }
        };
        let changes = windows.is_some().then(|| {
            cx.spawn(async move |tasks, cx| {
                while let Ok(mut session) = changes.recv().await {
                    // Only the last of several changes matters.
                    while let Ok(newer) = changes.try_recv() {
                        session = newer;
                    }
                    if tasks
                        .update(cx, |tasks, cx| tasks.update(session, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
        });
        cx.observe_global::<Settings>(Self::translate).detach();
        Self {
            bar: Taskbar::new(pinned),
            desktops: Vec::new(),
            icons,
            language,
            windows,
            _changes: changes,
        }
    }

    /// Looks for the names again when the language is another.
    fn translate(&mut self, cx: &mut Context<Self>) {
        let language = locale::resolve(cx.global::<Settings>().language).code();
        if std::mem::replace(&mut self.language, language) == language {
            return;
        }
        self.bar.rename(vec![own(settings::APP_ID)]);
        let ids = self.bar.ids();
        let found = cx
            .background_executor()
            .spawn(async move { applications::find(&ids, language) });
        cx.spawn(async move |tasks, cx| {
            let applications = found.await;
            let _ = tasks.update(cx, |tasks, cx| {
                tasks.bar.rename(applications);
                cx.notify();
            });
        })
        .detach();
    }

    fn update(&mut self, session: Session, cx: &mut Context<Self>) {
        log::debug!(
            "{} windows, {} desktops",
            session.windows.len(),
            session.desktops.len()
        );
        self.desktops = session.desktops;
        for app_id in self.bar.update(session.windows) {
            if app_id == settings::APP_ID {
                let shortcut = Shortcut {
                    application: own(&app_id),
                    icon: settings::icon(2.0 * metrics::APP_ICON, cx),
                };
                self.bar.found(&app_id, shortcut);
                continue;
            }
            let (icons, language) = (self.icons.clone(), self.language);
            let found = cx.background_executor().spawn(async move {
                let application = applications::of_window(&app_id, language);
                (app_id, shortcut(application, &icons))
            });
            cx.spawn(async move |tasks, cx| {
                let (app_id, shortcut) = found.await;
                let _ = tasks.update(cx, |tasks, cx| {
                    tasks.bar.found(&app_id, shortcut);
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// Brings one of the windows to the front.
    pub fn activate(&self, window: u64) {
        if let Some(windows) = &self.windows {
            windows.activate(window);
        }
    }

    pub fn close(&self, window: u64) {
        if let Some(windows) = &self.windows {
            windows.close(window);
        }
    }

    pub fn uuid(&self, window: u64) -> Option<String> {
        self.windows.as_ref()?.uuid(window)
    }

    pub fn title(&self, window: u64) -> String {
        let windows = self.windows.as_ref();
        windows
            .map(|windows| windows.title(window))
            .unwrap_or_default()
    }

    /// Changes to a desktop.
    pub fn show(&self, desktop: u64) {
        if let Some(windows) = &self.windows {
            windows.show(desktop);
        }
    }

    /// A click on the application in that place.
    pub fn click(&self, index: usize, cx: &App) {
        let Some((application, click)) = self.bar.click(index) else {
            return;
        };
        match (click, &self.windows) {
            (Click::Activate(id), Some(windows)) => windows.activate(id),
            (Click::Minimize(id), Some(windows)) => windows.minimize(id),
            _ => start(application.clone(), cx),
        }
    }

    /// Starts the application in that place, even if it has windows.
    pub fn start_another(&self, index: usize, cx: &App) {
        if let Some((application, _)) = self.bar.click(index) {
            start(application.clone(), cx);
        }
    }
}

/// The settings, which are a window of the shell and not an application of the menus.
fn own(app_id: &str) -> Application {
    Application {
        name: t!("settings.title").into_owned(),
        ..Application::unknown(app_id)
    }
}

/// An application with its icon. It reads files.
pub fn shortcut(application: Application, icons: &ProgramIcons) -> Shortcut {
    let program = Program {
        name: application.program().to_string(),
        path: application.command.first().map(|path| path.as_str().into()),
        command: None,
    };
    Shortcut {
        icon: icons.find(&program),
        application,
    }
}

/// Starts an application without stopping the bar.
pub fn start(application: Application, cx: &App) {
    log::info!("start {}", application.id);
    cx.background_executor()
        .spawn(async move {
            if let Err(error) = application.launch() {
                log::warn!("could not start {}: {error}", application.id);
            }
        })
        .detach();
}
