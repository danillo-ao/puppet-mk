//! Boundaries to the outside world. One trait per capability; each OS gets its own
//! adapter behind the same trait (see docs/architecture.md for the per-OS APIs).

use std::net::SocketAddr;

use puppet_domain::{Client, Peer, Settings};

use crate::AppResult;

pub trait SettingsRepository: Send + Sync {
    fn load(&self) -> AppResult<Settings>;
    fn save(&self, settings: &Settings) -> AppResult<()>;
}

/// What a discovery packet asks of its receiver. Every packet also carries its sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// "I am here" (broadcast every 2 s, or the unicast answer to a probe).
    Announce,
    /// "Answer me with an Announce": manual add by address (spec 3 §3.1).
    Probe,
    /// Master → puppet: restart the service (spec 3 §3.1).
    Restart,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub peer: Peer,
    pub signal: Signal,
    /// Exact source, port included: where a probe's answer must go.
    pub from: SocketAddr,
}

/// Announces this client and reports the others found on the LAN.
pub trait Discovery: Send + Sync {
    fn announce(&self, me: &Client) -> AppResult<()>;
    /// Unicast `signal` from `me` to one address.
    fn send(&self, me: &Client, signal: Signal, to: SocketAddr) -> AppResult<()>;
    /// Blocks up to the adapter's timeout; `None` when nothing arrived.
    fn next(&self) -> AppResult<Option<Heard>>;
}
