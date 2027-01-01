//! The programs that play music or videos, over MPRIS, for the keys of the keyboard and for when the
//! computer sleeps.

use vesper_core::link::Press;

use crate::bus::{Bus, Object, get};

const NAMES: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

const ROOT: &str = "org.mpris.MediaPlayer2";

fn player(name: &str) -> Object<'_> {
    Object {
        service: name,
        path: PATH,
        interface: PLAYER,
    }
}

/// The names of all of them in the bus, and whether each one is playing.
async fn all(bus: &Bus) -> zbus::Result<Vec<(String, bool)>> {
    let names = Object {
        service: "org.freedesktop.DBus",
        path: "/org/freedesktop/DBus",
        interface: "org.freedesktop.DBus",
    };
    let names = bus.call(names, "ListNames", &()).await?;
    let mut names: Vec<String> = names.body().deserialize()?;
    names.retain(|name| name.starts_with(NAMES));
    names.sort();
    let mut all = Vec::new();
    for name in names {
        let status = get::<String>(&bus.properties(player(&name)).await, "PlaybackStatus");
        all.push((name, status.as_deref() == Some("Playing")));
    }
    Ok(all)
}

/// Tells the one that is playing, or else the first one.
pub async fn tell(press: Press) {
    let method = match press {
        Press::Play => "PlayPause",
        Press::Stop => "Stop",
        Press::Next => "Next",
        Press::Previous => "Previous",
        _ => return,
    };
    let done = async {
        let bus = Bus::session().await?;
        let all = all(&bus).await?;
        let chosen = all.iter().find(|(_, playing)| *playing).or(all.first());
        let Some((name, _)) = chosen else {
            return Ok(());
        };
        bus.call(player(name), method, &()).await.map(drop)
    };
    let done: zbus::Result<()> = done.await;
    if let Err(error) = done {
        log::warn!("the music did not listen: {error}");
    }
}

/// Stops all the ones that are playing.
pub async fn pause() {
    let done = async {
        let bus = Bus::session().await?;
        for (name, _) in all(&bus).await?.iter().filter(|(_, playing)| *playing) {
            bus.call(player(name), "Pause", &()).await?;
        }
        Ok(())
    };
    let done: zbus::Result<()> = done.await;
    if let Err(error) = done {
        log::warn!("the music goes on: {error}");
    }
}

/// How the ones that are playing call themselves.
pub(crate) async fn playing() -> zbus::Result<Vec<String>> {
    let bus = Bus::session().await?;
    let mut names = Vec::new();
    for (name, _) in all(&bus).await?.iter().filter(|(_, playing)| *playing) {
        let root = Object {
            interface: ROOT,
            ..player(name)
        };
        let own = get::<String>(&bus.properties(root).await, "Identity");
        names.push(own.unwrap_or_else(|| name.trim_start_matches(NAMES).to_string()));
    }
    Ok(names)
}
