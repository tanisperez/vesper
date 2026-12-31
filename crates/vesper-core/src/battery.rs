//! What the bar says of the battery.

/// The charge of the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// From 0 to 100.
    pub percent: u8,
    /// Whether it is plugged in.
    pub plugged: bool,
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
        let level = |percent, plugged| Battery { percent, plugged }.level();
        assert_eq!(level(100, false), Level::Full);
        assert_eq!(level(70, false), Level::Medium);
        assert_eq!(level(30, false), Level::Low);
        assert_eq!(level(10, false), Level::Critical);
        assert_eq!(level(5, true), Level::Plugged);
    }
}
