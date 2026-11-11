//! LAN discovery: a small JSON beacon broadcast over UDP, like ShareMouse's UDP 1046
//! announce. Sessions (input, clipboard, files) will run over QUIC on `session_port`.

use std::{
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    time::Duration,
};

use puppet_application::{AppError, AppResult, ports::Discovery};
use puppet_domain::Client;
use serde::{Deserialize, Serialize};

const MAGIC: &str = "puppet-mk";
const PROTOCOL: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Beacon {
    magic: String,
    protocol: u32,
    client: Client,
}

pub struct UdpDiscovery {
    socket: UdpSocket,
    port: u16,
    self_id: String,
}

impl UdpDiscovery {
    // shortcut: binds 0.0.0.0 and broadcasts to 255.255.255.255; per-interface filter
    // (NetworkSettings.interface) and subnet broadcast come with the network feature (spec 2).
    pub fn bind(port: u16, self_id: String) -> AppResult<Self> {
        let net = |e: std::io::Error| AppError::Network(e.to_string());
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).map_err(net)?;
        socket.set_broadcast(true).map_err(net)?;
        socket.set_read_timeout(Some(Duration::from_secs(1))).map_err(net)?;
        Ok(Self { socket, port, self_id })
    }
}

impl Discovery for UdpDiscovery {
    fn announce(&self, me: &Client) -> AppResult<()> {
        let beacon = Beacon { magic: MAGIC.into(), protocol: PROTOCOL, client: me.clone() };
        let bytes = serde_json::to_vec(&beacon).map_err(|e| AppError::Network(e.to_string()))?;
        self.socket
            .send_to(&bytes, SocketAddr::from((Ipv4Addr::BROADCAST, self.port)))
            .map_err(|e| AppError::Network(e.to_string()))?;
        Ok(())
    }

    fn next_peer(&self) -> AppResult<Option<Client>> {
        let mut buf = [0u8; 2048];
        let n = match self.socket.recv_from(&mut buf) {
            Ok((n, _)) => n,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                return Ok(None);
            }
            Err(e) => return Err(AppError::Network(e.to_string())),
        };
        Ok(parse_beacon(&buf[..n]).filter(|c| c.id.0 != self.self_id))
    }
}

/// Untrusted LAN input: anything that is not a well-formed beacon of our protocol is dropped.
fn parse_beacon(bytes: &[u8]) -> Option<Client> {
    let b: Beacon = serde_json::from_slice(bytes).ok()?;
    (b.magic == MAGIC && b.protocol == PROTOCOL).then_some(b.client)
}

#[cfg(test)]
mod tests {
    use puppet_domain::{ClientId, Mode, Os};

    use super::*;

    #[test]
    fn beacon_round_trip_and_rejects_garbage() {
        let me = Client { id: ClientId("a".into()), name: "a".into(), os: Os::Linux, mode: Mode::Master };
        let bytes = serde_json::to_vec(&Beacon { magic: MAGIC.into(), protocol: PROTOCOL, client: me.clone() }).unwrap();
        assert_eq!(parse_beacon(&bytes), Some(me));
        assert_eq!(parse_beacon(b"{\"magic\":\"other\"}"), None);
        assert_eq!(parse_beacon(b"\xff\x00"), None);
    }
}
