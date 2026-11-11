//! Boundaries to the outside world. One trait per capability; each OS gets its own
//! adapter behind the same trait (see docs/architecture.md for the per-OS APIs).

use puppet_domain::{Client, Point, Settings};

use crate::AppResult;

pub trait SettingsRepository: Send + Sync {
    fn load(&self) -> AppResult<Settings>;
    fn save(&self, settings: &Settings) -> AppResult<()>;
}

/// Announces this client and reports the others found on the LAN.
pub trait Discovery: Send + Sync {
    fn announce(&self, me: &Client) -> AppResult<()>;
    /// Blocks up to the adapter's timeout; `None` when nothing arrived.
    fn next_peer(&self) -> AppResult<Option<Client>>;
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
pub trait InputCapture: Send {
    fn grab(&mut self, exclusive: bool) -> AppResult<()>;
    fn next_event(&mut self) -> AppResult<InputEvent>;
}

/// Puppet side: replays events into the OS.
pub trait InputInjector: Send {
    fn inject(&mut self, event: &InputEvent) -> AppResult<()>;
}
