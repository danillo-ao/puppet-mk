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
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }
    /// Largest of the horizontal and vertical distances between the two (0 when touching).
    fn gap(&self, o: &Rect) -> f64 {
        let dx = (o.x - self.right()).max(self.x - o.right()).max(0.0);
        let dy = (o.y - self.bottom()).max(self.y - o.bottom()).max(0.0);
        dx.max(dy)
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
    /// Drawn by the master (spec 13); none overlap.
    #[serde(default)]
    pub zones: Vec<Zone>,
    /// Unplugged while its profile was locked (spec 14): kept in place, never crossed into.
    #[serde(default)]
    pub missing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ZoneKind {
    /// A wall: the cursor cannot go in.
    Dead,
    /// The cursor cannot arrive on this display through it.
    BlockIn,
    /// The cursor cannot leave this display through it.
    BlockOut,
}

/// A rectangle on a display, in fractions of its size (0..1) so it keeps its place when the
/// resolution changes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub kind: ZoneKind,
    pub rect: Rect,
}

impl Display {
    fn area(&self, z: &Zone) -> Rect {
        let b = self.bounds;
        Rect { x: b.x + z.rect.x * b.w, y: b.y + z.rect.y * b.h, w: z.rect.w * b.w, h: z.rect.h * b.h }
    }

    /// The kind of zone under `p` (canvas coordinates).
    pub fn zone_at(&self, p: Point) -> Option<ZoneKind> {
        self.zones.iter().find(|z| self.area(z).contains(p)).map(|z| z.kind)
    }

    fn walkable(&self, p: Point) -> bool {
        self.bounds.contains(p) && self.zone_at(p) != Some(ZoneKind::Dead)
    }

    /// Where a cursor going from `from` to `to` on this display stops: dead zones are walls it
    /// slides along. A point already inside one (drawn under the cursor, a return point) goes
    /// out its nearest side; when no side is free it is left alone so the cursor never traps.
    pub fn wall(&self, from: Point, to: Point) -> Point {
        if self.zone_at(to) != Some(ZoneKind::Dead) {
            return to;
        }
        let nearest = |ps: Vec<Point>| ps.into_iter().filter(|p| self.walkable(*p)).min_by(|a, b| d2(*a, to).total_cmp(&d2(*b, to)));
        nearest(vec![Point { x: from.x, y: to.y }, Point { x: to.x, y: from.y }, from])
            .or_else(|| {
                let out = self.zones.iter().map(|z| self.area(z)).filter(|a| a.contains(to)).flat_map(|a| {
                    [
                        Point { x: a.x - 1.0, y: to.y },
                        Point { x: a.right(), y: to.y },
                        Point { x: to.x, y: a.y - 1.0 },
                        Point { x: to.x, y: a.bottom() },
                    ]
                });
                nearest(out.collect())
            })
            .unwrap_or(to)
    }
}

fn d2(a: Point, b: Point) -> f64 {
    (a.x - b.x).powi(2) + (a.y - b.y).powi(2)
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
    /// Spec 14: while active, nothing may change the arrangement.
    #[serde(default)]
    pub locked: bool,
}

impl Layout {
    pub fn get(&self, id: &DisplayId) -> Option<&Display> {
        self.displays.iter().find(|d| &d.id == id)
    }

    /// Bring `client`'s displays up to date with what it reports now: known ones keep their
    /// place and on/off state but take the new size (resolution change), gone ones leave,
    /// new ones are placed keeping the client's own arrangement (ShareMouse "autopos").
    /// `locked` (spec 14): gone ones stay as missing and new ones arrive turned off.
    pub fn sync(&mut self, client: &ClientId, reported: &[Display], locked: bool) {
        let reported_ids = |d: &Display| reported.iter().any(|r| r.id == d.id);
        if locked {
            self.displays.iter_mut().filter(|d| &d.client == client).for_each(|d| d.missing = !reported_ids(d));
        } else {
            self.displays.retain(|d| &d.client != client || reported_ids(d));
        }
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
                    // Locked too: the place stays, the size follows the screen so the cursor maps right.
                    (d.bounds.w, d.bounds.h, d.scale) = (r.bounds.w, r.bounds.h, r.scale);
                }
                None => {
                    let mut bounds = Rect { x: r.bounds.x + offset.0, y: r.bounds.y + offset.1, ..r.bounds };
                    // Snap only on a collision: the client's own monitors keep their arrangement.
                    if self.displays.iter().any(|d| d.bounds.overlaps(&bounds)) {
                        bounds = self.snap(&r.id, bounds, 0.0);
                    }
                    self.displays.push(Display { client: client.clone(), bounds, enabled: !locked, missing: false, ..r.clone() });
                }
            }
        }
    }

    /// Where a display dropped at `want` ends up (spec 13). Within `reach` of a neighbour its
    /// edges go flush and its sides line up; dropped further away it stays where it was put.
    /// Dropped onto another display it goes flush against the nearest edge instead
    /// (ShareMouse `findNearestSnapPosition`).
    pub fn snap(&self, id: &DisplayId, want: Rect, reach: f64) -> Rect {
        let others: Vec<&Rect> = self.displays.iter().filter(|d| &d.id != id).map(|d| &d.bounds).collect();
        let free = |c: &Rect| !others.iter().any(|o| c.overlaps(o));
        let round = |r: Rect| Rect { x: r.x.round(), y: r.y.round(), ..r };
        if free(&want) {
            let near: Vec<&&Rect> = others.iter().filter(|o| o.gap(&want) <= reach).collect();
            let pick = |at: f64, cands: &mut dyn Iterator<Item = f64>| {
                cands.filter(|c| (c - at).abs() <= reach).min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())).unwrap_or(at)
            };
            let x = pick(want.x, &mut near.iter().flat_map(|o| [o.x - want.w, o.right(), o.x, o.right() - want.w]));
            let y = pick(want.y, &mut near.iter().flat_map(|o| [o.y - want.h, o.bottom(), o.y, o.bottom() - want.h]));
            // Both axes, else one, else as dropped: a magnet never pulls into an overlap.
            let snapped = [Rect { x, y, ..want }, Rect { x, ..want }, Rect { y, ..want }].into_iter().find(|c| free(c));
            return round(snapped.unwrap_or(want));
        }
        let clamp = |v: f64, lo: f64, hi: f64| v.max(lo).min(hi);
        let flush = others
            .iter()
            .flat_map(|o| {
                // Keep at least 1 px of shared edge so the two displays can be crossed.
                let y = clamp(want.y, o.y - want.h + 1.0, o.bottom() - 1.0);
                let x = clamp(want.x, o.x - want.w + 1.0, o.right() - 1.0);
                [(o.x - want.w, y), (o.right(), y), (x, o.y - want.h), (x, o.bottom())]
            })
            .map(|(x, y)| round(Rect { x, y, ..want }))
            .filter(|c| free(c))
            .min_by(|a, b| dist2(a, &want).total_cmp(&dist2(b, &want)));
        // Pushed out flush, it still lines up with its neighbours like a free drop.
        flush.map_or(want, |f| self.snap(id, f, reach))
    }

    /// The display touching `from`'s `edge` at the exit point, and the entry point on it.
    /// Coordinates are on the shared canvas, so displays of different resolutions line up
    /// by their logical size (spec 4 quality).
    pub fn cross(&self, from: &DisplayId, edge: Edge, exit: Point, opts: DisplaySettings) -> Option<(&Display, Point)> {
        let src_display = self.get(from)?;
        // Spec 13: no way out through a dead or block-out zone, no way in through a dead or block-in one.
        if matches!(src_display.zone_at(exit), Some(ZoneKind::Dead | ZoneKind::BlockOut)) {
            return None;
        }
        let src = src_display.bounds;
        const EPS: f64 = 1.0;
        let horizontal = matches!(edge, Edge::Left | Edge::Right);
        // Span of `r` along the crossed edge, and the exit coordinate on that axis.
        let span = |r: &Rect| if horizontal { (r.y, r.bottom()) } else { (r.x, r.right()) };
        let along = if horizontal { exit.y } else { exit.x };
        let (s0, s1) = span(&src);
        let candidates = || self.displays.iter().filter(|d| d.enabled && !d.missing && &d.id != from);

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
        if matches!(target.zone_at(entry), Some(ZoneKind::Dead | ZoneKind::BlockIn)) {
            return None;
        }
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
            zones: vec![],
            missing: false,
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
        let at = |x, y| Rect { x, y, w: 50.0, h: 50.0 };
        // Dropped overlapping the right part of "a": pushed out to its right edge and top-aligned.
        assert_eq!(layout.snap(&b, at(80.0, 20.0), 40.0), at(100.0, 0.0));
        // Same without the magnet (keyboard): only pushed out.
        assert_eq!(layout.snap(&b, at(80.0, 20.0), 0.0), at(100.0, 20.0));
        // Dropped just below: pulled flush and left-aligned.
        assert_eq!(layout.snap(&b, at(10.0, 120.0), 40.0), at(0.0, 100.0));
        // Right of it, nearly top-aligned: flush and top-aligned.
        assert_eq!(layout.snap(&b, at(130.0, 8.0), 40.0), at(100.0, 0.0));
        // Pulled out of reach: stays where dropped.
        assert_eq!(layout.snap(&b, at(10.0, 400.0), 40.0), at(10.0, 400.0));
        // No magnet (keyboard nudges): free unless it overlaps.
        assert_eq!(layout.snap(&b, at(103.0, 7.0), 0.0), at(103.0, 7.0));
    }

    #[test]
    fn zones_block_crossings_and_wall_off_dead_areas() {
        let zone = |kind, x, y, w, h| Zone { kind, rect: Rect { x, y, w, h } };
        let mut layout = Layout { displays: vec![disp("a", "a", 0.0, 0.0, 100.0, 100.0), disp("b", "b", 100.0, 0.0, 100.0, 100.0)] };
        let (a, b) = (DisplayId("a".into()), DisplayId("b".into()));
        let right = |y| Point { x: 99.0, y };
        // a's right edge, top half: no way out.
        layout.displays[0].zones = vec![zone(ZoneKind::BlockOut, 0.9, 0.0, 0.1, 0.5)];
        assert!(layout.cross(&a, Edge::Right, right(20.0), PLAIN).is_none());
        assert!(layout.cross(&a, Edge::Right, right(70.0), PLAIN).is_some());
        // ...but coming back in through it is fine.
        assert!(layout.cross(&b, Edge::Left, Point { x: 100.0, y: 20.0 }, PLAIN).is_some());
        // b's left edge, bottom half: no way in.
        layout.displays[1].zones = vec![zone(ZoneKind::BlockIn, 0.0, 0.5, 0.1, 0.5)];
        assert!(layout.cross(&a, Edge::Right, right(70.0), PLAIN).is_none());

        // A dead square in the middle of b: the cursor slides along it, never in.
        layout.displays[1].zones = vec![zone(ZoneKind::Dead, 0.4, 0.4, 0.2, 0.2)];
        let d = layout.get(&b).unwrap();
        assert_eq!(d.zone_at(Point { x: 150.0, y: 50.0 }), Some(ZoneKind::Dead));
        assert_eq!(d.wall(Point { x: 130.0, y: 45.0 }, Point { x: 145.0, y: 50.0 }), Point { x: 130.0, y: 50.0 });
        // Already inside: out the nearest side.
        assert_eq!(d.wall(Point { x: 142.0, y: 50.0 }, Point { x: 142.0, y: 50.0 }), Point { x: 139.0, y: 50.0 });
        assert!(layout.cross(&a, Edge::Right, right(50.0), PLAIN).is_some(), "the edge is clear");
        // Covering everything: left alone rather than trapping the cursor.
        layout.displays[1].zones = vec![zone(ZoneKind::Dead, 0.0, 0.0, 1.0, 1.0)];
        let p = Point { x: 150.0, y: 50.0 };
        assert_eq!(layout.get(&b).unwrap().wall(p, p), p);
    }

    #[test]
    fn sync_keeps_places_updates_sizes_and_places_newcomers() {
        let mut layout = Layout::default();
        let (a, b) = (ClientId("a".into()), ClientId("b".into()));
        layout.sync(&a, &[disp("a1", "a", 0.0, 0.0, 1440.0, 900.0)], false);
        // b's OS puts its second screen left of its main one; the pair lands right of a1.
        layout.sync(&b, &[disp("b1", "b", 0.0, 0.0, 1920.0, 1080.0), disp("b2", "b", -1280.0, 0.0, 1280.0, 1024.0)], false);
        let x = |id: &str| layout.get(&DisplayId(id.into())).unwrap().bounds.x;
        assert_eq!((x("b2"), x("b1")), (1440.0, 2720.0));

        layout.displays[0].enabled = false;
        // a1 changed resolution and a2 was plugged in to its right; b is untouched.
        layout.sync(&a, &[disp("a1", "a", 0.0, 0.0, 1680.0, 1050.0), disp("a2", "a", 1680.0, 0.0, 800.0, 600.0)], false);
        let a1 = layout.get(&DisplayId("a1".into())).unwrap();
        assert_eq!((a1.bounds.w, a1.enabled), (1680.0, false));
        assert!(layout.get(&DisplayId("a2".into())).is_some_and(|d| !d.bounds.overlaps(&a1.bounds)));

        layout.sync(&b, &[disp("b1", "b", 0.0, 0.0, 1920.0, 1080.0)], false);
        assert!(layout.get(&DisplayId("b2".into())).is_none());
    }

    #[test]
    fn locked_sync_keeps_the_gone_and_turns_off_the_new() {
        let b = ClientId("b".into());
        let mut layout = Layout { displays: vec![disp("a1", "a", 0.0, 0.0, 100.0, 100.0), disp("b1", "b", 100.0, 0.0, 100.0, 100.0)] };
        // b1 unplugged, b2 plugged in: b1 stays (missing, not crossable), b2 comes in off.
        layout.sync(&b, &[disp("b2", "b", 0.0, 0.0, 50.0, 50.0)], true);
        let get = |l: &Layout, id: &str| l.get(&DisplayId(id.into())).cloned().unwrap();
        assert!(get(&layout, "b1").missing);
        assert!(!get(&layout, "b2").enabled);
        assert!(layout.cross(&DisplayId("a1".into()), Edge::Right, Point { x: 99.0, y: 50.0 }, PLAIN).is_none());
        // b1 back with a new resolution: same place, new size, no longer missing.
        layout.sync(&b, &[disp("b1", "b", 0.0, 0.0, 200.0, 120.0), disp("b2", "b", 0.0, 0.0, 50.0, 50.0)], true);
        let b1 = get(&layout, "b1");
        assert_eq!((b1.bounds, b1.missing), (Rect { x: 100.0, y: 0.0, w: 200.0, h: 120.0 }, false));
        // Unlocked: gone ones leave as usual.
        layout.sync(&b, &[disp("b2", "b", 0.0, 0.0, 50.0, 50.0)], false);
        assert!(layout.get(&DisplayId("b1".into())).is_none());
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
