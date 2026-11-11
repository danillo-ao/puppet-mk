//! Boundaries to the outside world. One trait per capability; each OS gets its own
//! adapter behind the same trait (see docs/architecture.md for the per-OS APIs).

use std::net::SocketAddr;

use puppet_domain::{Client, Peer, Point, Settings};

use crate::AppResult;

pub trait SettingsRepository: Send + Sync {
    fn load(&self) -> AppResult<Settings>;
    fn save(&self, settings: &Settings) -> AppResult<()>;
}

/// What a discovery packet asks of its receiver. Every packet also carries its sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// "I am here" (broadcast every 2 s, or the unicast answer to a probe).
    Announce,
    /// "Answer me with an Announce": manual add by address (spec 3 §3.1).
    Probe,
    /// Master → puppet: restart the service (spec 3 §3.1).
    Restart,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub peer: Peer,
    pub signal: Signal,
    /// Exact source, port included: where a probe's answer must go.
    pub from: SocketAddr,
}

/// Announces this client and reports the others found on the LAN.
pub trait Discovery: Send + Sync {
    fn announce(&self, me: &Client) -> AppResult<()>;
    /// Unicast `signal` from `me` to one address.
    fn send(&self, me: &Client, signal: Signal, to: SocketAddr) -> AppResult<()>;
    /// Blocks up to the adapter's timeout; `None` when nothing arrived.
    fn next(&self) -> AppResult<Option<Heard>>;
}

/// Wire-level input event, OS-neutral. Keys use USB HID usage codes so a Shift pressed on
/// Windows is Shift on macOS (CLAUDE.md quality rule).
#[derive(Debug, Clone, PartialEq)]
pub enum InputEvent {
    MouseMove { dx: f64, dy: f64 },
    MouseAbsolute(Point),
    MouseButton { button: u8, pressed: bool },
    Scroll { dx: f64, dy: f64 },
    Key { hid_usage: u16, pressed: bool },
    CapsLock(bool),
}

/// Master side: grabs the physical devices. While `grab(true)`, local events are
/// swallowed and the cursor is frozen/hidden (ShareMouse: CGEventTap + cursor detach).
/// Windows parks the cursor at the screen centre to keep reading deltas; the adapter must
/// hide it there (spec 4 quality). On `grab(false)` the cursor goes back to the point the
/// switcher hands it (`ReturnPoints`), not to where it was parked.
pub trait InputCapture: Send {
    fn grab(&mut self, exclusive: bool) -> AppResult<()>;
    fn next_event(&mut self) -> AppResult<InputEvent>;
}

/// Puppet side: replays events into the OS.
pub trait InputInjector: Send {
    fn inject(&mut self, event: &InputEvent) -> AppResult<()>;
}
