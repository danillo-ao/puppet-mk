//! Master mode: reads the physical keyboard and mouse, keeps a session with every managed
//! puppet and moves the cursor between them (specs 3, 4, 5).

use std::{
    collections::{HashMap, HashSet},
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use puppet_application::{
    AppResult,
    ports::SettingsRepository,
    session::Msg,
    switcher::{Action, Config, Env, Foreground, Switcher},
};
use puppet_domain::{ClientId, Mode, ServiceState, Settings};
use puppet_infrastructure::{
    clipboard::{self, Content, Incoming},
    input,
    input::keymap,
    network::session::{self, Writer},
    system::{self, locale, service},
};

use crate::{Ctx, watch};

struct OsEnv;

impl Env for OsEnv {
    fn foreground(&self) -> Foreground {
        input::foreground()
    }
    fn caps_lock(&self) -> bool {
        input::caps_lock()
    }
}

/// Work for the sender thread, so the capture callback never waits on the network.
enum Out {
    Send(ClientId, Msg),
    /// The cursor just left this machine: its clipboard is now the one to share.
    LeftHome,
    /// This machine's clipboard as read after a `LeftHome` (generation, content, fingerprint).
    Local(u64, Content, u64),
    /// A puppet's clipboard, now on this machine's too: share it on, that puppet has it.
    Adopt(ClientId, Content, u64),
}

struct Master {
    ctx: Arc<Ctx>,
    switcher: Mutex<Switcher>,
    links: Mutex<HashMap<ClientId, Writer>>,
    /// Puppets with a connect loop running.
    linking: Mutex<HashSet<ClientId>>,
    out: Sender<Out>,
    sync_caps_lock: AtomicBool,
    sync_clipboard: AtomicBool,
    /// Images and files travel with the clipboard (spec 8), up to `limit` bytes.
    file_transfer: AtomicBool,
    limit: AtomicU64,
    /// The image or files a puppet is sending.
    incoming: Mutex<Option<(ClientId, Incoming)>>,
    /// The latest transfer to each puppet; an older one still running stops.
    transfers: Mutex<HashMap<ClientId, u64>>,
    next_transfer: AtomicU64,
}

fn limit(s: &Settings) -> u64 {
    u64::from(s.behavior.file_transfer_limit_mb) << 20
}

fn config(s: &Settings) -> Config {
    Config::from_settings(s, &keymap::usage_of)
}

pub fn run(ctx: Arc<Ctx>, settings: Settings) -> AppResult<()> {
    let (tx, rx) = mpsc::channel();
    let m = Arc::new(Master {
        ctx,
        switcher: Mutex::new(Switcher::new(config(&settings))),
        links: Mutex::new(HashMap::new()),
        linking: Mutex::new(HashSet::new()),
        out: tx,
        sync_caps_lock: AtomicBool::new(settings.behavior.sync_caps_lock),
        sync_clipboard: AtomicBool::new(settings.behavior.sync_clipboard),
        file_transfer: AtomicBool::new(settings.behavior.file_transfer),
        limit: AtomicU64::new(limit(&settings)),
        incoming: Mutex::new(None),
        transfers: Mutex::new(HashMap::new()),
        next_transfer: AtomicU64::new(0),
    });

    let sender = m.clone();
    thread::spawn(move || sender.send_loop(rx));

    let watcher = m.clone();
    thread::spawn(move || {
        watch(&watcher.ctx.clone(), &settings, |s, synced| {
            watcher.sync_caps_lock.store(s.behavior.sync_caps_lock, Ordering::Relaxed);
            watcher.sync_clipboard.store(s.behavior.sync_clipboard, Ordering::Relaxed);
            watcher.file_transfer.store(s.behavior.file_transfer, Ordering::Relaxed);
            watcher.limit.store(limit(s), Ordering::Relaxed);
            watcher.switcher.lock().unwrap().configure(config(s));
            if let Some((version, settings)) = synced {
                watcher.broadcast(&Msg::Sync { version, settings }, None);
            }
            for p in &s.puppets {
                if watcher.linking.lock().unwrap().insert(p.client.id.clone()) {
                    let (m, id) = (watcher.clone(), p.client.id.clone());
                    thread::spawn(move || m.link(id));
                }
            }
        })
    });

    // The capture owns this thread (macOS run loop / Windows message loop). Without the
    // permission it fails; retry so granting it later starts working without a restart.
    loop {
        let m = m.clone();
        let handler = move |ev| {
            let (swallow, actions) = m.switcher.lock().unwrap().handle(ev, Instant::now(), &OsEnv);
            m.perform(actions);
            swallow
        };
        if let Err(e) = input::capture(handler) {
            eprintln!("capture: {e}");
            thread::sleep(Duration::from_secs(5));
        }
    }
}

impl Master {
    fn perform(&self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Grab => {
                    input::grab();
                    let _ = self.out.send(Out::LeftHome);
                }
                Action::Release(at) => input::release(at),
                Action::Warp(at) => input::warp(at),
                Action::SetCapsLock(on) if self.sync_caps_lock.load(Ordering::Relaxed) => input::set_caps_lock(on),
                Action::SetCapsLock(_) => {}
                Action::Send(id, msg) => {
                    let _ = self.out.send(Out::Send(id, msg));
                }
                Action::Panicked => {
                    let text = locale::strings(&locale::saved(), "notification");
                    system::notify(locale::text(&text, "panic_title"), locale::text(&text, "panic_body"));
                }
            }
        }
    }

    /// Which clipboard kinds are synced: (text, images and files).
    fn clip_kinds(&self) -> (bool, bool) {
        (self.sync_clipboard.load(Ordering::Relaxed), self.file_transfer.load(Ordering::Relaxed))
    }

    /// Writes in order. The clipboard is read on its own thread: reading and hashing an image
    /// takes long enough that the Enter (and every move after it) waiting on it was the stall
    /// at the border (spec 10). ShareMouse keeps a clipboard watcher apart from switching too.
    fn send_loop(self: Arc<Self>, rx: mpsc::Receiver<Out>) {
        // The latest clipboard with its fingerprint, and what each puppet already has.
        let mut clip: Option<(Content, u64)> = None;
        let mut sent: HashMap<ClientId, u64> = HashMap::new();
        // The puppet under the cursor, and which clipboard read is still current.
        let mut here: Option<ClientId> = None;
        let mut generation = 0u64;
        let offer = |id: &ClientId, clip: &Option<(Content, u64)>, sent: &mut HashMap<ClientId, u64>| {
            let (text, rich) = self.clip_kinds();
            if let Some((c, fp)) = clip
                && (if c.is_text() { text } else { rich })
                && sent.get(id) != Some(fp)
            {
                sent.insert(id.clone(), *fp);
                self.share(id, c);
            }
        };
        for out in rx {
            match out {
                Out::LeftHome => {
                    generation += 1;
                    let (tx, g, (text, rich)) = (self.out.clone(), generation, self.clip_kinds());
                    thread::spawn(move || {
                        if let Some(c) = clipboard::read(text, rich) {
                            let fp = c.fingerprint();
                            let _ = tx.send(Out::Local(g, c, fp));
                        }
                    });
                }
                // An older read lost to a newer one or to a puppet's clipboard adopted since.
                Out::Local(g, ..) if g != generation => {}
                Out::Local(_, c, fp) => {
                    clip = Some((c, fp));
                    if let Some(id) = &here {
                        offer(id, &clip, &mut sent);
                    }
                }
                Out::Adopt(id, content, fp) => {
                    generation += 1;
                    sent.insert(id, fp);
                    clip = Some((content, fp));
                }
                Out::Send(id, msg) => {
                    let enter = matches!(msg, Msg::Enter { .. });
                    if enter {
                        here = Some(id.clone());
                    } else if matches!(msg, Msg::Leave) && here.as_ref() == Some(&id) {
                        here = None;
                    }
                    self.send(&id, &msg);
                    // Right behind the Enter, still ahead of any key the user presses there.
                    if enter {
                        offer(&id, &clip, &mut sent);
                    }
                }
            }
        }
    }

    /// Text goes now, ahead of the Enter; an image or files stream from their own thread so
    /// the cursor keeps moving meanwhile.
    fn share(self: &Arc<Self>, id: &ClientId, c: &Content) {
        let n = self.next_transfer.fetch_add(1, Ordering::Relaxed) + 1;
        let limit = self.limit.load(Ordering::Relaxed);
        if c.is_text() {
            return clipboard::send(c, n, limit, |msg| self.send(id, &msg));
        }
        self.transfers.lock().unwrap().insert(id.clone(), n);
        let (m, id, c) = (self.clone(), id.clone(), c.clone());
        thread::spawn(move || {
            clipboard::send(&c, n, limit, |msg| m.transfers.lock().unwrap().get(&id) == Some(&n) && m.send(&id, &msg));
        });
    }

    /// Whether it went out.
    fn send(&self, id: &ClientId, msg: &Msg) -> bool {
        let mut links = self.links.lock().unwrap();
        let Some(w) = links.get_mut(id) else { return false };
        if let Err(e) = w.send(msg) {
            eprintln!("send to {id}: {e}");
            // Shutting the socket ends the reader too, which reconnects.
            links.remove(id);
            return false;
        }
        true
    }

    fn broadcast(&self, msg: &Msg, except: Option<&ClientId>) {
        let ids: Vec<ClientId> = self.links.lock().unwrap().keys().filter(|id| Some(*id) != except).cloned().collect();
        for id in ids {
            let _ = self.out.send(Out::Send(id, msg.clone()));
        }
    }

    fn set_connected(&self) {
        let ids: Vec<ClientId> = self.links.lock().unwrap().keys().cloned().collect();
        service::report(if ids.is_empty() { ServiceState::Running } else { ServiceState::Connected });
        let actions = self.switcher.lock().unwrap().set_connected(ids);
        self.perform(actions);
    }

    /// Keeps a session with one puppet while it is managed: connect, serve, reconnect.
    fn link(self: Arc<Self>, id: ClientId) {
        let mut last_error = String::new();
        loop {
            let Ok(s) = self.ctx.repo.load() else {
                thread::sleep(Duration::from_secs(2));
                continue;
            };
            let Some(p) = s.puppets.iter().find(|p| p.client.id == id) else { break };
            // The address follows the puppet's beacons (Settings::sync_displays).
            let addr = SocketAddr::new(p.address, s.network.session_port);
            match session::connect(addr, &s.client, &s.network.password) {
                Ok((peer, w, mut r)) if peer.id == id && peer.mode == Mode::Puppet => {
                    eprintln!("session: connected to {} at {addr}", peer.name);
                    last_error.clear();
                    self.links.lock().unwrap().insert(id.clone(), w);
                    // Start it in step: the layout and the other synced settings.
                    let (version, settings) = self.ctx.synced.lock().unwrap().clone();
                    let _ = self.out.send(Out::Send(id.clone(), Msg::Sync { version, settings }));
                    self.set_connected();
                    while let Ok(msg) = r.recv() {
                        self.on_message(&id, msg);
                    }
                    eprintln!("session: lost {}", peer.name);
                    self.links.lock().unwrap().remove(&id);
                    self.set_connected();
                }
                Ok((peer, ..)) => eprintln!("session: {addr} is {} ({:?}), not the puppet we manage", peer.name, peer.mode),
                Err(e) => {
                    // Log a failure once, not every retry.
                    let e = e.to_string();
                    if e != last_error {
                        eprintln!("session: {} at {addr}: {e}", p.client.name);
                        last_error = e;
                    }
                }
            }
            thread::sleep(Duration::from_secs(2));
        }
        self.linking.lock().unwrap().remove(&id);
    }

    /// A puppet's clipboard becomes this machine's; through the sender so it stays ordered
    /// with the next Enter.
    fn adopt(&self, from: &ClientId, content: Content) {
        let (text, rich) = self.clip_kinds();
        let local = clipboard::put(&content, text, rich).unwrap_or(content);
        // Hashed here, on the session reader, so the sender never stalls on a big image.
        let fp = local.fingerprint();
        let _ = self.out.send(Out::Adopt(from.clone(), local, fp));
    }

    fn on_message(&self, from: &ClientId, msg: Msg) {
        match msg {
            Msg::Clipboard(text) if self.sync_clipboard.load(Ordering::Relaxed) => self.adopt(from, Content::Text(text)),
            Msg::ClipboardData { id, kind, size } if self.file_transfer.load(Ordering::Relaxed) => {
                let incoming = Incoming::begin(id, kind, size, self.limit.load(Ordering::Relaxed));
                *self.incoming.lock().unwrap() = incoming.map(|i| (from.clone(), i));
            }
            Msg::ClipboardChunk { id, data } => {
                let mut incoming = self.incoming.lock().unwrap();
                let done = incoming.as_mut().filter(|(f, _)| f == from).and_then(|(_, i)| i.chunk(id, &data));
                if let Some(content) = done {
                    *incoming = None;
                    drop(incoming);
                    self.adopt(from, content);
                }
            }
            Msg::Sync { version, settings } if self.ctx.receive_sync(version, settings.clone(), false) => {
                self.broadcast(&Msg::Sync { version, settings }, Some(from));
            }
            _ => {}
        }
    }
}
