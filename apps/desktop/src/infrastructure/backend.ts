import { invoke } from "@tauri-apps/api/core";
import type { Mode, Settings } from "@/domain/settings";

// Thin adapter over the Tauri commands in src-tauri/src/lib.rs.
export const backend = {
  getSettings: () => invoke<Settings>("get_settings"),
  setMode: (mode: Mode) => invoke<Settings>("set_mode", { mode }),
};
