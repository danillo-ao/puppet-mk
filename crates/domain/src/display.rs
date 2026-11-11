//! Display arrangement. All rects live in one shared virtual desktop (logical pixels),
//! the way ShareMouse places local and remote monitors on a single layout canvas.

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Monitor identity: the OS's vendor/model/serial, so a layout survives reboots and
/// re-plugging (ShareMouse keys layouts the same way).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DisplayId(pub String);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Display {
    pub id: DisplayId,
    pub client: ClientId,
    pub bounds: Rect,
    /// Disabled displays stay in the layout but are skipped when switching (spec 4).
    pub enabled: bool,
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
    /// The display touching `from`'s `edge` at the exit point, and the entry point on it.
    /// The position along the edge maps proportionally, so displays with different
    /// resolutions line up (spec 4 quality).
    pub fn cross(&self, from: &DisplayId, edge: Edge, exit: Point) -> Option<(&Display, Point)> {
        let src = self.displays.iter().find(|d| &d.id == from)?.bounds;
        const EPS: f64 = 1.0;
        self.displays.iter().filter(|d| d.enabled && &d.id != from).find_map(|d| {
            let b = d.bounds;
            let (touches, overlap) = match edge {
                Edge::Right => ((b.x - src.right()).abs() < EPS, exit.y >= b.y && exit.y < b.bottom()),
                Edge::Left => ((b.right() - src.x).abs() < EPS, exit.y >= b.y && exit.y < b.bottom()),
                Edge::Bottom => ((b.y - src.bottom()).abs() < EPS, exit.x >= b.x && exit.x < b.right()),
                Edge::Top => ((b.bottom() - src.y).abs() < EPS, exit.x >= b.x && exit.x < b.right()),
            };
            if !(touches && overlap) {
                return None;
            }
            // Land one pixel inside the target so the next move does not bounce back.
            let entry = match edge {
                Edge::Right => Point { x: b.x, y: exit.y },
                Edge::Left => Point { x: b.right() - 1.0, y: exit.y },
                Edge::Bottom => Point { x: exit.x, y: b.y },
                Edge::Top => Point { x: exit.x, y: b.bottom() - 1.0 },
            };
            Some((d, entry))
        })
    }

    /// Convert a point in the shared layout to pixels on the display's own screen,
    /// whose native size may differ from its size on the layout canvas.
    pub fn to_native(display: &Display, p: Point, native_w: f64, native_h: f64) -> Point {
        let b = display.bounds;
        Point { x: (p.x - b.x) / b.w * native_w, y: (p.y - b.y) / b.h * native_h }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disp(id: &str, client: &str, x: f64, y: f64, w: f64, h: f64) -> Display {
        Display {
            id: DisplayId(id.into()),
            client: ClientId(client.into()),
            bounds: Rect { x, y, w, h },
            enabled: true,
        }
    }

    #[test]
    fn crosses_to_neighbor_and_skips_disabled() {
        let mut layout = Layout {
            displays: vec![disp("mac", "a", 0.0, 0.0, 1920.0, 1080.0), disp("pc", "b", 1920.0, 200.0, 1280.0, 720.0)],
        };
        let mac = DisplayId("mac".into());

        let (d, entry) = layout.cross(&mac, Edge::Right, Point { x: 1919.0, y: 500.0 }).unwrap();
        assert_eq!(d.id.0, "pc");
        assert_eq!(entry, Point { x: 1920.0, y: 500.0 });

        // Above the neighbor's vertical span: no crossing.
        assert!(layout.cross(&mac, Edge::Right, Point { x: 1919.0, y: 100.0 }).is_none());

        layout.displays[1].enabled = false;
        assert!(layout.cross(&mac, Edge::Right, Point { x: 1919.0, y: 500.0 }).is_none());
    }

    #[test]
    fn maps_layout_point_to_native_resolution() {
        // A 4K screen drawn at 1920x1080 on the canvas.
        let d = disp("4k", "b", 1920.0, 0.0, 1920.0, 1080.0);
        let p = Layout::to_native(&d, Point { x: 1920.0 + 960.0, y: 540.0 }, 3840.0, 2160.0);
        assert_eq!(p, Point { x: 1920.0, y: 1080.0 });
    }
}
