//! The windows of the shell.

mod bar;
mod battery;
mod bluetooth;
mod calendar;
mod captures;
mod choices;
mod clips;
mod desk;
mod faces;
mod field;
mod finder;
mod gate;
mod hint;
mod hinted;
mod launcher;
mod levels;
mod menu;
mod notices;
mod pager;
mod panel;
mod pick;
mod service;
mod settings;
mod sound;
mod start;
mod tasks;
mod toasts;
mod wallpaper;
mod wifi;

use gpui_kit::{App, Entity, Global};
use vesper_core::bar::Part;

pub use bar::{Bar, window_options};
pub use captures::CaptureView;
pub use choices::Choices;
pub use clips::ClipsWindow;
pub use desk::Desk;
pub use faces::Faces;
pub use gate::{Entered, GateView, State as GateState, face, keyboard as gate_keyboard};
pub use launcher::Launcher;
pub use levels::Levels;
pub use service::Service;
pub use sound::{mute, step as step_volume};
pub use start::Start;
pub use tasks::{FILES, MONITOR, Tasks, big_icon_pixels, find, icon_pixels, in_bar, shortcut};
pub use toasts::Toasts;

pub type Power = Service<vesper_core::battery::Power, vesper_system::power::Request>;

pub type Wifi = Service<vesper_core::wifi::Wifi, vesper_system::wifi::Request>;
pub type Bluetooth = Service<vesper_core::bluetooth::Bluetooth, vesper_system::bluetooth::Request>;
pub type Network = Service<vesper_core::network::Network, vesper_system::network::Request>;
pub type Notices = Service<vesper_core::notices::Notices, vesper_system::notices::Request>;
pub type Sound = Service<vesper_core::sound::Sound, vesper_system::sound::Request>;

/// What the bars of all the screens share.
#[derive(Clone)]
pub struct Shared {
    pub tasks: Entity<Tasks>,
    pub start: Entity<Start>,
    pub power: Entity<Power>,
    pub sound: Entity<Sound>,
    pub wifi: Entity<Wifi>,
    pub bluetooth: Entity<Bluetooth>,
    pub notices: Entity<Notices>,
    pub faces: Entity<Faces>,
}

impl Global for Shared {}

impl Shared {
    /// Whether the computer has what an icon of the system shows.
    pub fn has(&self, part: Part, cx: &App) -> bool {
        match part {
            Part::Keyboard => crate::desktop::layouts(cx).0.len() > 1,
            Part::Wifi => self.wifi.read(cx).state.present,
            Part::Bluetooth => self.bluetooth.read(cx).state.present,
            Part::Sound => self.sound.read(cx).state.output.is_some(),
            Part::Battery => self.power.read(cx).state.battery.is_some(),
            // Another program may have them.
            Part::Notices => self.notices.read(cx).state.present,
        }
    }
}
