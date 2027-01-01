//! What the Vesper shell reads from the computer and asks it to do. Everything here may touch the
//! disk: call it outside of the UI thread. No `gpui`.
//!
//! What changes by itself is a service with a `run`: it sends its state each time it is another and
//! receives requests.

pub mod account;
pub mod applications;
pub mod bluetooth;
pub mod brightness;
mod bus;
pub mod captures;
pub mod computer;
pub mod defaults;
pub mod desktop;
pub mod layouts;
pub mod login;
pub mod looks;
pub mod network;
pub mod notices;
pub mod password;
pub mod pictures;
pub mod players;
pub mod power;
pub mod printers;
pub mod recents;
pub mod session;
pub mod sound;
pub mod startup;
pub mod test_sound;
pub mod wifi;
