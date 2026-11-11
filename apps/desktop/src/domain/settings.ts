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
}

export interface DisplaySettings {
  wrap_around: boolean;
  equalize: boolean;
}

export interface Profile {
  name: string;
  layout: { displays: Display[] };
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

// Mirrors MAX_FILE_TRANSFER_MB in crates/domain.
export const MAX_FILE_TRANSFER_MB = 200;

export interface Settings {
  client: Client;
  initialized: boolean;
  network: { interface: string | null };
  behavior: ClientSettings;
  macos: MacosSettings;
  /** Master only: the puppets it manages (spec 3 §3). */
  puppets: Peer[];
  layout: { displays: Display[] };
  display_settings: DisplaySettings;
  profiles: Profile[];
  active_profile: string | null;
}
