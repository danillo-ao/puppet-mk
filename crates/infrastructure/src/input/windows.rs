//! Windows: low-level hooks capture, SendInput injection with scancodes (so Shift is a real
//! modifier). While a puppet is controlled the cursor is parked mid-screen and hidden (spec 4
//! quality). Coordinates: the process is per-monitor DPI aware, so the OS speaks physical
//! pixels; `Display.bounds` are those divided by the monitor's scale.

use std::{
    cell::{Cell, RefCell},
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::{
        LazyLock,
        atomic::{AtomicBool, AtomicI32, Ordering::SeqCst},
        mpsc::{Sender, channel},
    },
};

use puppet_application::{
    AppError, AppResult,
    session::{CAPS_LOCK, InputEvent},
    switcher::{Captured, Foreground},
};
use puppet_domain::{ClientId, Display, MacosSettings, Point, Rect};
use windows_sys::{
    Win32::{
        Foundation::{LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW,
            MonitorFromPoint, MonitorFromWindow,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{
                GetKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
                KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC_EX, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
                MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
                MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
                MapVirtualKeyW, SendInput, VK_CAPITAL, VK_RSHIFT,
            },
            WindowsAndMessaging::{
                CallNextHookEx, CreateCursor, DispatchMessageW, GetClassNameW, GetCursorPos, GetDesktopWindow,
                GetForegroundWindow, GetMessageW, GetShellWindow, GetSystemMetrics, GetWindowRect, IsZoomed, KBDLLHOOKSTRUCT,
                LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, OCR_APPSTARTING, OCR_CROSS,
                OCR_HAND, OCR_HELP, OCR_IBEAM, OCR_NO, OCR_NORMAL, OCR_SIZEALL, OCR_SIZENESW, OCR_SIZENS, OCR_SIZENWSE, OCR_SIZEWE,
                OCR_UP, OCR_WAIT, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
                SM_YVIRTUALSCREEN, SPI_SETCURSORS, SetCursorPos, SetSystemCursor, SetWindowsHookExW, SystemParametersInfoW,
                TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_LBUTTONDOWN, WM_LBUTTONUP,
                WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
                WM_XBUTTONDOWN, WM_XBUTTONUP, XBUTTON1, XBUTTON2,
            },
        },
    },
    core::BOOL,
};

use super::keymap;

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::System(e.to_string())
}

/// Before anything else: physical coordinates everywhere, and visible cursors in case a
/// previous run died while they were hidden.
pub fn prepare() {
    // SAFETY: plain calls without pointers we own.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    restore_cursors();
}

struct Hook {
    on_event: Box<dyn FnMut(Captured) -> bool>,
    caps_down: bool,
    /// The Caps Lock press went through to Windows, so its release must too.
    caps_native: bool,
}

thread_local! {
    static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
    /// Some while the hook handles a Caps Lock press; true once `set_caps_lock` asked to toggle.
    static CAPS_PRESS: Cell<Option<bool>> = const { Cell::new(None) };
}
static GRABBED: AtomicBool = AtomicBool::new(false);
/// Where the cursor is parked while grabbed, and the last local position (physical).
static PARK: (AtomicI32, AtomicI32) = (AtomicI32::new(0), AtomicI32::new(0));
static LAST: (AtomicI32, AtomicI32) = (AtomicI32::new(0), AtomicI32::new(0));

pub fn capture(on_event: impl FnMut(Captured) -> bool + 'static) -> AppResult<()> {
    HOOK.set(Some(Hook { on_event: Box::new(on_event), caps_down: false, caps_native: false }));
    // SAFETY: hooks are installed and removed on this thread, which pumps their messages.
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        set_last(p);
        let module = GetModuleHandleW(null());
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
        let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0);
        if mouse.is_null() || keyboard.is_null() {
            return Err(err("cannot hook the keyboard and mouse"));
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnhookWindowsHookEx(mouse);
        UnhookWindowsHookEx(keyboard);
    }
    Ok(())
}

fn set_last(p: POINT) {
    LAST.0.store(p.x, SeqCst);
    LAST.1.store(p.y, SeqCst);
}

fn dispatch(ev: Captured) -> bool {
    HOOK.with_borrow_mut(|h| h.as_mut().is_some_and(|h| (h.on_event)(ev)))
}

fn scale_at(p: POINT) -> f64 {
    // SAFETY: plain queries.
    unsafe { monitor_scale(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)) }
}

unsafe fn monitor_scale(m: HMONITOR) -> f64 {
    let (mut x, mut y) = (96, 96);
    // SAFETY: out-pointers to locals.
    unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    f64::from(x.max(1)) / 96.0
}

unsafe extern "system" fn mouse_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: for WH_MOUSE_LL, l points to an MSLLHOOKSTRUCT for the duration of the call.
    let info = unsafe { &*(l as *const MSLLHOOKSTRUCT) };
    if code < 0 || info.flags & LLMHF_INJECTED != 0 {
        return unsafe { CallNextHookEx(null_mut(), code, w, l) };
    }
    let data = (info.mouseData >> 16) as u16;
    let button = |button, pressed| Some(Captured::Input(InputEvent::Button { button, pressed }));
    let ev = match w as u32 {
        WM_MOUSEMOVE => {
            let p = info.pt;
            let scale = scale_at(p);
            // Grabbed: the cursor stays parked (the move is swallowed), so the offset from the
            // parking spot is the motion.
            let from = if GRABBED.load(SeqCst) { &PARK } else { &LAST };
            let (dx, dy) = (p.x - from.0.load(SeqCst), p.y - from.1.load(SeqCst));
            set_last(p);
            Some(Captured::Motion {
                at: Point { x: f64::from(p.x) / scale, y: f64::from(p.y) / scale },
                dx: f64::from(dx) / scale,
                dy: f64::from(dy) / scale,
            })
        }
        WM_LBUTTONDOWN => button(0, true),
        WM_LBUTTONUP => button(0, false),
        WM_RBUTTONDOWN => button(1, true),
        WM_RBUTTONUP => button(1, false),
        WM_MBUTTONDOWN => button(2, true),
        WM_MBUTTONUP => button(2, false),
        WM_XBUTTONDOWN | WM_XBUTTONUP => button(if data == XBUTTON1 { 3 } else { 4 }, w as u32 == WM_XBUTTONDOWN),
        WM_MOUSEWHEEL => Some(Captured::Input(InputEvent::Scroll { dx: 0.0, dy: f64::from(data as i16) })),
        WM_MOUSEHWHEEL => Some(Captured::Input(InputEvent::Scroll { dx: f64::from(data as i16), dy: 0.0 })),
        _ => None,
    };
    if ev.is_some_and(dispatch) { 1 } else { unsafe { CallNextHookEx(null_mut(), code, w, l) } }
}

unsafe extern "system" fn keyboard_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: for WH_KEYBOARD_LL, l points to a KBDLLHOOKSTRUCT for the duration of the call.
    let info = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
    if code < 0 || info.flags & LLKHF_INJECTED != 0 {
        return unsafe { CallNextHookEx(null_mut(), code, w, l) };
    }
    let pressed = info.flags & LLKHF_UP == 0;
    let scan = match info.scanCode as u16 {
        // Some keyboards and remote tools send no scancode; derive it (0xE0xx for extended).
        0 => (unsafe { MapVirtualKeyW(info.vkCode, MAPVK_VK_TO_VSC_EX) }) as u16,
        // Right Shift comes flagged extended but is not (0xE036 is no key), so it was lost.
        s if info.flags & LLKHF_EXTENDED != 0 && info.vkCode != u32::from(VK_RSHIFT) => s | 0xE000,
        s => s,
    };
    let swallow = keymap::from_windows(scan).is_some_and(|usage| {
        HOOK.with_borrow_mut(|h| {
            let Some(h) = h else { return false };
            // A held Caps Lock auto-repeats; it toggles once.
            if usage == CAPS_LOCK {
                let repeat = pressed && h.caps_down;
                h.caps_down = pressed;
                if repeat {
                    return GRABBED.load(SeqCst);
                }
                if !pressed && std::mem::take(&mut h.caps_native) {
                    (h.on_event)(Captured::Input(InputEvent::Key { usage, pressed }));
                    return false;
                }
                CAPS_PRESS.set(pressed.then_some(false));
            }
            let swallow = (h.on_event)(Captured::Input(InputEvent::Key { usage, pressed }));
            if CAPS_PRESS.take() == Some(true) {
                h.caps_native = true;
                return false;
            }
            swallow
        })
    });
    if swallow { 1 } else { unsafe { CallNextHookEx(null_mut(), code, w, l) } }
}

pub fn grab() {
    // SAFETY: plain calls.
    unsafe {
        let (x, y) = (GetSystemMetrics(SM_CXSCREEN) / 2, GetSystemMetrics(SM_CYSCREEN) / 2);
        PARK.0.store(x, SeqCst);
        PARK.1.store(y, SeqCst);
        SetCursorPos(x, y);
    }
    GRABBED.store(true, SeqCst);
    // Every time, not only on the first grab: a lock screen or UAC prompt reloads the cursors.
    let _ = CURSOR.send(true);
}

pub fn release(at: Point) {
    warp(at);
    GRABBED.store(false, SeqCst);
    let _ = CURSOR.send(false);
}

/// Move the visible cursor.
pub fn warp(at: Point) {
    let p = to_physical(at);
    // SAFETY: plain call.
    unsafe { SetCursorPos(p.x, p.y) };
    set_last(p);
}

/// Hides (`true`) or restores the cursors on one thread, in the order asked. grab/release run
/// on the hook thread and on session threads (a puppet lost): applied there, a slow restore
/// could interleave with a hide and leave the cursor blank, or a hide could be missed.
static CURSOR: LazyLock<Sender<bool>> = LazyLock::new(|| {
    let (tx, rx) = channel::<bool>();
    std::thread::spawn(move || {
        while let Ok(mut hide) = rx.recv() {
            // Only the latest request counts.
            while let Ok(h) = rx.try_recv() {
                hide = h;
            }
            if hide { hide_cursors() } else { restore_cursors() }
        }
    });
    tx
});

/// Every system cursor becomes a blank one; `restore_cursors` reloads the user's scheme.
fn hide_cursors() {
    let and = [0xFFu8; 128];
    let xor = [0u8; 128];
    let ids = [
        OCR_NORMAL, OCR_IBEAM, OCR_WAIT, OCR_CROSS, OCR_UP, OCR_SIZENWSE, OCR_SIZENESW, OCR_SIZEWE, OCR_SIZENS, OCR_SIZEALL,
        OCR_NO, OCR_HAND, OCR_APPSTARTING, OCR_HELP,
        // OCR_PIN, OCR_PERSON (Windows 10+), not in windows-sys.
        32671, 32672,
    ];
    for id in ids {
        // SAFETY: masks outlive the call; SetSystemCursor takes ownership of the new cursor.
        unsafe {
            let blank = CreateCursor(null_mut(), 0, 0, 32, 32, and.as_ptr().cast(), xor.as_ptr().cast());
            if !blank.is_null() {
                SetSystemCursor(blank, id);
            }
        }
    }
}

fn restore_cursors() {
    // SAFETY: SPI_SETCURSORS takes no buffer.
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), 0) };
}

fn to_physical(at: Point) -> POINT {
    let m = monitors().into_iter().find(|(_, r, s)| {
        let (x, y) = (at.x * s, at.y * s);
        x >= f64::from(r.left) - 1.0 && x < f64::from(r.right) + 1.0 && y >= f64::from(r.top) - 1.0 && y < f64::from(r.bottom) + 1.0
    });
    let s = m.map_or(1.0, |(_, _, s)| s);
    POINT { x: (at.x * s).round() as i32, y: (at.y * s).round() as i32 }
}

pub fn caps_lock() -> bool {
    // SAFETY: plain query.
    unsafe { GetKeyState(i32::from(VK_CAPITAL)) & 1 != 0 }
}

pub fn set_caps_lock(on: bool) {
    // On the Caps Lock press itself (on a puppet, spec 15): neither a key injected from inside
    // the hook nor GetKeyState there can be trusted, so the real press goes through and Windows
    // toggles state and LED exactly as for local typing. The switcher flipped its copy for this
    // same press, so both stay in step.
    if CAPS_PRESS.get().is_some() {
        CAPS_PRESS.set(Some(true));
        return;
    }
    if caps_lock() != on {
        key(0x3A, true);
        key(0x3A, false);
    }
}

pub fn foreground() -> Foreground {
    // SAFETY: plain queries with out-pointers to locals.
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() || w == GetShellWindow() || w == GetDesktopWindow() {
            return Foreground::default();
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(w, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        // The desktop itself covers the screen but is not a full-screen app.
        if matches!(String::from_utf16_lossy(&class[..n]).as_str(), "WorkerW" | "Progman") {
            return Foreground::default();
        }
        let mut r: RECT = zeroed();
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetWindowRect(w, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return Foreground::default();
        }
        let m = mi.rcMonitor;
        let maximized = IsZoomed(w) != 0;
        Foreground {
            // A maximized window's rect overhangs the monitor by its invisible resize border,
            // so it "covered" the screen and blocked switching as full screen (spec 11).
            full_screen: !maximized && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom,
            maximized,
        }
    }
}

/// (device name like `\\.\DISPLAY1`, physical rect, scale), in the OS's order.
fn monitors() -> Vec<(String, RECT, f64)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: data is the Vec passed below, alive for the whole enumeration.
        unsafe { (*(data as *mut Vec<HMONITOR>)).push(m) };
        1
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only touches `handles`; MONITORINFOEXW is sized as the API requires.
    unsafe {
        EnumDisplayMonitors(null_mut(), null(), Some(each), &mut handles as *mut _ as LPARAM);
        handles
            .into_iter()
            .filter_map(|h| {
                let mut mi: MONITORINFOEXW = zeroed();
                mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
                if GetMonitorInfoW(h, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO) == 0 {
                    return None;
                }
                let len = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
                Some((String::from_utf16_lossy(&mi.szDevice[..len]), mi.monitorInfo.rcMonitor, monitor_scale(h)))
            })
            .collect()
    }
}

/// Names are the device names Tauri reported before, so saved layouts keep their ids.
pub fn displays(client: &ClientId) -> AppResult<Vec<Display>> {
    let monitors = monitors()
        .into_iter()
        .map(|(name, r, s)| {
            let px = |v: i32| f64::from(v) / s;
            (name, Rect { x: px(r.left), y: px(r.top), w: px(r.right - r.left), h: px(r.bottom - r.top) }, s)
        })
        .collect();
    Ok(super::named(client, monitors))
}

fn send(input: INPUT) {
    // SAFETY: one fully initialised INPUT.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

fn mouse(dx: i32, dy: i32, data: i32, flags: u32) {
    let mi = MOUSEINPUT { dx, dy, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } });
}

fn key(scan: u16, pressed: bool) {
    let mut flags = KEYEVENTF_SCANCODE;
    if scan & 0xFF00 == 0xE000 {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !pressed {
        flags |= KEYEVENTF_KEYUP;
    }
    let ki = KEYBDINPUT { wVk: 0, wScan: scan & 0xFF, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
}

/// Replays a master's events.
pub struct Injector {
    keys: Vec<u16>,
    buttons: u8,
}

impl Injector {
    pub fn new(_macos: &MacosSettings) -> AppResult<Self> {
        Ok(Self { keys: Vec::new(), buttons: 0 })
    }

    pub fn configure(&mut self, _macos: &MacosSettings) {}

    /// `x, y`: logical pixels from the top-left of `d` (this machine's own display).
    pub fn move_to(&mut self, d: &Display, x: f64, y: f64) {
        let (px, py) = ((d.bounds.x + x) * d.scale, (d.bounds.y + y) * d.scale);
        // SAFETY: plain queries.
        let (vx, vy, vw, vh) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        // Absolute moves are 0..65535 across the whole virtual desktop.
        let norm = |p: f64, o: i32, len: i32| ((p - f64::from(o)) * 65535.0 / f64::from((len - 1).max(1))).round() as i32;
        mouse(norm(px, vx, vw), norm(py, vy, vh), 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
    }

    pub fn input(&mut self, e: InputEvent) {
        match e {
            InputEvent::Button { button, pressed } => self.button(button, pressed),
            InputEvent::Scroll { dx, dy } => {
                if dy != 0.0 {
                    mouse(0, 0, dy.round() as i32, MOUSEEVENTF_WHEEL);
                }
                if dx != 0.0 {
                    mouse(0, 0, dx.round() as i32, MOUSEEVENTF_HWHEEL);
                }
            }
            InputEvent::Key { usage, pressed } => {
                let Some(scan) = keymap::to_windows(usage) else { return };
                self.keys.retain(|k| *k != usage);
                if pressed {
                    self.keys.push(usage);
                }
                key(scan, pressed);
            }
        }
    }

    pub fn release_all(&mut self) {
        for usage in std::mem::take(&mut self.keys) {
            if let Some(scan) = keymap::to_windows(usage) {
                key(scan, false);
            }
        }
        for b in 0..8 {
            if self.buttons & (1 << b) != 0 {
                self.button(b, false);
            }
        }
    }

    fn button(&mut self, b: u8, pressed: bool) {
        let (flags, data) = match (b, pressed) {
            (0, true) => (MOUSEEVENTF_LEFTDOWN, 0),
            (0, false) => (MOUSEEVENTF_LEFTUP, 0),
            (1, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
            (1, false) => (MOUSEEVENTF_RIGHTUP, 0),
            (2, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
            (2, false) => (MOUSEEVENTF_MIDDLEUP, 0),
            (b, p) => (if p { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP }, i32::from(if b == 3 { XBUTTON1 } else { XBUTTON2 })),
        };
        if pressed {
            self.buttons |= 1 << b.min(7);
        } else {
            self.buttons &= !(1 << b.min(7));
        }
        mouse(0, 0, data, flags);
    }
}
