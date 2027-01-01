//! The Vesper shell. The entry point: the command line, the settings, the log, the language, the
//! theme and the bar of each screen.

mod bars;
mod captures;
mod clipboard;
mod desktop;
mod energy;
mod gate;
mod live;
mod looks;
mod night;
mod screens;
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
use vesper_cli::{IDENTITY, Mode};
use vesper_system::{bluetooth, notices, power, sound, wifi};

use state::date;
use state::gate::Kind;
use state::locale as language;
use state::looks::is;
use state::settings::{self, Settings};
use views::{Faces, Levels, Service, Shared, Start, Tasks, Toasts};

/// The icons are drawn at twice their size, for the screens with a scale.
const ICON_PIXELS: u32 = 2 * theme::metrics::APP_ICON as u32;

fn main() -> ExitCode {
    let mode = match vesper_cli::mode(std::env::args_os().skip(1)) {
        Ok(mode) => mode,
        Err(code) => return code,
    };
    let settings = settings::load();
    let level = std::env::var(logging::env_var(&IDENTITY)).ok();
    let level = logging::startup_level(settings.log_level, level.as_deref());
    logging::init(&IDENTITY, level.to_filter());
    log::info!("Vesper {}", vesper_cli::version_label());
    language::apply(language::resolve(settings.language));
    date::use_twelve_hours(settings.region.twelve_hours);
    match mode {
        Mode::Bar => {}
        Mode::Lock => return gate::run(Kind::Lock, settings),
        Mode::RestoreLooks => {
            vesper_system::looks::give_back();
            return ExitCode::SUCCESS;
        }
        Mode::Login => return gate::run(Kind::Login, settings),
    }

    let uses = state::uses::load();
    let failed = Rc::new(Cell::new(false));
    let failure = failed.clone();
    window::application().run(move |cx| {
        window::init(cx, &IDENTITY);
        // Without screens there are no bars for a while.
        cx.set_quit_mode(QuitMode::Explicit);
        theme::install(cx, &settings);
        cx.set_global(settings.clone());
        state::uses::install(uses, cx);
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

/// Reads what the bars show and opens them. It ends when a bar cannot open.
async fn open_bars(settings: Settings, cx: &mut AsyncApp) -> Result<()> {
    let renderer = cx.update(|cx| cx.svg_renderer());
    let ids = settings.pinned.clone();
    let language = language::resolve(settings.language).code();
    let (pixels, big) = (
        views::icon_pixels(&settings),
        views::big_icon_pixels(&settings),
    );
    let (icons, bar_icons, pinned) = cx
        .background_executor()
        .spawn(async move {
            let drawer = renderer.clone();
            let icons = Arc::new(ProgramIcons::load(renderer.clone(), ICON_PIXELS));
            let bar_icons = match big == ICON_PIXELS {
                true => icons.clone(),
                false => Arc::new(ProgramIcons::load(renderer, big)),
            };
            let pinned = views::find(&ids, language)
                .into_iter()
                .map(|one| views::in_bar(views::shortcut(one, &bar_icons, &drawer), pixels))
                .collect::<Vec<_>>();
            (icons, bar_icons, pinned)
        })
        .await;
    log::info!("{} applications", pinned.len());
    let start = settings.start.clone();
    let shared = Shared {
        faces: cx.new(|_| Faces::new(icons.clone(), language)),
        notices: cx.new(|cx| Service::new(notices::run, cx)),
        start: cx.new(|_| Start::new(start)),
        tasks: cx.new(|cx| Tasks::new(pinned, icons, bar_icons, language, cx)),
        power: cx.new(|cx| Service::new(power::run, cx)),
        sound: cx.new(|cx| Service::new(sound::run, cx)),
        wifi: cx.new(|cx| Service::new(wifi::run, cx)),
        bluetooth: cx.new(|cx| Service::new(bluetooth::run, cx)),
    };
    let (notices, faces) = (shared.notices.clone(), shared.faces.clone());
    let _toasts = cx.new(|cx| Toasts::new(notices, faces, cx));
    cx.update(|cx| cx.set_global(shared.clone()));
    cx.update(looks::keep);
    cx.update(|cx| desktop::keep(&shared, cx));
    // Plasma already shows its own.
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let _levels = (!is(&desktops, "KDE")).then(|| cx.new(|cx| Levels::new(&shared.sound, cx)));
    bars::keep(&shared, cx).await
}
