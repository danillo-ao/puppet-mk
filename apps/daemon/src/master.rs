//! Master mode: reads the physical keyboard and mouse, keeps a session with every managed
//! puppet and moves the cursor between them (specs 3, 4, 5).

use std::{
    collections::{HashMap, HashSet},
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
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
    clipboard, input,
    input::keymap,
    network::session::{self, Writer},
    system::service,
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
    });

    let sender = m.clone();
    thread::spawn(move || sender.send_loop(rx));

    let watcher = m.clone();
    thread::spawn(move || {
        watch(&watcher.ctx.clone(), &settings, |s, synced| {
            watcher.sync_caps_lock.store(s.behavior.sync_caps_lock, Ordering::Relaxed);
            watcher.sync_clipboard.store(s.behavior.sync_clipboard, Ordering::Relaxed);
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
                Action::SetCapsLock(on) if self.sync_caps_lock.load(Ordering::Relaxed) => input::set_caps_lock(on),
                Action::SetCapsLock(_) => {}
                Action::Send(id, msg) => {
                    let _ = self.out.send(Out::Send(id, msg));
                }
            }
        }
    }

    /// Writes in order; reads this machine's clipboard here, off the capture thread.
    fn send_loop(&self, rx: mpsc::Receiver<Out>) {
        // The latest clipboard text and what each puppet already has.
        let mut clip: Option<String> = None;
        let mut sent: HashMap<ClientId, String> = HashMap::new();
        for out in rx {
            let sync = self.sync_clipboard.load(Ordering::Relaxed);
            match out {
                Out::LeftHome if sync => {
                    if let Some(local) = clipboard::get() {
                        clip = Some(local);
                    }
                }
                Out::LeftHome => {}
                Out::Send(id, msg) => {
                    if let (true, Msg::Enter { .. }, Some(text)) = (sync, &msg, &clip)
                        && sent.get(&id) != Some(text)
                    {
                        sent.insert(id.clone(), text.clone());
                        self.send(&id, &Msg::Clipboard(text.clone()));
                    }
                    if let Msg::Clipboard(text) = &msg {
                        // Came from a puppet (see on_message): adopt it; that puppet has it.
                        clip = Some(text.clone());
                        sent.insert(id, text.clone());
                        continue;
                    }
                    self.send(&id, &msg);
                }
            }
        }
    }

    fn send(&self, id: &ClientId, msg: &Msg) {
        let mut links = self.links.lock().unwrap();
        if let Some(w) = links.get_mut(id)
            && let Err(e) = w.send(msg)
        {
            eprintln!("send to {id}: {e}");
            // Shutting the socket ends the reader too, which reconnects.
            links.remove(id);
        }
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

    fn on_message(&self, from: &ClientId, msg: Msg) {
        match msg {
            Msg::Clipboard(text) if self.sync_clipboard.load(Ordering::Relaxed) => {
                clipboard::set(&text);
                // Through the sender so it stays ordered with the next Enter.
                let _ = self.out.send(Out::Send(from.clone(), Msg::Clipboard(text)));
            }
            Msg::Sync { version, settings } if self.ctx.receive_sync(version, settings.clone(), false) => {
                self.broadcast(&Msg::Sync { version, settings }, Some(from));
            }
            _ => {}
        }
    }
}
