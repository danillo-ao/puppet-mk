//! Master-side switching (specs 4 and 5): decides when the cursor leaves this machine, moves
//! it across puppet displays on the shared layout and brings it home. Pure: the daemon feeds
//! captured events in and carries the returned actions out.

use std::time::{Duration, Instant};

use puppet_domain::{
    ClientId, Display, DisplayId, DisplaySettings, Edge, Layout, Modifier, Point, PreventSwitch, Rect, ReturnPoints,
    Settings, SwitchContext,
};

use crate::session::{CAPS_LOCK, InputEvent, Msg};

/// Logical pixels from a corner that count as "in the corner" (prevent switch).
const CORNER: f64 = 8.0;
const DOUBLE_TAP: Duration = Duration::from_millis(500);

/// One event from the master's physical keyboard and mouse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Captured {
    /// `at`: where the OS put the cursor (its own logical coordinates). While the cursor is on
    /// a puppet only the delta counts.
    Motion { at: Point, dx: f64, dy: f64 },
    Input(InputEvent),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Foreground {
    pub full_screen: bool,
    pub maximized: bool,
}

/// What the switcher asks the OS, only when it needs it.
pub trait Env {
    fn foreground(&self) -> Foreground;
    fn caps_lock(&self) -> bool;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Hide and freeze the local cursor; events now go to a puppet.
    Grab,
    /// Show the local cursor at this OS point.
    Release(Point),
    /// Put the visible local cursor at this OS point: a dead zone held it back (spec 13).
    Warp(Point),
    SetCapsLock(bool),
    Send(ClientId, Msg),
    /// The panic key brought the cursor home: tell the user (spec 9).
    Panicked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
    pub usage: u16,
}

impl Hotkey {
    /// `Ctrl+Alt+Shift+Meta+<code>` as stored in `Shortcuts`; `usage_of` maps a
    /// `KeyboardEvent.code` to its HID usage.
    pub fn parse(s: &str, usage_of: &dyn Fn(&str) -> Option<u16>) -> Option<Self> {
        let (mods, key) = s.rsplit_once('+')?;
        let has = |m: &str| mods.split('+').any(|x| x == m);
        Some(Self { ctrl: has("Ctrl"), alt: has("Alt"), shift: has("Shift"), meta: has("Meta"), usage: usage_of(key)? })
    }
}

/// Everything the switcher reads from the settings.
#[derive(Debug, Clone, Default)]
pub struct Config {
    pub me: ClientId,
    /// This machine's displays in its OS's own coordinates.
    pub local: Vec<Display>,
    pub layout: Layout,
    pub opts: DisplaySettings,
    pub prevent: PreventSwitch,
    /// Panic key usage and presses in a row.
    pub panic: Option<(u16, u8)>,
    pub next_display: Option<Hotkey>,
    pub pause: Option<Hotkey>,
}

impl Config {
    pub fn from_settings(s: &Settings, usage_of: &dyn Fn(&str) -> Option<u16>) -> Self {
        let g = &s.general;
        Self {
            me: s.client.id.clone(),
            local: s.client.displays.clone(),
            layout: s.layout.clone(),
            opts: s.display_settings,
            prevent: g.prevent_switch.clone(),
            panic: usage_of(&g.panic.key).map(|u| (u, g.panic.count)),
            next_display: g.shortcuts.next_display.as_deref().and_then(|h| Hotkey::parse(h, usage_of)),
            pause: g.shortcuts.pause_sharing.as_deref().and_then(|h| Hotkey::parse(h, usage_of)),
        }
    }
}

struct Remote {
    client: ClientId,
    display: DisplayId,
    /// On the shared canvas.
    pos: Point,
}

pub struct Switcher {
    cfg: Config,
    connected: Vec<ClientId>,
    remote: Option<Remote>,
    returns: ReturnPoints,
    /// Last local cursor position on the canvas.
    last_local: Option<Point>,
    buttons: u8,
    keys: Vec<u16>,
    caps: bool,
    paused: bool,
    panic_hits: u8,
    edge: Option<Edge>,
    last_hit: Option<(Edge, Instant)>,
}

impl Switcher {
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg,
            connected: Vec::new(),
            remote: None,
            returns: ReturnPoints::default(),
            last_local: None,
            buttons: 0,
            keys: Vec::new(),
            caps: false,
            paused: false,
            panic_hits: 0,
            edge: None,
            last_hit: None,
        }
    }

    pub fn configure(&mut self, cfg: Config) {
        self.cfg = cfg;
    }

    /// The puppets with a live session. Losing the one under the cursor brings it home.
    pub fn set_connected(&mut self, ids: Vec<ClientId>) -> Vec<Action> {
        self.connected = ids;
        let mut out = Vec::new();
        if self.remote.as_ref().is_some_and(|r| !self.connected.contains(&r.client)) {
            self.go_home(None, &mut out);
        }
        out
    }

    pub fn is_remote(&self) -> bool {
        self.remote.is_some()
    }

    /// Returns whether to swallow the event (it went to a puppet) and what to do.
    pub fn handle(&mut self, ev: Captured, now: Instant, env: &dyn Env) -> (bool, Vec<Action>) {
        let mut out = Vec::new();
        match ev {
            Captured::Motion { at, dx, dy } => {
                if self.remote.is_some() {
                    self.remote_motion(dx, dy, now, &mut out);
                    return (true, out);
                }
                if !self.paused {
                    self.local_motion(at, dx, dy, now, env, &mut out);
                }
                // The move that crossed is swallowed too: on Windows letting it through puts the
                // cursor back on the border after `grab` parked it, so every later delta is off.
                // Same for a move a dead zone held back: it would undo the warp.
                (self.remote.is_some() || matches!(out.last(), Some(Action::Warp(_))), out)
            }
            Captured::Input(e) => {
                self.track(e);
                if let InputEvent::Key { usage, pressed: true } = e
                    && self.hotkey(usage, env, &mut out)
                {
                    return (true, out);
                }
                let Some(r) = &self.remote else { return (false, out) };
                let msg = match e {
                    InputEvent::Key { usage: CAPS_LOCK, pressed: true } => {
                        // The keyboard is on the master: set it there too, so its LED follows (spec 15).
                        out.push(Action::Send(r.client.clone(), Msg::CapsLock(self.caps)));
                        out.push(Action::SetCapsLock(self.caps));
                        return (true, out);
                    }
                    InputEvent::Key { usage: CAPS_LOCK, .. } => return (true, out),
                    e => Msg::Input(e),
                };
                out.push(Action::Send(r.client.clone(), msg));
                (true, out)
            }
        }
    }

    fn track(&mut self, e: InputEvent) {
        match e {
            InputEvent::Button { button, pressed } if button < 8 => {
                if pressed { self.buttons |= 1 << button } else { self.buttons &= !(1 << button) }
            }
            // macOS reports Caps Lock once per toggle, never its release: count presses only.
            InputEvent::Key { usage: CAPS_LOCK, pressed } => {
                if pressed && self.remote.is_some() {
                    self.caps = !self.caps;
                }
            }
            InputEvent::Key { usage, pressed } => {
                self.keys.retain(|k| *k != usage);
                if pressed {
                    self.keys.push(usage);
                }
            }
            _ => {}
        }
    }

    fn modifiers(&self) -> Vec<Modifier> {
        self.keys.iter().filter_map(|&k| modifier(k)).collect()
    }

    fn hotkey(&mut self, usage: u16, env: &dyn Env, out: &mut Vec<Action>) -> bool {
        if let Some((key, count)) = self.cfg.panic {
            if usage == key {
                self.panic_hits += 1;
                if self.panic_hits >= count {
                    self.panic_hits = 0;
                    if self.remote.is_some() {
                        self.go_home_centered(out);
                        out.push(Action::Panicked);
                        return true;
                    }
                }
            } else if modifier(usage).is_none() {
                self.panic_hits = 0;
            }
        }
        let mods = self.modifiers();
        let matches = |h: &Option<Hotkey>| {
            h.is_some_and(|h| {
                h.usage == usage
                    && h.ctrl == mods.contains(&Modifier::Control)
                    && h.alt == mods.contains(&Modifier::Option)
                    && h.shift == mods.contains(&Modifier::Shift)
                    && h.meta == mods.contains(&Modifier::Command)
            })
        };
        if matches(&self.cfg.pause) {
            self.paused = !self.paused;
            if self.paused {
                self.go_home(None, out);
            }
            return true;
        }
        if matches(&self.cfg.next_display) && !self.paused {
            self.next_client(env, out);
            return true;
        }
        false
    }

    /// Cycle me → each connected puppet (in layout order) → me, landing mid-display.
    fn next_client(&mut self, env: &dyn Env, out: &mut Vec<Action>) {
        let mut order = vec![self.cfg.me.clone()];
        for d in self.cfg.layout.displays.iter().filter(|d| d.enabled && !d.missing) {
            if self.connected.contains(&d.client) && !order.contains(&d.client) {
                order.push(d.client.clone());
            }
        }
        let current = self.remote.as_ref().map_or(&self.cfg.me, |r| &r.client);
        let i = order.iter().position(|c| c == current).unwrap_or(0);
        let next = order[(i + 1) % order.len()].clone();
        if next == self.cfg.me {
            return self.go_home_centered(out);
        }
        let Some(target) = self.cfg.layout.displays.iter().find(|d| d.enabled && !d.missing && d.client == next).cloned() else { return };
        let b = target.bounds;
        if self.remote.is_none() {
            if let Some(p) = self.last_local {
                self.returns.leave(&self.cfg.me, p);
            }
            self.grab(env, out);
        }
        self.enter(&target, Point { x: b.x + b.w / 2.0, y: b.y + b.h / 2.0 }, out);
    }

    fn local_motion(&mut self, at: Point, dx: f64, dy: f64, now: Instant, env: &dyn Env, out: &mut Vec<Action>) {
        // The display under the cursor, else the nearest one: a fast move can report a point
        // past the border (Windows hook), which is pushing on it, not a move to drop.
        let Some(os) = self.cfg.local.iter().min_by(|a, b| gap(&a.bounds, at).total_cmp(&gap(&b.bounds, at))) else { return };
        let b = os.bounds;
        let at = Point { x: at.x.clamp(b.x, b.x + b.w - 1.0), y: at.y.clamp(b.y, b.y + b.h - 1.0) };
        let Some(ld) = self.cfg.layout.get(&os.id) else { return };
        let (from, p) = (ld.id.clone(), Point { x: ld.bounds.x + at.x - b.x, y: ld.bounds.y + at.y - b.y });
        let prev = self.last_local.filter(|q| ld.bounds.contains(*q)).unwrap_or(p);
        let held = ld.wall(prev, p);
        if held != p {
            self.last_local = Some(held);
            self.edge = None;
            out.push(Action::Warp(Point { x: b.x + held.x - ld.bounds.x, y: b.y + held.y - ld.bounds.y }));
            return;
        }
        self.last_local = Some(p);
        // The OS stops the cursor on the border pixel; pushing on (or sliding along) it switches.
        let edge = if at.x <= b.x + 0.5 && dx <= 0.0 {
            Some(Edge::Left)
        } else if at.x >= b.x + b.w - 1.0 && dx >= 0.0 {
            Some(Edge::Right)
        } else if at.y <= b.y + 0.5 && dy <= 0.0 {
            Some(Edge::Top)
        } else if at.y >= b.y + b.h - 1.0 && dy >= 0.0 {
            Some(Edge::Bottom)
        } else {
            None
        };
        let Some(edge) = edge else {
            self.edge = None;
            return;
        };
        let double_tap = self.hit(edge, now);
        let Some((target, entry)) = self.cfg.layout.cross(&from, edge, p, self.cfg.opts) else { return };
        // A neighbour of our own is the OS's business; an offline puppet is a wall.
        if target.client == self.cfg.me || !self.connected.contains(&target.client) {
            return;
        }
        let target = target.clone();
        let fg = if self.cfg.prevent.in_full_screen || self.cfg.prevent.in_maximized { env.foreground() } else { Foreground::default() };
        let ctx = SwitchContext {
            in_corner: in_corner(&b, at),
            full_screen: fg.full_screen,
            maximized: fg.maximized,
            button_held: self.buttons != 0,
            modifiers: self.modifiers(),
            double_tap,
        };
        if !self.cfg.prevent.allows(&ctx) {
            return;
        }
        self.returns.leave(&self.cfg.me, p);
        self.grab(env, out);
        self.enter(&target, entry, out);
    }

    fn remote_motion(&mut self, dx: f64, dy: f64, now: Instant, out: &mut Vec<Action>) {
        let Some(r) = &self.remote else { return };
        let Some(d) = self.cfg.layout.get(&r.display).cloned() else { return self.go_home(None, out) };
        let b = d.bounds;
        let want = Point { x: r.pos.x + dx, y: r.pos.y + dy };
        let clamped = Point { x: want.x.clamp(b.x, b.x + b.w - 1.0), y: want.y.clamp(b.y, b.y + b.h - 1.0) };
        let pos = d.wall(r.pos, clamped);
        // Held back by a dead zone: it never reached the border.
        let edge = if pos != clamped {
            None
        } else if want.x < b.x {
            Some(Edge::Left)
        } else if want.x > b.x + b.w - 1.0 {
            Some(Edge::Right)
        } else if want.y < b.y {
            Some(Edge::Top)
        } else if want.y > b.y + b.h - 1.0 {
            Some(Edge::Bottom)
        } else {
            None
        };
        if let Some(r) = &mut self.remote {
            r.pos = pos;
        }
        match edge {
            None => self.edge = None,
            Some(edge) => {
                let double_tap = self.hit(edge, now);
                let ctx = SwitchContext {
                    in_corner: in_corner(&b, pos),
                    button_held: self.buttons != 0,
                    modifiers: self.modifiers(),
                    double_tap,
                    ..Default::default()
                };
                let target = self.cfg.layout.cross(&d.id, edge, pos, self.cfg.opts).map(|(t, e)| (t.clone(), e));
                if let Some((t, entry)) = target
                    && (t.client == self.cfg.me || self.connected.contains(&t.client))
                    && self.cfg.prevent.allows(&ctx)
                {
                    if t.client == self.cfg.me {
                        self.go_home(Some(entry), out);
                    } else if let Some(r) = self.remote.as_mut().filter(|r| r.client == t.client) {
                        (r.display, r.pos) = (t.id.clone(), entry);
                        out.push(move_to(&r.client, &t, entry));
                    } else {
                        self.enter(&t, entry, out);
                    }
                    return;
                }
            }
        }
        let r = self.remote.as_ref().expect("remote");
        out.push(move_to(&r.client, &d, pos));
    }

    /// Whether arriving at `edge` now makes a double tap. Pushing on without leaving the
    /// border is one hit.
    fn hit(&mut self, edge: Edge, now: Instant) -> bool {
        if self.edge == Some(edge) {
            return false;
        }
        self.edge = Some(edge);
        let double = self.last_hit.is_some_and(|(e, t)| e == edge && now.duration_since(t) <= DOUBLE_TAP);
        self.last_hit = Some((edge, now));
        double
    }

    fn grab(&mut self, env: &dyn Env, out: &mut Vec<Action>) {
        self.caps = env.caps_lock();
        self.edge = None;
        out.push(Action::Grab);
    }

    /// Put the cursor on `target` (a puppet display), at the point it last left that puppet
    /// when there is one (spec 4 quality), else at `entry`.
    fn enter(&mut self, target: &Display, entry: Point, out: &mut Vec<Action>) {
        let want = self.returns.enter(&target.client, entry);
        let display = self
            .cfg
            .layout
            .displays
            .iter()
            .find(|d| d.enabled && d.client == target.client && inside(&d.bounds, want, 0.0))
            .unwrap_or(target)
            .clone();
        let pos = if inside(&display.bounds, want, 0.0) { want } else { entry };
        // A remembered point may sit in a zone drawn since.
        let pos = display.wall(pos, pos);
        if let Some(old) = self.remote.take() {
            self.returns.leave(&old.client, old.pos);
            out.push(Action::Send(old.client, Msg::Leave));
        }
        let b = display.bounds;
        out.push(Action::Send(
            display.client.clone(),
            Msg::Enter { display: display.id.clone(), x: pos.x - b.x, y: pos.y - b.y, caps_lock: self.caps },
        ));
        self.edge = None;
        self.remote = Some(Remote { client: display.client, display: display.id, pos });
    }

    fn go_home(&mut self, entry: Option<Point>, out: &mut Vec<Action>) {
        if self.remote.is_none() {
            return;
        }
        let me = self.cfg.me.clone();
        let mine = || self.cfg.layout.displays.iter().filter(|d| d.client == me);
        let center = mine().next().map(|d| center(&d.bounds));
        let p = self.returns.enter(&me, entry.or(self.last_local).or(center).unwrap_or(Point { x: 0.0, y: 0.0 }));
        let p = mine().find(|d| inside(&d.bounds, p, 0.0)).map_or(p, |d| d.wall(p, p));
        // Canvas → this OS: through the local display under the point, else the first one.
        let at = mine()
            .find(|d| inside(&d.bounds, p, 0.0))
            .or_else(|| mine().next())
            .and_then(|ld| self.cfg.local.iter().find(|os| os.id == ld.id).map(|os| (ld, os)))
            .map(|(ld, os)| {
                let b = os.bounds;
                Point {
                    x: (b.x + p.x - ld.bounds.x).clamp(b.x, b.x + b.w - 1.0),
                    y: (b.y + p.y - ld.bounds.y).clamp(b.y, b.y + b.h - 1.0),
                }
            })
            .unwrap_or(p);
        self.release(at, out);
    }

    /// Home to the middle of the main display instead of the border it left by: there the
    /// next nudge would cross straight back to the puppet (spec 9).
    fn go_home_centered(&mut self, out: &mut Vec<Action>) {
        // The main display holds the OS origin on macOS and Windows.
        let origin = Point { x: 0.0, y: 0.0 };
        let main = self.cfg.local.iter().find(|d| inside(&d.bounds, origin, 0.0)).or(self.cfg.local.first());
        match main.map(|d| center(&d.bounds)) {
            Some(at) => self.release(at, out),
            None => self.go_home(None, out),
        }
    }

    /// Leave the puppet and show the local cursor at `at` (OS coordinates).
    fn release(&mut self, at: Point, out: &mut Vec<Action>) {
        let Some(old) = self.remote.take() else { return };
        self.returns.leave(&old.client, old.pos);
        out.push(Action::Send(old.client, Msg::Leave));
        self.edge = None;
        out.push(Action::Release(at));
        out.push(Action::SetCapsLock(self.caps));
    }
}

fn center(b: &Rect) -> Point {
    Point { x: b.x + b.w / 2.0, y: b.y + b.h / 2.0 }
}

fn move_to(client: &ClientId, d: &Display, p: Point) -> Action {
    Action::Send(client.clone(), Msg::MoveTo { display: d.id.clone(), x: p.x - d.bounds.x, y: p.y - d.bounds.y })
}

fn inside(b: &Rect, p: Point, slack: f64) -> bool {
    p.x >= b.x - slack && p.x < b.x + b.w + slack && p.y >= b.y - slack && p.y < b.y + b.h + slack
}

/// How far `p` is from the pixels of `b` (0 on it).
fn gap(b: &Rect, p: Point) -> f64 {
    let dx = (b.x - p.x).max(p.x - (b.x + b.w - 1.0)).max(0.0);
    let dy = (b.y - p.y).max(p.y - (b.y + b.h - 1.0)).max(0.0);
    dx.hypot(dy)
}

fn in_corner(b: &Rect, p: Point) -> bool {
    let near_x = p.x - b.x < CORNER || b.x + b.w - p.x <= CORNER;
    let near_y = p.y - b.y < CORNER || b.y + b.h - p.y <= CORNER;
    near_x && near_y
}

/// HID modifier usages, left and right.
fn modifier(usage: u16) -> Option<Modifier> {
    match usage {
        0xE0 | 0xE4 => Some(Modifier::Control),
        0xE1 | 0xE5 => Some(Modifier::Shift),
        0xE2 | 0xE6 => Some(Modifier::Option),
        0xE3 | 0xE7 => Some(Modifier::Command),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoEnv;
    impl Env for NoEnv {
        fn foreground(&self) -> Foreground {
            Foreground::default()
        }
        fn caps_lock(&self) -> bool {
            true
        }
    }

    fn disp(id: &str, client: &str, x: f64, w: f64) -> Display {
        Display {
            id: DisplayId(id.into()),
            client: ClientId(client.into()),
            name: id.into(),
            bounds: Rect { x, y: 0.0, w, h: 100.0 },
            scale: 1.0,
            enabled: true,
            zones: vec![],
            missing: false,
        }
    }

    /// Master "m" (0..100, OS coords at 500..600) with puppet "p" to its right (100..300).
    fn switcher() -> Switcher {
        let mut os = disp("m1", "m", 500.0, 100.0);
        os.bounds.y = 50.0;
        let cfg = Config {
            me: ClientId("m".into()),
            local: vec![os],
            layout: Layout { displays: vec![disp("m1", "m", 0.0, 100.0), disp("p1", "p", 100.0, 200.0)] },
            panic: Some((0x29, 2)),
            ..Default::default()
        };
        let mut s = Switcher::new(cfg);
        s.set_connected(vec![ClientId("p".into())]);
        s
    }

    fn motion(s: &mut Switcher, x: f64, y: f64, dx: f64, dy: f64) -> (bool, Vec<Action>) {
        s.handle(Captured::Motion { at: Point { x, y }, dx, dy }, Instant::now(), &NoEnv)
    }

    fn key(s: &mut Switcher, usage: u16, pressed: bool) -> (bool, Vec<Action>) {
        s.handle(Captured::Input(InputEvent::Key { usage, pressed }), Instant::now(), &NoEnv)
    }

    #[test]
    fn crosses_right_tracks_the_puppet_and_comes_back() {
        let mut s = switcher();
        assert_eq!(motion(&mut s, 550.0, 80.0, 3.0, 0.0), (false, vec![]));
        let (swallow, out) = motion(&mut s, 599.0, 80.0, 3.0, 0.0);
        assert!(swallow, "the crossing move must not reach the OS");
        let p = ClientId("p".into());
        let enter = Msg::Enter { display: DisplayId("p1".into()), x: 0.0, y: 30.0, caps_lock: true };
        assert_eq!(out, vec![Action::Grab, Action::Send(p.clone(), enter)]);

        let (swallow, out) = motion(&mut s, 0.0, 0.0, 10.0, 5.0);
        let to = Msg::MoveTo { display: DisplayId("p1".into()), x: 10.0, y: 35.0 };
        assert!(swallow);
        assert_eq!(out, vec![Action::Send(p.clone(), to)]);

        // Typing goes to the puppet; Caps Lock travels as its state.
        assert_eq!(key(&mut s, 0x04, true).1, vec![Action::Send(p.clone(), Msg::Input(InputEvent::Key { usage: 0x04, pressed: true }))]);
        assert_eq!(
            key(&mut s, CAPS_LOCK, true).1,
            vec![Action::Send(p.clone(), Msg::CapsLock(false)), Action::SetCapsLock(false)],
            "the master's keyboard LED follows at once"
        );

        // Back over the left border: home at the point it left, Caps Lock state carried over.
        let (_, out) = motion(&mut s, 0.0, 0.0, -50.0, 0.0);
        assert_eq!(
            out,
            vec![Action::Send(p, Msg::Leave), Action::Release(Point { x: 599.0, y: 80.0 }), Action::SetCapsLock(false)]
        );
        assert!(!s.is_remote());
    }

    #[test]
    fn dead_zones_hold_the_cursor_back_on_both_sides() {
        use puppet_domain::{Zone, ZoneKind};
        let mut s = switcher();
        let strip = |x| vec![Zone { kind: ZoneKind::Dead, rect: Rect { x, y: 0.0, w: 0.2, h: 1.0 } }];
        // m1: dead at 40..60 on the canvas, 540..560 on its OS.
        s.cfg.layout.displays[0].zones = strip(0.4);
        motion(&mut s, 530.0, 80.0, 3.0, 0.0);
        assert_eq!(motion(&mut s, 545.0, 80.0, 15.0, 0.0), (true, vec![Action::Warp(Point { x: 530.0, y: 80.0 })]));

        // p1: dead at 180..220 on the canvas.
        s.cfg.layout.displays[0].zones.clear();
        s.cfg.layout.displays[1].zones = strip(0.4);
        motion(&mut s, 599.0, 80.0, 3.0, 0.0);
        let p = ClientId("p".into());
        let to = |x, y| vec![Action::Send(p.clone(), Msg::MoveTo { display: DisplayId("p1".into()), x, y })];
        assert_eq!(motion(&mut s, 0.0, 0.0, 75.0, 0.0).1, to(75.0, 30.0));
        assert_eq!(motion(&mut s, 0.0, 0.0, 10.0, 0.0).1, to(75.0, 30.0), "a wall");
        assert_eq!(motion(&mut s, 0.0, 0.0, 10.0, 5.0).1, to(75.0, 35.0), "slides along it");
    }

    #[test]
    fn a_move_reported_past_the_border_still_crosses() {
        let mut s = switcher();
        // Windows reports where a fast move would land, beyond the screen.
        let (swallow, out) = motion(&mut s, 612.0, 80.0, 12.0, 0.0);
        let enter = Msg::Enter { display: DisplayId("p1".into()), x: 0.0, y: 30.0, caps_lock: true };
        assert!(swallow);
        assert_eq!(out, vec![Action::Grab, Action::Send(ClientId("p".into()), enter)]);
    }

    #[test]
    fn held_button_offline_puppet_and_panic() {
        let mut s = switcher();
        s.handle(Captured::Input(InputEvent::Button { button: 0, pressed: true }), Instant::now(), &NoEnv);
        assert!(motion(&mut s, 599.0, 80.0, 3.0, 0.0).1.is_empty(), "no switch mid-drag");
        s.handle(Captured::Input(InputEvent::Button { button: 0, pressed: false }), Instant::now(), &NoEnv);

        s.set_connected(vec![]);
        assert!(motion(&mut s, 599.0, 80.0, 3.0, 0.0).1.is_empty(), "offline puppet is a wall");

        s.set_connected(vec![ClientId("p".into())]);
        motion(&mut s, 550.0, 80.0, -3.0, 0.0);
        assert!(!motion(&mut s, 599.0, 80.0, 3.0, 0.0).1.is_empty());
        assert!(!key(&mut s, 0x29, true).1.iter().any(|a| matches!(a, Action::Release(_))));
        let (swallow, out) = key(&mut s, 0x29, true);
        // Home mid-display, not on the right border it left by, and the user is told.
        assert!(swallow);
        assert_eq!(out[1..], [Action::Release(Point { x: 550.0, y: 100.0 }), Action::SetCapsLock(true), Action::Panicked]);
        assert!(motion(&mut s, 550.0, 100.0, 3.0, 0.0).1.is_empty(), "a nudge stays home");

        // Dropping the session while remote also brings the cursor home.
        motion(&mut s, 550.0, 80.0, -3.0, 0.0);
        motion(&mut s, 599.0, 80.0, 3.0, 0.0);
        assert!(s.is_remote());
        assert!(s.set_connected(vec![]).iter().any(|a| matches!(a, Action::Release(_))));
    }

    #[test]
    fn hotkeys_parse_and_cycle() {
        let usage = |c: &str| (c == "KeyN").then_some(0x11);
        let hk = Hotkey::parse("Ctrl+Alt+KeyN", &usage).unwrap();
        assert!(hk.ctrl && hk.alt && !hk.shift && hk.usage == 0x11);
        let mut s = switcher();
        s.cfg.next_display = Some(hk);
        key(&mut s, 0xE0, true);
        key(&mut s, 0xE2, true);
        let (swallow, out) = key(&mut s, 0x11, true);
        assert!(swallow && out[0] == Action::Grab && s.is_remote());
        let (_, out) = key(&mut s, 0x11, true);
        assert!(out[1] == Action::Release(Point { x: 550.0, y: 100.0 }) && !s.is_remote());
    }
}
