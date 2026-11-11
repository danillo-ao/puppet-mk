use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use puppet_application::{AppError, AppResult, ports::SettingsRepository};
use puppet_domain::{ClientId, Settings};

/// Settings stored as TOML in the OS config dir. Shared by the daemon and the desktop UI.
pub struct TomlSettingsRepository {
    path: PathBuf,
}

impl TomlSettingsRepository {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// `<config_dir>/settings.toml`.
    pub fn at_default_location() -> AppResult<Self> {
        Ok(Self::new(config_dir()?.join("settings.toml")))
    }
}

/// `~/Library/Application Support/puppet-mk`, `%APPDATA%\puppet-mk`, `~/.config/puppet-mk`.
pub fn config_dir() -> AppResult<PathBuf> {
    let dir = dirs::config_dir().ok_or_else(|| AppError::Storage("no config dir".into()))?;
    Ok(dir.join("puppet-mk"))
}

impl SettingsRepository for TomlSettingsRepository {
    fn load(&self) -> AppResult<Settings> {
        let mut settings: Settings = match fs::read_to_string(&self.path) {
            Ok(text) => toml::from_str(&text).map_err(|e| AppError::Storage(e.to_string()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(AppError::Storage(e.to_string())),
        };
        if settings.client.id.0.is_empty() {
            settings.client.id = new_client_id();
            settings.client.name = gethostname::gethostname().to_string_lossy().into_owned();
            self.save(&settings)?;
        }
        Ok(settings)
    }

    fn save(&self, settings: &Settings) -> AppResult<()> {
        let text = toml::to_string_pretty(settings).map_err(|e| AppError::Storage(e.to_string()))?;
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| AppError::Storage(e.to_string()))?;
        }
        // Write-then-rename so a crash mid-write never leaves a truncated settings file.
        let tmp = self.path.with_extension("toml.tmp");
        fs::write(&tmp, text).map_err(|e| AppError::Storage(e.to_string()))?;
        fs::rename(&tmp, &self.path).map_err(|e| AppError::Storage(e.to_string()))
    }
}

fn new_client_id() -> ClientId {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    ClientId(format!("{:x}-{:x}", nanos, std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_id_once_and_round_trips() {
        let dir = std::env::temp_dir().join(format!("pmk-test-{}", std::process::id()));
        let repo = TomlSettingsRepository::new(dir.join("settings.toml"));
        let first = repo.load().unwrap();
        assert!(!first.client.id.0.is_empty());
        assert_eq!(repo.load().unwrap(), first);
        fs::remove_dir_all(dir).unwrap();
    }
}
