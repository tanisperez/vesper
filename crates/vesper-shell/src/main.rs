//! The Vesper shell. The entry point: the command line, the settings, the log, the language, the
//! theme and the bar of each screen.

mod state;
mod theme;
mod views;

rust_i18n::i18n!("locales", fallback = "en");

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;

use gpui_kit::*;
use telaio_app::program_icons::{Program, ProgramIcons};
use telaio_app::{logging, window};
use telaio_ui::ThemeChoice;
use vesper_cli::IDENTITY;
use vesper_core::battery::Battery;
use vesper_system::{applications, power};

use state::locale as language;
use state::settings::{self, Settings};
use views::{Bar, Shortcut};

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
    let (shortcuts, battery) = cx
        .background_executor()
        .spawn(async move { (shortcuts(&ids, language, renderer), power::battery()) })
        .await;
    let screens: Vec<DisplayId> =
        cx.update(|cx| cx.displays().iter().map(|screen| screen.id()).collect());
    log::info!(
        "{} screens, {} applications",
        screens.len(),
        shortcuts.len()
    );
    // Before the compositor names the screens, it chooses where the only bar goes.
    if screens.is_empty() {
        return open_bar(&settings, None, shortcuts, battery, cx).await;
    }
    for screen in screens {
        open_bar(&settings, Some(screen), shortcuts.clone(), battery, cx).await?;
    }
    Ok(())
}

async fn open_bar(
    settings: &Settings,
    screen: Option<DisplayId>,
    shortcuts: Vec<Shortcut>,
    battery: Option<Battery>,
    cx: &mut AsyncApp,
) -> Result<()> {
    let options = views::window_options(settings, screen, shortcuts.len(), battery.is_some());
    let settings = settings.clone();
    let opened = cx.open_window(options, move |window, cx| {
        settings.theme.apply(Some(window), cx);
        let follows = settings.theme == ThemeChoice::System;
        window::follow_system_appearance(window, move |_| follows);
        cx.new(|cx| Bar::new(&settings, shortcuts, battery, cx))
    });
    opened.await?;
    Ok(())
}

fn shortcuts(ids: &[String], language: &str, renderer: SvgRenderer) -> Vec<Shortcut> {
    let icons = ProgramIcons::load(renderer, ICON_PIXELS);
    applications::find(ids, language)
        .into_iter()
        .map(|application| {
            let program = Program {
                name: application.program().to_string(),
                path: application.command.first().map(|path| path.as_str().into()),
                command: None,
            };
            Shortcut {
                icon: icons.find(&program),
                application,
            }
        })
        .collect()
}
