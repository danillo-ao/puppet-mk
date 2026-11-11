//! The service state behind the tray icon (spec 7). puppet-mkd writes it to a file next to
//! the settings and the UI reads it, the same way the two already share `settings.toml`.
//! A free session port means no daemon, so a file left by a crashed one is never trusted.

use std::{
    fs,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
};

use puppet_domain::ServiceState;

use crate::persistence::config_dir;

fn file(name: &str) -> Option<PathBuf> {
    config_dir().ok().map(|d| d.join(name))
}

/// Daemon side. Best effort: a missed write only leaves the icon a step behind.
pub fn report(state: ServiceState) {
    if let Some(path) = file("service.state") {
        let _ = fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = fs::write(path, if state == ServiceState::Connected { "connected" } else { "running" });
    }
}

/// UI side.
pub fn state(session_port: u16) -> ServiceState {
    file("service.state").map_or(ServiceState::Stopped, |path| read(&path, session_port))
}

fn read(path: &Path, session_port: u16) -> ServiceState {
    // puppet-mkd holds the session port for as long as it lives (its single-instance lock).
    if TcpListener::bind((Ipv4Addr::UNSPECIFIED, session_port)).is_ok() {
        return ServiceState::Stopped;
    }
    match fs::read_to_string(path) {
        Ok(s) if s.trim() == "connected" => ServiceState::Connected,
        _ => ServiceState::Running,
    }
}

/// UI side: ask the running daemon to restart; its settings watch picks this up within 2 s.
pub fn request_restart() -> std::io::Result<()> {
    request("service.restart")
}

/// Daemon side: whether a restart was asked for (and clear the request).
pub fn take_restart_request() -> bool {
    take("service.restart")
}

/// UI side (tray "Quit"): ask the running daemon to exit, same channel as a restart.
pub fn request_stop() -> std::io::Result<()> {
    request("service.stop")
}

/// Daemon side: whether a stop was asked for (and clear the request).
pub fn take_stop_request() -> bool {
    take("service.stop")
}

fn request(name: &str) -> std::io::Result<()> {
    let path = file(name).ok_or_else(|| std::io::Error::other("no config dir"))?;
    fs::write(path, "")
}

fn take(name: &str) -> bool {
    file(name).is_some_and(|p| fs::remove_file(p).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_port_reads_as_stopped_whatever_the_file_says() {
        let path = std::env::temp_dir().join(format!("pmk-state-{}", std::process::id()));
        fs::write(&path, "connected").unwrap();
        let daemon = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let port = daemon.local_addr().unwrap().port();
        assert_eq!(read(&path, port), ServiceState::Connected);
        fs::write(&path, "running").unwrap();
        assert_eq!(read(&path, port), ServiceState::Running);
        drop(daemon);
        assert_eq!(read(&path, port), ServiceState::Stopped);
        let _ = fs::remove_file(path);
    }
}
