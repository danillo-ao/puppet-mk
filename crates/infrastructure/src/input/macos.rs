//! macOS: CGEventTap capture and CGEventPost injection. Needs Accessibility (granted to the
//! Puppet MK app, which starts the daemon).

use std::{
    cell::RefCell,
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicPtr, Ordering},
    },
    time::{Duration, Instant},
};

use core_foundation::{
    base::{CFType, TCFType},
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    number::CFNumber,
    runloop::{CFRunLoop, kCFRunLoopCommonModes},
    string::{CFString, CFStringRef},
};
use core_graphics::{
    display::{CGDisplay, CGPoint},
    event::{
        CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType,
        CGMouseButton, CallbackResult, EventField, ScrollEventUnit,
    },
    event_source::{CGEventSource, CGEventSourceStateID},
    geometry::CGRect,
    window,
};
use puppet_application::{
    AppError, AppResult,
    session::{CAPS_LOCK, InputEvent},
    switcher::{Captured, Foreground},
};
use puppet_domain::{ClientId, Display, MacosSettings, Modifier, ModifierMap, Point, Rect};

use super::keymap;

/// Marks the events we post, so our own tap never captures them.
const OURS: i64 = 0x0050_4D4B;
const ALPHA_SHIFT: u64 = 0x1_0000;
const NUMERIC_PAD: u64 = 0x20_0000;
const SECONDARY_FN: u64 = 0x80_0000;
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
    fn CGEventSourceFlagsState(state: i32) -> u64;
    fn _CGSDefaultConnection() -> i32;
    fn CGSSetConnectionProperty(cid: i32, target: i32, key: CFStringRef, value: *const c_void) -> i32;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const std::ffi::c_char) -> *const c_void;
    fn IOServiceGetMatchingService(main_port: u32, matching: *const c_void) -> u32;
    fn IOServiceOpen(service: u32, owning_task: u32, kind: u32, connect: *mut u32) -> i32;
    fn IOServiceClose(connect: u32) -> i32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IOHIDSetModifierLockState(handle: u32, selector: i32, state: bool) -> i32;
}

unsafe extern "C" {
    static mach_task_self_: u32;
}

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::System(e.to_string())
}

pub fn prepare() {}

static TAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

pub fn capture(on_event: impl FnMut(Captured) -> bool + 'static) -> AppResult<()> {
    use CGEventType::*;
    let handler = RefCell::new(on_event);
    let callback = |_, ty: CGEventType, ev: &CGEvent| {
        if matches!(ty, TapDisabledByTimeout | TapDisabledByUserInput) {
            // macOS switches a slow tap off; switch it straight back on.
            // SAFETY: TAP holds the live tap's port while the run loop runs.
            unsafe { CGEventTapEnable(TAP.load(Ordering::Relaxed), true) };
            return CallbackResult::Keep;
        }
        if ev.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == OURS || caps_echo(ty, ev) {
            return CallbackResult::Keep;
        }
        match translate(ty, ev) {
            Some(c) if (handler.borrow_mut())(c) => CallbackResult::Drop,
            _ => CallbackResult::Keep,
        }
    };
    let events = vec![
        MouseMoved, LeftMouseDragged, RightMouseDragged, OtherMouseDragged, LeftMouseDown, LeftMouseUp, RightMouseDown,
        RightMouseUp, OtherMouseDown, OtherMouseUp, ScrollWheel, KeyDown, KeyUp, FlagsChanged,
    ];
    // SAFETY: the tap, its callback and the run loop source all live and die on this thread.
    let tap = unsafe {
        CGEventTap::new_unchecked(
            CGEventTapLocation::Session,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            events,
            callback,
        )
    }
    .map_err(|()| err("cannot read the keyboard and mouse: allow Puppet MK in Accessibility"))?;
    TAP.store(tap.mach_port().as_concrete_TypeRef() as *mut c_void, Ordering::Relaxed);
    let source = tap.mach_port().create_runloop_source(0).map_err(|()| err("event tap run loop source"))?;
    // SAFETY: reading an immutable CF constant.
    CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
    tap.enable();
    CFRunLoop::run_current();
    Ok(())
}

fn translate(ty: CGEventType, ev: &CGEvent) -> Option<Captured> {
    use CGEventType::*;
    let field = |f| ev.get_integer_value_field(f);
    let button = |button, pressed| Some(Captured::Input(InputEvent::Button { button, pressed }));
    let other = || field(EventField::MOUSE_EVENT_BUTTON_NUMBER).clamp(2, 7) as u8;
    let keycode = || field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;
    match ty {
        MouseMoved | LeftMouseDragged | RightMouseDragged | OtherMouseDragged => {
            let p = ev.location();
            Some(Captured::Motion {
                at: Point { x: p.x, y: p.y },
                dx: ev.get_double_value_field(EventField::MOUSE_EVENT_DELTA_X),
                dy: ev.get_double_value_field(EventField::MOUSE_EVENT_DELTA_Y),
            })
        }
        LeftMouseDown => button(0, true),
        LeftMouseUp => button(0, false),
        RightMouseDown => button(1, true),
        RightMouseUp => button(1, false),
        OtherMouseDown => button(other(), true),
        OtherMouseUp => button(other(), false),
        ScrollWheel => {
            // Wire unit: 120 per line; trackpads report pixels (ShareMouse `ScrollLineSize` 10).
            let (y, x) = if field(EventField::SCROLL_WHEEL_EVENT_IS_CONTINUOUS) != 0 {
                let px = |f| field(f) as f64 * 12.0;
                (px(EventField::SCROLL_WHEEL_EVENT_POINT_DELTA_AXIS_1), px(EventField::SCROLL_WHEEL_EVENT_POINT_DELTA_AXIS_2))
            } else {
                let lines = |f| field(f) as f64 * 120.0;
                (lines(EventField::SCROLL_WHEEL_EVENT_DELTA_AXIS_1), lines(EventField::SCROLL_WHEEL_EVENT_DELTA_AXIS_2))
            };
            Some(Captured::Input(InputEvent::Scroll { dx: -x, dy: y }))
        }
        KeyDown | KeyUp => {
            let usage = keymap::from_mac(keycode())?;
            Some(Captured::Input(InputEvent::Key { usage, pressed: matches!(ty, KeyDown) }))
        }
        FlagsChanged => {
            let usage = keymap::from_mac(keycode())?;
            // Caps Lock reports each toggle once; the others say up or down in their device bit.
            let pressed = usage == CAPS_LOCK || device_mask(usage).is_some_and(|m| ev.get_flags().bits() & m != 0);
            Some(Captured::Input(InputEvent::Key { usage, pressed }))
        }
        _ => None,
    }
}

/// NX_DEVICE*KEYMASK: left/right bits inside the event flags.
fn device_mask(usage: u16) -> Option<u64> {
    Some(match usage {
        0xE0 => 0x0001,
        0xE1 => 0x0002,
        0xE5 => 0x0004,
        0xE3 => 0x0008,
        0xE7 => 0x0010,
        0xE2 => 0x0020,
        0xE6 => 0x0040,
        0xE4 => 0x2000,
        _ => return None,
    })
}

fn generic_mask(usage: u16) -> u64 {
    match usage {
        0xE1 | 0xE5 => 0x2_0000,
        0xE0 | 0xE4 => 0x4_0000,
        0xE2 | 0xE6 => 0x8_0000,
        0xE3 | 0xE7 => 0x10_0000,
        _ => 0,
    }
}

static HIDDEN: AtomicBool = AtomicBool::new(false);

pub fn grab() {
    if !HIDDEN.swap(true, Ordering::SeqCst) {
        // Lets a background process hide the cursor (ShareMouse and Barrier do the same).
        let key = CFString::from_static_string("SetsCursorInBackground");
        // SAFETY: private but stable SkyLight call; both CF objects outlive it.
        unsafe {
            let cid = _CGSDefaultConnection();
            CGSSetConnectionProperty(cid, cid, key.as_concrete_TypeRef(), CFBoolean::true_value().as_CFTypeRef());
        }
        let _ = CGDisplay::main().hide_cursor();
    }
    let _ = CGDisplay::associate_mouse_and_mouse_cursor_position(false);
}

pub fn release(at: Point) {
    warp(at);
    if HIDDEN.swap(false, Ordering::SeqCst) {
        let _ = CGDisplay::main().show_cursor();
    }
}

/// Move the visible cursor.
pub fn warp(at: Point) {
    let _ = CGDisplay::warp_mouse_cursor_position(CGPoint::new(at.x, at.y));
    // Re-associating also lifts the short input freeze macOS applies after a warp.
    let _ = CGDisplay::associate_mouse_and_mouse_cursor_position(true);
}

pub fn caps_lock() -> bool {
    // SAFETY: plain query.
    unsafe { CGEventSourceFlagsState(CGEventSourceStateID::HIDSystemState as i32) & ALPHA_SHIFT != 0 }
}

/// The Caps Lock state `set_caps_lock` asked for, and when.
static CAPS_SET: Mutex<Option<(bool, Instant)>> = Mutex::new(None);

/// The Caps Lock change our own `set_caps_lock` made, coming back through the tap: taken as a
/// key press while on a puppet it would toggle again, and again.
// shortcut: matched by state within 300 ms, untested whether macOS sends it at all; tag the
// IOKit call's event if a fast double tap on a puppet ever gets lost.
fn caps_echo(ty: CGEventType, ev: &CGEvent) -> bool {
    if !matches!(ty, CGEventType::FlagsChanged)
        || keymap::from_mac(ev.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16) != Some(CAPS_LOCK)
    {
        return false;
    }
    let on = ev.get_flags().bits() & ALPHA_SHIFT != 0;
    CAPS_SET.lock().unwrap().take().is_some_and(|(want, at)| want == on && at.elapsed() < Duration::from_millis(300))
}

/// Through IOHIDSystem, like ShareMouse: posting a Caps Lock key event does not toggle it.
pub fn set_caps_lock(on: bool) {
    if caps_lock() == on {
        return;
    }
    *CAPS_SET.lock().unwrap() = Some((on, Instant::now()));
    // SAFETY: IOKit calls with handles we open and release here; the matching dictionary is
    // consumed by IOServiceGetMatchingService.
    unsafe {
        let service = IOServiceGetMatchingService(0, IOServiceMatching(c"IOHIDSystem".as_ptr()));
        if service == 0 {
            return;
        }
        let mut connect = 0;
        // 1 = kIOHIDParamConnectType; selector 1 = kIOHIDCapsLockState.
        if IOServiceOpen(service, mach_task_self_, 1, &mut connect) == 0 {
            IOHIDSetModifierLockState(connect, 1, on);
            IOServiceClose(connect);
        }
        IOObjectRelease(service);
    }
}

fn screens() -> Vec<Rect> {
    CGDisplay::active_displays().unwrap_or_default().into_iter().map(|id| rect(CGDisplay::new(id).bounds())).collect()
}

fn rect(b: CGRect) -> Rect {
    Rect { x: b.origin.x, y: b.origin.y, w: b.size.width, h: b.size.height }
}

/// The frontmost normal window (layer 0) against the screen it is on.
pub fn foreground() -> Foreground {
    let opts = window::kCGWindowListOptionOnScreenOnly | window::kCGWindowListExcludeDesktopElements;
    let Some(list) = window::copy_window_info(opts, window::kCGNullWindowID) else { return Foreground::default() };
    // SAFETY: CF constants.
    let (layer_key, bounds_key) =
        unsafe { (CFString::wrap_under_get_rule(window::kCGWindowLayer), CFString::wrap_under_get_rule(window::kCGWindowBounds)) };
    for item in list.iter() {
        // SAFETY: CGWindowListCopyWindowInfo returns an array of dictionaries.
        let info: CFDictionary<CFString, CFType> = unsafe { TCFType::wrap_under_get_rule(*item as CFDictionaryRef) };
        if info.find(&layer_key).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_i64()) != Some(0) {
            continue;
        }
        let Some(w) = info.find(&bounds_key).and_then(|v| v.downcast::<CFDictionary>()).and_then(|d| CGRect::from_dict_representation(&d))
        else {
            continue;
        };
        let w = rect(w);
        let Some(s) = screens().into_iter().find(|s| w.x < s.x + s.w && s.x < w.x + w.w && w.y < s.y + s.h && s.y < w.y + w.h)
        else {
            return Foreground::default();
        };
        let full = w.x <= s.x && w.y <= s.y && w.x + w.w >= s.x + s.w && w.y + w.h >= s.y + s.h;
        // shortcut: "maximized" = as wide as the screen and nearly as tall (menu bar, Dock);
        // read the zoom state through Accessibility if this misfires.
        return Foreground { full_screen: full, maximized: !full && w.w >= s.w - 1.0 && w.h >= s.h - 120.0 };
    }
    Foreground::default()
}

/// Names follow what Tauri reported before ("Monitor #<model>"), so saved layouts keep their ids.
pub fn displays(client: &ClientId) -> AppResult<Vec<Display>> {
    let ids = CGDisplay::active_displays().map_err(|e| err(format!("display list failed ({e})")))?;
    let monitors = ids
        .into_iter()
        .map(|id| {
            let d = CGDisplay::new(id);
            let b = rect(d.bounds());
            let px = d.display_mode().map_or(b.w, |m| m.pixel_width() as f64);
            (format!("Monitor #{}", d.model_number()), b, if b.w > 0.0 { px / b.w } else { 1.0 })
        })
        .collect();
    Ok(super::named(client, monitors))
}

/// Replays a master's events. Every event carries the full modifier flags, so Shift works as a
/// modifier in every app (CLAUDE.md quality rule; ShareMouse `CGEventSetFlags`).
pub struct Injector {
    source: CGEventSource,
    tap: CGEventTapLocation,
    map: ModifierMap,
    keys: Vec<u16>,
    buttons: u8,
    pos: CGPoint,
    /// Button, time, place and count of the last press, for double clicks.
    click: (u8, Instant, CGPoint, i64),
}

// SAFETY: CGEventSource is an immutable CF object; creating and posting events from it on any
// one thread at a time is fine (the injector lives behind a Mutex).
unsafe impl Send for Injector {}

impl Injector {
    pub fn new(macos: &MacosSettings) -> AppResult<Self> {
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).map_err(|()| err("event source"))?;
        let pos = CGEvent::new(source.clone()).map(|e| e.location()).unwrap_or(CGPoint::new(0.0, 0.0));
        Ok(Self {
            source,
            tap: tap_for(macos),
            map: macos.modifier_map.clone(),
            keys: Vec::new(),
            buttons: 0,
            pos,
            click: (u8::MAX, Instant::now(), pos, 0),
        })
    }

    pub fn configure(&mut self, macos: &MacosSettings) {
        (self.tap, self.map) = (tap_for(macos), macos.modifier_map.clone());
    }

    /// `x, y`: logical pixels from the top-left of `d` (this machine's own display).
    pub fn move_to(&mut self, d: &Display, x: f64, y: f64) {
        use CGEventType::*;
        let to = CGPoint::new(d.bounds.x + x, d.bounds.y + y);
        let (ty, button) = match self.buttons {
            0 => (MouseMoved, CGMouseButton::Left),
            b if b & 1 != 0 => (LeftMouseDragged, CGMouseButton::Left),
            b if b & 2 != 0 => (RightMouseDragged, CGMouseButton::Right),
            _ => (OtherMouseDragged, CGMouseButton::Center),
        };
        if let Ok(ev) = CGEvent::new_mouse_event(self.source.clone(), ty, to, button) {
            ev.set_double_value_field(EventField::MOUSE_EVENT_DELTA_X, to.x - self.pos.x);
            ev.set_double_value_field(EventField::MOUSE_EVENT_DELTA_Y, to.y - self.pos.y);
            self.pos = to;
            self.post(&ev, 0);
        }
    }

    pub fn input(&mut self, e: InputEvent) {
        match e {
            InputEvent::Button { button, pressed } => self.button(button, pressed),
            InputEvent::Scroll { dx, dy } => {
                // Whole notches scroll by lines like a local wheel; the rest by pixels.
                let (unit, per) =
                    if dx % 120.0 == 0.0 && dy % 120.0 == 0.0 { (ScrollEventUnit::LINE, 120.0) } else { (ScrollEventUnit::PIXEL, 12.0) };
                let (y, x) = ((dy / per).round() as i32, (-dx / per).round() as i32);
                if let Ok(ev) = CGEvent::new_scroll_event(self.source.clone(), unit, 2, y, x, 0) {
                    self.post(&ev, 0);
                }
            }
            InputEvent::Key { usage, pressed } => self.key(remap(usage, &self.map), pressed),
        }
    }

    pub fn release_all(&mut self) {
        for k in self.keys.clone() {
            self.key(k, false);
        }
        for b in 0..8 {
            if self.buttons & (1 << b) != 0 {
                self.button(b, false);
            }
        }
    }

    fn button(&mut self, b: u8, pressed: bool) {
        use CGEventType::*;
        let (down, up, cg) = match b {
            0 => (LeftMouseDown, LeftMouseUp, CGMouseButton::Left),
            1 => (RightMouseDown, RightMouseUp, CGMouseButton::Right),
            _ => (OtherMouseDown, OtherMouseUp, CGMouseButton::Center),
        };
        if pressed {
            let (last, at, p, n) = self.click;
            let near = (p.x - self.pos.x).abs() < 5.0 && (p.y - self.pos.y).abs() < 5.0;
            let n = if last == b && at.elapsed() < DOUBLE_CLICK && near { n + 1 } else { 1 };
            self.click = (b, Instant::now(), self.pos, n);
            self.buttons |= 1 << b.min(7);
        } else {
            self.buttons &= !(1 << b.min(7));
        }
        if let Ok(ev) = CGEvent::new_mouse_event(self.source.clone(), if pressed { down } else { up }, self.pos, cg) {
            ev.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, self.click.3);
            ev.set_integer_value_field(EventField::MOUSE_EVENT_BUTTON_NUMBER, i64::from(b));
            self.post(&ev, 0);
        }
    }

    fn key(&mut self, usage: u16, pressed: bool) {
        let Some(code) = keymap::to_mac(usage) else { return };
        self.keys.retain(|k| *k != usage);
        if pressed {
            self.keys.push(usage);
        }
        let Ok(ev) = CGEvent::new_keyboard_event(self.source.clone(), code, pressed) else { return };
        if device_mask(usage).is_some() {
            ev.set_type(CGEventType::FlagsChanged);
        }
        let extra = match usage {
            0x4F..=0x52 => NUMERIC_PAD | SECONDARY_FN,
            0x3A..=0x45 | 0x68..=0x6F | 0x49..=0x4E => SECONDARY_FN,
            0x53..=0x63 | 0x67 => NUMERIC_PAD,
            _ => 0,
        };
        self.post(&ev, extra);
    }

    fn post(&self, ev: &CGEvent, extra: u64) {
        let mods = self.keys.iter().map(|&k| device_mask(k).unwrap_or(0) | generic_mask(k)).fold(0, |a, b| a | b);
        let caps = if caps_lock() { ALPHA_SHIFT } else { 0 };
        ev.set_flags(CGEventFlags::from_bits_retain(mods | caps | extra));
        ev.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OURS);
        ev.post(self.tap);
    }
}

/// `iohid_simulation` (ShareMouse `HIDSimulation`): post at the HID level, below every app and
/// on the lock screen; off posts into the login session only.
fn tap_for(macos: &MacosSettings) -> CGEventTapLocation {
    if macos.iohid_simulation { CGEventTapLocation::HID } else { CGEventTapLocation::Session }
}

/// Spec 3: a physical modifier acts as the one the user mapped it to; the side is kept.
fn remap(usage: u16, map: &ModifierMap) -> u16 {
    let to = match usage {
        0xE3 | 0xE7 => map.command,
        0xE0 | 0xE4 => map.control,
        0xE2 | 0xE6 => map.option,
        0xE1 | 0xE5 => map.shift,
        _ => return usage,
    };
    let base = match to {
        Modifier::Control => 0xE0,
        Modifier::Shift => 0xE1,
        Modifier::Option => 0xE2,
        Modifier::Command => 0xE3,
    };
    if usage >= 0xE4 { base + 4 } else { base }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_remap_keeps_the_side() {
        let swap = ModifierMap { command: Modifier::Control, control: Modifier::Command, ..Default::default() };
        assert_eq!(remap(0xE3, &swap), 0xE0);
        assert_eq!(remap(0xE4, &swap), 0xE7);
        assert_eq!(remap(0xE1, &swap), 0xE1);
        assert_eq!(remap(0x04, &swap), 0x04);
    }
}
