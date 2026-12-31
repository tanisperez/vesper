//! The programs that play music or videos, over MPRIS, for the keys of the keyboard.

use vesper_core::link::Press;

use crate::bus::{Bus, Object, get};

const NAMES: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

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
        let names = Object {
            service: "org.freedesktop.DBus",
            path: "/org/freedesktop/DBus",
            interface: "org.freedesktop.DBus",
        };
        let names = bus.call(names, "ListNames", &()).await?;
        let mut names: Vec<String> = names.body().deserialize()?;
        names.retain(|name| name.starts_with(NAMES));
        names.sort();
        let mut chosen = None;
        for name in names {
            let player = Object {
                service: &name,
                path: PATH,
                interface: PLAYER,
            };
            let status = get::<String>(&bus.properties(player).await, "PlaybackStatus");
            if status.as_deref() == Some("Playing") {
                chosen = Some(name);
                break;
            }
            chosen.get_or_insert(name);
        }
        let Some(name) = chosen else {
            return Ok(());
        };
        let player = Object {
            service: &name,
            path: PATH,
            interface: PLAYER,
        };
        bus.call(player, method, &()).await.map(drop)
    };
    let done: zbus::Result<()> = done.await;
    if let Err(error) = done {
        log::warn!("the music did not listen: {error}");
    }
}
