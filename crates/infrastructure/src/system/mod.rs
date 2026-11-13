//! OS integrations behind the settings page (spec 5): start puppet-mkd at login, keep it on
//! the lock screen, the macOS privacy permissions and Windows elevation (spec 11).

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;
pub mod locale;
pub mod service;

use std::path::PathBuf;

use auto_launch::{AutoLaunch, AutoLaunchBuilder, WindowsEnableMode};
use puppet_application::{AppError, AppResult};
use puppet_domain::{LockScreen, PermissionKind, SystemStatus};

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::System(e.to_string())
}

/// puppet-mkd ships next to the app's own binary (Tauri sidecar, `Contents/MacOS` on macOS).
fn daemon_path() -> AppResult<PathBuf> {
    let exe = std::env::current_exe().map_err(err)?;
    let path = exe.with_file_name(if cfg!(windows) { "puppet-mkd.exe" } else { "puppet-mkd" });
    if path.exists() { Ok(path) } else { Err(err(format!("{} not found", path.display()))) }
}

/// macOS: `~/Library/LaunchAgents/com.puppetmk.daemon.plist`; Windows: HKCU `Run`;
/// Linux: `~/.config/autostart/puppet-mkd.desktop`. All per user, no admin prompt.
fn login_item() -> AppResult<AutoLaunch> {
    let path = daemon_path()?;
    AutoLaunchBuilder::new()
        .set_app_name(if cfg!(target_os = "macos") { "com.puppetmk.daemon" } else { "puppet-mkd" })
        .set_app_path(&path.to_string_lossy())
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        .build()
        .map_err(err)
}

/// Starts puppet-mkd. When one already runs, the new one finds the session port taken and
/// exits, so this is safe to call on every app start.
pub fn start_daemon() -> AppResult<()> {
    let mut cmd = std::process::Command::new(daemon_path()?);
    cmd.stdin(std::process::Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000); // CREATE_NO_WINDOW
    let mut child = cmd.spawn().map_err(err)?;
    // Reap it if it exits (already running), so no zombie lingers.
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn status() -> SystemStatus {
    SystemStatus {
        // No daemon next to the app (a bare `cargo run`) reads as "not registered".
        launch_at_login: login_item().and_then(|l| l.is_enabled().map_err(err)).unwrap_or(false),
        lock_screen: lock_screen(),
        #[cfg(windows)]
        elevated: Some(windows::task_installed()),
        #[cfg(not(windows))]
        elevated: None,
        #[cfg(target_os = "macos")]
        permissions: macos::permissions(),
        #[cfg(not(target_os = "macos"))]
        permissions: Vec::new(),
    }
}

/// The bundle identifier the notifications show as (tauri.conf.json `identifier`).
#[cfg(any(target_os = "macos", windows))]
const APP_ID: &str = "com.puppetmk.app";

/// A desktop notification under the app's name and icon. Best effort and off the calling
/// thread: the input capture must never wait on the notification service.
pub fn notify(title: String, body: String) {
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        // Fails when the app is not installed (a bare `cargo run`); the default sender stays.
        let _ = notify_rust::set_application(APP_ID);
        let mut n = notify_rust::Notification::new();
        n.summary(&title).body(&body).appname("Puppet MK");
        #[cfg(windows)]
        n.app_id(APP_ID);
        if let Err(e) = n.show() {
            eprintln!("notify: {e}");
        }
    });
}

pub fn set_launch_at_login(on: bool) -> AppResult<()> {
    let item = login_item()?;
    if on { item.enable() } else { item.disable() }.map_err(err)
}

fn lock_screen() -> LockScreen {
    #[cfg(target_os = "macos")]
    return if macos::lock_screen_agent_installed() { LockScreen::On } else { LockScreen::Off };
    #[cfg(target_os = "linux")]
    return LockScreen::Always;
    #[cfg(windows)]
    return LockScreen::Unsupported;
}

/// macOS asks for an administrator password (the agent lives in `/Library/LaunchAgents`).
pub fn set_run_on_lock_screen(on: bool) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    return macos::set_lock_screen_agent(on, &daemon_path()?);
    #[cfg(not(target_os = "macos"))]
    match lock_screen() {
        LockScreen::Always => Ok(()),
        _ => Err(err(format!("running on the lock screen is not available on this OS yet (asked: {on})"))),
    }
}

/// Windows: register (one UAC prompt) or remove the elevated task, then restart puppet-mkd
/// so it runs with the new rights.
pub fn set_elevated(on: bool) -> AppResult<()> {
    #[cfg(windows)]
    {
        windows::set_task(on, &daemon_path()?)?;
        // A restart keeps its current rights (the child inherits them): stop, start anew. The
        // new copy waits for the old one's port (see puppet-mkd `bind`).
        let _ = service::request_stop();
        start_daemon()
    }
    #[cfg(not(windows))]
    Err(err(format!("elevation is a Windows option (asked: {on})")))
}

/// puppet-mkd side, first thing: hand this start to the elevated task when it is installed.
/// Whether it did (this copy then exits).
pub fn relaunch_elevated() -> bool {
    #[cfg(windows)]
    return !std::env::args().any(|a| a == windows::ELEVATED_ARG) && windows::run_task();
    #[cfg(not(windows))]
    false
}

/// Shows the macOS prompt and, if still not granted, opens System Settings at that list.
pub fn request_permission(kind: PermissionKind) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    return macos::request(kind);
    #[cfg(not(target_os = "macos"))]
    Err(err(format!("{kind:?} is a macOS permission")))
}
