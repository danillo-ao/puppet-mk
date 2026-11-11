//! What master and puppet say to each other over a session (TCP on `session_port`).

use puppet_domain::{Client, DisplayId, SharedSettings};
use serde::{Deserialize, Serialize};

/// HID usage of Caps Lock. It travels as `Msg::CapsLock(state)`, never as a key, so the
/// puppet can honour its own `sync_caps_lock`.
pub const CAPS_LOCK: u16 = 0x39;

/// A physical input event, OS-neutral. Keys are USB HID usages (page 7), so Shift pressed on
/// Windows is Shift on macOS (CLAUDE.md quality rule).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum InputEvent {
    /// 0 left, 1 right, 2 middle, 3 back, 4 forward.
    Button { button: u8, pressed: bool },
    /// 120 = one wheel notch (Windows `WHEEL_DELTA`); positive = up / right.
    Scroll { dx: f64, dy: f64 },
    Key { usage: u16, pressed: bool },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Msg {
    /// First message both ways.
    Hello(Client),
    /// The cursor arrives on the receiver's `display`; `x, y` are logical pixels from that
    /// display's top-left, so each OS maps them to its own coordinates and scale.
    Enter { display: DisplayId, x: f64, y: f64, caps_lock: bool },
    MoveTo { display: DisplayId, x: f64, y: f64 },
    Input(InputEvent),
    CapsLock(bool),
    /// The cursor left the receiver: release whatever is still held.
    Leave,
    Clipboard(String),
    Sync { version: u64, settings: SharedSettings },
}
