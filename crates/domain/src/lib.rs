//! Puppet MK domain. Pure types and invariants; this crate must never depend on I/O,
//! OS APIs or the network. Every other crate depends on it, never the reverse.

pub mod client;
pub mod display;
pub mod network;
pub mod settings;
pub mod system;

pub use client::{Client, ClientId, Mode, Os};
pub use display::{Display, DisplayId, DisplaySettings, Edge, Layout, Point, Profile, Rect, ReturnPoints, Zone, ZoneKind};
pub use network::{NetworkInterface, Peer, allowed_interfaces};
pub use settings::{
    ClientSettings, GeneralSettings, MAX_FILE_TRANSFER_MB, MAX_PANIC_COUNT, MacosSettings, Modifier, ModifierMap,
    NetworkSettings, PanicKey, PreventSwitch, Settings, SharedSettings, Shortcuts, SwitchContext, UpdateSettings,
};
pub use system::{LockScreen, Permission, PermissionKind, ServiceState, SystemStatus};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DomainError {
    /// Carries the existing master's machine name, for the error shown to the user.
    #[error("only one master is allowed on the LAN; {0} is already the master")]
    MasterAlreadyDefined(String),
    #[error("the file transfer limit must be between 1 and {0} MB")]
    FileTransferLimit(u32),
    #[error("only the master manages puppets")]
    NotMaster,
    /// Carries the machine name, for the error shown to the user.
    #[error("{0} is not a puppet")]
    NotAPuppet(String),
    #[error("that puppet is not in the list")]
    UnknownPuppet,
    #[error("that display is not in the layout")]
    UnknownDisplay,
    #[error("only puppet displays can be turned off")]
    OwnDisplay,
    #[error("zones must lie on the display and not overlap")]
    InvalidZones,
    #[error("a profile needs a name")]
    ProfileName,
    #[error("that profile does not exist")]
    UnknownProfile,
    #[error("the profile is locked: unlock it to change the arrangement")]
    ProfileLocked,
    #[error("{0} is not a valid shortcut: it needs at least one modifier and one key")]
    Shortcut(String),
    #[error("{0} is already used by another shortcut")]
    ShortcutInUse(String),
    #[error("the panic key must be a single key")]
    PanicKey,
    #[error("the panic key must be pressed between 1 and {0} times")]
    PanicCount(u8),
    #[error("ports must be between 1024 and 65535 and differ from each other")]
    NetworkPorts,
}
