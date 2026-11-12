//! One table for every key: USB HID usage (the wire format), `KeyboardEvent.code` (how
//! shortcuts are stored), macOS virtual keycode, Windows set-1 scancode (0xE0xx =
//! extended) and Linux evdev keycode. A key missing on an OS has `NONE` there.

const NONE: u16 = 0xFFFF;

/// (code, hid usage, macOS keycode, Windows scancode, Linux evdev keycode)
const KEYS: &[(&str, u16, u16, u16, u16)] = &[
    ("KeyA", 0x04, 0x00, 0x1E, 30),
    ("KeyB", 0x05, 0x0B, 0x30, 48),
    ("KeyC", 0x06, 0x08, 0x2E, 46),
    ("KeyD", 0x07, 0x02, 0x20, 32),
    ("KeyE", 0x08, 0x0E, 0x12, 18),
    ("KeyF", 0x09, 0x03, 0x21, 33),
    ("KeyG", 0x0A, 0x05, 0x22, 34),
    ("KeyH", 0x0B, 0x04, 0x23, 35),
    ("KeyI", 0x0C, 0x22, 0x17, 23),
    ("KeyJ", 0x0D, 0x26, 0x24, 36),
    ("KeyK", 0x0E, 0x28, 0x25, 37),
    ("KeyL", 0x0F, 0x25, 0x26, 38),
    ("KeyM", 0x10, 0x2E, 0x32, 50),
    ("KeyN", 0x11, 0x2D, 0x31, 49),
    ("KeyO", 0x12, 0x1F, 0x18, 24),
    ("KeyP", 0x13, 0x23, 0x19, 25),
    ("KeyQ", 0x14, 0x0C, 0x10, 16),
    ("KeyR", 0x15, 0x0F, 0x13, 19),
    ("KeyS", 0x16, 0x01, 0x1F, 31),
    ("KeyT", 0x17, 0x11, 0x14, 20),
    ("KeyU", 0x18, 0x20, 0x16, 22),
    ("KeyV", 0x19, 0x09, 0x2F, 47),
    ("KeyW", 0x1A, 0x0D, 0x11, 17),
    ("KeyX", 0x1B, 0x07, 0x2D, 45),
    ("KeyY", 0x1C, 0x10, 0x15, 21),
    ("KeyZ", 0x1D, 0x06, 0x2C, 44),
    ("Digit1", 0x1E, 0x12, 0x02, 2),
    ("Digit2", 0x1F, 0x13, 0x03, 3),
    ("Digit3", 0x20, 0x14, 0x04, 4),
    ("Digit4", 0x21, 0x15, 0x05, 5),
    ("Digit5", 0x22, 0x17, 0x06, 6),
    ("Digit6", 0x23, 0x16, 0x07, 7),
    ("Digit7", 0x24, 0x1A, 0x08, 8),
    ("Digit8", 0x25, 0x1C, 0x09, 9),
    ("Digit9", 0x26, 0x19, 0x0A, 10),
    ("Digit0", 0x27, 0x1D, 0x0B, 11),
    ("Enter", 0x28, 0x24, 0x1C, 28),
    ("Escape", 0x29, 0x35, 0x01, 1),
    ("Backspace", 0x2A, 0x33, 0x0E, 14),
    ("Tab", 0x2B, 0x30, 0x0F, 15),
    ("Space", 0x2C, 0x31, 0x39, 57),
    ("Minus", 0x2D, 0x1B, 0x0C, 12),
    ("Equal", 0x2E, 0x18, 0x0D, 13),
    ("BracketLeft", 0x2F, 0x21, 0x1A, 26),
    ("BracketRight", 0x30, 0x1E, 0x1B, 27),
    ("Backslash", 0x31, 0x2A, 0x2B, 43),
    ("Semicolon", 0x33, 0x29, 0x27, 39),
    ("Quote", 0x34, 0x27, 0x28, 40),
    ("Backquote", 0x35, 0x32, 0x29, 41),
    ("Comma", 0x36, 0x2B, 0x33, 51),
    ("Period", 0x37, 0x2F, 0x34, 52),
    ("Slash", 0x38, 0x2C, 0x35, 53),
    ("CapsLock", 0x39, 0x39, 0x3A, 58),
    ("F1", 0x3A, 0x7A, 0x3B, 59),
    ("F2", 0x3B, 0x78, 0x3C, 60),
    ("F3", 0x3C, 0x63, 0x3D, 61),
    ("F4", 0x3D, 0x76, 0x3E, 62),
    ("F5", 0x3E, 0x60, 0x3F, 63),
    ("F6", 0x3F, 0x61, 0x40, 64),
    ("F7", 0x40, 0x62, 0x41, 65),
    ("F8", 0x41, 0x64, 0x42, 66),
    ("F9", 0x42, 0x65, 0x43, 67),
    ("F10", 0x43, 0x6D, 0x44, 68),
    ("F11", 0x44, 0x67, 0x57, 87),
    ("F12", 0x45, 0x6F, 0x58, 88),
    ("PrintScreen", 0x46, NONE, 0xE037, 99),
    ("ScrollLock", 0x47, NONE, 0x46, 70),
    ("Insert", 0x49, 0x72, 0xE052, 110),
    ("Home", 0x4A, 0x73, 0xE047, 102),
    ("PageUp", 0x4B, 0x74, 0xE049, 104),
    ("Delete", 0x4C, 0x75, 0xE053, 111),
    ("End", 0x4D, 0x77, 0xE04F, 107),
    ("PageDown", 0x4E, 0x79, 0xE051, 109),
    ("ArrowRight", 0x4F, 0x7C, 0xE04D, 106),
    ("ArrowLeft", 0x50, 0x7B, 0xE04B, 105),
    ("ArrowDown", 0x51, 0x7D, 0xE050, 108),
    ("ArrowUp", 0x52, 0x7E, 0xE048, 103),
    ("NumLock", 0x53, 0x47, 0xE045, 69),
    ("NumpadDivide", 0x54, 0x4B, 0xE035, 98),
    ("NumpadMultiply", 0x55, 0x43, 0x37, 55),
    ("NumpadSubtract", 0x56, 0x4E, 0x4A, 74),
    ("NumpadAdd", 0x57, 0x45, 0x4E, 78),
    ("NumpadEnter", 0x58, 0x4C, 0xE01C, 96),
    ("Numpad1", 0x59, 0x53, 0x4F, 79),
    ("Numpad2", 0x5A, 0x54, 0x50, 80),
    ("Numpad3", 0x5B, 0x55, 0x51, 81),
    ("Numpad4", 0x5C, 0x56, 0x4B, 75),
    ("Numpad5", 0x5D, 0x57, 0x4C, 76),
    ("Numpad6", 0x5E, 0x58, 0x4D, 77),
    ("Numpad7", 0x5F, 0x59, 0x47, 71),
    ("Numpad8", 0x60, 0x5B, 0x48, 72),
    ("Numpad9", 0x61, 0x5C, 0x49, 73),
    ("Numpad0", 0x62, 0x52, 0x52, 82),
    ("NumpadDecimal", 0x63, 0x41, 0x53, 83),
    ("IntlBackslash", 0x64, 0x0A, 0x56, 86),
    ("ContextMenu", 0x65, NONE, 0xE05D, 127),
    ("NumpadEqual", 0x67, 0x51, 0x59, 117),
    ("F13", 0x68, 0x69, 0x64, 183),
    ("F14", 0x69, 0x6B, 0x65, 184),
    ("F15", 0x6A, 0x71, 0x66, 185),
    ("F16", 0x6B, 0x6A, 0x67, 186),
    ("F17", 0x6C, 0x40, 0x68, 187),
    ("F18", 0x6D, 0x4F, 0x69, 188),
    ("F19", 0x6E, 0x50, 0x6A, 189),
    ("F20", 0x6F, 0x5A, 0x6B, 190),
    ("AudioVolumeMute", 0x7F, 0x4A, 0xE020, 113),
    ("AudioVolumeUp", 0x80, 0x48, 0xE030, 115),
    ("AudioVolumeDown", 0x81, 0x49, 0xE02E, 114),
    ("IntlRo", 0x87, 0x5E, 0x73, 89),
    ("IntlYen", 0x89, 0x5D, 0x7D, 124),
    ("Lang1", 0x90, 0x68, 0xF2, 122),
    ("Lang2", 0x91, 0x66, 0xF1, 123),
    ("ControlLeft", 0xE0, 0x3B, 0x1D, 29),
    ("ShiftLeft", 0xE1, 0x38, 0x2A, 42),
    ("AltLeft", 0xE2, 0x3A, 0x38, 56),
    ("MetaLeft", 0xE3, 0x37, 0xE05B, 125),
    ("ControlRight", 0xE4, 0x3E, 0xE01D, 97),
    ("ShiftRight", 0xE5, 0x3C, 0x36, 54),
    ("AltRight", 0xE6, 0x3D, 0xE038, 100),
    ("MetaRight", 0xE7, 0x36, 0xE05C, 126),
];

/// `KeyboardEvent.code` → HID usage (shortcuts and the panic key).
pub fn usage_of(code: &str) -> Option<u16> {
    KEYS.iter().find(|k| k.0 == code).map(|k| k.1)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn from_mac(keycode: u16) -> Option<u16> {
    KEYS.iter().find(|k| k.2 == keycode).map(|k| k.1)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn to_mac(usage: u16) -> Option<u16> {
    KEYS.iter().find(|k| k.1 == usage && k.2 != NONE).map(|k| k.2)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn from_windows(scancode: u16) -> Option<u16> {
    KEYS.iter().find(|k| k.3 == scancode).map(|k| k.1)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn to_windows(usage: u16) -> Option<u16> {
    KEYS.iter().find(|k| k.1 == usage && k.3 != NONE).map(|k| k.3)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn from_linux(code: u16) -> Option<u16> {
    KEYS.iter().find(|k| k.4 == code).map(|k| k.1)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn to_linux(usage: u16) -> Option<u16> {
    KEYS.iter().find(|k| k.1 == usage).map(|k| k.4)
}

/// Every evdev keycode in the table (the uinput keyboard declares them).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn linux_codes() -> impl Iterator<Item = u16> {
    KEYS.iter().map(|k| k.4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_no_duplicates_and_round_trips() {
        for (i, a) in KEYS.iter().enumerate() {
            for b in &KEYS[i + 1..] {
                assert!(a.0 != b.0 && a.1 != b.1, "{} / {}", a.0, b.0);
                assert!(a.2 == NONE || a.2 != b.2, "mac {} / {}", a.0, b.0);
                assert!(a.3 == NONE || a.3 != b.3, "win {} / {}", a.0, b.0);
                assert!(a.4 != b.4, "linux {} / {}", a.0, b.0);
            }
        }
        let shift = usage_of("ShiftLeft").unwrap();
        assert_eq!((to_mac(shift), to_windows(shift)), (Some(0x38), Some(0x2A)));
        assert_eq!(from_windows(0x2A).and_then(to_mac).and_then(from_mac), Some(shift));
        assert_eq!(to_mac(usage_of("PrintScreen").unwrap()), None);
        assert_eq!(to_linux(shift), Some(42));
        assert_eq!(from_linux(54), usage_of("ShiftRight"));
    }
}
