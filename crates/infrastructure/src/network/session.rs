//! Master ↔ puppet session: TCP on `session_port`, one length-prefixed JSON `Msg` per frame,
//! Nagle off so mouse moves go out at once. With a network password both sides derive keys
//! from it and fresh nonces (PBKDF2) and every frame is ChaCha20-Poly1305 sealed: a wrong
//! password fails on the first frame. Without one, frames are plaintext (ShareMouse default).

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

use chacha20poly1305::{ChaCha20Poly1305, KeyInit, Nonce, aead::Aead};
use puppet_application::{AppError, AppResult, session::Msg};
use puppet_domain::Client;

const MAGIC: &[u8; 4] = b"PMK1";
/// Untrusted length prefix: nothing legitimate (clipboard text included) comes near this.
const MAX_FRAME: usize = 16 << 20;
const KDF_ROUNDS: u32 = 50_000;

fn net(e: impl std::fmt::Display) -> AppError {
    AppError::Network(e.to_string())
}

pub struct Writer {
    stream: TcpStream,
    seal: Option<ChaCha20Poly1305>,
    counter: u64,
}

pub struct Reader {
    stream: TcpStream,
    open: Option<ChaCha20Poly1305>,
    counter: u64,
}

/// Master side. Returns the puppet as it introduced itself.
pub fn connect(to: SocketAddr, me: &Client, password: &str) -> AppResult<(Client, Writer, Reader)> {
    let stream = TcpStream::connect_timeout(&to, Duration::from_secs(3)).map_err(net)?;
    handshake(stream, me, password, true)
}

/// Puppet side, on an accepted connection.
pub fn accept(stream: TcpStream, me: &Client, password: &str) -> AppResult<(Client, Writer, Reader)> {
    handshake(stream, me, password, false)
}

fn handshake(stream: TcpStream, me: &Client, password: &str, initiator: bool) -> AppResult<(Client, Writer, Reader)> {
    stream.set_nodelay(true).map_err(net)?;
    stream.set_read_timeout(Some(Duration::from_secs(10))).map_err(net)?;
    // A stalled peer must not freeze the sender (the master's capture feeds it).
    stream.set_write_timeout(Some(Duration::from_secs(2))).map_err(net)?;
    // A peer that vanishes (power cut, Wi-Fi gone) is noticed within ~20 s.
    let keepalive = socket2::TcpKeepalive::new().with_time(Duration::from_secs(10));
    socket2::SockRef::from(&stream).set_tcp_keepalive(&keepalive).map_err(net)?;

    let mut mine = [0u8; 21];
    mine[..4].copy_from_slice(MAGIC);
    mine[4] = u8::from(!password.is_empty());
    getrandom::fill(&mut mine[5..]).map_err(net)?;
    (&stream).write_all(&mine).map_err(net)?;
    let mut theirs = [0u8; 21];
    (&stream).read_exact(&mut theirs).map_err(net)?;
    if &theirs[..4] != MAGIC {
        return Err(net("not a Puppet MK client"));
    }
    if theirs[4] != mine[4] {
        return Err(net("the network password is set on one computer only"));
    }
    let (seal, open) = if password.is_empty() {
        (None, None)
    } else {
        let (i, r) = if initiator { (&mine[5..], &theirs[5..]) } else { (&theirs[5..], &mine[5..]) };
        let salt = [b"puppet-mk".as_slice(), i, r].concat();
        let mut okm = [0u8; 64];
        pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), &salt, KDF_ROUNDS, &mut okm);
        let key = |k: &[u8]| ChaCha20Poly1305::new_from_slice(k).map_err(net);
        let (to_responder, to_initiator) = (key(&okm[..32])?, key(&okm[32..])?);
        if initiator { (Some(to_responder), Some(to_initiator)) } else { (Some(to_initiator), Some(to_responder)) }
    };
    let mut w = Writer { stream: stream.try_clone().map_err(net)?, seal, counter: 0 };
    let mut r = Reader { stream, open, counter: 0 };
    w.send(&Msg::Hello(me.clone()))?;
    let Msg::Hello(peer) = r.recv().map_err(|_| net("handshake failed: check that the network password matches"))? else {
        return Err(net("handshake failed: no hello"));
    };
    r.stream.set_read_timeout(None).map_err(net)?;
    Ok((peer, w, r))
}

fn nonce(counter: u64) -> Nonce {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&counter.to_be_bytes());
    n.into()
}

impl Writer {
    pub fn send(&mut self, msg: &Msg) -> AppResult<()> {
        let mut body = serde_json::to_vec(msg).map_err(net)?;
        if let Some(k) = &self.seal {
            body = k.encrypt(&nonce(self.counter), body.as_slice()).map_err(net)?;
            self.counter += 1;
        }
        let mut frame = (body.len() as u32).to_be_bytes().to_vec();
        frame.extend_from_slice(&body);
        self.stream.write_all(&frame).map_err(net)
    }
}

impl Reader {
    pub fn recv(&mut self) -> AppResult<Msg> {
        let mut len = [0u8; 4];
        self.stream.read_exact(&mut len).map_err(net)?;
        let len = u32::from_be_bytes(len) as usize;
        if len > MAX_FRAME {
            return Err(net("frame too large"));
        }
        let mut body = vec![0u8; len];
        self.stream.read_exact(&mut body).map_err(net)?;
        if let Some(k) = &self.open {
            body = k.decrypt(&nonce(self.counter), body.as_slice()).map_err(|_| net("frame failed authentication"))?;
            self.counter += 1;
        }
        serde_json::from_slice(&body).map_err(net)
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use puppet_application::session::InputEvent;
    use puppet_domain::{ClientId, Mode, Os};

    use super::*;

    fn client(id: &str, mode: Mode) -> Client {
        Client { id: ClientId(id.into()), name: id.into(), os: Os::Macos, mode, displays: vec![] }
    }

    fn pair(master_pw: &'static str, puppet_pw: &'static str) -> (AppResult<(Client, Writer, Reader)>, AppResult<Client>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let puppet = std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let (_, mut w, mut r) = accept(s, &client("p", Mode::Puppet), puppet_pw)?;
            let got = r.recv()?;
            w.send(&got)?;
            Ok(client("p", Mode::Puppet))
        });
        let master = connect(addr, &client("m", Mode::Master), master_pw).and_then(|(peer, mut w, mut r)| {
            let key = Msg::Input(InputEvent::Key { usage: 0x04, pressed: true });
            w.send(&key)?;
            assert_eq!(r.recv()?, key);
            Ok((peer, w, r))
        });
        (master, puppet.join().unwrap())
    }

    #[test]
    fn plaintext_and_encrypted_sessions_round_trip() {
        let (m, p) = pair("", "");
        assert_eq!(m.unwrap().0.id.0, "p");
        assert!(p.is_ok());
        let (m, p) = pair("secret", "secret");
        assert!(m.is_ok() && p.is_ok());
    }

    #[test]
    fn wrong_or_missing_password_is_refused() {
        let (m, p) = pair("secret", "other");
        assert!(m.is_err() && p.is_err());
        let (m, p) = pair("secret", "");
        assert!(m.is_err() && p.is_err());
    }
}
