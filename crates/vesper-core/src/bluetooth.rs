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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bluetooth {
    /// Whether the computer has it.
    pub present: bool,
    pub enabled: bool,
    /// The paired ones, by their names.
    pub devices: Vec<Device>,
}

impl Bluetooth {
    pub fn connected(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|device| device.connected)
    }
}
