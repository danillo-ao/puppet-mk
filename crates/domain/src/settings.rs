//! Settings aggregate. Defaults follow specs 2, 3 and 5; fields mirror the ShareMouse
//! defaults where the spec does not say otherwise.

use serde::{Deserialize, Serialize};

use crate::{Client, ClientId, DisplayId, DisplaySettings, DomainError, Layout, Mode, Os, Peer, Profile, Rect, Display, Zone};

/// Spec 3: files and images up to 200 MB. Also the default.
pub const MAX_FILE_TRANSFER_MB: u32 = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub client: Client,
    /// `false` until the user picks a mode on first launch (spec 1).
    pub initialized: bool,
    /// The app opens with its window minimized. Per machine, so not in `GeneralSettings`, which
    /// every client shares.
    pub start_minimized: bool,
    /// Version of the master-pushed snapshot this client last applied. The master is
    /// authoritative; puppets only accept a higher version.
    pub sync_version: u64,
    pub behavior: ClientSettings,
    pub macos: MacosSettings,
    pub network: NetworkSettings,
    pub general: GeneralSettings,
    /// The live arrangement of every known display (spec 4).
    pub layout: Layout,
    pub display_settings: DisplaySettings,
    pub profiles: Vec<Profile>,
    /// The profile `layout` was loaded from; edits to the layout are saved into it too,
    /// like ShareMouse's layouts. `None` when no profile is active.
    pub active_profile: Option<String>,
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

    /// A locked profile keeps the puppet's screens, as missing, until it is unlocked (spec 14).
    pub fn remove_puppet(&mut self, id: &ClientId) {
        self.puppets.retain(|p| &p.client.id != id);
        if self.locked() {
            self.layout.displays.iter_mut().filter(|d| &d.client == id).for_each(|d| d.missing = true);
        } else {
            self.layout.displays.retain(|d| &d.client != id);
        }
        self.commit_layout();
    }

    /// Refresh the layout from this machine's monitors and the clients heard on the LAN:
    /// a master shows its managed puppets, a puppet shows the master. Clients not heard
    /// keep their last known displays.
    pub fn sync_displays(&mut self, local: Vec<Display>, heard: &[Peer]) {
        let me = self.client.id.clone();
        let locked = self.locked();
        self.layout.sync(&me, &local, locked);
        self.client.displays = local;
        let master = self.client.mode == Mode::Master;
        if master && !locked {
            // Screens of puppets removed while a profile was locked.
            let puppets = &self.puppets;
            self.layout.displays.retain(|d| d.client == me || puppets.iter().any(|p| p.client.id == d.client));
        }
        for peer in heard {
            let c = &peer.client;
            let managed = self.puppets.iter_mut().find(|p| p.client.id == c.id);
            let relevant = if master { managed.is_some() } else { c.mode == Mode::Master };
            if !relevant || c.id == me {
                continue;
            }
            if let Some(p) = managed {
                *p = peer.clone();
            }
            self.layout.sync(&c.id, &c.displays, locked);
        }
        self.commit_layout();
    }

    /// Drag-and-drop, master only: a puppet mirrors the master's arrangement (spec 15). Snaps
    /// within `reach` (spec 13, see `Layout::snap`); returns the place it landed.
    pub fn move_display(&mut self, id: &DisplayId, x: f64, y: f64, reach: f64) -> Result<Rect, DomainError> {
        self.ensure_master()?;
        self.ensure_unlocked()?;
        let want = Rect { x, y, ..self.layout.get(id).ok_or(DomainError::UnknownDisplay)?.bounds };
        let at = self.layout.snap(id, want, reach);
        self.display_mut(id)?.bounds = at;
        self.commit_layout();
        Ok(at)
    }

    /// Master only, puppet displays only: a disabled display is skipped when switching, the
    /// puppet itself is untouched (spec 4).
    pub fn set_display_enabled(&mut self, id: &DisplayId, enabled: bool) -> Result<(), DomainError> {
        self.ensure_master()?;
        self.ensure_unlocked()?;
        let me = self.client.id.clone();
        let d = self.display_mut(id)?;
        if d.client == me {
            return Err(DomainError::OwnDisplay);
        }
        d.enabled = enabled;
        self.commit_layout();
        Ok(())
    }

    /// Master only (spec 13): replaces the zones drawn on a display. Each must lie on the
    /// display and none may overlap.
    pub fn set_display_zones(&mut self, id: &DisplayId, zones: Vec<Zone>) -> Result<(), DomainError> {
        self.ensure_master()?;
        self.ensure_unlocked()?;
        // Slack for the UI's float maths at the display's borders.
        let on = |r: &Rect| r.w > 0.0 && r.h > 0.0 && r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1.0 + 1e-9 && r.y + r.h <= 1.0 + 1e-9;
        let valid = zones.iter().enumerate().all(|(i, z)| on(&z.rect) && zones[..i].iter().all(|o| !o.rect.overlaps(&z.rect)));
        if !valid {
            return Err(DomainError::InvalidZones);
        }
        self.display_mut(id)?.zones = zones;
        self.commit_layout();
        Ok(())
    }

    /// Save the current layout as `name` (replacing a profile of that name) and make it active.
    /// A locked profile is never replaced.
    pub fn save_profile(&mut self, name: &str) -> Result<(), DomainError> {
        self.ensure_master()?;
        let name = name.trim();
        if name.is_empty() {
            return Err(DomainError::ProfileName);
        }
        if self.profiles.iter().any(|p| p.name == name && p.locked) {
            return Err(DomainError::ProfileLocked);
        }
        self.profiles.retain(|p| p.name != name);
        self.profiles.push(Profile { name: name.into(), layout: self.layout.clone(), locked: false });
        self.active_profile = Some(name.into());
        Ok(())
    }

    /// Toggle to a saved profile: its arrangement becomes the live layout.
    pub fn activate_profile(&mut self, name: &str) -> Result<(), DomainError> {
        self.ensure_master()?;
        let p = self.profiles.iter().find(|p| p.name == name).ok_or(DomainError::UnknownProfile)?;
        self.layout = p.layout.clone();
        self.active_profile = Some(p.name.clone());
        Ok(())
    }

    /// Spec 14. Unlocking turns this machine's screens back on: own screens can't be turned
    /// off by hand, so any that are off were added by the lock.
    pub fn set_profile_locked(&mut self, name: &str, locked: bool) -> Result<(), DomainError> {
        self.ensure_master()?;
        let me = self.client.id.clone();
        let active = self.active_profile.as_deref() == Some(name);
        let p = self.profiles.iter_mut().find(|p| p.name == name).ok_or(DomainError::UnknownProfile)?;
        p.locked = locked;
        if !locked {
            p.layout.displays.iter_mut().filter(|d| d.client == me).for_each(|d| d.enabled = true);
            if active {
                self.layout.clone_from(&p.layout);
            }
        }
        Ok(())
    }

    /// Whether the active profile is locked: the live layout is then frozen (spec 14).
    pub fn locked(&self) -> bool {
        self.profiles.iter().any(|p| p.locked && Some(&p.name) == self.active_profile.as_ref())
    }

    fn ensure_unlocked(&self) -> Result<(), DomainError> {
        if self.locked() { Err(DomainError::ProfileLocked) } else { Ok(()) }
    }

    /// The live layout stays as it is; it just stops being saved into the deleted profile.
    pub fn delete_profile(&mut self, name: &str) -> Result<(), DomainError> {
        self.ensure_master()?;
        self.profiles.retain(|p| p.name != name);
        if self.active_profile.as_deref() == Some(name) {
            self.active_profile = None;
        }
        Ok(())
    }

    fn display_mut(&mut self, id: &DisplayId) -> Result<&mut Display, DomainError> {
        self.layout.displays.iter_mut().find(|d| &d.id == id).ok_or(DomainError::UnknownDisplay)
    }

    fn commit_layout(&mut self) {
        if let Some(p) = self.profiles.iter_mut().find(|p| Some(&p.name) == self.active_profile.as_ref()) {
            p.layout.clone_from(&self.layout);
        }
    }

    /// The part every connected client keeps the same (CLAUDE.md §6). Versioned by
    /// `sync_version`.
    pub fn shared(&self) -> SharedSettings {
        SharedSettings {
            general: self.general.clone(),
            layout: self.layout.clone(),
            display_settings: self.display_settings,
            profiles: self.profiles.clone(),
            active_profile: self.active_profile.clone(),
        }
    }

    /// Adopt a snapshot another client sent when it is newer. On a tie the master wins, so two
    /// edits made at once settle on the master's. Returns whether anything changed.
    pub fn apply_shared(&mut self, version: u64, s: SharedSettings, from_master: bool) -> bool {
        let tie = from_master && version == self.sync_version;
        if !(version > self.sync_version || tie) || s == self.shared() && version == self.sync_version {
            return false;
        }
        let SharedSettings { general, layout, display_settings, profiles, active_profile } = s;
        (self.general, self.layout, self.display_settings) = (general, layout, display_settings);
        (self.profiles, self.active_profile, self.sync_version) = (profiles, active_profile, version);
        true
    }

    pub fn managed_puppet(&self, id: &ClientId) -> Result<&Peer, DomainError> {
        self.ensure_master()?;
        self.puppets.iter().find(|p| &p.client.id == id).ok_or(DomainError::UnknownPuppet)
    }

    fn ensure_master(&self) -> Result<(), DomainError> {
        if self.client.mode == Mode::Master { Ok(()) } else { Err(DomainError::NotMaster) }
    }
}

/// See `Settings::shared`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedSettings {
    pub general: GeneralSettings,
    pub layout: Layout,
    pub display_settings: DisplaySettings,
    pub profiles: Vec<Profile>,
    pub active_profile: Option<String>,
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
    /// Shared secret, the same on every client. Set: sessions are encrypted and only clients
    /// that know it can connect (ShareMouse `DoEncrypt` + password, off by default there too).
    /// Empty: plaintext, and a puppet only obeys the master it hears on the LAN.
    pub password: String,
}

/// Spec 5. Launch at login and the lock-screen agent are not stored here: the OS is the
/// source of truth for both (`SystemStatus`), so they cannot drift from what is installed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GeneralSettings {
    pub prevent_switch: PreventSwitch,
    pub shortcuts: Shortcuts,
    pub panic: PanicKey,
    pub updates: UpdateSettings,
}

/// When the cursor stays on its screen at a border instead of crossing to the next client
/// (ShareMouse "switch prevention": `CanSwitchCorners`, `CanSwitchFullScreen`,
/// `CanSwitchMaximized`, `MouseSwitchHK`, `DoubleForceSwitch`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreventSwitch {
    pub in_corners: bool,
    pub in_full_screen: bool,
    pub in_maximized: bool,
    /// No switch while a mouse button is held, so a drag never lands on another computer
    /// (CLAUDE.md quality rule).
    pub while_mouse_pressed: bool,
    /// Switch only while this modifier is held; `None` = always.
    pub hold_modifier: Option<Modifier>,
    /// Hitting the border twice in a row crosses anyway.
    pub double_tap_override: bool,
}

/// What the switcher knows when the cursor pushes against a border.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SwitchContext {
    pub in_corner: bool,
    pub full_screen: bool,
    pub maximized: bool,
    pub button_held: bool,
    pub modifiers: Vec<Modifier>,
    /// The border was hit twice in a row.
    pub double_tap: bool,
}

impl PreventSwitch {
    /// Whether the cursor may cross. A held button and a missing hold-modifier always block;
    /// the double tap overrides the window/corner rules only.
    pub fn allows(&self, c: &SwitchContext) -> bool {
        if (self.while_mouse_pressed && c.button_held) || self.hold_modifier.is_some_and(|m| !c.modifiers.contains(&m)) {
            return false;
        }
        let blocked = (self.in_corners && c.in_corner)
            || (self.in_full_screen && c.full_screen)
            || (self.in_maximized && c.maximized);
        !blocked || (self.double_tap_override && c.double_tap)
    }
}

/// Accelerators as `Ctrl+Alt+Shift+Meta+<KeyboardEvent.code>` (modifiers in that order),
/// e.g. `Ctrl+Alt+ArrowRight`. Physical key codes, so a shortcut means the same key on every
/// layout. `None` = off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Shortcuts {
    /// Move the cursor to the next client's screen (ShareMouse "Toggle monitors hotkey").
    pub next_display: Option<String>,
    /// Keep the keyboard and mouse on this computer until pressed again.
    pub pause_sharing: Option<String>,
}

/// Pressing `key` (a `KeyboardEvent.code`) `count` times in a row brings the cursor back to
/// the master (ShareMouse `PanicKey`, `PanicCount`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanicKey {
    pub key: String,
    pub count: u8,
}

pub const MAX_PANIC_COUNT: u8 = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// Look for a new release on start and every few hours (spec 6).
    pub check: bool,
    /// Download and install it without asking (ShareMouse `AutoUpdate`).
    pub auto_install: bool,
}

const SHORTCUT_MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Meta"];

impl GeneralSettings {
    pub fn validate(&self) -> Result<(), DomainError> {
        let PanicKey { key, count } = &self.panic;
        if key.trim().is_empty() || key.contains('+') {
            return Err(DomainError::PanicKey);
        }
        if !(1..=MAX_PANIC_COUNT).contains(count) {
            return Err(DomainError::PanicCount(MAX_PANIC_COUNT));
        }
        let set: Vec<&str> = [&self.shortcuts.next_display, &self.shortcuts.pause_sharing]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        for (i, s) in set.iter().enumerate() {
            let (mods, key) = s.rsplit_once('+').ok_or_else(|| DomainError::Shortcut(s.to_string()))?;
            // Modifiers present, known, each once, in canonical order; then one plain key.
            let mut order = SHORTCUT_MODIFIERS.iter();
            let ordered = mods.split('+').all(|m| order.any(|o| *o == m));
            if !ordered || key.is_empty() || SHORTCUT_MODIFIERS.contains(&key) {
                return Err(DomainError::Shortcut(s.to_string()));
            }
            if set[..i].contains(s) {
                return Err(DomainError::ShortcutInUse(s.to_string()));
            }
        }
        Ok(())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            client: Client {
                id: ClientId(String::new()),
                name: String::new(),
                os: Os::current(),
                mode: Mode::default(),
                displays: Vec::new(),
            },
            initialized: false,
            start_minimized: false,
            sync_version: 0,
            behavior: ClientSettings::default(),
            macos: MacosSettings::default(),
            network: NetworkSettings::default(),
            general: GeneralSettings::default(),
            layout: Layout::default(),
            display_settings: DisplaySettings::default(),
            profiles: Vec::new(),
            active_profile: None,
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

impl NetworkSettings {
    /// Below 1024 needs root on macOS/Linux; one port for both would clash UDP and TCP checks.
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.discovery_port >= 1024 && self.session_port >= 1024 && self.discovery_port != self.session_port {
            Ok(())
        } else {
            Err(DomainError::NetworkPorts)
        }
    }
}

impl Default for NetworkSettings {
    fn default() -> Self {
        // Not ShareMouse's 1046/6555, so both apps can run side by side. Below 32768 to stay out
        // of the Linux ephemeral range, which WSL2 mirrored networking reserves on Windows (10013).
        Self { interface: None, discovery_port: 28720, session_port: 28721, password: String::new() }
    }
}

impl Default for PreventSwitch {
    fn default() -> Self {
        // ShareMouse allows switching everywhere by default; the drag rule is ours.
        Self {
            in_corners: false,
            in_full_screen: false,
            in_maximized: false,
            while_mouse_pressed: true,
            hold_modifier: None,
            double_tap_override: false,
        }
    }
}

impl Default for PanicKey {
    fn default() -> Self {
        Self { key: "Escape".into(), count: 2 }
    }
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self { check: true, auto_install: true }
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
    fn network_ports_validation() {
        let ok = |d, s| NetworkSettings { discovery_port: d, session_port: s, ..Default::default() }.validate().is_ok();
        assert!(NetworkSettings::default().validate().is_ok() && ok(1024, 65535));
        assert!(!ok(1023, 28721) && !ok(28720, 80) && !ok(28720, 28720));
    }

    #[test]
    fn general_settings_validation() {
        let with = |next: Option<&str>, pause: Option<&str>| GeneralSettings {
            shortcuts: Shortcuts { next_display: next.map(Into::into), pause_sharing: pause.map(Into::into) },
            ..Default::default()
        };
        assert!(GeneralSettings::default().validate().is_ok());
        assert!(with(Some("Ctrl+Alt+ArrowRight"), Some("Meta+KeyP")).validate().is_ok());
        for bad in ["KeyN", "Ctrl+", "Ctrl+Shift", "Alt+Ctrl+KeyN", "Ctrl+Ctrl+KeyN", "Hyper+KeyN"] {
            assert_eq!(with(Some(bad), None).validate(), Err(DomainError::Shortcut(bad.into())), "{bad}");
        }
        assert_eq!(
            with(Some("Ctrl+KeyN"), Some("Ctrl+KeyN")).validate(),
            Err(DomainError::ShortcutInUse("Ctrl+KeyN".into()))
        );

        let panic = |key: &str, count| GeneralSettings { panic: PanicKey { key: key.into(), count }, ..Default::default() };
        assert!(panic("F13", 1).validate().is_ok() && panic("Escape", MAX_PANIC_COUNT).validate().is_ok());
        assert_eq!(panic("Escape", 0).validate(), Err(DomainError::PanicCount(MAX_PANIC_COUNT)));
        assert_eq!(panic("Escape", MAX_PANIC_COUNT + 1).validate(), Err(DomainError::PanicCount(MAX_PANIC_COUNT)));
        assert_eq!(panic(" ", 2).validate(), Err(DomainError::PanicKey));
        assert_eq!(panic("Ctrl+Escape", 2).validate(), Err(DomainError::PanicKey));
    }

    #[test]
    fn prevent_switch_rules() {
        let p = PreventSwitch { in_corners: true, double_tap_override: true, ..Default::default() };
        assert!(p.allows(&SwitchContext::default()));
        assert!(!p.allows(&SwitchContext { button_held: true, double_tap: true, ..Default::default() }));
        assert!(!p.allows(&SwitchContext { in_corner: true, ..Default::default() }));
        assert!(p.allows(&SwitchContext { in_corner: true, double_tap: true, ..Default::default() }));
        let held = PreventSwitch { hold_modifier: Some(Modifier::Control), ..Default::default() };
        assert!(!held.allows(&SwitchContext::default()));
        assert!(held.allows(&SwitchContext { modifiers: vec![Modifier::Control], ..Default::default() }));
    }

    #[test]
    fn shared_settings_newer_wins_master_wins_ties() {
        let mut s = Settings::default();
        let mut edit = s.shared();
        edit.display_settings.wrap_around = true;
        assert!(!s.apply_shared(0, edit.clone(), false));
        assert!(s.apply_shared(0, edit.clone(), true));
        assert!(!s.apply_shared(0, edit.clone(), true), "same content, same version: nothing to do");
        edit.display_settings.equalize = true;
        assert!(s.apply_shared(3, edit, false));
        assert_eq!((s.sync_version, s.display_settings.equalize), (3, true));
        assert!(!s.apply_shared(2, Settings::default().shared(), true));
    }

    #[test]
    fn master_manages_puppets() {
        let peer = |id: &str, mode| Peer {
            client: Client { id: ClientId(id.into()), name: id.into(), os: Os::Linux, mode, displays: vec![] },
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

    fn display(id: &str, client: &str, x: f64) -> Display {
        Display {
            id: DisplayId(id.into()),
            client: ClientId(client.into()),
            name: id.into(),
            bounds: Rect { x, y: 0.0, w: 100.0, h: 100.0 },
            scale: 1.0,
            enabled: true,
            zones: vec![],
            missing: false,
        }
    }

    fn master_with_puppet() -> Settings {
        let client = |id: &str, mode| Client {
            id: ClientId(id.into()),
            name: id.into(),
            os: Os::Macos,
            mode,
            displays: vec![display(&format!("{id}1"), id, 0.0)],
        };
        let mut s = Settings { client: client("m", Mode::Master), ..Default::default() };
        let peer = |id| Peer { client: client(id, Mode::Puppet), address: [10, 0, 0, 2].into() };
        s.add_puppet(peer("p")).unwrap();
        let (peer, stranger) = (peer("p"), peer("x"));
        s.sync_displays(vec![display("m1", "m", 0.0)], &[peer, stranger]);
        s
    }

    #[test]
    fn master_sees_only_managed_puppets() {
        let s = master_with_puppet();
        let ids: Vec<_> = s.layout.displays.iter().map(|d| d.id.0.as_str()).collect();
        assert_eq!(ids, ["m1", "p1"]);
        assert_eq!(s.client.displays.len(), 1);
    }

    #[test]
    fn only_the_master_turns_puppet_displays_off() {
        let mut s = master_with_puppet();
        let (p1, m1) = (DisplayId("p1".into()), DisplayId("m1".into()));
        s.set_display_enabled(&p1, false).unwrap();
        assert!(!s.layout.get(&p1).unwrap().enabled);
        assert_eq!(s.set_display_enabled(&m1, false), Err(DomainError::OwnDisplay));
        assert_eq!(s.set_display_enabled(&DisplayId("?".into()), false), Err(DomainError::UnknownDisplay));
        s.client.mode = Mode::Puppet;
        assert_eq!(s.set_display_enabled(&p1, true), Err(DomainError::NotMaster));
    }

    #[test]
    fn zones_lie_on_the_display_without_overlapping() {
        use crate::ZoneKind::{BlockIn, Dead};
        let mut s = master_with_puppet();
        let m1 = DisplayId("m1".into());
        let z = |kind, x, w| Zone { kind, rect: Rect { x, y: 0.0, w, h: 0.5 } };
        s.set_display_zones(&m1, vec![z(Dead, 0.0, 0.5), z(BlockIn, 0.5, 0.5)]).unwrap();
        assert_eq!(s.layout.get(&m1).unwrap().zones.len(), 2);
        assert_eq!(s.set_display_zones(&m1, vec![z(Dead, 0.0, 0.6), z(BlockIn, 0.5, 0.5)]), Err(DomainError::InvalidZones));
        assert_eq!(s.set_display_zones(&m1, vec![z(Dead, 0.8, 0.5)]), Err(DomainError::InvalidZones));
        assert_eq!(s.set_display_zones(&m1, vec![z(Dead, f64::NAN, 0.5)]), Err(DomainError::InvalidZones));
        // A refresh (new resolution) keeps them.
        s.sync_displays(vec![Display { bounds: Rect { w: 200.0, ..s.client.displays[0].bounds }, ..display("m1", "m", 0.0) }], &[]);
        assert_eq!(s.layout.get(&m1).unwrap().zones.len(), 2);
        s.client.mode = Mode::Puppet;
        assert_eq!(s.set_display_zones(&m1, vec![]), Err(DomainError::NotMaster));
    }

    #[test]
    fn profiles_save_toggle_and_follow_edits() {
        let mut s = master_with_puppet();
        let p1 = DisplayId("p1".into());
        assert_eq!(s.save_profile("  "), Err(DomainError::ProfileName));
        s.save_profile("Desk").unwrap();
        s.save_profile("Sofa").unwrap();
        // Dropped near m1's left: pulled flush.
        assert_eq!(s.move_display(&p1, -150.0, 0.0, 60.0).unwrap().x, -100.0);

        s.activate_profile("Desk").unwrap();
        assert_eq!(s.layout.get(&p1).unwrap().bounds.x, 100.0);
        // Editing while "Desk" is active saves into Desk, not Sofa.
        s.set_display_enabled(&p1, false).unwrap();
        assert!(!s.profiles[0].layout.get(&p1).unwrap().enabled);
        assert!(s.profiles[1].layout.get(&p1).unwrap().enabled);

        s.delete_profile("Desk").unwrap();
        assert_eq!((s.profiles.len(), s.active_profile.as_deref()), (1, None));
        assert_eq!(s.activate_profile("Desk"), Err(DomainError::UnknownProfile));

        s.remove_puppet(&ClientId("p".into()));
        assert!(s.layout.get(&p1).is_none());
    }

    #[test]
    fn locked_profile_freezes_the_arrangement() {
        use DomainError::ProfileLocked;
        let mut s = master_with_puppet();
        let (m1, p1) = (DisplayId("m1".into()), DisplayId("p1".into()));
        s.save_profile("Desk").unwrap();
        s.set_profile_locked("Desk", true).unwrap();
        assert!(s.locked());
        assert_eq!(s.move_display(&p1, 500.0, 0.0, 0.0), Err(ProfileLocked));
        assert_eq!(s.set_display_enabled(&p1, false), Err(ProfileLocked));
        assert_eq!(s.set_display_zones(&m1, vec![]), Err(ProfileLocked));
        assert_eq!(s.save_profile("Desk"), Err(ProfileLocked));
        s.client.mode = Mode::Puppet;
        assert_eq!(s.move_display(&p1, 500.0, 0.0, 0.0), Err(DomainError::NotMaster), "puppets can't move either");
        s.client.mode = Mode::Master;

        // A new own screen arrives off and the old one stays as missing, in the profile too.
        s.sync_displays(vec![display("m2", "m", 0.0)], &[]);
        let d = |s: &Settings, id: &str| s.profiles[0].layout.get(&DisplayId(id.into())).cloned().unwrap();
        assert!(d(&s, "m1").missing && !d(&s, "m2").enabled);
        // A removed puppet stays as missing.
        s.remove_puppet(&ClientId("p".into()));
        assert!(d(&s, "p1").missing);

        // Unlock: own screens back on; the next refresh drops what is gone.
        s.set_profile_locked("Desk", false).unwrap();
        assert!(s.layout.get(&DisplayId("m2".into())).unwrap().enabled);
        s.sync_displays(vec![display("m2", "m", 0.0)], &[]);
        let ids: Vec<_> = s.layout.displays.iter().map(|d| d.id.0.as_str()).collect();
        assert_eq!(ids, ["m2"]);

        // Switching away and deleting a locked profile stay allowed.
        s.save_profile("Sofa").unwrap();
        s.set_profile_locked("Desk", true).unwrap();
        s.activate_profile("Desk").unwrap();
        s.activate_profile("Sofa").unwrap();
        assert!(!s.locked());
        s.delete_profile("Desk").unwrap();
    }
}
