//! Linux: evdev capture and uinput injection. Both sit below X11 and Wayland, so they keep
//! working on the lock screen (`LockScreen::Always`). They need read/write access to
//! /dev/input/event* and /dev/uinput: the .deb installs a udev rule granting it to the
//! logged-in user (`apps/desktop/src-tauri/linux/60-puppet-mk.rules`). X11 (XWayland under
//! Wayland) lists the monitors and reports the cursor and the foreground window.
//!
//! Coordinates are X root-window pixels and the scale is always 1.
// shortcut: one coordinate space at scale 1; a mixed-DPI Wayland layout misplaces the cursor. Use xdg-output when that matters.
// shortcut: touchpads are not captured (they report absolute contacts), only mice and keyboards.
// shortcut: on a puppet the motion is raw mouse counts, without the desktop's acceleration; add a curve if it feels slow.
// shortcut: events are only swallowed while grabbed, so a hotkey pressed at home also reaches the focused app.

use std::{
    os::fd::AsFd,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::{Sender, channel},
    },
    thread,
    time::Duration,
};

use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, EventSummary, EventType, InputEvent as Ev, KeyCode, LedCode,
    RelativeAxisCode as Rel, SynchronizationCode, UinputAbsSetup, raw_stream::RawDevice, uinput::VirtualDevice,
};
use puppet_application::{
    AppError, AppResult,
    session::{CAPS_LOCK, InputEvent},
    switcher::{Captured, Foreground},
};
use puppet_domain::{ClientId, Display, MacosSettings, Point, Rect};
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xfixes::ConnectionExt as _,
        xproto::{AtomEnum, ConnectionExt as _, Window},
    },
    rust_connection::RustConnection,
};

use super::keymap;

/// Prefix of our own uinput devices, which the capture must never read back.
const NAME: &str = "Puppet MK";
/// BTN_LEFT, RIGHT, MIDDLE, SIDE, EXTRA: buttons 0..4 on the wire.
const BUTTONS: std::ops::RangeInclusive<u16> = 0x110..=0x114;

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::System(e.to_string())
}

fn x11() -> AppResult<(RustConnection, Window)> {
    let (c, screen) =
        x11rb::connect(None).map_err(|e| err(format!("no X display ({e}): Puppet MK on Linux needs X11 or XWayland")))?;
    let root = c.setup().roots[screen].root;
    Ok((c, root))
}

/// Create the uinput devices now: the desktop takes a moment to adopt a new device, and
/// events sent before that are lost.
pub fn prepare() {
    if let Err(e) = with_virtual(|_| ()) {
        eprintln!("input: {e}");
    }
}

static GRABBED: AtomicBool = AtomicBool::new(false);
/// A second handle on every captured device, to grab it from another thread while its
/// reader blocks on the first one.
static OPEN: Mutex<Vec<(PathBuf, RawDevice)>> = Mutex::new(Vec::new());
/// The cursor position the master last saw or placed.
static POS: Mutex<Point> = Mutex::new(Point { x: 0.0, y: 0.0 });

pub fn capture(mut on_event: impl FnMut(Captured) -> bool + 'static) -> AppResult<()> {
    let (tx, rx) = channel();
    open_new(&tx);
    if OPEN.lock().unwrap().is_empty() {
        return Err(err(
            "cannot read any keyboard or mouse in /dev/input: install the .deb (it adds a udev rule) or join the input group",
        ));
    }
    // Hotplug: pick up keyboards and mice plugged in later.
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(2));
            open_new(&tx);
        }
    });
    let mut pointer = Pointer::new();
    // Swallowing is the grab's job (see `grab`): evdev cannot drop single events.
    for mut ev in rx {
        if let Captured::Motion { at, dx, dy } = &mut ev {
            *at = pointer.moved(*dx, *dy);
        }
        on_event(ev);
    }
    Ok(())
}

fn open_new(tx: &Sender<Captured>) {
    for (path, dev) in evdev::raw_stream::enumerate() {
        let keys = dev.supported_keys();
        let keyboard = keys.is_some_and(|k| k.contains(KeyCode::KEY_A));
        let mouse = keys.is_some_and(|k| k.contains(KeyCode::BTN_LEFT))
            && dev.supported_relative_axes().is_some_and(|r| r.contains(Rel::REL_X));
        if !(keyboard || mouse) || dev.name().is_some_and(|n| n.starts_with(NAME)) {
            continue;
        }
        let mut open = OPEN.lock().unwrap();
        if open.iter().any(|(p, _)| *p == path) {
            continue;
        }
        let Some(mut handle) = dev.as_fd().try_clone_to_owned().ok().and_then(|fd| RawDevice::from_fd(fd).ok()) else {
            continue;
        };
        if GRABBED.load(SeqCst) {
            hold(&mut handle);
        }
        open.push((path.clone(), handle));
        let tx = tx.clone();
        thread::spawn(move || read(path, dev, tx));
    }
}

fn read(path: PathBuf, mut dev: RawDevice, tx: Sender<Captured>) {
    let hi_res = |axis| dev.supported_relative_axes().is_some_and(|r| r.contains(axis));
    let (hi_v, hi_h) = (hi_res(Rel::REL_WHEEL_HI_RES), hi_res(Rel::REL_HWHEEL_HI_RES));
    let (mut dx, mut dy) = (0, 0);
    'read: while let Ok(events) = dev.fetch_events() {
        for e in events {
            let input = |e| Some(Captured::Input(e));
            // Wheels on the wire: 120 per notch, positive up and right (the hi-res axes' unit).
            let scroll = |dx: i32, dy: i32| input(InputEvent::Scroll { dx: f64::from(dx), dy: f64::from(dy) });
            let ev = match e.destructure() {
                EventSummary::Key(_, k, v) if BUTTONS.contains(&k.0) => {
                    input(InputEvent::Button { button: (k.0 - BUTTONS.start()) as u8, pressed: v != 0 })
                }
                // Auto-repeat (2) is one more press, except Caps Lock, which toggles once.
                EventSummary::Key(_, k, v) => keymap::from_linux(k.0)
                    .filter(|&usage| v != 2 || usage != CAPS_LOCK)
                    .and_then(|usage| input(InputEvent::Key { usage, pressed: v != 0 })),
                EventSummary::RelativeAxis(_, Rel::REL_X, v) => {
                    dx += v;
                    None
                }
                EventSummary::RelativeAxis(_, Rel::REL_Y, v) => {
                    dy += v;
                    None
                }
                EventSummary::RelativeAxis(_, Rel::REL_WHEEL_HI_RES, v) => scroll(0, v),
                EventSummary::RelativeAxis(_, Rel::REL_WHEEL, v) if !hi_v => scroll(0, v * 120),
                EventSummary::RelativeAxis(_, Rel::REL_HWHEEL_HI_RES, v) => scroll(v, 0),
                EventSummary::RelativeAxis(_, Rel::REL_HWHEEL, v) if !hi_h => scroll(v * 120, 0),
                EventSummary::Synchronization(_, SynchronizationCode::SYN_REPORT, _) if dx != 0 || dy != 0 => {
                    let (x, y) = (std::mem::take(&mut dx), std::mem::take(&mut dy));
                    // `at` is filled in by the capture loop.
                    Some(Captured::Motion { at: Point { x: 0.0, y: 0.0 }, dx: f64::from(x), dy: f64::from(y) })
                }
                _ => None,
            };
            if let Some(ev) = ev
                && tx.send(ev).is_err()
            {
                break 'read;
            }
        }
    }
    // Unplugged: drop the grab handle before this one closes.
    OPEN.lock().unwrap().retain(|(p, _)| *p != path);
}

/// Where the cursor is. X11 says so; under Wayland the X server only sees it over X windows,
/// so the motion is summed up instead, kept on the monitors. Pushing on at an edge still
/// reaches it, so crossing works, but without the desktop's acceleration the sum lags.
struct Pointer {
    x11: Option<(RustConnection, Window)>,
    monitors: Vec<Rect>,
}

impl Pointer {
    fn new() -> Self {
        let wayland = std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s == "wayland");
        let monitors = displays(&ClientId(String::new())).unwrap_or_default().into_iter().map(|d| d.bounds).collect();
        Self { x11: if wayland { None } else { x11().ok() }, monitors }
    }

    fn moved(&mut self, dx: f64, dy: f64) -> Point {
        let mut pos = POS.lock().unwrap();
        // While grabbed only the delta counts.
        if GRABBED.load(SeqCst) {
            return *pos;
        }
        if let Some((c, root)) = &self.x11 {
            if let Some(r) = c.query_pointer(*root).ok().and_then(|c| c.reply().ok()) {
                *pos = Point { x: r.root_x.into(), y: r.root_y.into() };
            }
            return *pos;
        }
        let next = Point { x: pos.x + dx, y: pos.y + dy };
        let on = |r: &Rect, p: Point| p.x >= r.x && p.x < r.x + r.w && p.y >= r.y && p.y < r.y + r.h;
        *pos = if self.monitors.iter().any(|r| on(r, next)) {
            next
        } else if let Some(r) = self.monitors.iter().find(|r| on(r, *pos)).or(self.monitors.first()) {
            Point { x: next.x.clamp(r.x, r.x + r.w - 1.0), y: next.y.clamp(r.y, r.y + r.h - 1.0) }
        } else {
            next
        };
        *pos
    }
}

/// Grabbing the devices hides every event from the desktop, so the cursor freezes where it
/// crossed; XFixes hides it.
pub fn grab() {
    GRABBED.store(true, SeqCst);
    for (_, d) in OPEN.lock().unwrap().iter_mut() {
        hold(d);
    }
    cursor(false);
}

/// Keys held now (a hotkey's modifiers) would stay down on the desktop, since their release
/// only reaches the grab: release them there first.
fn hold(d: &mut RawDevice) {
    if let Ok(keys) = d.get_key_state()
        && keys.iter().next().is_some()
    {
        let mut up: Vec<Ev> = keys.iter().map(|k| Ev::new(EventType::KEY.0, k.0, 0)).collect();
        up.push(Ev::new(EventType::SYNCHRONIZATION.0, SynchronizationCode::SYN_REPORT.0, 0));
        let _ = d.send_events(&up);
    }
    let _ = d.grab();
}

pub fn release(at: Point) {
    GRABBED.store(false, SeqCst);
    for (_, d) in OPEN.lock().unwrap().iter_mut() {
        let _ = d.ungrab();
    }
    warp(at);
    cursor(true);
}

/// Move the visible cursor.
pub fn warp(at: Point) {
    *POS.lock().unwrap() = at;
    place(at);
}

static CURSOR: Mutex<Option<(RustConnection, Window)>> = Mutex::new(None);

/// XFixes hides the cursor for as long as this connection asks; it comes back if we die.
fn cursor(show: bool) {
    let mut x = CURSOR.lock().unwrap();
    if x.is_none() {
        *x = x11().ok().filter(|(c, _)| c.xfixes_query_version(4, 0).ok().and_then(|r| r.reply().ok()).is_some());
    }
    if let Some((c, root)) = x.as_ref() {
        let _ = if show { c.xfixes_show_cursor(*root) } else { c.xfixes_hide_cursor(*root) };
        let _ = c.flush();
    }
}

/// Caps Lock as last set through us, for machines without a keyboard LED to read.
static CAPS: AtomicBool = AtomicBool::new(false);

/// The keyboards' Caps Lock LED is the session's state, under X11, Wayland and the console.
pub fn caps_lock() -> bool {
    let leds: Vec<bool> = evdev::raw_stream::enumerate()
        .filter(|(_, d)| d.supported_leds().is_some_and(|l| l.contains(LedCode::LED_CAPSL)))
        .map(|(_, d)| d.get_led_state().is_ok_and(|s| s.contains(LedCode::LED_CAPSL)))
        .collect();
    if leds.is_empty() { CAPS.load(SeqCst) } else { leds.contains(&true) }
}

pub fn set_caps_lock(on: bool) {
    if caps_lock() == on {
        return;
    }
    let code = keymap::to_linux(CAPS_LOCK).unwrap_or(58);
    let r = with_virtual(|v| {
        v.keyboard.emit(&[key(code, 1)])?;
        v.keyboard.emit(&[key(code, 0)])
    });
    match r.and_then(|r| r.map_err(err)) {
        Ok(()) => CAPS.store(on, SeqCst),
        Err(e) => eprintln!("caps lock: {e}"),
    }
}

/// `_NET_ACTIVE_WINDOW`'s `_NET_WM_STATE` (EWMH). Under Wayland only X windows report it.
pub fn foreground() -> Foreground {
    active_window().unwrap_or_default()
}

fn active_window() -> Option<Foreground> {
    let (c, root) = x11().ok()?;
    let atom = |name: &[u8]| c.intern_atom(false, name).ok()?.reply().ok().map(|r| r.atom);
    let prop = |w, name, kind: AtomEnum| -> Option<Vec<u32>> {
        Some(c.get_property(false, w, atom(name)?, kind, 0, 64).ok()?.reply().ok()?.value32()?.collect())
    };
    let active = *prop(root, b"_NET_ACTIVE_WINDOW", AtomEnum::WINDOW)?.first().filter(|&&w| w != 0)?;
    let state = prop(active, b"_NET_WM_STATE", AtomEnum::ATOM)?;
    let has = |name| atom(name).is_some_and(|a| state.contains(&a));
    Some(Foreground {
        full_screen: has(b"_NET_WM_STATE_FULLSCREEN"),
        maximized: has(b"_NET_WM_STATE_MAXIMIZED_VERT") && has(b"_NET_WM_STATE_MAXIMIZED_HORZ"),
    })
}

/// RandR monitors, named by their output ("HDMI-1", "eDP-1").
pub fn displays(client: &ClientId) -> AppResult<Vec<Display>> {
    let (c, root) = x11()?;
    let monitors = c.randr_get_monitors(root, true).map_err(err)?.reply().map_err(err)?.monitors;
    let monitors = monitors
        .into_iter()
        .map(|m| {
            let name = c.get_atom_name(m.name).ok().and_then(|r| r.reply().ok());
            let name = name.map_or_else(String::new, |r| String::from_utf8_lossy(&r.name).into_owned());
            (name, Rect { x: m.x.into(), y: m.y.into(), w: m.width.into(), h: m.height.into() }, 1.0)
        })
        .collect();
    Ok(super::named(client, monitors))
}

fn key(code: u16, value: i32) -> Ev {
    Ev::new(EventType::KEY.0, code, value)
}

/// The uinput keyboard and absolute pointer every injection goes through. The pointer's
/// range is the root window, so a value is a pixel on X11 and the same fraction of the
/// desktop on Wayland.
struct Virtual {
    keyboard: VirtualDevice,
    pointer: VirtualDevice,
    size: (i32, i32),
}

static VIRTUAL: Mutex<Option<Virtual>> = Mutex::new(None);

fn uinput_err(e: std::io::Error) -> AppError {
    err(format!("cannot create input devices in /dev/uinput ({e}): install the .deb (it adds a udev rule)"))
}

fn with_virtual<R>(f: impl FnOnce(&mut Virtual) -> R) -> AppResult<R> {
    let mut v = VIRTUAL.lock().unwrap();
    if v.is_none() {
        let size = root_size()?;
        let keys: AttributeSet<KeyCode> = keymap::linux_codes().map(KeyCode::new).collect();
        let keyboard = VirtualDevice::builder()
            .and_then(|b| b.name("Puppet MK keyboard").with_keys(&keys))
            .and_then(|b| b.build())
            .map_err(uinput_err)?;
        *v = Some(Virtual { keyboard, pointer: pointer(size).map_err(uinput_err)?, size });
    }
    Ok(f(v.as_mut().expect("just created")))
}

fn root_size() -> AppResult<(i32, i32)> {
    let (c, root) = x11()?;
    let g = c.get_geometry(root).map_err(err)?.reply().map_err(err)?;
    Ok((g.width.into(), g.height.into()))
}

/// Absolute axes and mouse buttons, no touch: udev and libinput take it for a mouse with
/// absolute motion (as a VM's tablet), which X11 and Wayland map onto the whole desktop.
fn pointer((w, h): (i32, i32)) -> std::io::Result<VirtualDevice> {
    let buttons: AttributeSet<KeyCode> = BUTTONS.map(KeyCode::new).collect();
    let wheels: AttributeSet<Rel> =
        [Rel::REL_WHEEL, Rel::REL_HWHEEL, Rel::REL_WHEEL_HI_RES, Rel::REL_HWHEEL_HI_RES].into_iter().collect();
    let axis = |code, max: i32| UinputAbsSetup::new(code, AbsInfo::new(0, 0, max.max(1), 0, 0, 0));
    VirtualDevice::builder()?
        .name("Puppet MK pointer")
        .with_keys(&buttons)?
        .with_relative_axes(&wheels)?
        .with_absolute_axis(&axis(AbsoluteAxisCode::ABS_X, w - 1))?
        .with_absolute_axis(&axis(AbsoluteAxisCode::ABS_Y, h - 1))?
        .build()
}

/// Puts the cursor at `at` (root pixels).
fn place(at: Point) {
    let r = with_virtual(|v| {
        let (x, y) = (at.x.round() as i32, at.y.round() as i32);
        // shortcut: the range only follows a desktop that grew; a smaller one waits for a restart.
        if (x >= v.size.0 || y >= v.size.1)
            && let Ok(size) = root_size()
            && size != v.size
            && let Ok(p) = pointer(size)
        {
            (v.pointer, v.size) = (p, size);
        }
        let (x, y) = (x.clamp(0, v.size.0 - 1), y.clamp(0, v.size.1 - 1));
        let abs = |axis: AbsoluteAxisCode, value| Ev::new(EventType::ABSOLUTE.0, axis.0, value);
        // The kernel drops a value equal to the device's last one, and the cursor may have
        // moved since: step off it first, in the same frame.
        let off = |v: i32| if v > 0 { v - 1 } else { v + 1 };
        v.pointer.emit(&[
            abs(AbsoluteAxisCode::ABS_X, off(x)),
            abs(AbsoluteAxisCode::ABS_Y, off(y)),
            abs(AbsoluteAxisCode::ABS_X, x),
            abs(AbsoluteAxisCode::ABS_Y, y),
        ])
    });
    if let Err(e) = r.and_then(|r| r.map_err(err)) {
        eprintln!("input: {e}");
    }
}

/// Replays a master's events.
pub struct Injector {
    keys: Vec<u16>,
    buttons: u8,
    /// Wheel motion not yet a whole notch (the notch axes only take whole ones).
    wheel: (f64, f64),
}

impl Injector {
    pub fn new(_macos: &MacosSettings) -> AppResult<Self> {
        with_virtual(|_| ())?;
        Ok(Self { keys: Vec::new(), buttons: 0, wheel: (0.0, 0.0) })
    }

    pub fn configure(&mut self, _macos: &MacosSettings) {}

    /// `x, y`: pixels from the top-left of `d` (this machine's own display).
    pub fn move_to(&mut self, d: &Display, x: f64, y: f64) {
        place(Point { x: d.bounds.x + x, y: d.bounds.y + y });
    }

    pub fn input(&mut self, e: InputEvent) {
        match e {
            InputEvent::Button { button, pressed } => self.button(button, pressed),
            InputEvent::Scroll { dx, dy } => {
                self.wheel = (self.wheel.0 + dx, self.wheel.1 + dy);
                let notches = ((self.wheel.0 / 120.0).trunc(), (self.wheel.1 / 120.0).trunc());
                self.wheel = (self.wheel.0 - notches.0 * 120.0, self.wheel.1 - notches.1 * 120.0);
                let rel = |axis: Rel, v: f64| (v != 0.0).then(|| Ev::new(EventType::RELATIVE.0, axis.0, v.round() as i32));
                let events: Vec<Ev> = [
                    rel(Rel::REL_WHEEL_HI_RES, dy),
                    rel(Rel::REL_WHEEL, notches.1),
                    rel(Rel::REL_HWHEEL_HI_RES, dx),
                    rel(Rel::REL_HWHEEL, notches.0),
                ]
                .into_iter()
                .flatten()
                .collect();
                emit(|v| &mut v.pointer, &events);
            }
            InputEvent::Key { usage, pressed } => {
                let Some(code) = keymap::to_linux(usage) else { return };
                self.keys.retain(|k| *k != usage);
                if pressed {
                    self.keys.push(usage);
                }
                emit(|v| &mut v.keyboard, &[key(code, i32::from(pressed))]);
            }
        }
    }

    pub fn release_all(&mut self) {
        let up: Vec<Ev> = std::mem::take(&mut self.keys).into_iter().filter_map(keymap::to_linux).map(|c| key(c, 0)).collect();
        if !up.is_empty() {
            emit(|v| &mut v.keyboard, &up);
        }
        for b in 0..8 {
            if self.buttons & (1 << b) != 0 {
                self.button(b, false);
            }
        }
    }

    fn button(&mut self, b: u8, pressed: bool) {
        let code = BUTTONS.start() + u16::from(b);
        if pressed {
            self.buttons |= 1 << b.min(7);
        } else {
            self.buttons &= !(1 << b.min(7));
        }
        if BUTTONS.contains(&code) {
            emit(|v| &mut v.pointer, &[key(code, i32::from(pressed))]);
        }
    }
}

fn emit(device: impl FnOnce(&mut Virtual) -> &mut VirtualDevice, events: &[Ev]) {
    if let Err(e) = with_virtual(|v| device(v).emit(events)).and_then(|r| r.map_err(err)) {
        eprintln!("input: {e}");
    }
}
