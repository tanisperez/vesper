//! The Vesper shell. The entry point: the command line, the settings, the log, the language, the
//! theme and the bar of each screen.

mod state;
mod theme;
mod views;

rust_i18n::i18n!("locales", fallback = "en");

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::*;
use telaio_app::program_icons::ProgramIcons;
use telaio_app::{logging, window};
use telaio_ui::ThemeChoice;
use vesper_cli::IDENTITY;
use vesper_system::{applications, bluetooth, power, sound, wifi};

use state::locale as language;
use state::settings::{self, Settings};
use state::taskbar::Shortcut;
use views::{Bar, Service, Shared, Start, Tasks};

/// The icons are drawn at twice their size, for the screens with a scale.
const ICON_PIXELS: u32 = 2 * theme::metrics::APP_ICON as u32;

fn main() -> ExitCode {
    if let Some(code) = vesper_cli::run_if_cli(std::env::args_os().skip(1)) {
        return code;
    }
    let settings = settings::load();
    let level = std::env::var(logging::env_var(&IDENTITY)).ok();
    let level = logging::startup_level(settings.log_level, level.as_deref());
    logging::init(&IDENTITY, level.to_filter());
    log::info!("Vesper {}", vesper_cli::version_label());
    language::apply(language::resolve(settings.language));

    let failed = Rc::new(Cell::new(false));
    let failure = failed.clone();
    window::application().run(move |cx| {
        window::init(cx, &IDENTITY);
        theme::install(cx, &settings);
        cx.spawn(async move |cx| {
            if let Err(error) = open_bars(settings, cx).await {
                log::error!("could not open the bar: {error}");
                eprintln!("error: could not open the bar: {error}");
                failure.set(true);
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    if failed.get() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Opens a bar on each screen.
async fn open_bars(settings: Settings, cx: &mut AsyncApp) -> Result<()> {
    let renderer = cx.update(|cx| cx.svg_renderer());
    let ids = settings.pinned.clone();
    let language = language::resolve(settings.language).code();
    let (icons, pinned) = cx
        .background_executor()
        .spawn(async move {
            let icons = Arc::new(ProgramIcons::load(renderer, ICON_PIXELS));
            let pinned = pinned(&ids, language, &icons);
            (icons, pinned)
        })
        .await;
    let screens: Vec<DisplayId> =
        cx.update(|cx| cx.displays().iter().map(|screen| screen.id()).collect());
    log::info!("{} screens, {} applications", screens.len(), pinned.len());
    let start = settings.start.clone();
    let shared = Shared {
        start: cx.new(|_| Start::new(start, language)),
        tasks: cx.new(|cx| Tasks::new(pinned, icons, language, cx)),
        power: cx.new(|cx| Service::new(power::run, cx)),
        sound: cx.new(|cx| Service::new(sound::run, cx)),
        wifi: cx.new(|cx| Service::new(wifi::run, cx)),
        bluetooth: cx.new(|cx| Service::new(bluetooth::run, cx)),
    };
    // Before the compositor names the screens, it chooses where the only bar goes.
    if screens.is_empty() {
        return open_bar(&settings, None, shared, cx).await;
    }
    for screen in screens {
        open_bar(&settings, Some(screen), shared.clone(), cx).await?;
    }
    Ok(())
}

async fn open_bar(
    settings: &Settings,
    screen: Option<DisplayId>,
    shared: Shared,
    cx: &mut AsyncApp,
) -> Result<()> {
    let apps = shared.tasks.read_with(cx, |tasks, _| tasks.bar.len());
    let options = views::window_options(settings, screen, apps);
    let settings = settings.clone();
    let opened = cx.open_window(options, move |window, cx| {
        settings.theme.apply(Some(window), cx);
        let follows = settings.theme == ThemeChoice::System;
        window::follow_system_appearance(window, move |_| follows);
        cx.new(|cx| Bar::new(&settings, shared, window, cx))
    });
    opened.await?;
    Ok(())
}

fn pinned(ids: &[String], language: &str, icons: &ProgramIcons) -> Vec<Shortcut> {
    applications::find(ids, language)
        .into_iter()
        .map(|application| views::shortcut(application, icons))
        .collect()
}
