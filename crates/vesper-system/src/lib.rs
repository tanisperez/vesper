//! What the Vesper shell reads from the computer and asks it to do. Everything here may touch the
//! disk: call it outside of the UI thread. No `gpui`.

pub mod applications;
pub mod power;
