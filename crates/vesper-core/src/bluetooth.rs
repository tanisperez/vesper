//! The Bluetooth devices of the computer.

/// The picture of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Headphones,
    Speaker,
    Mouse,
    Keyboard,
    Gamepad,
    Phone,
    Computer,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// How the system calls it.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub connected: bool,
    /// Connecting or disconnecting.
    pub busy: bool,
    /// From 0 to 100, when it says it.
    pub battery: Option<u8>,
}

/// What a device needs to be paired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// The id of the device.
    pub device: String,
    pub code: String,
    /// The user says whether both have the same code. If not, it is written in the device.
    pub confirm: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bluetooth {
    /// Whether the computer has it.
    pub present: bool,
    pub enabled: bool,
    /// The paired ones, by their names.
    pub devices: Vec<Device>,
    /// The others see the computer.
    pub visible: bool,
    /// It is looking for devices.
    pub looking: bool,
    /// The ones around that are not paired, by their names.
    pub near: Vec<Device>,
    pub asks: Option<Ask>,
}

impl Bluetooth {
    pub fn connected(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|device| device.connected)
    }
}
