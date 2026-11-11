//! Puppet mode: accepts the master's session and replays its keyboard and mouse here.

use std::{
    net::{IpAddr, TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
};

use puppet_application::{AppResult, ports::SettingsRepository, session::Msg};
use puppet_domain::{ClientId, ClientSettings, Display, Mode, ServiceState, Settings};
use puppet_infrastructure::{
    clipboard, input,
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
    /// Clipboard text last exchanged with the master.
    clip: Mutex<Option<String>>,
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
    fn serve(&self, stream: TcpStream) {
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

    fn reply(&self, msg: Msg) {
        let mut master = self.master.lock().unwrap();
        if let Some((id, w)) = master.as_mut()
            && let Err(e) = w.send(&msg)
        {
            eprintln!("session: send to {id}: {e}");
        }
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

    fn on_message(&self, msg: Msg) {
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
                // What was copied here goes back with the cursor.
                if behavior.sync_clipboard
                    && let Some(text) = clipboard::get()
                {
                    let mut clip = self.clip.lock().unwrap();
                    if clip.as_ref() != Some(&text) {
                        *clip = Some(text.clone());
                        drop(clip);
                        self.reply(Msg::Clipboard(text));
                    }
                }
            }
            Msg::Clipboard(text) if behavior.sync_clipboard => {
                clipboard::set(&text);
                *self.clip.lock().unwrap() = Some(text);
            }
            Msg::Sync { version, settings } => {
                self.ctx.receive_sync(version, settings, true);
            }
            _ => {}
        }
    }
}
