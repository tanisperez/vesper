//! What sounds, where and how loud.

/// How much a step of the wheel changes the volume.
const STEP: u8 = 5;
/// The most that Vesper asks for. Other programs may go over it.
pub const MAX: u8 = 100;

/// Where the sound comes out, or in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    Speakers,
    Headphones,
    /// A monitor or a television.
    Screen,
    #[default]
    Other,
}

/// How loud something is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Volume {
    /// 100 is what the sound card calls normal, and it may be more.
    pub percent: u8,
    pub muted: bool,
}

/// The picture for a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loudness {
    Muted,
    Low,
    High,
}

impl Volume {
    pub fn loudness(self) -> Loudness {
        match self.percent {
            _ if self.muted => Loudness::Muted,
            0 => Loudness::Muted,
            percent if percent < 50 => Loudness::Low,
            _ => Loudness::High,
        }
    }

    /// The volume after a step of the wheel, on the steps and never over [`MAX`]. One that another program
    /// put higher does not go up.
    pub fn step(self, up: bool) -> u8 {
        if up {
            let next = (self.percent / STEP).saturating_add(1).saturating_mul(STEP);
            next.min(MAX.max(self.percent))
        } else {
            (self.percent.saturating_sub(1) / STEP) * STEP
        }
    }
}

/// A place where the sound can come out, or in: a sound card, or one of its connectors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// How the sound server calls the card.
    pub device: String,
    pub port: Option<String>,
    pub name: String,
    pub kind: Kind,
    /// Whether it is the one in use.
    pub active: bool,
}

/// The card in use for one direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub volume: Volume,
    /// From 0, all at the left, to 100. `None` when it has not two channels.
    pub balance: Option<u8>,
}

/// An application that makes sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Application {
    /// One for each of its sounds. A browser has one for each tab.
    pub streams: Vec<u32>,
    pub name: String,
    /// The program, to look for its icon.
    pub program: Option<String>,
    /// The one of its loudest sound.
    pub volume: Volume,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sound {
    /// `None` when the computer has no sound.
    pub output: Option<Device>,
    pub outputs: Vec<Output>,
    pub input: Option<Device>,
    /// The places where it can come in.
    pub inputs: Vec<Output>,
    pub applications: Vec<Application>,
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn volume(percent: u8) -> Volume {
        Volume {
            percent,
            muted: false,
        }
    }

    #[test]
    fn the_wheel_goes_by_steps() {
        assert_eq!((volume(40).step(true), volume(40).step(false)), (45, 35));
        assert_eq!((volume(42).step(true), volume(42).step(false)), (45, 40));
        assert_eq!((volume(98).step(true), volume(0).step(false)), (100, 0));
        assert_eq!(
            (volume(130).step(true), volume(130).step(false)),
            (130, 125)
        );
        assert_eq!(volume(255).step(true), 255);
    }

    #[test]
    fn silence_is_silence() {
        let muted = Volume {
            percent: 80,
            muted: true,
        };
        assert_eq!(muted.loudness(), Loudness::Muted);
        assert_eq!(volume(0).loudness(), Loudness::Muted);
        assert_eq!(volume(49).loudness(), Loudness::Low);
        assert_eq!(volume(50).loudness(), Loudness::High);
    }
}
