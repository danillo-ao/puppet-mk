import { invoke } from "@tauri-apps/api/core";
import type {
  ClientSettings,
  DisplaySettings,
  GeneralSettings,
  MacosSettings,
  Mode,
  NetworkInterface,
  Peer,
  PermissionKind,
  Rect,
  ServiceState,
  Settings,
  SystemStatus,
  Zone,
} from "@/domain/settings";

// Thin adapter over the Tauri commands in src-tauri/src/lib.rs.
export const backend = {
  getSettings: () => invoke<Settings>("get_settings"),
  // Takes ~2.5 s: the backend listens for LAN beacons.
  discoverPeers: () => invoke<Peer[]>("discover_peers"),
  setMode: (mode: Mode) => invoke<Settings>("set_mode", { mode }),
  listNetworkInterfaces: () => invoke<NetworkInterface[]>("list_network_interfaces"),
  // null = every interface.
  setNetworkInterface: (iface: string | null) => invoke<Settings>("set_network_interface", { interface: iface }),
  // Empty = no password. The service restarts to apply it.
  setNetworkPassword: (password: string) => invoke<Settings>("set_network_password", { password }),
  // Must match on every client. The service restarts to apply them.
  setNetworkPorts: (discoveryPort: number, sessionPort: number) =>
    invoke<Settings>("set_network_ports", { discoveryPort, sessionPort }),
  setClientSettings: (behavior: ClientSettings, macos: MacosSettings) =>
    invoke<Settings>("set_client_settings", { behavior, macos }),
  addPuppet: (peer: Peer) => invoke<Settings>("add_puppet", { peer }),
  // ~2 s when nobody answers. null = no Puppet MK at that address.
  addPuppetByAddress: (address: string) => invoke<Settings | null>("add_puppet_by_address", { address }),
  removePuppet: (id: string) => invoke<Settings>("remove_puppet", { id }),
  restartPuppet: (id: string) => invoke<void>("restart_puppet", { id }),
  // The tray menu reads the same locale files; this tells it which one.
  setTrayLanguage: (language: string) => invoke<void>("set_tray_language", { language }),
  // ~2.5 s: reads this machine's monitors, then listens for the others' beacons.
  refreshDisplays: () => invoke<Settings>("refresh_displays"),
  /** `reach`: snap distance in layout pixels; 0 places it as asked unless it overlaps. */
  moveDisplay: (id: string, x: number, y: number, reach: number) => invoke<Settings>("move_display", { id, x, y, reach }),
  /** Where `moveDisplay` would put it, without saving. */
  snapDisplay: (id: string, x: number, y: number, reach: number) => invoke<Rect>("snap_display", { id, x, y, reach }),
  setDisplayZones: (id: string, zones: Zone[]) => invoke<Settings>("set_display_zones", { id, zones }),
  setDisplayEnabled: (id: string, enabled: boolean) => invoke<Settings>("set_display_enabled", { id, enabled }),
  setDisplaySettings: (options: DisplaySettings) => invoke<Settings>("set_display_settings", { options }),
  saveProfile: (name: string) => invoke<Settings>("save_profile", { name }),
  activateProfile: (name: string) => invoke<Settings>("activate_profile", { name }),
  deleteProfile: (name: string) => invoke<Settings>("delete_profile", { name }),
  setProfileLocked: (name: string, locked: boolean) => invoke<Settings>("set_profile_locked", { name, locked }),
  setGeneralSettings: (general: GeneralSettings) => invoke<Settings>("set_general_settings", { general }),
  getSystemStatus: () => invoke<SystemStatus>("get_system_status"),
  setLaunchAtLogin: (on: boolean) => invoke<SystemStatus>("set_launch_at_login", { on }),
  setStartMinimized: (on: boolean) => invoke<Settings>("set_start_minimized", { on }),
  // macOS: waits for the administrator password dialog.
  setRunOnLockScreen: (on: boolean) => invoke<SystemStatus>("set_run_on_lock_screen", { on }),
  // Windows: waits for the UAC prompt.
  setElevated: (on: boolean) => invoke<SystemStatus>("set_elevated", { on }),
  requestPermission: (kind: PermissionKind) => invoke<SystemStatus>("request_permission", { kind }),
  getServiceState: () => invoke<ServiceState>("get_service_state"),
  // Starts a stopped service; a running one restarts itself within ~2 s.
  restartService: () => invoke<void>("restart_service"),
};
