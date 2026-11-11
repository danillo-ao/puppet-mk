//! Composition root for the desktop UI. Commands are thin: they call application use cases.

use std::{net::ToSocketAddrs, time::Duration};

use puppet_application::{AppResult, ports::SettingsRepository, use_cases};
use puppet_domain::{ClientId, ClientSettings, MacosSettings, Mode, NetworkInterface, Peer, Settings};
use puppet_infrastructure::{
    network::{UdpDiscovery, list_interfaces},
    persistence::TomlSettingsRepository,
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_settings,
            discover_peers,
            set_mode,
            list_network_interfaces,
            set_network_interface,
            set_client_settings,
            add_puppet,
            add_puppet_by_address,
            remove_puppet,
            restart_puppet
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
