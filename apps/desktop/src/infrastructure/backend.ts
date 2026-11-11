import { invoke } from "@tauri-apps/api/core";
import type { ClientSettings, MacosSettings, Mode, NetworkInterface, Peer, Settings } from "@/domain/settings";

// Thin adapter over the Tauri commands in src-tauri/src/lib.rs.
export const backend = {
  getSettings: () => invoke<Settings>("get_settings"),
  // Takes ~2.5 s: the backend listens for LAN beacons.
  discoverPeers: () => invoke<Peer[]>("discover_peers"),
  setMode: (mode: Mode) => invoke<Settings>("set_mode", { mode }),
  listNetworkInterfaces: () => invoke<NetworkInterface[]>("list_network_interfaces"),
  // null = every interface.
  setNetworkInterface: (iface: string | null) => invoke<Settings>("set_network_interface", { interface: iface }),
  setClientSettings: (behavior: ClientSettings, macos: MacosSettings) =>
    invoke<Settings>("set_client_settings", { behavior, macos }),
  addPuppet: (peer: Peer) => invoke<Settings>("add_puppet", { peer }),
  // ~2 s when nobody answers. null = no Puppet MK at that address.
  addPuppetByAddress: (address: string) => invoke<Settings | null>("add_puppet_by_address", { address }),
  removePuppet: (id: string) => invoke<Settings>("remove_puppet", { id }),
  restartPuppet: (id: string) => invoke<void>("restart_puppet", { id }),
};
