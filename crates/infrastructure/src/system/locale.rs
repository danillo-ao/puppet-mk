//! Texts Rust shows itself (tray menu, notifications) come from the UI's own locale files, so
//! every surface says the same thing. The window reports its language (spec 7); it is saved
//! next to the settings so puppet-mkd, which has no window, speaks it too.

use std::fs;

use serde_json::Value;

use crate::persistence::config_dir;

/// The first is the fallback.
const LOCALES: [(&str, &str); 2] = [
    ("en", include_str!("../../../../apps/desktop/src/i18n/locales/en.json")),
    ("pt-BR", include_str!("../../../../apps/desktop/src/i18n/locales/pt-BR.json")),
];
pub const LANGUAGES: [&str; 2] = [LOCALES[0].0, LOCALES[1].0];
const FILE: &str = "ui.language";

/// The `section` object of `language`'s file, English when the language is unknown.
pub fn strings(language: &str, section: &str) -> Value {
    let json = LOCALES.iter().find(|(l, _)| *l == language).unwrap_or(&LOCALES[0]).1;
    serde_json::from_str::<Value>(json).map(|v| v[section].clone()).unwrap_or_default()
}

/// The text under `key`, the key itself when missing.
pub fn text(strings: &Value, key: &str) -> String {
    strings[key].as_str().unwrap_or(key).to_owned()
}

/// UI side. Best effort: a missed write leaves notifications in the previous language.
pub fn save(language: &str) {
    if let Ok(dir) = config_dir() {
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join(FILE), language);
    }
}

/// Daemon side: the window's last language, English before it ever opened.
pub fn saved() -> String {
    config_dir().ok().and_then(|d| fs::read_to_string(d.join(FILE)).ok()).map_or_else(|| "en".into(), |s| s.trim().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_notification_text() {
        for language in LANGUAGES {
            let s = strings(language, "notification");
            for key in ["panic_title", "panic_body"] {
                assert!(s[key].as_str().is_some_and(|t| !t.is_empty()), "{language}: notification.{key}");
            }
        }
    }
}
