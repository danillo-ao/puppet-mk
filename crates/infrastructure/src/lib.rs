//! Adapters implementing `puppet_application::ports`, plus the OS input, clipboard and
//! session transport the daemon wires together.

pub mod clipboard;
pub mod input;
pub mod network;
pub mod persistence;
pub mod system;
