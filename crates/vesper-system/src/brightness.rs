//! The light of the built-in screen: read from `/sys/class/backlight` and changed through logind, which lets
//! the user of the session do it.

use std::path::{Path, PathBuf};
use std::{fs, io};

use async_channel::Sender;
use async_io::Async;
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};

use crate::bus::{Bus, Object};

const SCREENS: &str = "/sys/class/backlight";
const SESSION: Object = Object {
    service: "org.freedesktop.login1",
    path: "/org/freedesktop/login1/session/auto",
    interface: "org.freedesktop.login1.Session",
};
/// The best kind of control first, as the kernel says.
const KINDS: [&str; 3] = ["firmware", "platform", "raw"];

/// From 0 to 100, `None` when no screen has it. It reads files.
pub fn read() -> Option<u8> {
    let screen = screen(Path::new(SCREENS))?;
    let (now, max) = (
        number(&screen, "brightness")?,
        number(&screen, "max_brightness")?,
    );
    Some(percent(now, max))
}

/// The light after a press of its key.
pub fn step(percent: u8, up: bool) -> u8 {
    const STEP: u8 = 5;
    if up {
        percent.saturating_add(STEP).min(100)
    } else {
        percent.saturating_sub(STEP).max(1)
    }
}

/// The light when nobody uses the computer.
pub fn dimmed(percent: u8) -> u8 {
    (percent / 3).max(1)
}

/// The lowest is not zero, which turns some screens off.
pub(crate) async fn set(bus: &Bus, percent: u8) -> zbus::Result<()> {
    let Some(screen) = screen(Path::new(SCREENS)) else {
        return Ok(());
    };
    let name = screen.file_name().unwrap_or_default().to_string_lossy();
    let max = number(&screen, "max_brightness").unwrap_or_default();
    let body = ("backlight", name.as_ref(), raw(percent, max));
    bus.call(SESSION, "SetBrightness", &body).await.map(drop)
}

const KEYS: &str = "/sys/class/leds";

/// The light of the keys, in percentages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyLight {
    pub now: u8,
    /// Most keyboards only have two or three lights.
    pub step: u8,
}

/// `None` when the keys have no light. It reads files.
pub fn keys() -> Option<KeyLight> {
    let keys = lit_keys(Path::new(KEYS))?;
    let (now, max) = (
        number(&keys, "brightness")?,
        number(&keys, "max_brightness")?,
    );
    Some(KeyLight {
        now: percent(now, max),
        step: percent(1, max).max(1),
    })
}

/// Zero turns it off.
pub(crate) async fn set_keys(bus: &Bus, percent: u8) -> zbus::Result<()> {
    let Some(keys) = lit_keys(Path::new(KEYS)) else {
        return Ok(());
    };
    let name = keys.file_name().unwrap_or_default().to_string_lossy();
    let max = number(&keys, "max_brightness").unwrap_or_default();
    let light = f64::from(max) * f64::from(percent.min(100)) / 100.0;
    let body = ("leds", name.as_ref(), light.round() as u32);
    bus.call(SESSION, "SetBrightness", &body).await.map(drop)
}

/// The kernel calls them `<maker>::kbd_backlight`.
fn lit_keys(lights: &Path) -> Option<PathBuf> {
    let lights = fs::read_dir(lights).ok()?.flatten();
    let mut keys = lights.filter(|light| {
        light
            .file_name()
            .to_string_lossy()
            .ends_with(":kbd_backlight")
    });
    keys.next().map(|keys| keys.path())
}

/// Tells the light of now, and then each time that anybody changes it. It ends when no screen has it.
pub async fn follow(changes: Sender<u8>) {
    if let Some(screen) = screen(Path::new(SCREENS))
        && let Err(error) = follow_screen(&screen, &changes).await
    {
        log::warn!("the light of the screen is not followed: {error}");
    }
}

/// The kernel tells a write to `brightness`, and a change of its own, as with a key of the computer, in
/// `actual_brightness`.
async fn follow_screen(screen: &Path, changes: &Sender<u8>) -> io::Result<()> {
    let files = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
    inotify::add_watch(&files, screen.join("brightness"), WatchFlags::MODIFY)?;
    // Only the first one is always there.
    let _ = inotify::add_watch(&files, screen.join("actual_brightness"), WatchFlags::MODIFY);
    let files = Async::new(files)?;
    let mut last = None;
    loop {
        let light = number(screen, "brightness").zip(number(screen, "max_brightness"));
        let now = light.map(|(now, max)| percent(now, max));
        if let Some(percent) = now.filter(|_| now != last) {
            last = now;
            if changes.send(percent).await.is_err() {
                return Ok(());
            }
        }
        files.readable().await?;
        // What each change says does not matter: the file is read again.
        let mut told = [0; 1024];
        while rustix::io::read(files.get_ref(), &mut told).is_ok_and(|read| read > 0) {}
    }
}

fn screen(screens: &Path) -> Option<PathBuf> {
    let mut found: Vec<(usize, PathBuf)> = fs::read_dir(screens)
        .ok()?
        .flatten()
        .filter_map(|screen| {
            let kind = fs::read_to_string(screen.path().join("type")).ok()?;
            let place = KINDS.iter().position(|known| *known == kind.trim())?;
            (number(&screen.path(), "max_brightness")? > 0).then(|| (place, screen.path()))
        })
        .collect();
    found.sort();
    found.into_iter().next().map(|(_, screen)| screen)
}

fn number(screen: &Path, name: &str) -> Option<u32> {
    let text = fs::read_to_string(screen.join(name)).ok()?;
    text.trim().parse().ok()
}

fn percent(now: u32, max: u32) -> u8 {
    let percent = f64::from(now) * 100.0 / f64::from(max.max(1));
    percent.round().clamp(0.0, 100.0) as u8
}

fn raw(percent: u8, max: u32) -> u32 {
    let raw = f64::from(max) * f64::from(percent.min(100)) / 100.0;
    (raw.round() as u32).max(1)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_percentage_comes_back() {
        for asked in 1..=100 {
            assert_eq!(percent(raw(asked, 19_393), 19_393), asked);
        }
        assert_eq!(raw(0, 19_393), 1);
        assert_eq!(percent(500, 400), 100);
        assert_eq!(percent(0, 0), 0);
    }

    #[test]
    fn a_change_from_outside_is_told_once() {
        let folder = tempfile::tempdir().expect("a folder");
        let write = |text: &str| fs::write(folder.path().join("brightness"), text).expect("a file");
        fs::write(folder.path().join("max_brightness"), "200\n").expect("a file");
        write("100\n");
        let (sender, changes) = async_channel::unbounded();
        async_io::block_on(futures_util::future::select(
            Box::pin(follow_screen(folder.path(), &sender)),
            Box::pin(async {
                assert_eq!(changes.recv().await, Ok(50));
                write("50\n");
                assert_eq!(changes.recv().await, Ok(25));
                write("50\n");
                write("60\n");
                assert_eq!(changes.recv().await, Ok(30));
            }),
        ));
    }

    #[test]
    fn the_best_control_is_used() {
        let folder = tempfile::tempdir().expect("a folder");
        assert_eq!(screen(folder.path()), None);
        for (name, kind) in [
            ("a_raw", "raw"),
            ("z_firmware", "firmware"),
            ("odd", "other"),
        ] {
            let screen = folder.path().join(name);
            fs::create_dir(&screen).expect("a folder");
            fs::write(screen.join("type"), format!("{kind}\n")).expect("a file");
            fs::write(screen.join("max_brightness"), "100\n").expect("a file");
        }
        assert_eq!(
            screen(folder.path()),
            Some(folder.path().join("z_firmware"))
        );
    }
}
