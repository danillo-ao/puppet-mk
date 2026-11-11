//! Settings aggregate. Defaults follow specs 2, 3 and 5; fields mirror the ShareMouse
//! defaults where the spec does not say otherwise.

use serde::{Deserialize, Serialize};

use crate::{Client, ClientId, DomainError, Layout, Mode, Os, Peer, Profile};

/// Spec 3: files and images up to 200 MB. Also the default.
pub const MAX_FILE_TRANSFER_MB: u32 = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub client: Client,
    /// `false` until the user picks a mode on first launch (spec 1).
    pub initialized: bool,
    /// Version of the master-pushed snapshot this client last applied. The master is
    /// authoritative; puppets only accept a higher version.
    pub sync_version: u64,
    pub behavior: ClientSettings,
    pub macos: MacosSettings,
    pub network: NetworkSettings,
    pub general: GeneralSettings,
    pub layout: Layout,
    pub profiles: Vec<Profile>,
    /// Master only: the puppets it manages, with their last known address (spec 3 §3).
    pub puppets: Vec<Peer>,
}

impl Settings {
    /// Adds or refreshes (same id: new name/address) a managed puppet.
    pub fn add_puppet(&mut self, peer: Peer) -> Result<(), DomainError> {
        self.ensure_master()?;
        if peer.client.mode != Mode::Puppet || peer.client.id == self.client.id {
            return Err(DomainError::NotAPuppet(peer.client.name));
        }
        self.puppets.retain(|p| p.client.id != peer.client.id);
        self.puppets.push(peer);
        Ok(())
    }

    pub fn remove_puppet(&mut self, id: &ClientId) {
        self.puppets.retain(|p| &p.client.id != id);
    }

    pub fn managed_puppet(&self, id: &ClientId) -> Result<&Peer, DomainError> {
        self.ensure_master()?;
        self.puppets.iter().find(|p| &p.client.id == id).ok_or(DomainError::UnknownPuppet)
    }

    fn ensure_master(&self) -> Result<(), DomainError> {
        if self.client.mode == Mode::Master { Ok(()) } else { Err(DomainError::NotMaster) }
    }
}

/// How this machine behaves when it is controlled (spec 3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClientSettings {
    pub sync_caps_lock: bool,
    pub sync_clipboard: bool,
    pub file_transfer: bool,
    pub file_transfer_limit_mb: u32,
    pub discoverable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacosSettings {
    /// Inject through IOHIDPostEvent instead of CGEventPost (ShareMouse "HIDSimulation").
    pub iohid_simulation: bool,
    /// Remap of incoming modifiers. Identity by default: Windows/Super maps to Command.
    pub modifier_map: ModifierMap,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModifierMap {
    pub command: Modifier,
    pub control: Modifier,
    pub option: Modifier,
    pub shift: Modifier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modifier {
    Command,
    Control,
    Option,
    Shift,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings {
    /// Only operate on this interface name; `None` means every interface (spec 2).
    pub interface: Option<String>,
    pub discovery_port: u16,
    pub session_port: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    pub launch_at_login: bool,
    pub run_on_lock_screen: bool,
    pub prevent_switch_while_pressed: bool,
    /// Pressing this key `panic_count` times returns control to the master.
    pub panic_key: String,
    pub panic_count: u8,
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            client: Client {
                id: ClientId(String::new()),
                name: String::new(),
                os: Os::current(),
                mode: Mode::default(),
            },
            initialized: false,
            sync_version: 0,
            behavior: ClientSettings::default(),
            macos: MacosSettings::default(),
            network: NetworkSettings::default(),
            general: GeneralSettings::default(),
            layout: Layout::default(),
            profiles: Vec::new(),
            puppets: Vec::new(),
        }
    }
}

impl Default for ClientSettings {
    fn default() -> Self {
        Self {
            sync_caps_lock: true,
            sync_clipboard: true,
            file_transfer: true,
            file_transfer_limit_mb: MAX_FILE_TRANSFER_MB,
            discoverable: true,
        }
    }
}

impl ClientSettings {
    pub fn validate(&self) -> Result<(), DomainError> {
        if (1..=MAX_FILE_TRANSFER_MB).contains(&self.file_transfer_limit_mb) {
            Ok(())
        } else {
            Err(DomainError::FileTransferLimit(MAX_FILE_TRANSFER_MB))
        }
    }
}

impl Default for MacosSettings {
    fn default() -> Self {
        Self { iohid_simulation: true, modifier_map: ModifierMap::default() }
    }
}

impl Default for ModifierMap {
    fn default() -> Self {
        Self {
            command: Modifier::Command,
            control: Modifier::Control,
            option: Modifier::Option,
            shift: Modifier::Shift,
        }
    }
}

impl Default for NetworkSettings {
    fn default() -> Self {
        // Not ShareMouse's 1046/6555, so both apps can run side by side.
        Self { interface: None, discovery_port: 47820, session_port: 47821 }
    }
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            launch_at_login: true,
            run_on_lock_screen: true,
            prevent_switch_while_pressed: true,
            panic_key: "Escape".into(),
            panic_count: 2,
            check_updates: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_transfer_limit_bounds() {
        let ok = |mb| ClientSettings { file_transfer_limit_mb: mb, ..Default::default() }.validate().is_ok();
        assert!(ok(1) && ok(MAX_FILE_TRANSFER_MB));
        assert!(!ok(0) && !ok(MAX_FILE_TRANSFER_MB + 1));
    }

    #[test]
    fn master_manages_puppets() {
        let peer = |id: &str, mode| Peer {
            client: Client { id: ClientId(id.into()), name: id.into(), os: Os::Linux, mode },
            address: [10, 0, 0, 2].into(),
        };
        let mut s = Settings::default();
        s.client.id = ClientId("me".into());
        assert_eq!(s.add_puppet(peer("p", Mode::Puppet)), Err(DomainError::NotMaster));

        s.client.mode = Mode::Master;
        assert!(s.add_puppet(peer("m2", Mode::Master)).is_err());
        assert!(s.add_puppet(peer("me", Mode::Puppet)).is_err());
        s.add_puppet(peer("p", Mode::Puppet)).unwrap();
        let mut moved = peer("p", Mode::Puppet);
        moved.address = [10, 0, 0, 9].into();
        s.add_puppet(moved.clone()).unwrap();
        assert_eq!(s.puppets, vec![moved]);

        assert!(s.managed_puppet(&ClientId("p".into())).is_ok());
        s.remove_puppet(&ClientId("p".into()));
        assert_eq!(s.managed_puppet(&ClientId("p".into())), Err(DomainError::UnknownPuppet));
    }
}
