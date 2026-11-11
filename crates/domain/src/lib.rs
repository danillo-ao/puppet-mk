//! Puppet MK domain. Pure types and invariants; this crate must never depend on I/O,
//! OS APIs or the network. Every other crate depends on it, never the reverse.

pub mod client;
pub mod display;
pub mod settings;

pub use client::{Client, ClientId, Mode, Os};
pub use display::{Display, DisplayId, Edge, Layout, Point, Profile, Rect};
pub use settings::{ClientSettings, GeneralSettings, MacosSettings, NetworkSettings, Settings};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DomainError {
    #[error("only one master is allowed on the LAN (already: {0})")]
    MasterAlreadyDefined(ClientId),
}
