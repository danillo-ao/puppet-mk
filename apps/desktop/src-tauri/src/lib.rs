//! Composition root for the desktop UI. Commands are thin: they call application use cases.

mod tray;

use std::{net::ToSocketAddrs, time::Duration};

use puppet_application::{AppResult, ports::SettingsRepository, use_cases};
use puppet_domain::{
    ClientId, ClientSettings, DisplayId, DisplaySettings, GeneralSettings, MacosSettings, Mode, NetworkInterface, Peer,
    PermissionKind, Rect, ServiceState, Settings, SystemStatus, Zone,
};
use puppet_infrastructure::{
    input,
    network::{UdpDiscovery, list_interfaces},
    persistence::TomlSettingsRepository,
    system,
};

type CmdResult<T> = Result<T, String>;

/// Daemons announce every 2 s; listen a bit longer to hear each one at least once.
const SCAN_WINDOW: Duration = Duration::from_millis(2500);
/// A probe answer is one LAN round trip; 2 s covers a slow Wi-Fi without feeling stuck.
const PROBE_WINDOW: Duration = Duration::from_secs(2);

fn repo() -> CmdResult<TomlSettingsRepository> {
    TomlSettingsRepository::at_default_location().map_err(|e| e.to_string())
}

// shortcut: the UI scans the LAN itself instead of asking puppet-mkd; switch to the daemon's
// live peer list once the UI talks to it over IPC.
fn scan_peers() -> AppResult<Vec<Peer>> {
    let settings = TomlSettingsRepository::at_default_location()?.load()?;
    let discovery = UdpDiscovery::bind(settings.network.discovery_port, settings.client.id.0, settings.network.interface)?;
    use_cases::discover_peers(&discovery, SCAN_WINDOW)
}

/// Runs a blocking scan off the main thread so the window stays responsive.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_settings() -> CmdResult<Settings> {
    repo()?.load().map_err(|e| e.to_string())
}

/// Other clients currently on the LAN (first launch uses it to tell whether master is taken).
#[tauri::command]
async fn discover_peers() -> CmdResult<Vec<Peer>> {
    blocking(|| scan_peers().map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn set_mode(mode: Mode) -> CmdResult<Settings> {
    blocking(move || {
        // Rescan rather than trust the UI's list: a master may have appeared since it was shown.
        let peers: Vec<_> = if mode == Mode::Master {
            scan_peers().map_err(|e| e.to_string())?.into_iter().map(|p| p.client).collect()
        } else {
            Vec::new()
        };
        use_cases::set_mode(&repo()?, mode, &peers).map_err(|e| e.to_string())
    })
    .await
}

/// Connected IPv4 interfaces, for the Network page filter (spec 2).
#[tauri::command]
fn list_network_interfaces() -> CmdResult<Vec<NetworkInterface>> {
    list_interfaces().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_network_interface(interface: Option<String>) -> CmdResult<Settings> {
    use_cases::set_network_interface(&repo()?, interface).map_err(|e| e.to_string())
}

/// Same password on every client: sessions are encrypted and only those clients connect.
#[tauri::command]
fn set_network_password(password: String) -> CmdResult<Settings> {
    use_cases::set_network_password(&repo()?, password).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_network_ports(discovery_port: u16, session_port: u16) -> CmdResult<Settings> {
    use_cases::set_network_ports(&repo()?, discovery_port, session_port).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_client_settings(behavior: ClientSettings, macos: MacosSettings) -> CmdResult<Settings> {
    use_cases::set_client_settings(&repo()?, behavior, macos).map_err(|e| e.to_string())
}

/// Add a puppet picked from the discovered list (spec 3 §3.1).
#[tauri::command]
fn add_puppet(peer: Peer) -> CmdResult<Settings> {
    use_cases::add_puppet(&repo()?, peer).map_err(|e| e.to_string())
}

/// Manual add: `address` is an IP or host name typed by the user. `None` when no Puppet MK
/// answered there, so the UI can say so inline.
#[tauri::command]
async fn add_puppet_by_address(address: String) -> CmdResult<Option<Settings>> {
    blocking(move || {
        let repo = repo()?;
        let settings = repo.load().map_err(|e| e.to_string())?;
        let target = (address.trim(), settings.network.discovery_port)
            .to_socket_addrs()
            .map_err(|e| format!("{}: {e}", address.trim()))?
            .find(|a| a.is_ipv4())
            .ok_or_else(|| format!("{}: no IPv4 address", address.trim()))?;
        // Port 0: the answer comes back to this socket alone, not to the daemon sharing the
        // discovery port.
        let discovery = UdpDiscovery::bind(0, settings.client.id.0.clone(), settings.network.interface.clone())
            .map_err(|e| e.to_string())?;
        match use_cases::probe(&discovery, &settings.client, target, PROBE_WINDOW).map_err(|e| e.to_string())? {
            Some(peer) => use_cases::add_puppet(&repo, peer).map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    })
    .await
}

#[tauri::command]
fn remove_puppet(id: ClientId) -> CmdResult<Settings> {
    use_cases::remove_puppet(&repo()?, &id).map_err(|e| e.to_string())
}

#[tauri::command]
fn restart_puppet(id: ClientId) -> CmdResult<()> {
    let repo = repo()?;
    let settings = repo.load().map_err(|e| e.to_string())?;
    let discovery = UdpDiscovery::bind(0, settings.client.id.0, settings.network.interface).map_err(|e| e.to_string())?;
    use_cases::restart_puppet(&repo, &discovery, &id).map_err(|e| e.to_string())
}

/// Re-read this machine's monitors and the displays the other clients announce (~2.5 s scan).
#[tauri::command]
async fn refresh_displays() -> CmdResult<Settings> {
    let repo = repo()?;
    let me = repo.load().map_err(|e| e.to_string())?.client.id;
    // Same listing as puppet-mkd, so both write the same display ids.
    let local = input::displays(&me).map_err(|e| e.to_string())?;
    blocking(move || {
        let heard = scan_peers().map_err(|e| e.to_string())?;
        use_cases::sync_displays(&repo, local, &heard).map_err(|e| e.to_string())
    })
    .await
}

fn edit<T>(f: impl FnOnce(&mut Settings) -> Result<T, puppet_domain::DomainError>) -> CmdResult<Settings> {
    use_cases::edit(&repo()?, f).map_err(|e| e.to_string())
}

/// `reach`: snap distance in layout pixels (spec 13); 0 places it as asked unless it overlaps.
#[tauri::command]
fn move_display(id: DisplayId, x: f64, y: f64, reach: f64) -> CmdResult<Settings> {
    edit(|s| s.move_display(&id, x, y, reach))
}

/// Where `move_display` would put it, without saving: the live preview while dragging.
#[tauri::command]
fn snap_display(id: DisplayId, x: f64, y: f64, reach: f64) -> CmdResult<Rect> {
    let layout = repo()?.load().map_err(|e| e.to_string())?.layout;
    let d = layout.get(&id).ok_or_else(|| puppet_domain::DomainError::UnknownDisplay.to_string())?;
    Ok(layout.snap(&id, Rect { x, y, ..d.bounds }, reach))
}

#[tauri::command]
fn set_display_zones(id: DisplayId, zones: Vec<Zone>) -> CmdResult<Settings> {
    edit(|s| s.set_display_zones(&id, zones))
}

#[tauri::command]
fn set_display_enabled(id: DisplayId, enabled: bool) -> CmdResult<Settings> {
    edit(|s| s.set_display_enabled(&id, enabled))
}

#[tauri::command]
fn set_display_settings(options: DisplaySettings) -> CmdResult<Settings> {
    edit(|s| {
        s.display_settings = options;
        Ok(())
    })
}

#[tauri::command]
fn save_profile(name: String) -> CmdResult<Settings> {
    edit(|s| s.save_profile(&name))
}

#[tauri::command]
fn activate_profile(name: String) -> CmdResult<Settings> {
    edit(|s| s.activate_profile(&name))
}

#[tauri::command]
fn set_profile_locked(name: String, locked: bool) -> CmdResult<Settings> {
    edit(|s| s.set_profile_locked(&name, locked))
}

#[tauri::command]
fn delete_profile(name: String) -> CmdResult<Settings> {
    edit(|s| s.delete_profile(&name))
}

/// Spec 5: prevent switch, shortcuts, panic key, updates.
#[tauri::command]
fn set_general_settings(general: GeneralSettings) -> CmdResult<Settings> {
    edit(|s| {
        general.validate()?;
        s.general = general;
        Ok(())
    })
}

/// Login item, lock-screen agent and macOS permissions, read from the OS each time.
#[tauri::command]
fn get_system_status() -> SystemStatus {
    system::status()
}

#[tauri::command]
fn set_launch_at_login(on: bool) -> CmdResult<SystemStatus> {
    system::set_launch_at_login(on).map_err(|e| e.to_string())?;
    Ok(system::status())
}

#[tauri::command]
fn set_start_minimized(on: bool) -> CmdResult<Settings> {
    edit(|s| {
        s.start_minimized = on;
        Ok(())
    })
}

/// Blocks on the macOS administrator password dialog, so it runs off the main thread.
#[tauri::command]
async fn set_run_on_lock_screen(on: bool) -> CmdResult<SystemStatus> {
    blocking(move || {
        system::set_run_on_lock_screen(on).map_err(|e| e.to_string())?;
        Ok(system::status())
    })
    .await
}

/// Windows: blocks on the UAC prompt, so it runs off the main thread.
#[tauri::command]
async fn set_elevated(on: bool) -> CmdResult<SystemStatus> {
    blocking(move || {
        system::set_elevated(on).map_err(|e| e.to_string())?;
        Ok(system::status())
    })
    .await
}

#[tauri::command]
fn request_permission(kind: PermissionKind) -> CmdResult<SystemStatus> {
    system::request_permission(kind).map_err(|e| e.to_string())?;
    Ok(system::status())
}

/// Same state the tray icon shows (dashboard, spec 8).
#[tauri::command]
fn get_service_state() -> ServiceState {
    tray::current()
}

/// Starts a stopped service, restarts a running one (tray "Restart Service").
#[tauri::command]
fn restart_service() -> CmdResult<()> {
    tray::restart()
}

/// The window's language, so the tray menu matches it (spec 7).
#[tauri::command]
fn set_tray_language(app: tauri::AppHandle, language: String) {
    tray::set_language(&app, &language);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The service does the actual sharing; make sure it runs whenever the app is opened.
    if let Err(e) = system::start_daemon() {
        eprintln!("puppet-mkd not started: {e}");
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        // Spec 6: the UI checks, downloads and installs through these; nothing app-specific in Rust.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            tray::setup(app.handle())?;
            // Minimized, not left closed: the page checks for updates and reports the tray language.
            if get_settings().is_ok_and(|s| s.start_minimized)
                && let Some(w) = tauri::Manager::get_webview_window(app, "main")
            {
                w.minimize()?;
            }
            Ok(())
        })
        // Closing the window frees it and its web view; the tray and puppet-mkd keep running.
        .on_window_event(|_window, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::WindowEvent::CloseRequested { .. } = _event {
                let _ = tauri::Manager::app_handle(_window).set_activation_policy(tauri::ActivationPolicy::Accessory);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            discover_peers,
            set_mode,
            list_network_interfaces,
            set_network_interface,
            set_network_password,
            set_network_ports,
            set_client_settings,
            add_puppet,
            add_puppet_by_address,
            remove_puppet,
            restart_puppet,
            refresh_displays,
            move_display,
            snap_display,
            set_display_zones,
            set_display_enabled,
            set_display_settings,
            save_profile,
            activate_profile,
            delete_profile,
            set_profile_locked,
            set_general_settings,
            get_system_status,
            set_launch_at_login,
            set_start_minimized,
            set_run_on_lock_screen,
            set_elevated,
            request_permission,
            get_service_state,
            restart_service,
            set_tray_language
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_app, _event| {
            // Spec 7: the tray keeps the app alive once the last window is closed (`code: None`);
            // the tray's Quit (`app.exit`) still exits.
            if let tauri::RunEvent::ExitRequested { code: None, api, .. } = _event {
                api.prevent_exit();
                return;
            }
            // macOS: clicking the Dock icon brings the window back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                tray::show(_app, None);
            }
        });
}
