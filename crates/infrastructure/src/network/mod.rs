//! LAN discovery: a small JSON beacon broadcast over UDP, like ShareMouse's UDP 1046
//! announce. Sessions (input, clipboard, settings) run over TCP on `session_port`.

mod interfaces;
pub mod session;

use std::{
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    time::Duration,
};

pub use interfaces::list_interfaces;
use puppet_application::{
    AppError, AppResult,
    ports::{Discovery, Heard, Signal},
};
use puppet_domain::{Client, NetworkInterface, Peer, allowed_interfaces};
use serde::{Deserialize, Serialize};

const MAGIC: &str = "puppet-mk";
const PROTOCOL: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Beacon {
    magic: String,
    protocol: u32,
    client: Client,
    /// Absent in plain announces.
    #[serde(default)]
    signal: WireSignal,
}

/// Wire form of `Signal`, kept here so the application port stays serde-free.
#[derive(Serialize, Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum WireSignal {
    #[default]
    Announce,
    Probe,
    Restart,
}

impl From<Signal> for WireSignal {
    fn from(s: Signal) -> Self {
        match s {
            Signal::Announce => Self::Announce,
            Signal::Probe => Self::Probe,
            Signal::Restart => Self::Restart,
        }
    }
}

impl From<WireSignal> for Signal {
    fn from(s: WireSignal) -> Self {
        match s {
            WireSignal::Announce => Self::Announce,
            WireSignal::Probe => Self::Probe,
            WireSignal::Restart => Self::Restart,
        }
    }
}

fn encode(me: &Client, signal: Signal) -> AppResult<Vec<u8>> {
    let beacon = Beacon { magic: MAGIC.into(), protocol: PROTOCOL, client: me.clone(), signal: signal.into() };
    serde_json::to_vec(&beacon).map_err(|e| AppError::Network(e.to_string()))
}

pub struct UdpDiscovery {
    socket: UdpSocket,
    port: u16,
    self_id: String,
    /// `NetworkSettings.interface`: `None` uses every interface (spec 2).
    interface: Option<String>,
}

impl UdpDiscovery {
    /// Binds 0.0.0.0 on every OS (Linux only delivers broadcasts to wildcard sockets) and
    /// applies the interface filter per packet: beacons go out as subnet broadcasts of the
    /// allowed interfaces, and only beacons from those subnets are accepted.
    pub fn bind(port: u16, self_id: String, interface: Option<String>) -> AppResult<Self> {
        let net = |e: std::io::Error| AppError::Network(e.to_string());
        // Reuse the port so the daemon and the UI's scan (first launch, mode change) can both
        // listen; broadcasts reach every bound socket.
        let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, None).map_err(net)?;
        socket.set_reuse_address(true).map_err(net)?;
        #[cfg(unix)]
        socket.set_reuse_port(true).map_err(net)?;
        socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into()).map_err(net)?;
        let socket = UdpSocket::from(socket);
        socket.set_broadcast(true).map_err(net)?;
        socket.set_read_timeout(Some(Duration::from_secs(1))).map_err(net)?;
        Ok(Self { socket, port, self_id, interface })
    }

    // Listed per call, not cached: Wi-Fi, cables and DHCP leases change under a running daemon.
    fn allowed(&self) -> AppResult<Vec<NetworkInterface>> {
        let all = list_interfaces()?;
        Ok(allowed_interfaces(&all, self.interface.as_deref()).cloned().collect())
    }
}

impl Discovery for UdpDiscovery {
    fn announce(&self, me: &Client) -> AppResult<()> {
        let bytes = encode(me, Signal::Announce)?;
        // One directed broadcast per interface: 255.255.255.255 leaves through the primary
        // interface only (macOS, Windows), so peers on a second LAN would never hear us.
        // A filtered interface that is not connected means nothing is sent, by design.
        let mut last_err = None;
        let mut sent = false;
        for target in self.allowed()?.iter().filter_map(NetworkInterface::broadcast) {
            match self.socket.send_to(&bytes, SocketAddr::from((target, self.port))) {
                Ok(_) => sent = true,
                Err(e) => last_err = Some(e),
            }
        }
        match last_err {
            Some(e) if !sent => Err(AppError::Network(e.to_string())),
            _ => Ok(()),
        }
    }

    fn send(&self, me: &Client, signal: Signal, to: SocketAddr) -> AppResult<()> {
        self.socket.send_to(&encode(me, signal)?, to).map(drop).map_err(|e| AppError::Network(e.to_string()))
    }

    fn next(&self) -> AppResult<Option<Heard>> {
        // Room for a client with several displays; LAN UDP fragments larger datagrams fine.
        let mut buf = [0u8; 8192];
        let (n, from) = match self.socket.recv_from(&mut buf) {
            Ok(got) => got,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                return Ok(None);
            }
            Err(e) => return Err(AppError::Network(e.to_string())),
        };
        // shortcut: matches the sender's subnet, not the receiving interface; two interfaces on
        // the same subnet are indistinguishable. Use IP_PKTINFO / IP_RECVIF if that matters.
        if self.interface.is_some() {
            let std::net::IpAddr::V4(ip) = from.ip() else { return Ok(None) };
            if !self.allowed()?.iter().any(|i| i.contains(ip)) {
                return Ok(None);
            }
        }
        Ok(parse_beacon(&buf[..n]).filter(|(c, _)| c.id.0 != self.self_id).map(|(client, signal)| Heard {
            peer: Peer { client, address: from.ip() },
            signal,
            from,
        }))
    }
}

/// Untrusted LAN input: anything that is not a well-formed beacon of our protocol is dropped.
fn parse_beacon(bytes: &[u8]) -> Option<(Client, Signal)> {
    let b: Beacon = serde_json::from_slice(bytes).ok()?;
    (b.magic == MAGIC && b.protocol == PROTOCOL).then_some((b.client, b.signal.into()))
}

#[cfg(test)]
mod tests {
    use puppet_domain::{ClientId, Mode, Os};

    use super::*;

    #[test]
    fn daemon_and_ui_can_share_the_port() {
        let a = UdpDiscovery::bind(0, "a".into(), None).unwrap();
        let port = a.socket.local_addr().unwrap().port();
        assert!(UdpDiscovery::bind(port, "b".into(), None).is_ok());
    }

    #[test]
    fn lists_real_interfaces_without_loopback() {
        let all = list_interfaces().unwrap();
        assert!(all.iter().all(|i| !i.ip.is_loopback()));
    }

    #[test]
    fn filter_on_a_missing_interface_announces_nothing() {
        let d = UdpDiscovery::bind(0, "a".into(), Some("no-such-if0".into())).unwrap();
        assert!(d.allowed().unwrap().is_empty());
        let me = Client { id: ClientId("a".into()), name: "a".into(), os: Os::Linux, mode: Mode::Puppet, displays: vec![] };
        assert!(d.announce(&me).is_ok());
    }

    #[test]
    fn probe_is_answered_to_the_exact_source() {
        let c = |id: &str| Client { id: ClientId(id.into()), name: id.into(), os: Os::Linux, mode: Mode::Puppet, displays: vec![] };
        let puppet = UdpDiscovery::bind(0, "p".into(), None).unwrap();
        let master = UdpDiscovery::bind(0, "m".into(), None).unwrap();
        let to = |d: &UdpDiscovery| SocketAddr::from((Ipv4Addr::LOCALHOST, d.socket.local_addr().unwrap().port()));

        master.send(&c("m"), Signal::Probe, to(&puppet)).unwrap();
        let probe = puppet.next().unwrap().unwrap();
        assert_eq!((probe.signal, probe.peer.client.id.0.as_str()), (Signal::Probe, "m"));
        puppet.send(&c("p"), Signal::Announce, probe.from).unwrap();
        let answer = master.next().unwrap().unwrap();
        assert_eq!((answer.signal, answer.peer.address), (Signal::Announce, Ipv4Addr::LOCALHOST.into()));
    }

    #[test]
    fn beacon_round_trip_and_rejects_garbage() {
        let me = Client { id: ClientId("a".into()), name: "a".into(), os: Os::Linux, mode: Mode::Master, displays: vec![] };
        let bytes = encode(&me, Signal::Restart).unwrap();
        assert_eq!(parse_beacon(&bytes), Some((me.clone(), Signal::Restart)));
        // Announces from before the signal field existed still parse.
        let old = format!(r#"{{"magic":"{MAGIC}","protocol":{PROTOCOL},"client":{}}}"#, serde_json::to_string(&me).unwrap());
        assert_eq!(parse_beacon(old.as_bytes()), Some((me, Signal::Announce)));
        assert_eq!(parse_beacon(b"{\"magic\":\"other\"}"), None);
        assert_eq!(parse_beacon(b"\xff\x00"), None);
    }
}
