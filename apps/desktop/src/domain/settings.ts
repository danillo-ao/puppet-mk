// Mirrors crates/domain (serde JSON shape). Only the fields the UI reads today.
export type Mode = "master" | "puppet";
export type Os = "macos" | "windows" | "linux";

export interface Client {
  id: string;
  name: string;
  os: Os;
  mode: Mode;
  /** Its monitors as its own OS arranges them. */
  displays: Display[];
}

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Spec 4. Ids are unique across the LAN (client id + monitor name). */
export interface Display {
  id: string;
  client: string;
  name: string;
  /** Logical pixels on the shared canvas. */
  bounds: Rect;
  /** Native pixels per logical pixel. */
  scale: number;
  /** Off = skipped when switching; the machine itself is untouched. */
  enabled: boolean;
  /** Spec 13, drawn by the master; never overlapping. */
  zones: Zone[];
  /** Spec 14: unplugged while its profile was locked; kept in place, never crossed into. */
  missing: boolean;
}

/** dead: the cursor can't go in; block-in / block-out: it can't arrive / leave through it. */
export type ZoneKind = "dead" | "block-in" | "block-out";

/** `rect` is in fractions (0..1) of the display's size. */
export interface Zone {
  kind: ZoneKind;
  rect: Rect;
}

export interface DisplaySettings {
  wrap_around: boolean;
  equalize: boolean;
}

export interface Profile {
  name: string;
  layout: { displays: Display[] };
  /** Spec 14: while active, the arrangement can't change. */
  locked: boolean;
}

/** A client as heard on the LAN, with the address its packet came from. */
export interface Peer {
  client: Client;
  address: string;
}

/** One IPv4 address of a local interface; an interface with two addresses appears twice. */
export interface NetworkInterface {
  name: string;
  label: string;
  ip: string;
  netmask: string;
}

/** Spec 3: how this machine behaves when controlled. */
export interface ClientSettings {
  sync_caps_lock: boolean;
  sync_clipboard: boolean;
  file_transfer: boolean;
  file_transfer_limit_mb: number;
  discoverable: boolean;
}

export type Modifier = "command" | "control" | "option" | "shift";
/** Physical modifier → what it acts as. Identity by default (Windows/Super = Command). */
export type ModifierMap = Record<Modifier, Modifier>;

export interface MacosSettings {
  iohid_simulation: boolean;
  modifier_map: ModifierMap;
}

/** Spec 5: when the cursor stays put at a border instead of crossing to the next client. */
export interface PreventSwitch {
  in_corners: boolean;
  in_full_screen: boolean;
  in_maximized: boolean;
  while_mouse_pressed: boolean;
  /** Switch only while this modifier is held; null = always. */
  hold_modifier: Modifier | null;
  double_tap_override: boolean;
}

/** "Ctrl+Alt+Shift+Meta+<KeyboardEvent.code>", modifiers in that order. null = off. */
export interface Shortcuts {
  next_display: string | null;
  pause_sharing: string | null;
}

export interface GeneralSettings {
  prevent_switch: PreventSwitch;
  shortcuts: Shortcuts;
  /** Press `key` (a KeyboardEvent.code) `count` times to bring the cursor home. */
  panic: { key: string; count: number };
  updates: { check: boolean; auto_install: boolean };
}

// Mirrors MAX_PANIC_COUNT in crates/domain.
export const MAX_PANIC_COUNT = 5;

/** What the tray icon shows: no service, running alone, or in a session. */
export type ServiceState = "stopped" | "running" | "connected";

export type PermissionKind = "accessibility" | "input_monitoring";

/** Read from the OS each time, never stored. */
export interface SystemStatus {
  launch_at_login: boolean;
  /** on/off: an agent to install (macOS). always: nothing to do (Linux). unsupported: Windows for now. */
  lock_screen: "on" | "off" | "always" | "unsupported";
  /** Windows only (null elsewhere): the service runs with administrator rights (spec 11). */
  elevated: boolean | null;
  /** macOS only. */
  permissions: { kind: PermissionKind; granted: boolean }[];
}

// Mirrors MAX_FILE_TRANSFER_MB in crates/domain.
export const MAX_FILE_TRANSFER_MB = 200;

export interface Settings {
  client: Client;
  initialized: boolean;
  /** This machine only, never synced. */
  start_minimized: boolean;
  /** password: same on every client; empty = plaintext sessions. */
  network: { interface: string | null; password: string; discovery_port: number; session_port: number };
  behavior: ClientSettings;
  macos: MacosSettings;
  general: GeneralSettings;
  /** Master only: the puppets it manages (spec 3 §3). */
  puppets: Peer[];
  layout: { displays: Display[] };
  display_settings: DisplaySettings;
  profiles: Profile[];
  active_profile: string | null;
}
