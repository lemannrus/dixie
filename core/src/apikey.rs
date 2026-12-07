//! Gemini API key entered from a UI (Decky panel), kept in a user-only file.
//!
//! Lookup order: the saved file, then `GEMINI_API_KEY` from the environment / `.env`.
//! The key itself never goes back to UIs, only a short hint (`…abcd`).

use anyhow::{bail, Context, Result};
use crate::i18n::UiLang;
use std::path::{Path, PathBuf};

/// `$XDG_CONFIG_HOME/dixie/gemini_key`, else `~/.config/dixie/gemini_key`.
pub fn default_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("dixie").join("gemini_key")
}

pub fn load(path: &Path) -> Option<String> {
    let key = std::fs::read_to_string(path).ok()?;
    let key = key.trim();
    (!key.is_empty()).then(|| key.to_string())
}

pub fn save(path: &Path, key: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let tmp = path.with_extension("tmp");
    write_private(&tmp, key).with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))
}

pub fn clear(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("cannot delete {}", path.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(unix)]
fn write_private(path: &Path, key: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    f.write_all(key.as_bytes())
}

#[cfg(not(unix))]
fn write_private(path: &Path, key: &str) -> std::io::Result<()> {
    std::fs::write(path, key)
}

/// Strips whitespace a paste might bring along and rejects obvious garbage
/// before it costs a round-trip to Google.
pub fn normalize(raw: &str, lang: UiLang) -> Result<String> {
    let key: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if key.is_empty() {
        bail!(lang.t("the key is empty", "ключ порожній"));
    }
    // Old keys: `AIza…` (39 chars). Newer ones: `AQ.…` with dots.
    let charset_ok = key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if key.len() < 20 || key.len() > 200 || !charset_ok {
        bail!(lang.t(
            "this doesn't look like a Gemini key. Copy the whole key from aistudio.google.com/apikey",
            "це не схоже на ключ Gemini. Скопіюй його з aistudio.google.com/apikey повністю"
        ));
    }
    Ok(key)
}

/// `…abcd`: enough to tell keys apart, useless to anyone reading the panel.
pub fn hint(key: &str) -> String {
    let tail: String = key.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("…{tail}")
}

/// The key itself is the problem (not the network, not quota): retrying won't help.
pub fn is_rejected(err: &str) -> bool {
    let e = err.to_lowercase();
    e.contains("api key not valid") || e.contains("api_key_invalid") || e.contains("invalid api key")
        || e.contains("permission_denied") || e.contains("api key expired")
}

/// Turns Gemini's close reasons for a bad key into something a player understands.
pub fn explain_error(err: &str, lang: UiLang) -> Option<&'static str> {
    let e = err.to_lowercase();
    if e.contains("api key expired") {
        Some(lang.t("The key has expired. Create a new one at aistudio.google.com/apikey", "Термін дії ключа минув. Створи новий у aistudio.google.com/apikey"))
    } else if e.contains("api key not valid") || e.contains("api_key_invalid") || e.contains("invalid api key") {
        Some(lang.t("Google didn't accept the key. Check that you copied all of it", "Google не прийняв ключ. Перевір, чи скопійовано повністю"))
    } else if e.contains("permission_denied") {
        Some(lang.t("The key has no access to the Gemini API. Create one at aistudio.google.com/apikey", "Ключ не має доступу до Gemini API. Створи ключ у aistudio.google.com/apikey"))
    } else if e.contains("quota") || e.contains("resource_exhausted") {
        Some(lang.t("The key is out of quota. Wait, or enable billing in Google AI Studio", "Ліміт ключа вичерпано. Зачекай або увімкни оплату в Google AI Studio"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_trims_and_validates() {
        assert_eq!(normalize("  AIzaSyA-bcdefghijklmnopqrstuvwxyz012\n", UiLang::En).unwrap(), "AIzaSyA-bcdefghijklmnopqrstuvwxyz012");
        assert!(normalize("AQ.Ab8RN6Kxyz-abcdefghijklmnopqrstuvwxyz_0123", UiLang::En).is_ok());
        assert!(normalize("", UiLang::En).is_err());
        assert!(normalize("short", UiLang::En).is_err());
        assert!(normalize("AIzaSy€bcdefghijklmnopqrstuvwxyz012", UiLang::En).is_err());
    }

    #[test]
    fn hint_shows_tail_only() {
        assert_eq!(hint("AIzaSyABCDEFGH1234"), "…1234");
    }

    #[test]
    fn save_load_clear_roundtrip() {
        let dir = std::env::temp_dir().join(format!("dixie-key-test-{}", std::process::id()));
        let path = dir.join("gemini_key");
        save(&path, "AIzaTESTKEY").unwrap();
        assert_eq!(load(&path).as_deref(), Some("AIzaTESTKEY"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        clear(&path).unwrap();
        assert_eq!(load(&path), None);
        clear(&path).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
