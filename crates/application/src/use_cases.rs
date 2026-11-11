use puppet_domain::{Client, Mode, Settings, client::ensure_can_become_master};

use crate::{AppResult, ports::SettingsRepository};

/// Change this client's mode (first launch, spec 1, or later from settings).
/// `known_peers` is what discovery currently sees, used to enforce the single-master rule.
pub fn set_mode(
    repo: &dyn SettingsRepository,
    mode: Mode,
    known_peers: &[Client],
) -> AppResult<Settings> {
    let mut settings = repo.load()?;
    if mode == Mode::Master {
        ensure_can_become_master(&settings.client.id, known_peers)?;
    }
    settings.client.mode = mode;
    settings.initialized = true;
    repo.save(&settings)?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use puppet_domain::{ClientId, Os};

    use super::*;

    struct MemRepo(Mutex<Settings>);
    impl SettingsRepository for MemRepo {
        fn load(&self) -> AppResult<Settings> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn save(&self, s: &Settings) -> AppResult<()> {
            *self.0.lock().unwrap() = s.clone();
            Ok(())
        }
    }

    #[test]
    fn refuses_second_master_and_persists_valid_mode() {
        let mut s = Settings::default();
        s.client.id = ClientId("me".into());
        let repo = MemRepo(Mutex::new(s));
        let other_master =
            Client { id: ClientId("x".into()), name: "x".into(), os: Os::Windows, mode: Mode::Master };

        assert!(set_mode(&repo, Mode::Master, &[other_master]).is_err());
        assert!(!repo.load().unwrap().initialized);

        let saved = set_mode(&repo, Mode::Master, &[]).unwrap();
        assert_eq!(saved.client.mode, Mode::Master);
        assert!(repo.load().unwrap().initialized);
    }
}
