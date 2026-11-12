//! Puppet mode: accepts the master's session and replays its keyboard and mouse here.

use std::{
    net::{IpAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use puppet_application::{AppResult, ports::SettingsRepository, session::Msg};
use puppet_domain::{ClientId, ClientSettings, Display, Mode, ServiceState, Settings};
use puppet_infrastructure::{
    clipboard::{self, Content, Incoming},
    input,
    input::Injector,
    network::session::{self, Writer},
    system::service,
};

use crate::{Ctx, watch};

struct Puppet {
    ctx: Arc<Ctx>,
    /// The master in control and the way back to it. A new session replaces the old one.
    master: Mutex<Option<(ClientId, Writer)>>,
    injector: Mutex<Option<Injector>>,
    behavior: Mutex<ClientSettings>,
    /// This machine's displays, to place the cursor the master sends.
    displays: Mutex<Vec<Display>>,
    /// Fingerprint of the clipboard last exchanged with the master.
    clip: Mutex<Option<u64>>,
    /// The image or files the master is sending (spec 8).
    incoming: Mutex<Option<Incoming>>,
    /// The latest transfer to the master; an older one still running stops.
    transfer: AtomicU64,
}

fn limit(b: &ClientSettings) -> u64 {
    u64::from(b.file_transfer_limit_mb) << 20
}

pub fn run(ctx: Arc<Ctx>, settings: Settings, listener: TcpListener) -> AppResult<()> {
    let injector = Injector::new(&settings.macos).inspect_err(|e| eprintln!("input: {e}")).ok();
    let p = Arc::new(Puppet {
        ctx,
        master: Mutex::new(None),
        injector: Mutex::new(injector),
        behavior: Mutex::new(settings.behavior.clone()),
        displays: Mutex::new(settings.client.displays.clone()),
        clip: Mutex::new(None),
        incoming: Mutex::new(None),
        transfer: AtomicU64::new(0),
    });

    let watcher = p.clone();
    thread::spawn(move || {
        watch(&watcher.ctx.clone(), &settings, |s, synced| {
            *watcher.behavior.lock().unwrap() = s.behavior.clone();
            *watcher.displays.lock().unwrap() = s.client.displays.clone();
            if let Some(i) = watcher.injector.lock().unwrap().as_mut() {
                i.configure(&s.macos);
            }
            if let Some((version, settings)) = synced {
                watcher.reply(Msg::Sync { version, settings });
            }
        })
    });

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let p = p.clone();
                thread::spawn(move || p.serve(stream));
            }
            Err(e) => eprintln!("session: {e}"),
        }
    }
    Ok(())
}

impl Puppet {
    fn serve(self: Arc<Self>, stream: TcpStream) {
        let Ok(from) = stream.peer_addr().map(|a| a.ip()) else { return };
        let Ok(s) = self.ctx.repo.load() else { return };
        let (peer, w, mut r) = match session::accept(stream, &s.client, &s.network.password) {
            Ok(got) => got,
            Err(e) => return eprintln!("session from {from}: {e}"),
        };
        if !self.trusted(&s, &peer.id, peer.mode, from) {
            return eprintln!("session: refused {} at {from}: not the master on this LAN", peer.name);
        }
        eprintln!("session: controlled by {} at {from}", peer.name);
        *self.master.lock().unwrap() = Some((peer.id.clone(), w));
        service::report(ServiceState::Connected);
        while let Ok(msg) = r.recv() {
            self.on_message(msg);
        }
        eprintln!("session: {} disconnected", peer.name);
        let mut master = self.master.lock().unwrap();
        if master.as_ref().is_some_and(|(id, _)| *id == peer.id) {
            *master = None;
            service::report(ServiceState::Running);
            if let Some(i) = self.injector.lock().unwrap().as_mut() {
                i.release_all();
            }
        }
    }

    /// Trust boundary: only the master may drive this machine. With a password the handshake
    /// already proved it; without one, the peer must be the master heard on the LAN at that
    /// address (all ShareMouse checks without encryption).
    fn trusted(&self, s: &Settings, id: &ClientId, mode: Mode, from: IpAddr) -> bool {
        mode == Mode::Master
            && (!s.network.password.is_empty()
                || self.ctx.peers.lock().unwrap().get(id).is_some_and(|h| h.client.mode == Mode::Master && h.address == from))
    }

    /// Whether it went out.
    fn reply(&self, msg: Msg) -> bool {
        let mut master = self.master.lock().unwrap();
        let Some((id, w)) = master.as_mut() else { return false };
        w.send(&msg).inspect_err(|e| eprintln!("session: send to {id}: {e}")).is_ok()
    }

    /// Text goes now; an image or files stream from their own thread so input keeps flowing.
    fn share(self: &Arc<Self>, c: Content, limit: u64) {
        let n = self.transfer.fetch_add(1, Ordering::Relaxed) + 1;
        if c.is_text() {
            return clipboard::send(&c, n, limit, |m| self.reply(m));
        }
        let p = self.clone();
        thread::spawn(move || clipboard::send(&c, n, limit, |m| p.transfer.load(Ordering::Relaxed) == n && p.reply(m)));
    }

    fn adopt(&self, c: Content, b: &ClientSettings) {
        // Lock before writing: a Leave's clipboard read still running must finish first.
        let mut clip = self.clip.lock().unwrap();
        *clip = clipboard::put(&c, b.sync_clipboard, b.file_transfer).map(|c| c.fingerprint());
    }

    fn display(&self, id: &puppet_domain::DisplayId) -> Option<Display> {
        let find = |ds: &[Display]| ds.iter().find(|d| &d.id == id).cloned();
        let mut displays = self.displays.lock().unwrap();
        find(&displays).or_else(|| {
            // Plugged in since the last refresh: list again.
            let me = self.ctx.repo.load().ok()?.client.id;
            *displays = input::displays(&me).ok()?;
            find(&displays)
        })
    }

    fn on_message(self: &Arc<Self>, msg: Msg) {
        let behavior = self.behavior.lock().unwrap().clone();
        let mut injector = self.injector.lock().unwrap();
        match msg {
            Msg::Enter { display, x, y, caps_lock } => {
                if let (Some(d), Some(i)) = (self.display(&display), injector.as_mut()) {
                    i.move_to(&d, x, y);
                }
                if behavior.sync_caps_lock {
                    input::set_caps_lock(caps_lock);
                }
            }
            Msg::MoveTo { display, x, y } => {
                if let (Some(d), Some(i)) = (self.display(&display), injector.as_mut()) {
                    i.move_to(&d, x, y);
                }
            }
            Msg::Input(e) => {
                if let Some(i) = injector.as_mut() {
                    i.input(e);
                }
            }
            Msg::CapsLock(on) if behavior.sync_caps_lock => input::set_caps_lock(on),
            Msg::Leave => {
                if let Some(i) = injector.as_mut() {
                    i.release_all();
                }
                drop(injector);
                // What was copied here goes back with the cursor. Read on its own thread so a
                // quick return's Enter does not wait on it (spec 10); holding `clip` keeps an
                // `adopt` arriving meanwhile ordered after this read.
                let p = self.clone();
                thread::spawn(move || {
                    let mut clip = p.clip.lock().unwrap();
                    let Some(c) = clipboard::read(behavior.sync_clipboard, behavior.file_transfer) else { return };
                    let fp = Some(c.fingerprint());
                    if *clip != fp {
                        *clip = fp;
                        drop(clip);
                        p.share(c, limit(&behavior));
                    }
                });
            }
            Msg::Clipboard(text) if behavior.sync_clipboard => self.adopt(Content::Text(text), &behavior),
            Msg::ClipboardData { id, kind, size } if behavior.file_transfer => {
                *self.incoming.lock().unwrap() = Incoming::begin(id, kind, size, limit(&behavior));
            }
            Msg::ClipboardChunk { id, data } => {
                let mut incoming = self.incoming.lock().unwrap();
                if let Some(c) = incoming.as_mut().and_then(|i| i.chunk(id, &data)) {
                    *incoming = None;
                    drop(incoming);
                    self.adopt(c, &behavior);
                }
            }
            Msg::Sync { version, settings } => {
                self.ctx.receive_sync(version, settings, true);
            }
            _ => {}
        }
    }
}
