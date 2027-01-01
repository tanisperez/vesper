//! The lock and the login, which are programs of their own: the compositor starts them and shows nothing else
//! while they are open. They end with [`UNLOCKED`] when somebody may enter.

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::layer_shell::{KeyboardInteractivity, Layer};
use gpui_kit::*;
use telaio_app::program_icons::ProgramIcons;
use telaio_app::window;
use telaio_ui::ThemeChoice;
use vesper_cli::IDENTITY;
use vesper_core::entry::User;
use vesper_core::link::{Event, UNLOCKED};
use vesper_system::desktop::{self, Events};
use vesper_system::{account, login, password, power, session, wifi};

use crate::state::gate::{Gate, Kind};
use crate::state::locale as language;
use crate::state::settings::Settings;
use crate::views::{Entered, Faces, GateState, GateView, Service, gate_keyboard};
use crate::{ICON_PIXELS, screens, theme};

const NAMESPACE: &str = "vesper-lock";

pub fn run(kind: Kind, mut settings: Settings) -> ExitCode {
    // Only the compositor hides the rest, so without it this would lock nothing.
    let Some((_desktop, events)) = desktop::connect() else {
        eprintln!("error: only the compositor of Vesper can start the lock");
        return ExitCode::FAILURE;
    };
    // Nobody entered yet, so nobody chose the colors.
    if kind == Kind::Login && settings.theme == ThemeChoice::System {
        settings.theme = ThemeChoice::Dark;
    }
    let entered = Rc::new(Cell::new(false));
    let enters = entered.clone();
    window::application().run(move |cx| {
        window::init(cx, &IDENTITY);
        cx.set_quit_mode(QuitMode::Explicit);
        theme::install(cx, &settings);
        cx.set_global(settings);
        cx.spawn(async move |cx| open(kind, events, enters, cx).await)
            .detach();
    });
    if entered.get() {
        ExitCode::from(UNLOCKED)
    } else {
        ExitCode::FAILURE
    }
}

async fn open(kind: Kind, events: Events, enters: Rc<Cell<bool>>, cx: &mut AsyncApp) {
    let language = cx.update(|cx| language::resolve(cx.global::<Settings>().language).code());
    let gate = cx.background_executor().spawn(async move {
        match kind {
            Kind::Lock => {
                let login = session::login();
                let user = User {
                    picture: account::picture(&login),
                    login,
                    name: session::user_name(),
                };
                Gate::lock(user, password::is_missing())
            }
            Kind::Login => Gate::login(login::users(), login::sessions(language), login::last()),
        }
    });
    let gate = gate.await;
    let wifi = cx.new(|cx| Service::new(wifi::run, cx));
    let power = cx.new(|cx| Service::new(power::run, cx));
    let state = cx.new(|cx| GateState::new(gate, wifi, power, cx));
    cx.update(|cx| {
        cx.subscribe(&state, move |_, _: &Entered, cx| {
            enters.set(true);
            cx.quit();
        })
        .detach();
    });
    let own = state.clone();
    cx.spawn(async move |cx| {
        while let Ok((event, _)) = events.recv().await {
            own.update(cx, |state, cx| match event {
                Event::Waiting(waiting) => state.wait(waiting, cx),
                Event::Keyboard(layouts) => {
                    state.keyboard = gate_keyboard(&layouts);
                    cx.notify();
                }
                _ => {}
            });
        }
        // The compositor is gone, or it opened the session from another place.
        cx.update(|cx| cx.quit());
    })
    .detach();
    if kind == Kind::Lock {
        find_faces(state.clone(), language, cx);
    }
    let view = move |first: bool, window: &mut Window, cx: &mut Context<GateView>| {
        GateView::new(state.clone(), first, window, cx)
    };
    let options = |screen, first| {
        let keyboard = match first {
            true => KeyboardInteractivity::Exclusive,
            false => KeyboardInteractivity::None,
        };
        screens::covering(screen, NAMESPACE, Layer::Overlay, keyboard)
    };
    screens::cover(options, view, cx).await;
}

/// The icons take a while, and the lock does not wait for them.
fn find_faces(state: Entity<GateState>, language: &'static str, cx: &mut AsyncApp) {
    let renderer = cx.update(|cx| cx.svg_renderer());
    let icons = cx
        .background_executor()
        .spawn(async move { Arc::new(ProgramIcons::load(renderer, ICON_PIXELS)) });
    cx.spawn(async move |cx| {
        let icons = icons.await;
        let faces = cx.new(|_| Faces::new(icons, language));
        state.update(cx, |state, cx| {
            cx.observe(&faces, |_, _, cx| cx.notify()).detach();
            state.faces = Some(faces);
            state.find_faces(cx);
        });
    })
    .detach();
}
