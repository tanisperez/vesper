//! The windows of the shell.

mod bar;
mod battery;
mod calendar;
mod panel;
mod service;
mod sound;
mod tasks;

use gpui_kit::Entity;

pub use bar::{Bar, window_options};
pub use service::Service;
pub use tasks::{Tasks, shortcut};

pub type Power = Service<vesper_core::battery::Power, vesper_system::power::Request>;

pub type Sound = Service<vesper_core::sound::Sound, vesper_system::sound::Request>;

/// What the bars of all the screens share.
#[derive(Clone)]
pub struct Shared {
    pub tasks: Entity<Tasks>,
    pub power: Entity<Power>,
    pub sound: Entity<Sound>,
}
