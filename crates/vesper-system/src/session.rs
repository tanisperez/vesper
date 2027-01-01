//! The session of the user: their name, and what logind does with the session and the computer.

use std::os::fd::OwnedFd;
use std::{env, fs};

use async_channel::Sender;
use futures_util::StreamExt as _;
use futures_util::stream::select_all;
use zbus::{MatchRule, MessageStream, OwnedObjectPath};

use crate::bus::{Bus, Object, get};
use crate::players;

const SERVICE: &str = "org.freedesktop.login1";
const MANAGER: Object = Object {
    service: SERVICE,
    path: "/org/freedesktop/login1",
    interface: "org.freedesktop.login1.Manager",
};
const SESSION: Object = Object {
    service: SERVICE,
    path: "/org/freedesktop/login1/session/auto",
    interface: "org.freedesktop.login1.Session",
};

/// What can be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Lock,
    LogOut,
    Suspend,
    Restart,
    TurnOff,
}

/// Does it. An application that is saving something may stop it.
pub async fn ask(request: Request) {
    log::info!("session: {request:?}");
    let done = async {
        let bus = Bus::system().await?;
        // It may ask the user, when somebody else is using the computer.
        let interactive = &(true);
        match request {
            // The program that draws the lock listens to this.
            Request::Lock => bus.call(SESSION, "Lock", &()).await,
            Request::LogOut => bus.call(SESSION, "Terminate", &()).await,
            Request::Suspend => bus.call(MANAGER, "Suspend", interactive).await,
            Request::Restart => bus.call(MANAGER, "Reboot", interactive).await,
            Request::TurnOff => bus.call(MANAGER, "PowerOff", interactive).await,
        }
    };
    if let Err(error) = done.await {
        log::warn!("the session could not do it: {error}");
    }
}

/// What logind tells of the session.
#[derive(Debug)]
pub enum Told {
    Lock,
    Unlock,
    /// The computer is going to sleep, and waits a little while this lives.
    Sleep(Option<OwnedFd>),
    /// It sleeps no more.
    Wake,
}

/// Tells it until nobody listens.
pub async fn follow(told: Sender<Told>) {
    if let Err(error) = follow_logind(&told).await {
        log::warn!("the session is not followed: {error}");
    }
}

async fn follow_logind(told: &Sender<Told>) -> zbus::Result<()> {
    let bus = Bus::system().await?;
    let id: Option<String> = get(&bus.properties(SESSION).await, "Id");
    // The signals do not come from the short name of the session.
    let own = bus
        .call(MANAGER, "GetSession", &(id.unwrap_or_default()))
        .await?;
    let own: OwnedObjectPath = own.body().deserialize()?;
    let rule = |interface: &'static str| {
        MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(SERVICE)
            .interface(interface)
            .build()
    };
    let mut signals = select_all([
        MessageStream::for_match_rule(rule(SESSION.interface)?, bus.connection(), None).await?,
        MessageStream::for_match_rule(rule(MANAGER.interface)?, bus.connection(), None).await?,
    ]);
    let mut waits = wait_for_lock(&bus).await;
    while let Some(signal) = signals.next().await {
        let signal = signal?;
        let header = signal.header();
        let member = header.member().map(|member| member.as_str().to_string());
        let of_session = header.path().is_some_and(|path| *path == *own);
        let next = match member.as_deref() {
            Some("Lock") if of_session => Told::Lock,
            Some("Unlock") if of_session => Told::Unlock,
            Some("PrepareForSleep") if signal.body().deserialize::<bool>()? => {
                Told::Sleep(waits.take())
            }
            // It woke up.
            Some("PrepareForSleep") => {
                waits = wait_for_lock(&bus).await;
                Told::Wake
            }
            _ => continue,
        };
        if told.send(next).await.is_err() {
            break;
        }
    }
    Ok(())
}

/// Without it the computer may sleep before the lock is on the screen.
async fn wait_for_lock(bus: &Bus) -> Option<OwnedFd> {
    inhibit(bus, "sleep", "The session is locked before it", "delay").await
}

/// While it lives, logind leaves the lid and the button of the computer to Vesper.
pub async fn take_lid_and_button() -> Option<OwnedFd> {
    let bus = Bus::system().await.ok()?;
    let what = "handle-power-key:handle-lid-switch";
    inhibit(&bus, what, "Vesper has settings for them", "block").await
}

async fn inhibit(bus: &Bus, what: &str, why: &str, mode: &str) -> Option<OwnedFd> {
    let body = (what, "Vesper", why, mode);
    let answer = bus.call(MANAGER, "Inhibit", &body).await;
    let held = answer.and_then(|answer| answer.body().deserialize::<zbus::OwnedFd>());
    match held {
        Ok(held) => Some(held.into()),
        Err(error) => {
            log::warn!("logind does not wait for {what}: {error}");
            None
        }
    }
}

/// Something that does not let the computer sleep by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keeper {
    pub name: String,
    /// What it is doing, in its own words. `None` is music.
    pub why: Option<String>,
}

/// What, who, why, how, and the numbers of its user and its process.
type Inhibitor = (String, String, String, String, u32, u32);

pub async fn keepers() -> Vec<Keeper> {
    let listed = async {
        let bus = Bus::system().await?;
        let listed = bus.call(MANAGER, "ListInhibitors", &()).await?;
        listed.body().deserialize::<Vec<Inhibitor>>()
    };
    let listed = listed.await.unwrap_or_else(|error| {
        log::warn!("what keeps the computer on is not known: {error}");
        Vec::new()
    });
    let playing = players::playing().await.unwrap_or_else(|error| {
        log::warn!("the music is not known: {error}");
        Vec::new()
    });
    let music = playing.into_iter().map(|name| Keeper { name, why: None });
    music.chain(blocking(listed)).collect()
}

fn blocking(listed: Vec<Inhibitor>) -> impl Iterator<Item = Keeper> {
    let listed = listed.into_iter();
    listed.filter_map(|(what, name, why, mode, ..)| {
        let sleep = what.split(':').any(|what| matches!(what, "sleep" | "idle"));
        // The others only ask for a moment before it.
        (sleep && mode.starts_with("block")).then_some(Keeper {
            name,
            why: Some(why),
        })
    })
}

/// So the other programs know that nobody is looking.
pub async fn tell_locked(locked: bool) {
    let done = async {
        let bus = Bus::system().await?;
        bus.call(SESSION, "SetLockedHint", &(locked)).await
    };
    if let Err(error) = done.await {
        log::debug!("the lock is not told: {error}");
    }
}

/// The name that the computer knows the user by.
pub fn login() -> String {
    env::var("USER").unwrap_or_default()
}

/// The name of the user, as they wrote it when there is one.
pub fn user_name() -> String {
    let login = login();
    let users = fs::read_to_string("/etc/passwd").unwrap_or_default();
    full_name(&users, &login).unwrap_or(login)
}

fn full_name(users: &str, login: &str) -> Option<String> {
    let user = users
        .lines()
        .find(|line| line.split(':').next() == Some(login))?;
    // After it, separated by commas, there may be a phone or an address.
    let name = user.split(':').nth(4)?.split(',').next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn only_what_blocks_the_sleep_keeps_it_on() {
        let inhibitor = |what: &str, name: &str, mode: &str| {
            let text = str::to_string;
            (text(what), text(name), text("why"), text(mode), 0, 0)
        };
        let listed = vec![
            inhibitor("sleep", "UPower", "delay"),
            inhibitor("handle-power-key:handle-lid-switch", "Vesper", "block"),
            inhibitor("shutdown:sleep", "pacman", "block"),
            inhibitor("idle", "film", "block-weak"),
        ];
        let names: Vec<_> = blocking(listed).map(|keeper| keeper.name).collect();
        assert_eq!(names, ["pacman", "film"]);
    }

    #[test]
    fn the_name_is_the_one_that_the_user_wrote() {
        let users =
            "root:x:0:0::/root:/bin/sh\nana:x:1000:1000:Ana Pérez,12,,:/home/ana:/bin/zsh\n";
        assert_eq!(full_name(users, "ana").as_deref(), Some("Ana Pérez"));
        assert_eq!(full_name(users, "root"), None);
        assert_eq!(full_name(users, "an"), None);
    }
}
