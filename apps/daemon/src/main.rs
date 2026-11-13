//! puppet-mkd: composition root for the background service. Keeps running while the UI is
//! closed and (once installed as launchd agent / Windows service / systemd unit) on the
//! lock screen. The desktop app starts it; a second copy exits at once.

// No console window on Windows: the login item (HKCU `Run`) starts this exe directly, and a
// console-subsystem exe opens a cmd window there (spec 9). Logs then go nowhere on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod master;
mod puppet;

use std::{
    collections::HashMap,
    net::{Ipv4Addr, TcpListener},
    process::ExitCode,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime},
};

use puppet_application::{
    AppResult,
    ports::{Discovery, Heard, SettingsRepository, Signal},
};
use puppet_domain::{ClientId, Mode, Peer, ServiceState, Settings, SharedSettings, client::accepts_command_from};
use puppet_infrastructure::{input, network::UdpDiscovery, persistence::TomlSettingsRepository, system::{self, service}};

const POLL: Duration = Duration::from_secs(2);

/// State every part of the daemon reads.
pub struct Ctx {
    pub repo: TomlSettingsRepository,
    /// Clients heard on the LAN, latest beacon wins.
    pub peers: Mutex<HashMap<ClientId, Peer>>,
    /// The synced settings as last sent or received, to tell local edits apart (CLAUDE.md §6).
    pub synced: Mutex<(u64, SharedSettings)>,
}

impl Ctx {
    /// Adopt a snapshot from another client. Returns whether it was newer (and saved).
    pub fn receive_sync(&self, version: u64, settings: SharedSettings, from_master: bool) -> bool {
        let mut synced = self.synced.lock().unwrap();
        let Ok(mut s) = self.repo.load() else { return false };
        if !s.apply_shared(version, settings, from_master) {
            return false;
        }
        *synced = (s.sync_version, s.shared());
        self.repo.save(&s).is_ok()
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("puppet-mkd: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> AppResult<()> {
    // Windows: the elevated copy takes over, so admin windows do not hide input (spec 11).
    if system::relaunch_elevated() {
        return Ok(());
    }
    input::prepare();
    let repo = TomlSettingsRepository::at_default_location()?;
    let settings = repo.load()?;
    // The session port doubles as the single-instance lock.
    let Some(listener) = bind(settings.network.session_port) else {
        eprintln!("puppet-mkd: already running");
        return Ok(());
    };
    service::report(ServiceState::Running);
    // Requests left from before this start are already served by it (a stop by the app
    // quitting while no daemon ran must not stop this one).
    service::take_restart_request();
    service::take_stop_request();
    let me = &settings.client;
    eprintln!("puppet-mkd {} — {} ({:?}, {:?})", env!("CARGO_PKG_VERSION"), me.name, me.mode, me.os);

    let ctx = Arc::new(Ctx {
        synced: Mutex::new((settings.sync_version, settings.shared())),
        repo,
        peers: Mutex::new(HashMap::new()),
    });
    let discovery = UdpDiscovery::bind(settings.network.discovery_port, me.id.0.clone(), settings.network.interface.clone())?;
    let c = ctx.clone();
    let discoverable = settings.behavior.discoverable;
    thread::spawn(move || discover(&c, &discovery, discoverable));

    match settings.client.mode {
        Mode::Master => master::run(ctx, settings),
        Mode::Puppet => puppet::run(ctx, settings, listener),
    }
}

/// Retries for a few seconds: a restarting daemon (Windows, updates) may still hold the port.
fn bind(port: u16) -> Option<TcpListener> {
    for _ in 0..10 {
        match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(l) => return Some(l),
            Err(_) => thread::sleep(Duration::from_millis(300)),
        }
    }
    None
}

fn discover(ctx: &Ctx, discovery: &UdpDiscovery, discoverable: bool) {
    let mut last_announce: Option<Instant> = None;
    loop {
        if discoverable && last_announce.is_none_or(|t| t.elapsed() >= POLL) {
            // Re-read so the beacon carries this machine's current displays (spec 4).
            if let Ok(fresh) = ctx.repo.load()
                && let Err(e) = discovery.announce(&fresh.client)
            {
                // Not fatal: an unplugged cable or Wi-Fi drop must not kill the daemon.
                eprintln!("announce: {e}");
            }
            last_announce = Some(Instant::now());
        }
        let Some(Heard { peer, signal, from }) = discovery.next().unwrap_or_else(|e| {
            eprintln!("discovery: {e}");
            thread::sleep(POLL);
            None
        }) else {
            continue;
        };
        match signal {
            Signal::Announce => {
                let mut peers = ctx.peers.lock().unwrap();
                if peers.insert(peer.client.id.clone(), peer.clone()).as_ref() != Some(&peer) {
                    eprintln!("peer: {} ({:?}, {:?}) at {}", peer.client.name, peer.client.mode, peer.client.os, peer.address);
                }
            }
            // Answered even when not discoverable: that is how a master adds us by address.
            Signal::Probe => {
                if let Ok(s) = ctx.repo.load()
                    && let Err(e) = discovery.send(&s.client, Signal::Announce, from)
                {
                    eprintln!("probe answer to {from}: {e}");
                }
            }
            Signal::Restart => match ctx.repo.load() {
                Ok(s) if accepts_command_from(&s.client, &peer.client) => {
                    eprintln!("restart requested by {} ({from})", peer.client.name);
                    restart();
                }
                _ => eprintln!("ignored restart from {} ({from}): not the master", peer.client.name),
            },
        }
    }
}

/// Every `POLL`: restart when the mode, network settings or the binary itself (an update)
/// changed, or the app's tray asked to (or to stop); refresh the layout from this machine's monitors and the beacons; when the synced
/// part changed here (UI edit, new monitor), bump its version and hand it to `changed` to send.
pub fn watch(ctx: &Ctx, started: &Settings, mut changed: impl FnMut(&Settings, Option<(u64, SharedSettings)>)) -> ! {
    let binary = exe_time();
    loop {
        thread::sleep(POLL);
        if exe_time() != binary {
            eprintln!("puppet-mkd was updated, restarting");
            restart();
        }
        if service::take_restart_request() {
            eprintln!("restart requested from the app");
            restart();
        }
        if service::take_stop_request() {
            eprintln!("stop requested from the app");
            std::process::exit(0);
        }
        let Ok(mut s) = ctx.repo.load() else { continue };
        if s.client.mode != started.client.mode
            || s.network != started.network
            || s.behavior.discoverable != started.behavior.discoverable
        {
            eprintln!("mode or network settings changed, restarting");
            restart();
        }
        let before = s.clone();
        match input::displays(&s.client.id) {
            Ok(local) => {
                let heard: Vec<Peer> = ctx.peers.lock().unwrap().values().cloned().collect();
                s.sync_displays(local, &heard);
            }
            Err(e) => eprintln!("displays: {e}"),
        }
        let out = {
            let mut synced = ctx.synced.lock().unwrap();
            let shared = s.shared();
            (shared != synced.1).then(|| {
                s.sync_version = synced.0.max(s.sync_version) + 1;
                *synced = (s.sync_version, shared);
                synced.clone()
            })
        };
        // shortcut: load-modify-save races the UI's own writes; a lost edit is retried by
        // the user. Route UI writes through the daemon (IPC) if it shows up.
        if s != before
            && let Err(e) = ctx.repo.save(&s)
        {
            eprintln!("settings: {e}");
        }
        changed(&s, out);
    }
}

fn exe_time() -> Option<SystemTime> {
    std::env::current_exe().and_then(std::fs::metadata).and_then(|m| m.modified()).ok()
}

/// Replace this process with a fresh copy, which also reloads the settings. Same PID on
/// Unix, so launchd/systemd keep tracking it.
pub fn restart() -> ! {
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap_or_else(|_| "puppet-mkd".into()));
    cmd.args(std::env::args_os().skip(1));
    #[cfg(unix)]
    let err = std::os::unix::process::CommandExt::exec(&mut cmd);
    #[cfg(not(unix))]
    let err = match cmd.spawn() {
        Ok(_) => std::process::exit(0),
        Err(e) => e,
    };
    eprintln!("puppet-mkd: restart failed: {err}");
    std::process::exit(1)
}
