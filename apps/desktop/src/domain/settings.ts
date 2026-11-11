// Mirrors crates/domain (serde JSON shape). Only the fields the UI reads today.
export type Mode = "master" | "puppet";
export type Os = "macos" | "windows" | "linux";

export interface Client {
  id: string;
  name: string;
  os: Os;
  mode: Mode;
}

export interface Settings {
  client: Client;
  initialized: boolean;
}
