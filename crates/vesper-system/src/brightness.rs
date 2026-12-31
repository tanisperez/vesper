//! The light of the built-in screen: read from `/sys/class/backlight` and changed through logind, which lets
//! the user of the session do it.

use std::fs;
use std::path::{Path, PathBuf};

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
