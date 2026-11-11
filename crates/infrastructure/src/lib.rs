//! Adapters implementing `puppet_application::ports`.
//! OS input adapters will live in `input/{macos,windows,linux}.rs` behind `cfg(target_os)`.

pub mod network;
pub mod persistence;
pub mod system;
