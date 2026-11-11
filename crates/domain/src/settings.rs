//! Settings aggregate. Defaults follow specs 2, 3 and 5; fields mirror the ShareMouse
//! defaults where the spec does not say otherwise.

use serde::{Deserialize, Serialize};

use crate::{Client, ClientId, Layout, Mode, Os, Profile};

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
        }
    }
}

impl Default for ClientSettings {
    fn default() -> Self {
        Self {
            sync_caps_lock: true,
            sync_clipboard: true,
            file_transfer: true,
            file_transfer_limit_mb: 200,
            discoverable: true,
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
