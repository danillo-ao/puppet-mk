//! Spec 7: the tray (Windows, Linux) / menu bar (macOS) icon. It shows the service state as a
//! dot on the app icon; left click opens the window, right click the menu (ShareMouse splits
//! its tray clicks the same way). Texts come from the UI's locale files (en / pt-BR).

use std::{
    sync::{LazyLock, Mutex},
    time::Duration,
};

use puppet_application::ports::SettingsRepository;
use puppet_domain::ServiceState;
use puppet_infrastructure::{
    persistence::TomlSettingsRepository,
    system::{self, locale, service},
};
use serde_json::Value;
use tauri::{
    AppHandle, Emitter, Manager, Wry,
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

/// 128 px stays sharp on a 2x menu bar (22 pt).
static ICON: LazyLock<Image<'static>> =
    LazyLock::new(|| Image::from_bytes(include_bytes!("../icons/tray.png")).expect("bundled icon"));
/// Same pace as the daemon's own settings watch.
const POLL: Duration = Duration::from_secs(2);
/// Menu item ids, which are also their keys under `tray` in the locale files.
const ITEMS: [&str; 4] = ["open", "displays", "restart", "quit"];

struct Tray {
    items: Vec<MenuItem<Wry>>,
    /// The `tray` object of the current language.
    text: Mutex<Value>,
    /// What the icon shows; `None` makes the next poll redraw it.
    shown: Mutex<Option<ServiceState>>,
}

fn strings(language: &str) -> Value {
    locale::strings(language, "tray")
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    // English until the window reports its language (set_language), a moment after start.
    let strings = strings("en");
    let items = ITEMS
        .iter()
        .map(|id| MenuItem::with_id(app, *id, locale::text(&strings, id), true, None::<&str>))
        .collect::<tauri::Result<Vec<_>>>()?;
    let menu = Menu::with_items(
        app,
        &[
            &items[0],
            &items[1],
            &PredefinedMenuItem::separator(app)?,
            &items[2],
            &PredefinedMenuItem::separator(app)?,
            &items[3],
        ],
    )?;
    let icon = TrayIconBuilder::with_id("status")
        .icon(badge(ServiceState::Stopped))
        .menu(&menu)
        // Linux trays only open the menu: they report no clicks, hence "Open" in it.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show(app, None),
            "displays" => show(app, Some("displays")),
            "restart" => {
                if let Err(e) = restart() {
                    eprintln!("restart puppet-mkd: {e}");
                }
            }
            "quit" => {
                // Quit means the whole app, sharing included (the next app start relaunches it).
                if current() != ServiceState::Stopped
                    && let Err(e) = service::request_stop()
                {
                    eprintln!("stop puppet-mkd: {e}");
                }
                app.exit(0)
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show(tray.app_handle(), None);
            }
        })
        .build(app)?;
    app.manage(Tray { items, text: Mutex::new(strings), shown: Mutex::new(None) });

    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            let state = current();
            let tray = app.state::<Tray>();
            let mut shown = tray.shown.lock().unwrap();
            if *shown != Some(state) {
                let key = match state {
                    ServiceState::Connected => "connected",
                    ServiceState::Running => "running",
                    ServiceState::Stopped => "stopped",
                };
                let _ = icon.set_icon(Some(badge(state)));
                let _ = icon.set_tooltip(Some(locale::text(&tray.text.lock().unwrap(), key)));
                *shown = Some(state);
            }
            drop(shown);
            std::thread::sleep(POLL);
        }
    });
    Ok(())
}

/// The window's language (en / pt-BR); anything else falls back to English.
pub fn set_language(app: &AppHandle, language: &str) {
    // puppet-mkd's notifications follow it too (spec 9).
    locale::save(language);
    let tray = app.state::<Tray>();
    let strings = strings(language);
    for (item, id) in tray.items.iter().zip(ITEMS) {
        let _ = item.set_text(locale::text(&strings, id));
    }
    *tray.text.lock().unwrap() = strings;
    *tray.shown.lock().unwrap() = None;
}

/// Brings the window back, opening it again if it was closed, and, if asked, switches its section.
pub fn show(app: &AppHandle, section: Option<&str>) {
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Some(section) = section {
            let _ = app.emit("navigate", section);
        }
        return;
    }
    // A new page is not listening yet, so the section goes in the URL (App.tsx reads it).
    let mut config = app.config().app.windows[0].clone();
    config.url = tauri::WebviewUrl::App(format!("index.html#{}", section.unwrap_or_default()).into());
    match tauri::WebviewWindowBuilder::from_config(app, &config).and_then(|b| b.build()) {
        Ok(w) => drop(w.set_focus()),
        Err(e) => eprintln!("open window: {e}"),
    }
}

pub fn current() -> ServiceState {
    TomlSettingsRepository::at_default_location()
        .and_then(|r| r.load())
        .map_or(ServiceState::Stopped, |s| service::state(s.network.session_port))
}

/// A stopped service is started; a running one is asked to restart itself.
pub fn restart() -> Result<(), String> {
    if current() == ServiceState::Stopped {
        system::start_daemon().map_err(|e| e.to_string())
    } else {
        service::request_restart().map_err(|e| e.to_string())
    }
}

/// The bare logo mark (icons/tray.png; the app icon has an opaque plate) with a status dot
/// in its empty bottom-right corner, ringed in white so it reads on light and dark menu bars.
fn badge(state: ServiceState) -> Image<'static> {
    let color = match state {
        ServiceState::Connected => [34, 197, 94],
        ServiceState::Running => [245, 158, 11],
        ServiceState::Stopped => [239, 68, 68],
    };
    let (w, h) = (ICON.width(), ICON.height());
    let mut px = ICON.rgba().to_vec();
    let (cx, cy, r) = (w as f32 * 0.78, h as f32 * 0.78, w as f32 * 0.22);
    for y in 0..h {
        for x in 0..w {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
            let rgb = if d <= r * 0.72 {
                color
            } else if d <= r {
                [255, 255, 255]
            } else {
                continue;
            };
            let i = ((y * w + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    Image::new_owned(px, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_tray_text() {
        for language in locale::LANGUAGES {
            let s = strings(language);
            for key in ITEMS.iter().chain(&["connected", "running", "stopped"]) {
                assert!(s[key].as_str().is_some_and(|t| !t.is_empty()), "{language}: tray.{key}");
            }
        }
    }
}
