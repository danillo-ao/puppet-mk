//! puppet-mkd: composition root for the background service. Keeps running while the UI is
//! closed and (once installed as launchd agent / Windows service / systemd unit) on the
//! lock screen.

use std::{collections::HashMap, process::ExitCode, time::Instant};

use puppet_application::ports::{Discovery, Heard, SettingsRepository, Signal};
use puppet_domain::client::accepts_command_from;
use puppet_infrastructure::{network::UdpDiscovery, persistence::TomlSettingsRepository};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("puppet-mkd: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> puppet_application::AppResult<()> {
    let repo = TomlSettingsRepository::at_default_location()?;
    let settings = repo.load()?;
    let mut me = settings.client;
    eprintln!("puppet-mkd {} — {} ({:?}, {:?})", env!("CARGO_PKG_VERSION"), me.name, me.mode, me.os);

    // shortcut: settings are read once; a new interface filter applies after a daemon restart
    // until the UI talks to the daemon over IPC.
    let discovery = UdpDiscovery::bind(settings.network.discovery_port, me.id.0.clone(), settings.network.interface)?;
    let mut peers = HashMap::new();
    let mut last_announce: Option<Instant> = None;
    loop {
        if settings.behavior.discoverable && last_announce.is_none_or(|t| t.elapsed().as_secs() >= 2) {
            // Re-read so the beacon carries the displays the UI last stored (spec 4).
            if let Ok(fresh) = repo.load() {
                me = fresh.client;
            }
            // Not fatal: an unplugged cable or Wi-Fi drop must not kill the daemon.
            if let Err(e) = discovery.announce(&me) {
                eprintln!("announce: {e}");
            }
            last_announce = Some(Instant::now());
        }
        let Some(Heard { peer, signal, from }) = discovery.next()? else { continue };
        match signal {
            Signal::Announce => {
                if peers.insert(peer.client.id.clone(), peer.clone()).as_ref() != Some(&peer) {
                    eprintln!("peer: {} ({:?}, {:?}) at {}", peer.client.name, peer.client.mode, peer.client.os, peer.address);
                }
            }
            // Answered even when not discoverable: that is how a master adds us by address.
            Signal::Probe => {
                if let Err(e) = discovery.send(&me, Signal::Announce, from) {
                    eprintln!("probe answer to {from}: {e}");
                }
            }
            Signal::Restart if accepts_command_from(&me, &peer.client) => {
                eprintln!("restart requested by {} ({from})", peer.client.name);
                restart();
            }
            Signal::Restart => eprintln!("ignored restart from {} ({from}): not the master", peer.client.name),
        }
    }
}

/// Replace this process with a fresh copy, which also reloads the settings. Same PID on
/// Unix, so launchd/systemd keep tracking it.
fn restart() -> ! {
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
