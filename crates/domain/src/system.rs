//! What the OS reports about this machine for the settings page (spec 5). Read from the OS
//! every time, never stored: the user can change these in System Settings behind our back.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemStatus {
    /// The service (puppet-mkd) is registered to start when the user logs in.
    pub launch_at_login: bool,
    pub lock_screen: LockScreen,
    /// Windows only (None elsewhere): puppet-mkd runs with administrator rights, so focused
    /// administrator windows no longer hide input from it (spec 11).
    pub elevated: Option<bool>,
    /// macOS only; empty elsewhere.
    pub permissions: Vec<Permission>,
}

/// Whether the service keeps working on the lock / login screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LockScreen {
    /// Needs an extra agent the user can install or remove (macOS: LoginWindow LaunchAgent).
    On,
    Off,
    /// Nothing to install: the service keeps running while locked (Linux, evdev/uinput).
    Always,
    /// Not available on this OS yet (Windows needs puppet-mkd as a system service).
    Unsupported,
}

/// What the tray icon shows (spec 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceState {
    /// puppet-mkd is not running: nothing is shared.
    Stopped,
    /// Running, but no session with another client yet.
    Running,
    /// A master controls this puppet, or this master reaches at least one puppet.
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permission {
    pub kind: PermissionKind,
    pub granted: bool,
}

/// The macOS privacy permissions Puppet MK needs (ShareMouse asks for the same two to
/// control input; screen recording and full disk access are for features we do not have).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionKind {
    /// Post input events into other apps (puppet) and read them (master).
    Accessibility,
    /// Read the keyboard and mouse with an event tap (master).
    InputMonitoring,
}
