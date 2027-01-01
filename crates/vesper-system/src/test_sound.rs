//! A short sound to hear whether an output works.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The ones that come with the sound server.
const PLAYERS: [&str; 2] = ["pw-play", "paplay"];
const SOUNDS: [&str; 2] = [
    "/usr/share/sounds/freedesktop/stereo/bell.oga",
    "/usr/share/sounds/freedesktop/stereo/audio-test-signal.oga",
];

/// What plays it, and the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample(PathBuf, &'static str);

/// `None` when this computer has nothing to play it with. It reads the disk.
pub fn sample() -> Option<Sample> {
    let folders = std::env::var_os("PATH")?;
    let player = std::env::split_paths(&folders)
        .flat_map(|folder| PLAYERS.map(|player| folder.join(player)))
        .find(|player| player.is_file())?;
    let sound = SOUNDS
        .into_iter()
        .find(|sound| Path::new(sound).is_file())?;
    Some(Sample(player, sound))
}

impl Sample {
    /// Until it ends.
    pub fn play(&self) {
        let played = Command::new(&self.0)
            .arg(self.1)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if let Err(error) = played {
            log::warn!("the sound could not be tried: {error}");
        }
    }
}
