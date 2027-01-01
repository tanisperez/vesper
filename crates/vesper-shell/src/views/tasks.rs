//! The applications and their windows, shared by the bars of all the screens.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use image::{Frame, RgbaImage, imageops};
use telaio_app::program_icons::{Program, ProgramIcons};
use vesper_core::motion::Motion;
use vesper_core::windows::{Click, Desktop, Session};
use vesper_system::applications::{self, Application};
use vesper_windows::Windows;

use super::settings;
use crate::live;
use crate::state::locale;
use crate::state::settings::Settings;
use crate::state::taskbar::{self, Shortcut, Taskbar};
use crate::state::uses;
use crate::theme::metrics;

/// The application of the monitor of resources.
pub const MONITOR: &str = "codes.tanis.latexo";
/// The file explorer.
pub const FILES: &str = "codes.tanis.horreo";

/// How long a size of the icons stays before they are drawn for it.
const SETTLE: Duration = Duration::from_millis(300);

/// The pixels of each side of the icons of the bar: twice their size, for the screens with a scale. Other
/// parts show them too, and never smaller.
pub fn icon_pixels(settings: &Settings) -> u32 {
    2 * u32::from(settings.bar_sizes.icon()).max(metrics::APP_ICON as u32)
}

/// The ones of the icons that grow under the pointer, when they need more.
pub fn big_icon_pixels(settings: &Settings) -> u32 {
    let usual = icon_pixels(settings);
    match settings.motions.time(Motion::Icons) {
        Some(_) => usual.max(2 * u32::from(settings.magnify.size())),
        None => usual,
    }
}

/// The place of the desktop in use, for who does not see the rest.
#[derive(PartialEq)]
pub struct InUse(pub Option<usize>);

impl Global for InUse {}

pub struct Tasks {
    pub bar: Taskbar,
    /// The virtual desktops, in their order.
    pub desktops: Vec<Desktop>,
    pub icons: Arc<ProgramIcons>,
    /// The ones of the bar, which has its own size for them. They have the pixels of the ones that grow.
    bar_icons: Arc<ProgramIcons>,
    /// The pixels of the ones that do not.
    pixels: u32,
    _drawing: Option<Task<()>>,
    /// The ones that have keys of their own and are installed, as the monitor of resources.
    known: Vec<Application>,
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
        bar_icons: Arc<ProgramIcons>,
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
        let sizes = |cx: &App| {
            let settings = cx.global::<Settings>();
            (icon_pixels(settings), big_icon_pixels(settings))
        };
        let mut drawn = sizes(cx);
        cx.observe_global::<Settings>(move |tasks, cx| {
            let now = sizes(cx);
            if std::mem::replace(&mut drawn, now) != now {
                tasks.draw(now, cx);
            }
        })
        .detach();
        let mut tasks = Self {
            bar: Taskbar::new(pinned),
            desktops: Vec::new(),
            icons,
            bar_icons,
            pixels: icon_pixels(cx.global::<Settings>()),
            _drawing: None,
            known: Vec::new(),
            language,
            windows,
            _changes: changes,
        };
        tasks.look_for_known(cx);
        tasks
    }

    /// Looks for the names again when the language is another.
    fn translate(&mut self, cx: &mut Context<Self>) {
        let language = locale::resolve(cx.global::<Settings>().language).code();
        if std::mem::replace(&mut self.language, language) == language {
            return;
        }
        self.bar.rename(vec![settings::application()]);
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

    /// Draws the icons of the bar again, once the user leaves them at a size.
    fn draw(&mut self, (pixels, big): (u32, u32), cx: &mut Context<Self>) {
        let renderer = cx.svg_renderer();
        self._drawing = Some(cx.spawn(async move |tasks, cx| {
            cx.background_executor().timer(SETTLE).await;
            let Ok(applications) = tasks.read_with(cx, |tasks, _| tasks.bar.applications()) else {
                return;
            };
            let drawn = cx.background_executor().spawn(async move {
                let icons = Arc::new(ProgramIcons::load(renderer.clone(), big));
                let applications = applications.into_iter();
                let drawn = applications
                    .map(|application| in_bar(shortcut(application, &icons, &renderer), pixels));
                (drawn.collect(), icons.clone())
            });
            let (drawn, icons): (Vec<Shortcut>, _) = drawn.await;
            let _ = tasks.update(cx, |tasks, cx| {
                tasks.bar.draw(drawn);
                tasks.bar_icons = icons;
                tasks.pixels = pixels;
                cx.notify();
            });
        }));
    }

    fn update(&mut self, session: Session, cx: &mut Context<Self>) {
        log::debug!(
            "{} windows, {} desktops",
            session.windows.len(),
            session.desktops.len()
        );
        self.desktops = session.desktops;
        let now = InUse(self.desktops.iter().position(|desktop| desktop.active));
        if cx.try_global() != Some(&now) {
            cx.set_global(now);
        }
        for app_id in self.bar.update(session.windows) {
            let (icons, language) = (self.bar_icons.clone(), self.language);
            let (pixels, renderer) = (self.pixels, cx.svg_renderer());
            let found = cx.background_executor().spawn(async move {
                let application = match app_id == settings::APP_ID {
                    true => settings::application(),
                    false => applications::of_window(&app_id, language),
                };
                (
                    app_id,
                    in_bar(shortcut(application, &icons, &renderer), pixels),
                )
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

    /// They may be installed or removed while the bar is open.
    pub fn look_for_known(&mut self, cx: &mut Context<Self>) {
        let language = self.language;
        let found = cx.background_executor().spawn(async move {
            applications::find(&[MONITOR, FILES].map(String::from), language)
        });
        cx.spawn(async move |tasks, cx| {
            let found = found.await;
            let _ = tasks.update(cx, |tasks, _| tasks.known = found);
        })
        .detach();
    }

    /// One of the applications with keys of their own, when it is installed.
    pub fn known(&self, id: &str) -> Option<&Application> {
        self.known.iter().find(|known| known.id == id)
    }

    pub fn knows(&self, id: &str) -> bool {
        self.known(id).is_some()
    }

    pub fn has_monitor(&self) -> bool {
        self.knows(MONITOR)
    }

    /// Opens one of the known applications, or brings it to the front.
    pub fn open(&self, id: &str, cx: &App) {
        let place = self.bar.ids().iter().position(|other| other == id);
        let known = self.known(id);
        let windows = place.map(|place| self.bar.windows_at(place));
        let windows = windows.unwrap_or_default();
        match (place, known) {
            _ if windows.iter().any(|(_, active)| *active) => {}
            (Some(place), _) => self.click(place, cx),
            (None, Some(known)) => start(known.clone(), cx),
            (None, None) => log::info!("{id} is not installed"),
        }
    }

    /// Brings the windows of an application to the front, or starts it when it has none.
    pub fn show_or_start(&self, application: &Application, cx: &App) {
        let id = &application.id;
        let place = self.bar.ids().iter().position(|known| known == id);
        let windows = place.map(|place| (place, self.bar.windows_at(place)));
        match windows {
            Some((_, windows)) if windows.iter().any(|(_, active)| *active) => uses::add(id, cx),
            Some((place, windows)) if !windows.is_empty() => {
                uses::add(id, cx);
                self.click(place, cx);
            }
            _ => start(application.clone(), cx),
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

    /// Asks all the windows of the application in that place to close.
    pub fn close_all(&self, index: usize) {
        for (window, _) in self.bar.windows_at(index) {
            self.close(window);
        }
    }

    /// Changes the applications of the bar, and remembers it.
    pub fn arrange(
        &mut self,
        change: impl FnOnce(&mut Taskbar),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.bar.pinned();
        change(&mut self.bar);
        let now = self.bar.pinned();
        if before != now {
            live::change(window, cx, |settings| {
                settings.pinned = taskbar::saved(&settings.pinned, &before, &now);
            });
        }
        cx.notify();
    }

    /// Keeps an application of the menus in the bar.
    pub fn pin(&mut self, application: Application, window: &Window, cx: &mut Context<Self>) {
        let (icons, pixels) = (self.bar_icons.clone(), self.pixels);
        let renderer = cx.svg_renderer();
        let found = cx
            .background_executor()
            .spawn(async move { in_bar(shortcut(application, &icons, &renderer), pixels) });
        cx.spawn_in(window, async move |tasks, cx| {
            let shortcut = found.await;
            let _ = tasks.update_in(cx, |tasks, window, cx| {
                tasks.arrange(|bar| bar.pin(shortcut), window, cx);
            });
        })
        .detach();
    }

    /// Starts the application in that place, even if it has windows.
    pub fn start_another(&self, index: usize, cx: &App) {
        if let Some((application, _)) = self.bar.click(index) {
            start(application.clone(), cx);
        }
    }
}

/// The applications with these ids that are installed, and the settings of the shell, in the same order.
pub fn find(ids: &[String], language: &str) -> Vec<Application> {
    let mut found = applications::find(ids, language);
    if let Some(place) = ids.iter().position(|id| id == settings::APP_ID) {
        let before = |known: &Application| ids[..place].contains(&known.id);
        let place = found.iter().take_while(|known| before(known)).count();
        found.insert(place, settings::application());
    }
    found
}

/// An application with its icon. It reads files.
pub fn shortcut(
    application: Application,
    icons: &ProgramIcons,
    renderer: &SvgRenderer,
) -> Shortcut {
    if application.id == settings::APP_ID {
        return Shortcut {
            application,
            icon: settings::icon(icons.pixels(), renderer),
            big: None,
        };
    }
    let program = Program {
        name: application.program().to_string(),
        path: application.command.first().map(|path| path.as_str().into()),
        command: None,
    };
    Shortcut {
        icon: icons.find(&program),
        big: None,
        application,
    }
}

/// An application whose icon has the pixels that it needs to grow. The usual one has `pixels`, because one that is
/// drawn much smaller than it is loses its lines.
pub fn in_bar(shortcut: Shortcut, pixels: u32) -> Shortcut {
    let reduced = shortcut.icon.as_deref().and_then(|icon| {
        let big = icon.size(0).width.0 > pixels as i32;
        big.then(|| reduced(icon, pixels)).flatten()
    });
    match reduced {
        Some(icon) => Shortcut {
            application: shortcut.application,
            icon: Some(Arc::new(icon)),
            big: shortcut.icon,
        },
        None => shortcut,
    }
}

fn reduced(icon: &RenderImage, pixels: u32) -> Option<RenderImage> {
    let size = icon.size(0);
    let (width, height) = (size.width.0 as u32, size.height.0 as u32);
    let mut picture = RgbaImage::from_raw(width, height, icon.as_bytes(0)?.to_vec())?;
    // The color of what is not seen does not go into what is beside it.
    for pixel in picture.pixels_mut() {
        let [color @ .., alpha] = &mut pixel.0;
        for part in color {
            *part = (u16::from(*part) * u16::from(*alpha) / 255) as u8;
        }
    }
    let high = (pixels * height / width).max(1);
    let mut picture = imageops::thumbnail(&picture, pixels, high);
    for pixel in picture.pixels_mut() {
        let [color @ .., alpha] = &mut pixel.0;
        for part in color {
            let whole = u16::from(*part) * 255 / u16::from(*alpha).max(1);
            *part = whole.min(255) as u8;
        }
    }
    Some(RenderImage::new(vec![Frame::new(picture)]))
}

/// Starts an application without stopping the bar.
pub fn start(application: Application, cx: &App) {
    log::info!("start {}", application.id);
    uses::add(&application.id, cx);
    if application.id == settings::APP_ID {
        // Later, after the menu that asked for them, which would take the keyboard from their window.
        cx.spawn(async move |cx| cx.update(settings::open)).detach();
        return;
    }
    cx.background_executor()
        .spawn(async move {
            if let Err(error) = application.launch() {
                log::warn!("could not start {}: {error}", application.id);
            }
        })
        .detach();
}
