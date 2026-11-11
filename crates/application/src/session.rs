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
    /// Spec 8: an image or files copied with `file_transfer` on. `size` bytes follow in
    /// `ClipboardChunk`s with the same `id`; a new `id` replaces an unfinished transfer.
    ClipboardData { id: u64, kind: ClipKind, size: u64 },
    ClipboardChunk {
        id: u64,
        #[serde(with = "b64")]
        data: Vec<u8>,
    },
    Sync { version: u64, settings: SharedSettings },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipKind {
    /// A PNG.
    Image,
    /// Names and sizes; the bytes come one file after the other, in this order.
    Files(Vec<(String, u64)>),
}

/// Bytes as base64: a JSON array of numbers would triple a file's size on the wire.
mod b64 {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        STANDARD.decode(String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}
