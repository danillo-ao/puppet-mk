use serde::{Deserialize, Serialize};

use crate::{Display, DomainError};

/// Stable per-install identifier, generated once and persisted with the settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClientId(pub String);

impl std::fmt::Display for ClientId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// `Master` owns the physical keyboard and mouse; `Puppet` is controlled by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Master,
    #[default]
    Puppet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Macos,
    Windows,
    Linux,
}

impl Os {
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// One Puppet MK instance on the LAN.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Client {
    pub id: ClientId,
    pub name: String,
    pub os: Os,
    pub mode: Mode,
    /// This machine's monitors as its OS arranges them. Announced in the beacon so every
    /// client can draw the whole layout (spec 4).
    #[serde(default)]
    pub displays: Vec<Display>,
}

/// Invariant: at most one master on the LAN. Returns the error naming the existing master
/// if `candidate` would become a second one.
pub fn ensure_can_become_master<'a>(
    candidate: &ClientId,
    known: impl IntoIterator<Item = &'a Client>,
) -> Result<(), DomainError> {
    match known
        .into_iter()
        .find(|c| c.mode == Mode::Master && &c.id != candidate)
    {
        Some(other) => Err(DomainError::MasterAlreadyDefined(other.name.clone())),
        None => Ok(()),
    }
}

/// Only a master may command a puppet (spec 3 §3.1: restart).
// shortcut: trusts the mode the sender announces; add pairing keys once sessions exist.
pub fn accepts_command_from(me: &Client, sender: &Client) -> bool {
    me.mode == Mode::Puppet && sender.mode == Mode::Master && sender.id != me.id
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(id: &str, mode: Mode) -> Client {
        Client { id: ClientId(id.into()), name: id.into(), os: Os::Macos, mode, displays: vec![] }
    }

    #[test]
    fn single_master_rule() {
        let lan = [client("a", Mode::Master), client("b", Mode::Puppet)];
        assert!(ensure_can_become_master(&ClientId("a".into()), &lan).is_ok());
        assert_eq!(
            ensure_can_become_master(&ClientId("b".into()), &lan),
            Err(DomainError::MasterAlreadyDefined("a".into()))
        );
        assert!(ensure_can_become_master(&ClientId("b".into()), &lan[1..]).is_ok());
    }

    #[test]
    fn only_a_puppet_obeys_and_only_the_master() {
        let (m, p) = (client("m", Mode::Master), client("p", Mode::Puppet));
        assert!(accepts_command_from(&p, &m));
        assert!(!accepts_command_from(&p, &client("q", Mode::Puppet)));
        assert!(!accepts_command_from(&m, &m));
    }
}
