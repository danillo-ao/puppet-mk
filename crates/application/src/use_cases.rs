use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

use puppet_domain::{
    Client, ClientId, ClientSettings, Display, DomainError, MacosSettings, Mode, Peer, Settings,
    client::ensure_can_become_master,
};

use crate::{
    AppResult,
    ports::{Discovery, Heard, SettingsRepository, Signal},
};

/// Listen for `window` and return every distinct client heard, latest beacon wins.
/// The window must exceed the announce interval (2 s) to hear everyone at least once.
pub fn discover_peers(discovery: &dyn Discovery, window: Duration) -> AppResult<Vec<Peer>> {
    let deadline = Instant::now() + window;
    let mut peers: Vec<Peer> = Vec::new();
    while Instant::now() < deadline {
        if let Some(Heard { peer, signal: Signal::Announce, .. }) = discovery.next()? {
            peers.retain(|p| p.client.id != peer.client.id);
            peers.push(peer);
        }
    }
    Ok(peers)
}

/// Ask one address who is there (manual add, spec 3 §3.1). `None` if nothing answered
/// within `window`: no Puppet MK at that address, or a firewall in the way.
pub fn probe(discovery: &dyn Discovery, me: &Client, target: SocketAddr, window: Duration) -> AppResult<Option<Peer>> {
    discovery.send(me, Signal::Probe, target)?;
    let deadline = Instant::now() + window;
    while Instant::now() < deadline {
        if let Some(Heard { peer, signal: Signal::Announce, from }) = discovery.next()?
            && from.ip() == target.ip()
        {
            return Ok(Some(peer));
        }
    }
    Ok(None)
}

pub fn add_puppet(repo: &dyn SettingsRepository, peer: Peer) -> AppResult<Settings> {
    let mut settings = repo.load()?;
    settings.add_puppet(peer)?;
    repo.save(&settings)?;
    Ok(settings)
}

pub fn remove_puppet(repo: &dyn SettingsRepository, id: &ClientId) -> AppResult<Settings> {
    let mut settings = repo.load()?;
    settings.remove_puppet(id);
    repo.save(&settings)?;
    Ok(settings)
}

/// Fire-and-forget: the puppet restarts its service and reappears on its next beacon.
// shortcut: assumes the puppet uses the same discovery port as this master (the default).
pub fn restart_puppet(repo: &dyn SettingsRepository, discovery: &dyn Discovery, id: &ClientId) -> AppResult<()> {
    let settings = repo.load()?;
    let puppet = settings.managed_puppet(id)?;
    discovery.send(&settings.client, Signal::Restart, SocketAddr::new(puppet.address, settings.network.discovery_port))
}

/// Load, apply one domain rule, save. Nothing is written when the rule refuses. Used for
/// the Display Manager edits (spec 4): move, on/off, profiles, switching options.
pub fn edit<T>(repo: &dyn SettingsRepository, f: impl FnOnce(&mut Settings) -> Result<T, DomainError>) -> AppResult<Settings> {
    let mut settings = repo.load()?;
    let before = settings.clone();
    f(&mut settings)?;
    if settings != before {
        repo.save(&settings)?;
    }
    Ok(settings)
}

/// Refresh the layout with this machine's monitors (`local`, from the OS) and the displays
/// the clients in `heard` announced.
pub fn sync_displays(repo: &dyn SettingsRepository, local: Vec<Display>, heard: &[Peer]) -> AppResult<Settings> {
    edit(repo, |s| {
        s.sync_displays(local, heard);
        Ok(())
    })
}

/// Change this client's mode (first launch, spec 1, or later from settings).
/// `known_peers` is what discovery currently sees, used to enforce the single-master rule.
pub fn set_mode(
    repo: &dyn SettingsRepository,
    mode: Mode,
    known_peers: &[Client],
) -> AppResult<Settings> {
    let mut settings = repo.load()?;
    if mode == Mode::Master {
        ensure_can_become_master(&settings.client.id, known_peers)?;
    }
    settings.client.mode = mode;
    settings.initialized = true;
    repo.save(&settings)?;
    Ok(settings)
}

/// Restrict Puppet MK to one network interface by name, or `None` for every interface
/// (spec 2). Per machine: interface names mean nothing on other clients, so this is not
/// part of the master-synced settings.
pub fn set_network_interface(repo: &dyn SettingsRepository, interface: Option<String>) -> AppResult<Settings> {
    let mut settings = repo.load()?;
    settings.network.interface = interface.map(|i| i.trim().to_owned()).filter(|i| !i.is_empty());
    repo.save(&settings)?;
    Ok(settings)
}

/// Per machine like the interface, but it must match on every client (see
/// `NetworkSettings::password`). Kept as typed: spaces are part of a password.
pub fn set_network_password(repo: &dyn SettingsRepository, password: String) -> AppResult<Settings> {
    let mut settings = repo.load()?;
    settings.network.password = password;
    repo.save(&settings)?;
    Ok(settings)
}

/// Per machine but must match on every client. The daemon restarts on any network change.
pub fn set_network_ports(repo: &dyn SettingsRepository, discovery_port: u16, session_port: u16) -> AppResult<Settings> {
    let mut settings = repo.load()?;
    settings.network.discovery_port = discovery_port;
    settings.network.session_port = session_port;
    settings.network.validate()?;
    repo.save(&settings)?;
    Ok(settings)
}

/// Save how this machine behaves when controlled (spec 3). `macos` is stored on every OS
/// so the file round-trips; only macOS reads it.
pub fn set_client_settings(
    repo: &dyn SettingsRepository,
    behavior: ClientSettings,
    macos: MacosSettings,
) -> AppResult<Settings> {
    behavior.validate()?;
    let mut settings = repo.load()?;
    settings.behavior = behavior;
    settings.macos = macos;
    repo.save(&settings)?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use puppet_domain::{ClientId, Os};

    use super::*;

    struct MemRepo(Mutex<Settings>);
    impl SettingsRepository for MemRepo {
        fn load(&self) -> AppResult<Settings> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn save(&self, s: &Settings) -> AppResult<()> {
            *self.0.lock().unwrap() = s.clone();
            Ok(())
        }
    }

    /// `inbox` is handed out last-first by pop(); `sent` records every unicast.
    #[derive(Default)]
    struct FakeDiscovery {
        inbox: Mutex<Vec<Heard>>,
        sent: Mutex<Vec<(Signal, SocketAddr)>>,
    }
    impl Discovery for FakeDiscovery {
        fn announce(&self, _: &Client) -> AppResult<()> {
            Ok(())
        }
        fn send(&self, _: &Client, signal: Signal, to: SocketAddr) -> AppResult<()> {
            self.sent.lock().unwrap().push((signal, to));
            Ok(())
        }
        fn next(&self) -> AppResult<Option<Heard>> {
            Ok(self.inbox.lock().unwrap().pop())
        }
    }

    fn heard(id: &str, mode: Mode, signal: Signal, ip: [u8; 4]) -> Heard {
        let client = Client { id: ClientId(id.into()), name: id.into(), os: Os::Linux, mode, displays: vec![] };
        Heard { peer: Peer { client, address: ip.into() }, signal, from: (ip, 40000).into() }
    }

    #[test]
    fn discover_dedups_by_id_keeping_latest() {
        let fake = FakeDiscovery::default();
        // pop() hands these out last-first: a probe (ignored), b, a (puppet), then a (master).
        *fake.inbox.lock().unwrap() = vec![
            heard("a", Mode::Master, Signal::Announce, [10, 0, 0, 1]),
            heard("a", Mode::Puppet, Signal::Announce, [10, 0, 0, 1]),
            heard("b", Mode::Puppet, Signal::Announce, [10, 0, 0, 2]),
            heard("c", Mode::Puppet, Signal::Probe, [10, 0, 0, 3]),
        ];
        let peers = discover_peers(&fake, Duration::from_millis(20)).unwrap();
        assert_eq!(peers.len(), 2);
        assert_eq!(peers.iter().find(|p| p.client.id.0 == "a").unwrap().client.mode, Mode::Master);
    }

    #[test]
    fn probe_only_accepts_the_answer_from_the_target() {
        let fake = FakeDiscovery::default();
        *fake.inbox.lock().unwrap() = vec![
            heard("target", Mode::Puppet, Signal::Announce, [10, 0, 0, 7]),
            heard("bystander", Mode::Puppet, Signal::Announce, [10, 0, 0, 8]),
        ];
        let me = heard("me", Mode::Master, Signal::Announce, [10, 0, 0, 1]).peer.client;
        let target: SocketAddr = ([10, 0, 0, 7], 47820).into();
        let found = probe(&fake, &me, target, Duration::from_millis(50)).unwrap().unwrap();
        assert_eq!(found.client.id.0, "target");
        assert_eq!(*fake.sent.lock().unwrap(), vec![(Signal::Probe, target)]);
        assert!(probe(&fake, &me, target, Duration::from_millis(20)).unwrap().is_none());
    }

    #[test]
    fn restart_goes_to_the_managed_puppet_address() {
        let mut s = Settings::default();
        s.client.mode = Mode::Master;
        let repo = MemRepo(Mutex::new(s));
        let p = heard("p", Mode::Puppet, Signal::Announce, [10, 0, 0, 5]).peer;
        add_puppet(&repo, p).unwrap();

        let fake = FakeDiscovery::default();
        restart_puppet(&repo, &fake, &ClientId("p".into())).unwrap();
        assert_eq!(*fake.sent.lock().unwrap(), vec![(Signal::Restart, ([10, 0, 0, 5], 28720).into())]);

        assert!(remove_puppet(&repo, &ClientId("p".into())).unwrap().puppets.is_empty());
        assert!(restart_puppet(&repo, &fake, &ClientId("p".into())).is_err());
    }

    #[test]
    fn refuses_second_master_and_persists_valid_mode() {
        let mut s = Settings::default();
        s.client.id = ClientId("me".into());
        let repo = MemRepo(Mutex::new(s));
        let other_master =
            Client { id: ClientId("x".into()), name: "x".into(), os: Os::Windows, mode: Mode::Master, displays: vec![] };

        assert!(set_mode(&repo, Mode::Master, &[other_master]).is_err());
        assert!(!repo.load().unwrap().initialized);

        let saved = set_mode(&repo, Mode::Master, &[]).unwrap();
        assert_eq!(saved.client.mode, Mode::Master);
        assert!(repo.load().unwrap().initialized);
    }

    #[test]
    fn invalid_client_settings_are_not_saved() {
        let repo = MemRepo(Mutex::new(Settings::default()));
        let bad = ClientSettings { file_transfer_limit_mb: 0, sync_clipboard: false, ..Default::default() };
        assert!(set_client_settings(&repo, bad, MacosSettings::default()).is_err());
        assert!(repo.load().unwrap().behavior.sync_clipboard);

        let good = ClientSettings { sync_clipboard: false, ..Default::default() };
        assert!(!set_client_settings(&repo, good, MacosSettings::default()).unwrap().behavior.sync_clipboard);
    }

    #[test]
    fn refused_edit_is_not_saved() {
        let repo = MemRepo(Mutex::new(Settings::default()));
        // A puppet may not create profiles.
        assert!(edit(&repo, |s| s.save_profile("Desk")).is_err());
        assert!(repo.load().unwrap().profiles.is_empty());
        assert!(edit(&repo, |s| {
            s.display_settings.wrap_around = true;
            Ok(())
        })
        .unwrap()
        .display_settings
        .wrap_around);
    }

    #[test]
    fn blank_interface_means_all() {
        let repo = MemRepo(Mutex::new(Settings::default()));
        assert_eq!(set_network_interface(&repo, Some(" en0 ".into())).unwrap().network.interface.as_deref(), Some("en0"));
        assert_eq!(set_network_interface(&repo, Some("  ".into())).unwrap().network.interface, None);
    }
}
