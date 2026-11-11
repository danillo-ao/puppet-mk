//! Composition root for the desktop UI. Commands are thin: they call application use cases.

use puppet_application::{ports::SettingsRepository, use_cases};
use puppet_domain::{Mode, Settings};
use puppet_infrastructure::persistence::TomlSettingsRepository;

type CmdResult<T> = Result<T, String>;

fn repo() -> CmdResult<TomlSettingsRepository> {
    TomlSettingsRepository::at_default_location().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings() -> CmdResult<Settings> {
    repo()?.load().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_mode(mode: Mode) -> CmdResult<Settings> {
    // shortcut: no peer list yet, so the single-master check only sees this client;
    // pass discovered peers once the UI talks to puppet-mkd over IPC.
    use_cases::set_mode(&repo()?, mode, &[]).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![get_settings, set_mode])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
