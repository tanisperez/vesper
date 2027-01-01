//! What the settings of the energy say, done: it follows the battery, the lid, the button of the computer and whether
//! somebody uses it. Only over the compositor of Vesper.

use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

use gpui_kit::*;
use rust_i18n::t;
use vesper_core::battery::{Battery, Mode};
use vesper_core::energy::{Act, Lid, Source, Times, Warning, Warnings};
use vesper_core::link::Request;
use vesper_system::power;
use vesper_system::session::{self, Request as Ask};
use vesper_system::{brightness, notices, players};

use crate::desktop::ask;
use crate::state::settings::Settings;
use crate::views::{Launcher, Power};

/// What the compositor needs to put the lock on the screens, before the computer sleeps.
const LOCKING: Duration = Duration::from_millis(400);
/// Another screen may take this long to be known, when the session starts or the computer wakes.
const SETTLE: Duration = Duration::from_secs(10);
/// The user can still plug it in.
const LAST_MINUTE: Duration = Duration::from_secs(60);
/// The button that wakes the computer does nothing else.
const WAKING: Duration = Duration::from_secs(2);

pub struct Keeper {
    pub power: Entity<Power>,
    launcher: Entity<Launcher>,
    /// `None` until the battery is known.
    source: Option<Source>,
    times: Times,
    /// The light and the mode that the settings asked for.
    asked: (Option<u8>, Option<Mode>),
    warnings: Warnings,
    lid: Lid,
    since: Instant,
    locked: bool,
    /// The user does not want it to rest.
    kept_on: bool,
    /// The light to go back to.
    before_dim: Option<u8>,
    /// The light that this asked for, until it comes.
    own_light: Option<u8>,
    /// In a window of another desktop, which is the one that minds the computer: nobody using the window says
    /// nothing about who uses the computer.
    inside: bool,
    asleep: bool,
    woke: Option<Instant>,
    dimming: Task<()>,
    closing: Task<()>,
    ending: Task<()>,
    _button: Task<Option<OwnedFd>>,
}

struct Kept(Entity<Keeper>);

impl Global for Kept {}

/// `None` in another desktop, which has its own.
pub fn keeper(cx: &App) -> Option<Entity<Keeper>> {
    cx.try_global::<Kept>().map(|kept| kept.0.clone())
}

pub fn keep(power: &Entity<Power>, launcher: &Entity<Launcher>, cx: &mut App) -> Entity<Keeper> {
    let keeper = cx.new(|cx| Keeper::new(power.clone(), launcher.clone(), cx));
    cx.set_global(Kept(keeper.clone()));
    keeper
}

/// Whether the light of the screen is another because of this, and not of the user. It is asked once for each change.
pub fn made_light(percent: u8, cx: &mut App) -> bool {
    let Some(keeper) = keeper(cx) else {
        return false;
    };
    keeper.update(cx, |keeper, _| {
        let own = keeper.own_light == Some(percent);
        if own {
            keeper.own_light = None;
        }
        own
    })
}

impl Keeper {
    fn new(power: Entity<Power>, launcher: Entity<Launcher>, cx: &mut Context<Self>) -> Self {
        cx.observe(&power, |this, _, cx| this.look(cx)).detach();
        cx.observe_global::<Settings>(|this, cx| {
            if this.source.is_some() {
                this.look(cx);
            }
        })
        .detach();
        let times = cx.global::<Settings>().energy.times(Source::Plugged);
        ask(&Request::Rest(times), cx);
        // A shell that ended may have left it on.
        ask(&Request::KeepOn(false), cx);
        let inside = std::env::var_os(vesper_core::link::INSIDE).is_some();
        let button = match inside {
            true => Task::ready(None),
            false => cx
                .background_executor()
                .spawn(session::take_lid_and_button()),
        };
        Self {
            power,
            launcher,
            source: None,
            times,
            asked: (None, None),
            warnings: Warnings::default(),
            lid: Lid::default(),
            since: Instant::now(),
            locked: false,
            kept_on: false,
            before_dim: None,
            own_light: None,
            inside,
            asleep: false,
            woke: None,
            dimming: Task::ready(()),
            closing: Task::ready(()),
            ending: Task::ready(()),
            _button: button,
        }
    }

    pub fn source(&self) -> Source {
        self.source.unwrap_or(Source::Plugged)
    }

    pub fn is_kept_on(&self) -> bool {
        self.kept_on
    }

    pub fn keep_on(&mut self, on: bool, cx: &mut Context<Self>) {
        self.kept_on = on;
        ask(&Request::KeepOn(on), cx);
        cx.notify();
    }

    /// The battery or the settings are others.
    fn look(&mut self, cx: &mut Context<Self>) {
        let energy = cx.global::<Settings>().energy.clone();
        let (battery, modes) = {
            let state = &self.power.read(cx).state;
            (state.battery, state.modes.clone())
        };
        let source = Source::of(battery, energy.low);
        let times = energy.times(source);
        if std::mem::replace(&mut self.times, times) != times {
            ask(&Request::Rest(times), cx);
        }
        let before = self.source.replace(source);
        let changed = before != Some(source);
        if changed {
            log::info!("the energy is of {}", source.key());
        }
        let wanted = (energy.light(source), energy.mode(source));
        let asked = std::mem::replace(&mut self.asked, wanted);
        if let Some(light) = wanted.0.filter(|_| changed || asked.0 != wanted.0) {
            match &mut self.before_dim {
                Some(before) => *before = light,
                None => self.set_light(light, cx),
            }
        }
        if let Some(mode) = wanted.1.filter(|_| changed || asked.1 != wanted.1)
            && modes.contains(&mode)
            && !self.inside
        {
            self.power.read(cx).ask(power::Request::Mode(mode));
        }
        if before.is_some_and(|before| before != source) {
            self.look_at_lid(SETTLE, cx);
        }
        if battery.is_none_or(|battery| battery.plugged) {
            self.ending = Task::ready(());
        }
        if let Some((warning, battery)) = self.warnings.look(battery, &energy).zip(battery) {
            self.warn(warning, battery, energy.when_critical, cx);
        }
        cx.notify();
    }

    fn warn(&mut self, warning: Warning, battery: Battery, act: Act, cx: &mut Context<Self>) {
        log::info!("the battery is {warning:?}, {} %", battery.percent);
        let left = t!("energy.left", number = battery.percent);
        let end = match (warning, act) {
            (Warning::Low, _) => None,
            (Warning::Critical, Act::Suspend) => Some(t!("energy.suspends")),
            (Warning::Critical, Act::TurnOff) => Some(t!("energy.turns_off")),
            (Warning::Critical, _) => None,
        };
        let (title, body) = match warning {
            Warning::Low => (t!("energy.low"), left.into_owned()),
            Warning::Critical => {
                let end = end.as_deref().unwrap_or_default();
                let body = format!("{left} {end}").trim().to_string();
                (t!("energy.critical"), body)
            }
        };
        let title = title.into_owned();
        cx.background_executor()
            .spawn(async move { notices::tell(&title, &body, true).await })
            .detach();
        if end.is_some() {
            self.ending = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LAST_MINUTE).await;
                let _ = this.update(cx, |this, cx| this.act(act, cx));
            });
        }
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        if act != Act::Nothing {
            log::info!("the energy settings say {act:?}");
        }
        let session = |request, cx: &App| {
            cx.background_executor()
                .spawn(session::ask(request))
                .detach();
        };
        match act {
            Act::Nothing => {}
            Act::Suspend | Act::TurnOff if self.inside => {}
            Act::Lock => ask(&Request::Lock, cx),
            Act::ScreenOff => ask(&Request::Screens(false), cx),
            Act::Suspend => session(Ask::Suspend, cx),
            Act::TurnOff => {
                // The next session would start with little light.
                self.dim(false, cx);
                session(Ask::TurnOff, cx);
            }
            // Nobody could see it under the lock.
            Act::Ask if self.locked => {}
            Act::Ask => self.launcher.update(cx, Launcher::ask_to_leave),
        }
    }

    /// The button of the computer.
    pub fn press(&mut self, cx: &mut Context<Self>) {
        let waking = self.woke.is_some_and(|woke| woke.elapsed() < WAKING);
        if !self.asleep && !waking {
            let act = cx.global::<Settings>().energy.button(self.source());
            self.act(act, cx);
        }
    }

    pub fn set_lid(&mut self, lid: Lid, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.lid, lid);
        if before == lid {
            return;
        }
        let closes = lid.closed && !before.closed && self.since.elapsed() > SETTLE;
        let wait = if closes { Duration::ZERO } else { SETTLE };
        self.look_at_lid(wait, cx);
    }

    /// Does what the lid asks for, if it is still closed after that time.
    fn look_at_lid(&mut self, wait: Duration, cx: &mut Context<Self>) {
        if !self.lid.closed {
            self.closing = Task::ready(());
            return;
        }
        self.closing = cx.spawn(async move |this, cx| {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let _ = this.update(cx, |this, cx| {
                let energy = &cx.global::<Settings>().energy;
                let act = energy.at_lid(this.source(), this.lid);
                this.act(act, cx);
            });
        });
    }

    /// A little light, and then the one that there was.
    pub fn dim(&mut self, on: bool, cx: &mut Context<Self>) {
        self.dimming = Task::ready(());
        if !on {
            if let Some(light) = self.before_dim.take() {
                self.set_light(light, cx);
            }
            return;
        }
        let read = cx.background_executor().spawn(async { brightness::read() });
        self.dimming = cx.spawn(async move |this, cx| {
            let Some(now) = read.await else { return };
            let _ = this.update(cx, |this, cx| {
                let less = brightness::dimmed(now);
                if less < now && this.before_dim.is_none() {
                    this.before_dim = Some(now);
                    this.set_light(less, cx);
                }
            });
        });
    }

    fn set_light(&mut self, percent: u8, cx: &App) {
        if self.inside {
            return;
        }
        log::info!("the light of the screen goes to {percent} %");
        self.own_light = Some(percent);
        self.power.read(cx).ask(power::Request::Brightness(percent));
    }

    /// Nobody uses the computer, and it is time to sleep.
    pub fn unused(&mut self, cx: &mut Context<Self>) {
        if self.inside {
            return;
        }
        let keepers = cx.background_executor().spawn(session::keepers());
        cx.spawn(async move |this, cx| {
            let keepers = keepers.await;
            if let Some(keeper) = keepers.first() {
                return log::info!("{} keeps the computer on", keeper.name);
            }
            let _ = this.update(cx, |this, cx| this.act(Act::Suspend, cx));
        })
        .detach();
    }

    pub fn set_locked(&mut self, locked: bool) {
        self.locked = locked;
    }

    /// The computer sleeps when `waits` is gone.
    pub fn sleep(&mut self, waits: Option<OwnedFd>, cx: &mut Context<Self>) {
        self.asleep = true;
        let energy = &cx.global::<Settings>().energy;
        let (lock, pause) = (energy.lock, energy.pause);
        if lock {
            ask(&Request::Lock, cx);
        }
        let locked = cx.background_executor().timer(LOCKING);
        cx.background_executor()
            .spawn(async move {
                if pause {
                    players::pause().await;
                }
                locked.await;
                drop(waits);
            })
            .detach();
    }

    pub fn wake(&mut self, cx: &mut Context<Self>) {
        self.asleep = false;
        self.woke = Some(Instant::now());
        ask(&Request::Screens(true), cx);
        // It may have been by accident, as inside of a bag.
        if !self.lid.others {
            self.look_at_lid(SETTLE, cx);
        }
    }
}
