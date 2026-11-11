//! Display arrangement (spec 4). All rects live in one shared virtual desktop (logical
//! pixels), the way ShareMouse places local and remote monitors on a single layout canvas.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::ClientId;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    fn right(&self) -> f64 {
        self.x + self.w
    }
    fn bottom(&self) -> f64 {
        self.y + self.h
    }
    fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Monitor identity, unique across the LAN: the adapter prefixes the OS's monitor name with
/// the client id, so a layout survives reboots and re-plugging (ShareMouse keys layouts by
/// monitor too).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DisplayId(pub String);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Display {
    pub id: DisplayId,
    pub client: ClientId,
    /// What the OS calls it ("Built-in Retina Display", "DELL U2720Q").
    pub name: String,
    /// Logical size. On `Client.displays` the position is the OS's own arrangement; on a
    /// `Layout` it is the place on the shared canvas.
    pub bounds: Rect,
    /// Native pixels per logical pixel.
    pub scale: f64,
    /// Disabled displays stay in the layout but are skipped when switching (spec 4).
    pub enabled: bool,
}

/// Switching options of the Display Manager, as in ShareMouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// Leaving the outermost edge enters the display on the opposite side ("LoopSwitch").
    pub wrap_around: bool,
    /// Treat neighbours as equally long along the shared edge, so any point of the edge
    /// crosses and lands at the same relative position ("EasySwitch").
    pub equalize: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Layout {
    pub displays: Vec<Display>,
}

/// A named, saved layout the master can toggle between.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub layout: Layout,
}

impl Layout {
    pub fn get(&self, id: &DisplayId) -> Option<&Display> {
        self.displays.iter().find(|d| &d.id == id)
    }

    /// Bring `client`'s displays up to date with what it reports now: known ones keep their
    /// place and on/off state but take the new size (resolution change), gone ones leave,
    /// new ones are placed keeping the client's own arrangement (ShareMouse "autopos").
    // shortcut: an unplugged monitor loses its place; keep it as "offline" if users miss it.
    pub fn sync(&mut self, client: &ClientId, reported: &[Display]) {
        self.displays.retain(|d| &d.client != client || reported.iter().any(|r| r.id == d.id));
        // Where the client's OS origin sits on the canvas: from a display already placed,
        // else to the right of everything, top-aligned.
        let offset = reported
            .iter()
            .find_map(|r| self.get(&r.id).map(|d| (d.bounds.x - r.bounds.x, d.bounds.y - r.bounds.y)))
            .unwrap_or_else(|| {
                let right = self.displays.iter().map(|d| d.bounds.right()).fold(f64::NAN, f64::max);
                let top = self.displays.iter().map(|d| d.bounds.y).fold(f64::NAN, f64::min);
                let min_x = reported.iter().map(|r| r.bounds.x).fold(f64::NAN, f64::min);
                let min_y = reported.iter().map(|r| r.bounds.y).fold(f64::NAN, f64::min);
                (if right.is_nan() { 0.0 } else { right } - min_x, if top.is_nan() { 0.0 } else { top } - min_y)
            });
        for r in reported {
            match self.displays.iter_mut().find(|d| d.id == r.id) {
                Some(d) => {
                    d.name.clone_from(&r.name);
                    (d.bounds.w, d.bounds.h, d.scale) = (r.bounds.w, r.bounds.h, r.scale);
                }
                None => {
                    let mut bounds = Rect { x: r.bounds.x + offset.0, y: r.bounds.y + offset.1, ..r.bounds };
                    // Snap only on a collision: the client's own monitors keep their arrangement.
                    if self.displays.iter().any(|d| d.bounds.overlaps(&bounds)) {
                        bounds = self.snap(&r.id, bounds);
                    }
                    self.displays.push(Display { client: client.clone(), bounds, enabled: true, ..r.clone() });
                }
            }
        }
    }

    /// Where a display dropped at `want` ends up: flush against the nearest edge of another
    /// display, overlapping none (ShareMouse `findNearestSnapPosition`). Unchanged when it is
    /// the only display.
    pub fn snap(&self, id: &DisplayId, want: Rect) -> Rect {
        let others: Vec<&Rect> = self.displays.iter().filter(|d| &d.id != id).map(|d| &d.bounds).collect();
        let clamp = |v: f64, lo: f64, hi: f64| v.max(lo).min(hi);
        others
            .iter()
            .flat_map(|o| {
                // Keep at least 1 px of shared edge so the two displays can be crossed.
                let y = clamp(want.y, o.y - want.h + 1.0, o.bottom() - 1.0);
                let x = clamp(want.x, o.x - want.w + 1.0, o.right() - 1.0);
                [(o.x - want.w, y), (o.right(), y), (x, o.y - want.h), (x, o.bottom())]
            })
            .map(|(x, y)| Rect { x: x.round(), y: y.round(), ..want })
            .filter(|c| !others.iter().any(|o| c.overlaps(o)))
            .min_by(|a, b| dist2(a, &want).total_cmp(&dist2(b, &want)))
            .unwrap_or(want)
    }

    /// The display touching `from`'s `edge` at the exit point, and the entry point on it.
    /// Coordinates are on the shared canvas, so displays of different resolutions line up
    /// by their logical size (spec 4 quality).
    pub fn cross(&self, from: &DisplayId, edge: Edge, exit: Point, opts: DisplaySettings) -> Option<(&Display, Point)> {
        let src = self.get(from)?.bounds;
        const EPS: f64 = 1.0;
        let horizontal = matches!(edge, Edge::Left | Edge::Right);
        // Span of `r` along the crossed edge, and the exit coordinate on that axis.
        let span = |r: &Rect| if horizontal { (r.y, r.bottom()) } else { (r.x, r.right()) };
        let along = if horizontal { exit.y } else { exit.x };
        let (s0, s1) = span(&src);
        let candidates = || self.displays.iter().filter(|d| d.enabled && &d.id != from);

        let touching = candidates().filter(|d| {
            let b = d.bounds;
            match edge {
                Edge::Right => (b.x - src.right()).abs() < EPS,
                Edge::Left => (b.right() - src.x).abs() < EPS,
                Edge::Bottom => (b.y - src.bottom()).abs() < EPS,
                Edge::Top => (b.bottom() - src.y).abs() < EPS,
            }
        });
        let hit = |d: &&Display| {
            let (a, b) = span(&d.bounds);
            along >= a && along < b
        };
        let direct = if opts.equalize {
            // The relative position along the source edge picks the point on the neighbours'
            // combined span.
            let ns: Vec<_> = touching.filter(|d| span(&d.bounds).0 < s1 && span(&d.bounds).1 > s0).collect();
            let lo = ns.iter().map(|d| span(&d.bounds).0).fold(f64::INFINITY, f64::min);
            let hi = ns.iter().map(|d| span(&d.bounds).1).fold(f64::NEG_INFINITY, f64::max);
            let at = lo + (along - s0) / (s1 - s0) * (hi - lo);
            ns.into_iter().find(|d| at >= span(&d.bounds).0 && at < span(&d.bounds).1).map(|d| (d, at))
        } else {
            touching.into_iter().find(hit).map(|d| (d, along))
        };
        let (target, at) = match direct {
            Some(t) => t,
            // Wrap: the outermost display on the opposite side, on the same row/column.
            None if opts.wrap_around => {
                let row = candidates().filter(hit);
                let outermost = match edge {
                    Edge::Right => row.min_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x)),
                    Edge::Left => row.max_by(|a, b| a.bounds.right().total_cmp(&b.bounds.right())),
                    Edge::Bottom => row.min_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y)),
                    Edge::Top => row.max_by(|a, b| a.bounds.bottom().total_cmp(&b.bounds.bottom())),
                };
                (outermost?, along)
            }
            None => return None,
        };
        let b = target.bounds;
        // Land one pixel inside the target so the next move does not bounce back.
        let entry = match edge {
            Edge::Right => Point { x: b.x, y: at },
            Edge::Left => Point { x: b.right() - 1.0, y: at },
            Edge::Bottom => Point { x: at, y: b.y },
            Edge::Top => Point { x: at, y: b.bottom() - 1.0 },
        };
        Some((target, entry))
    }

    /// Convert a point in the shared layout to native pixels on the display's own screen.
    pub fn to_native(display: &Display, p: Point) -> Point {
        let b = display.bounds;
        Point { x: (p.x - b.x) * display.scale, y: (p.y - b.y) * display.scale }
    }
}

fn dist2(a: &Rect, b: &Rect) -> f64 {
    (a.x - b.x).powi(2) + (a.y - b.y).powi(2)
}

/// Where the cursor was when it left each client, so coming back puts it there again
/// instead of at the crossing point (spec 4 quality).
#[derive(Debug, Default)]
pub struct ReturnPoints(HashMap<ClientId, Point>);

impl ReturnPoints {
    pub fn leave(&mut self, client: &ClientId, at: Point) {
        self.0.insert(client.clone(), at);
    }

    /// The remembered point when there is one, else the edge `entry`.
    pub fn enter(&mut self, client: &ClientId, entry: Point) -> Point {
        self.0.remove(client).unwrap_or(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disp(id: &str, client: &str, x: f64, y: f64, w: f64, h: f64) -> Display {
        Display {
            id: DisplayId(id.into()),
            client: ClientId(client.into()),
            name: id.into(),
            bounds: Rect { x, y, w, h },
            scale: 1.0,
            enabled: true,
        }
    }
    const PLAIN: DisplaySettings = DisplaySettings { wrap_around: false, equalize: false };

    #[test]
    fn crosses_to_neighbor_and_skips_disabled() {
        let mut layout = Layout {
            displays: vec![disp("mac", "a", 0.0, 0.0, 1920.0, 1080.0), disp("pc", "b", 1920.0, 200.0, 1280.0, 720.0)],
        };
        let mac = DisplayId("mac".into());

        let (d, entry) = layout.cross(&mac, Edge::Right, Point { x: 1919.0, y: 500.0 }, PLAIN).unwrap();
        assert_eq!(d.id.0, "pc");
        assert_eq!(entry, Point { x: 1920.0, y: 500.0 });

        // Above the neighbor's vertical span: no crossing, unless equalized.
        assert!(layout.cross(&mac, Edge::Right, Point { x: 1919.0, y: 100.0 }, PLAIN).is_none());
        let eq = DisplaySettings { equalize: true, ..PLAIN };
        let (d, entry) = layout.cross(&mac, Edge::Right, Point { x: 1919.0, y: 0.0 }, eq).unwrap();
        assert_eq!((d.id.0.as_str(), entry), ("pc", Point { x: 1920.0, y: 200.0 }));
        let (_, entry) = layout.cross(&mac, Edge::Right, Point { x: 1919.0, y: 540.0 }, eq).unwrap();
        assert_eq!(entry.y, 200.0 + 360.0);

        layout.displays[1].enabled = false;
        assert!(layout.cross(&mac, Edge::Right, Point { x: 1919.0, y: 500.0 }, PLAIN).is_none());
    }

    #[test]
    fn wraps_around_to_the_opposite_side() {
        let layout = Layout {
            displays: vec![disp("a", "a", 0.0, 0.0, 100.0, 100.0), disp("b", "b", 100.0, 0.0, 100.0, 100.0)],
        };
        let b = DisplayId("b".into());
        assert!(layout.cross(&b, Edge::Right, Point { x: 199.0, y: 50.0 }, PLAIN).is_none());
        let wrap = DisplaySettings { wrap_around: true, ..PLAIN };
        let (d, entry) = layout.cross(&b, Edge::Right, Point { x: 199.0, y: 50.0 }, wrap).unwrap();
        assert_eq!((d.id.0.as_str(), entry), ("a", Point { x: 0.0, y: 50.0 }));
    }

    #[test]
    fn snaps_flush_without_overlap() {
        let layout = Layout { displays: vec![disp("a", "a", 0.0, 0.0, 100.0, 100.0), disp("b", "b", 500.0, 0.0, 50.0, 50.0)] };
        let b = DisplayId("b".into());
        // Dropped overlapping the right part of "a": pushed out to its right edge.
        assert_eq!(layout.snap(&b, Rect { x: 80.0, y: 20.0, w: 50.0, h: 50.0 }), Rect { x: 100.0, y: 20.0, w: 50.0, h: 50.0 });
        // Dropped far below: keeps at least a pixel of shared edge.
        assert_eq!(layout.snap(&b, Rect { x: 10.0, y: 400.0, w: 50.0, h: 50.0 }), Rect { x: 10.0, y: 100.0, w: 50.0, h: 50.0 });
    }

    #[test]
    fn sync_keeps_places_updates_sizes_and_places_newcomers() {
        let mut layout = Layout::default();
        let (a, b) = (ClientId("a".into()), ClientId("b".into()));
        layout.sync(&a, &[disp("a1", "a", 0.0, 0.0, 1440.0, 900.0)]);
        // b's OS puts its second screen left of its main one; the pair lands right of a1.
        layout.sync(&b, &[disp("b1", "b", 0.0, 0.0, 1920.0, 1080.0), disp("b2", "b", -1280.0, 0.0, 1280.0, 1024.0)]);
        let x = |id: &str| layout.get(&DisplayId(id.into())).unwrap().bounds.x;
        assert_eq!((x("b2"), x("b1")), (1440.0, 2720.0));

        layout.displays[0].enabled = false;
        // a1 changed resolution and a2 was plugged in to its right; b is untouched.
        layout.sync(&a, &[disp("a1", "a", 0.0, 0.0, 1680.0, 1050.0), disp("a2", "a", 1680.0, 0.0, 800.0, 600.0)]);
        let a1 = layout.get(&DisplayId("a1".into())).unwrap();
        assert_eq!((a1.bounds.w, a1.enabled), (1680.0, false));
        assert!(layout.get(&DisplayId("a2".into())).is_some_and(|d| !d.bounds.overlaps(&a1.bounds)));

        layout.sync(&b, &[disp("b1", "b", 0.0, 0.0, 1920.0, 1080.0)]);
        assert!(layout.get(&DisplayId("b2".into())).is_none());
    }

    #[test]
    fn maps_layout_point_to_native_resolution() {
        // A 4K screen at 200%: 1920x1080 on the canvas.
        let d = Display { scale: 2.0, ..disp("4k", "b", 1920.0, 0.0, 1920.0, 1080.0) };
        assert_eq!(Layout::to_native(&d, Point { x: 1920.0 + 960.0, y: 540.0 }), Point { x: 1920.0, y: 1080.0 });
    }

    #[test]
    fn returns_to_the_last_position() {
        let (mut rp, c) = (ReturnPoints::default(), ClientId("m".into()));
        let edge = Point { x: 0.0, y: 10.0 };
        assert_eq!(rp.enter(&c, edge), edge);
        rp.leave(&c, Point { x: 500.0, y: 300.0 });
        assert_eq!(rp.enter(&c, edge), Point { x: 500.0, y: 300.0 });
        assert_eq!(rp.enter(&c, edge), edge);
    }
}
