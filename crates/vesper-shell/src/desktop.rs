//! What the shell only does over the compositor of Vesper: the windows to choose from, the key of the start menu,
//! and the colors of the title bars.

use std::rc::Rc;

use gpui_kit::component::Theme;
use gpui_kit::layer_shell::{KeyboardInteractivity, Layer};
use gpui_kit::*;
use telaio_ui::PaletteExt as _;
use vesper_core::desktops::{self, Change};
use vesper_core::layout::Area;
use vesper_core::link::{self, Colors, Event, Press, Request};
use vesper_core::shortcuts::Keys;
use vesper_system::desktop::{self, Desktop};
use vesper_system::session::{self, Told};
use vesper_system::{brightness, notices, players, power};

use crate::captures::Captures;
use crate::energy::Keeper;
use crate::state::settings::Settings;
use crate::views::{
    Choices, ClipsWindow, Desk, FILES, Launcher, MONITOR, Notices, Power, Shared, Sound,
};
use crate::{bars, clipboard, energy, live, night, screens, views};

/// The name of the wallpaper for the compositor.
const WALLPAPER: &str = "vesper-wallpaper";

struct Link(Desktop);

impl Global for Link {}

/// Asks the compositor for something. The other ones do not have it.
pub fn ask(request: &Request, cx: &App) {
    if let Some(link) = cx.try_global::<Link>() {
        link.0.ask(request);
    }
}

/// Where the windows are, as the compositor says.
pub struct Lying(Vec<link::Lying>);

impl Global for Lying {}

/// The windows of the desktop of a place that are on that part of the screens, from the one at the back, as parts of it.
pub fn windows_on(place: usize, screen: Area, cx: &App) -> Vec<(f32, f32, f32, f32)> {
    let lying = cx.try_global::<Lying>().map_or(&[][..], |lying| &lying.0);
    let own = lying.iter().filter(|window| window.desktop == place);
    own.filter_map(|window| window.area.part_of(screen))
        .collect()
}

/// The layouts of the keyboard, and the place of the one in use.
#[derive(Default)]
pub struct Layouts(pub Vec<String>, pub usize);

impl Global for Layouts {}

/// None in another desktop.
pub fn layouts(cx: &App) -> (&[String], usize) {
    let known = cx.try_global::<Layouts>();
    known.map_or((&[], 0), |known| (known.0.as_slice(), known.1))
}

pub fn is_vesper(cx: &App) -> bool {
    cx.has_global::<Link>()
}

pub fn keep(shared: &Shared, cx: &mut App) {
    let Some((desktop, events)) = desktop::connect() else {
        return;
    };
    log::info!("over the compositor of Vesper");
    cx.set_global(Link(desktop));
    tell_colors(cx);
    tell(
        |settings| Request::Shortcuts(settings.shortcuts.clone()),
        cx,
    );
    tell(|settings| Request::Arrange(settings.screens.clone()), cx);
    tell(|settings| Request::Access(settings.access), cx);
    night::keep(cx);
    tell(|settings| Request::Motions(settings.motions), cx);
    tell(|settings| Request::Gesture(settings.gesture), cx);
    tell(|settings| Request::Input(settings.input.clone()), cx);
    ask(
        &Request::Desktops(desktops::same(&cx.global::<Settings>().desktops)),
        cx,
    );
    let choices = cx.new(|_| Choices::new(shared.faces.clone()));
    let launcher = cx.new(|cx| Launcher::new(shared.clone(), cx));
    let history = clipboard::keep_history(shared.tasks.clone(), cx);
    let clips = cx.new(|_| ClipsWindow::new(shared.clone(), history));
    let captures = cx.new(|_| Captures::default());
    tell_notices(&shared.notices, cx);
    let sound = shared.sound.clone();
    let power = shared.power.clone();
    let notices = shared.notices.clone();
    let tasks = shared.tasks.clone();
    let keeper = energy::keep(&power, &launcher, cx);
    follow_session(&keeper, cx);
    let desk = shared.clone();
    cx.spawn(async move |cx| {
        let options = |screen, first| {
            // The files of the first one take the keyboard with a click.
            let keyboard = match first {
                true => KeyboardInteractivity::OnDemand,
                false => KeyboardInteractivity::None,
            };
            WindowOptions {
                focus: false,
                ..screens::covering(screen, WALLPAPER, Layer::Background, keyboard)
            }
        };
        let build =
            move |first, _: &mut Window, cx: &mut Context<Desk>| Desk::new(desk.clone(), first, cx);
        screens::cover(options, build, cx).await;
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok((event, pixels)) = events.recv().await {
            cx.update(|cx| match event {
                Event::Choose(chooser) => {
                    choices.update(cx, |choices, cx| choices.show(chooser, cx))
                }
                Event::Picture { id, width, height } => {
                    let size = (width, height);
                    choices.update(cx, |choices, cx| choices.picture(id, size, pixels, cx));
                }
                Event::Press(Press::Power) => keeper.update(cx, Keeper::press),
                Event::Press(press) => pressed(press, &sound, &power, cx),
                Event::Dim(on) => keeper.update(cx, |keeper, cx| keeper.dim(on, cx)),
                Event::Unused => keeper.update(cx, Keeper::unused),
                Event::Lid(lid) => keeper.update(cx, |keeper, cx| keeper.set_lid(lid, cx)),
                Event::Frozen {
                    take,
                    screens,
                    windows,
                } => {
                    launcher.update(cx, Launcher::close);
                    clips.update(cx, ClipsWindow::close);
                    captures.update(cx, |captures, cx| {
                        captures.freeze(take, screens, windows, pixels, cx);
                    });
                }
                Event::Locked(locked) => {
                    launcher.update(cx, Launcher::close);
                    clips.update(cx, ClipsWindow::close);
                    captures.update(cx, Captures::close);
                    keeper.update(cx, |keeper, _| keeper.set_locked(locked));
                    locked_now(locked, cx);
                }
                Event::Layouts(layouts, used) => {
                    cx.set_global(Layouts(layouts, used));
                    cx.refresh_windows();
                }
                Event::FullScreen(full) => {
                    notices.read(cx).ask(notices::Request::FullScreen(full));
                }
                Event::Lying(windows) => cx.set_global(Lying(windows)),
                // They are for the lock.
                Event::Waiting(_) | Event::Keyboard(_) => {}
                Event::Screens(known) => {
                    cx.set_global(screens::Known(known));
                    cx.refresh_windows();
                }
                Event::AboveTab(key) => cx.set_global(AboveTab(key)),
                Event::Heard(keys) => heard(keys, cx),
                Event::App { place, another } => {
                    let tasks = tasks.read(cx);
                    match another {
                        true => tasks.start_another(place, cx),
                        false => tasks.click(place, cx),
                    }
                }
                Event::Launcher => {
                    clips.update(cx, ClipsWindow::close);
                    launcher.update(cx, Launcher::toggle);
                }
                Event::Clipboard => {
                    launcher.update(cx, Launcher::close);
                    clips.update(cx, ClipsWindow::toggle);
                }
                Event::Monitor => tasks.read(cx).open(MONITOR, cx),
                Event::Files => tasks.read(cx).open(FILES, cx),
                Event::Menu { x, y } => bars::toggle_start(point(px(x as f32), px(y as f32)), cx),
            });
        }
    })
    .detach();
}

/// The one of the level shows by itself.
fn pressed(press: Press, sound: &Entity<Sound>, power: &Entity<Power>, cx: &mut App) {
    match press {
        Press::Louder | Press::Quieter => views::step_volume(sound, press == Press::Louder, cx),
        Press::Mute | Press::MuteMicrophone => {
            views::mute(sound, press == Press::MuteMicrophone, cx);
        }
        Press::Brighter | Press::Darker => {
            let light = cx.background_executor().spawn(async { brightness::read() });
            let power = power.clone();
            cx.spawn(async move |cx| {
                if let Some(percent) = light.await {
                    let next = brightness::step(percent, press == Press::Brighter);
                    power.read_with(cx, |power, _| power.ask(power::Request::Brightness(next)));
                }
            })
            .detach();
        }
        Press::Play | Press::Stop | Press::Next | Press::Previous => cx
            .background_executor()
            .spawn(players::tell(press))
            .detach(),
        // It is of the settings of the energy.
        Press::Power => {}
    }
}

/// Locks it when logind asks, and before the computer sleeps.
fn follow_session(keeper: &Entity<Keeper>, cx: &mut App) {
    let keeper = keeper.clone();
    let (sender, told) = async_channel::unbounded();
    let following = cx.background_executor().spawn(session::follow(sender));
    cx.spawn(async move |cx| {
        while let Ok(told) = told.recv().await {
            cx.update(|cx| match told {
                Told::Lock => ask(&Request::Lock, cx),
                Told::Unlock => ask(&Request::Unlock, cx),
                Told::Sleep(waits) => keeper.update(cx, |keeper, cx| keeper.sleep(waits, cx)),
                Told::Wake => keeper.update(cx, Keeper::wake),
            });
        }
        drop(following);
    })
    .detach();
}

fn locked_now(locked: bool, cx: &App) {
    cx.background_executor()
        .spawn(session::tell_locked(locked))
        .detach();
}

/// The lock says which applications notified, and not what.
fn tell_notices(notices: &Entity<Notices>, cx: &mut App) {
    let mut last = Vec::new();
    cx.observe(notices, move |notices, cx| {
        let now = notices.read(cx).state.waiting();
        if last != now {
            last.clone_from(&now);
            ask(&Request::Waiting(now), cx);
        }
    })
    .detach();
}

/// Changes the desktops, with their windows.
pub fn change(change: &Change, window: &mut Window, cx: &mut App) {
    let names = &cx.global::<Settings>().desktops;
    let now = desktops::changed(names, change);
    if now == desktops::same(names) {
        return;
    }
    ask(&Request::Desktops(now.clone()), cx);
    live::change(window, cx, |settings| {
        settings.desktops = now.into_iter().map(|desktop| desktop.name).collect();
    });
}

/// Something of the settings, now and each time that they say another thing.
fn tell(read: fn(&Settings) -> Request, cx: &mut App) {
    let mut last = read(cx.global::<Settings>());
    ask(&last, cx);
    cx.observe_global::<Settings>(move |cx| {
        let now = read(cx.global::<Settings>());
        if last != now {
            ask(&now, cx);
            last = now;
        }
    })
    .detach();
}

type Heard = dyn Fn(Option<Keys>, &mut App);

/// Who waits for the keys of a shortcut.
struct Listener(Rc<Heard>);

impl Global for Listener {}

/// Gives the next keys to `heard`, and to no program, until [`stop_listening`]. Nothing is that the user changed
/// their mind.
pub fn listen(heard: impl Fn(Option<Keys>, &mut App) + 'static, cx: &mut App) {
    cx.set_global(Listener(Rc::new(heard)));
    ask(&Request::Listen(true), cx);
}

pub fn stop_listening(cx: &mut App) {
    if cx.has_global::<Listener>() {
        cx.remove_global::<Listener>();
        ask(&Request::Listen(false), cx);
    }
}

fn heard(keys: Option<Keys>, cx: &mut App) {
    let listener = cx.try_global::<Listener>();
    if let Some(heard) = listener.map(|listener| listener.0.clone()) {
        heard(keys, cx);
    }
}

/// What the key under Escape writes.
struct AboveTab(char);

impl Global for AboveTab {}

pub fn above_tab(cx: &App) -> Option<char> {
    cx.try_global::<AboveTab>().map(|key| key.0)
}

/// Now, and each time that they are others.
fn tell_colors(cx: &mut App) {
    let mut last = colors(cx);
    ask(&Request::Colors(last), cx);
    cx.observe_global::<Theme>(move |cx| {
        let now = colors(cx);
        if std::mem::replace(&mut last, now) != now {
            ask(&Request::Colors(now), cx);
        }
    })
    .detach();
}

fn colors(cx: &App) -> Colors {
    let palette = cx.palette();
    let solid = |color: Hsla| {
        // Some are a tint of what is under them.
        let color = palette.chrome.opacity(1.0).blend(color).to_rgb();
        [color.r, color.g, color.b].map(|part| (part * 255.0).round() as u8)
    };
    Colors {
        bar: solid(palette.chrome),
        text: solid(palette.fg),
        faint: solid(palette.fg_muted),
        hover: solid(palette.hover),
        danger: solid(palette.danger),
        border: solid(palette.border_strong),
        accent: solid(palette.accent),
    }
}
