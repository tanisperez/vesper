//! What the bar says of the battery and the energy.

use std::time::Duration;

/// The charge of the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// From 0 to 100.
    pub percent: u8,
    /// Whether it is plugged in.
    pub plugged: bool,
    /// Until it is empty, or full when it charges. `None` while it is not known.
    pub left: Option<Duration>,
}

/// How the computer spends its energy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Saver,
    Balanced,
    Performance,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Saver, Mode::Balanced, Mode::Performance];
}

/// The energy of the computer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Power {
    /// `None` when it has none.
    pub battery: Option<Battery>,
    /// The modes that it offers, maybe none.
    pub modes: Vec<Mode>,
    pub mode: Option<Mode>,
    /// The percentage where the battery stops charging. `None` when it cannot be chosen.
    pub limit: Option<u8>,
    /// Whether the computer has a lid.
    pub lid: bool,
    /// Whether the light of its screen can be changed.
    pub light: bool,
}

/// The picture for a charge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Plugged,
    Full,
    Medium,
    Low,
    /// The computer is about to turn off.
    Critical,
}

/// From here down, the battery asks for attention.
const CRITICAL: u8 = 10;
const LOW: u8 = 30;
const MEDIUM: u8 = 70;

impl Battery {
    pub fn level(self) -> Level {
        match self.percent {
            _ if self.plugged => Level::Plugged,
            percent if percent <= CRITICAL => Level::Critical,
            percent if percent <= LOW => Level::Low,
            percent if percent <= MEDIUM => Level::Medium,
            _ => Level::Full,
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_level_follows_the_charge() {
        let level = |percent, plugged| {
            let left = None;
            Battery {
                percent,
                plugged,
                left,
            }
            .level()
        };
        assert_eq!(level(100, false), Level::Full);
        assert_eq!(level(70, false), Level::Medium);
        assert_eq!(level(30, false), Level::Low);
        assert_eq!(level(10, false), Level::Critical);
        assert_eq!(level(5, true), Level::Plugged);
    }
}
