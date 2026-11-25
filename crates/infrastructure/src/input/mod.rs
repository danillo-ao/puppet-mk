//! OS input: capture on the master, injection on the puppet, and the local monitor list.
//! Same functions on every OS (ShareMouse uses the same APIs on macOS: CGEventTap,
//! CGEventPost, CGSSetConnectionProperty, IOHIDSetModifierLockState).
//!
//! - `capture(on_event)`: blocks this thread, hands every physical event to `on_event`;
//!   `true` swallows it.
//! - `grab()` / `release(at)`: hide and freeze the cursor / show it at `at`; `warp(at)`
//!   moves the visible cursor.
//! - `caps_lock()` / `set_caps_lock(on)`, `foreground()`, `displays(client)`.
//! - `Injector`: replays a puppet's events.

pub mod keymap;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
pub use windows::*;

use puppet_domain::{ClientId, Display, DisplayId, Rect};

/// Builds the ids the way the layout keys them: client id + OS monitor name, `#n` for
/// identical names (same scheme as before the native listing, so saved layouts still match).
fn named(client: &ClientId, monitors: Vec<(String, Rect, f64)>) -> Vec<Display> {
    let mut seen: Vec<String> = Vec::new();
    monitors
        .into_iter()
        .map(|(name, bounds, scale)| {
            let n = seen.iter().filter(|s| **s == name).count();
            seen.push(name.clone());
            let id = if n == 0 { format!("{client}/{name}") } else { format!("{client}/{name}#{n}") };
            Display { id: DisplayId(id), client: client.clone(), name, bounds, scale, enabled: true, zones: vec![], missing: false }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_monitor_names_get_distinct_ids() {
        let r = Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
        let ids: Vec<_> =
            named(&ClientId("c".into()), vec![("A".into(), r, 1.0), ("A".into(), r, 1.0), ("B".into(), r, 1.0)])
                .into_iter()
                .map(|d| d.id.0)
                .collect();
        assert_eq!(ids, ["c/A", "c/A#1", "c/B"]);
    }
}
