//! puppet-mkd: composition root for the background service. Keeps running while the UI is
//! closed and (once installed as launchd agent / Windows service / systemd unit) on the
//! lock screen.

use std::{collections::HashMap, process::ExitCode, time::Instant};

use puppet_application::ports::{Discovery, SettingsRepository};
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
    let me = settings.client;
    eprintln!("puppet-mkd {} — {} ({:?}, {:?})", env!("CARGO_PKG_VERSION"), me.name, me.mode, me.os);

    let discovery = UdpDiscovery::bind(settings.network.discovery_port, me.id.0.clone())?;
    let mut peers = HashMap::new();
    let mut last_announce: Option<Instant> = None;
    loop {
        if settings.behavior.discoverable && last_announce.is_none_or(|t| t.elapsed().as_secs() >= 2) {
            discovery.announce(&me)?;
            last_announce = Some(Instant::now());
        }
        if let Some(peer) = discovery.next_peer()? {
            if peers.insert(peer.id.clone(), peer.clone()).as_ref() != Some(&peer) {
                eprintln!("peer: {} ({:?}, {:?})", peer.name, peer.mode, peer.os);
            }
        }
    }
}
