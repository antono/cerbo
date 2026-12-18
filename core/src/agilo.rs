//! Settings of Agilo, the agent built into Cerbo (spec `agilo-agent`).
//!
//! They live in `agilo.toml` in Cerbo's config directory, mode 0600, because
//! the file holds the API key:
//!
//! ```toml
//! base_url = "https://api.openai.com/v1"
//! model = "gpt-4.1-mini"
//! api_key = "sk-..."      # optional: a local server may need none
//! ```
//!
//! The file is also Agilo's "login file": the daemon reports Agilo as signed in
//! when it exists, and gives a session a read-only view of it.

use crate::fsio;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The base URL offered when nothing is set.
pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";

/// The file name inside the config directory.
pub const FILE_NAME: &str = "agilo.toml";

/// What Agilo needs to reach a model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgiloSettings {
    pub base_url: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

/// What the desktop app may show: everything but the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgiloSettingsView {
    pub base_url: String,
    pub model: String,
    pub has_key: bool,
    /// Whether `agilo.toml` exists (Agilo is set up).
    pub configured: bool,
}

/// `agilo.toml` in `config_dir`.
pub fn path(config_dir: &Path) -> PathBuf {
    config_dir.join(FILE_NAME)
}

/// Read the settings file; `Ok(None)` when there is none.
pub fn load_file(file: &Path) -> Result<Option<AgiloSettings>, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => toml::from_str(&text).map(Some).map_err(|e| format!("{}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

/// The settings of `config_dir`; `Ok(None)` when Agilo is not set up.
pub fn load(config_dir: &Path) -> Result<Option<AgiloSettings>, String> {
    load_file(&path(config_dir))
}

/// The settings without the key, with the defaults when none are stored.
pub fn view(config_dir: &Path) -> Result<AgiloSettingsView, String> {
    Ok(match load(config_dir)? {
        Some(s) => AgiloSettingsView {
            base_url: s.base_url,
            model: s.model,
            has_key: s.api_key.as_deref().is_some_and(|k| !k.is_empty()),
            configured: true,
        },
        None => AgiloSettingsView { base_url: DEFAULT_BASE_URL.to_string(), model: String::new(), has_key: false, configured: false },
    })
}

/// Check and tidy settings typed by a person.
pub fn normalize(base_url: &str, model: &str) -> Result<(String, String), String> {
    let base_url = base_url.trim().trim_end_matches('/').to_string();
    let model = model.trim().to_string();
    if !(base_url.starts_with("https://") || base_url.starts_with("http://")) {
        return Err("the base URL must start with https:// or http://".to_string());
    }
    if model.is_empty() {
        return Err("the model must not be empty".to_string());
    }
    Ok((base_url, model))
}

/// Write the settings. `api_key: None` (or empty) keeps the stored key;
/// `clear_key` removes it.
pub fn save(config_dir: &Path, base_url: &str, model: &str, api_key: Option<&str>, clear_key: bool) -> Result<(), String> {
    let (base_url, model) = normalize(base_url, model)?;
    let old_key = load(config_dir).ok().flatten().and_then(|s| s.api_key);
    let new_key = api_key.map(str::trim).filter(|k| !k.is_empty()).map(str::to_string);
    let api_key = if clear_key { None } else { new_key.or(old_key) };
    let settings = AgiloSettings { base_url, model, api_key };
    let text = toml::to_string(&settings).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(config_dir).map_err(|e| format!("{}: {e}", config_dir.display()))?;
    let file = path(config_dir);
    // The atomic write keeps the mode of the file it replaces (a new one is
    // created 0600 by `tempfile`): make sure an old file is private first.
    #[cfg(unix)]
    if file.exists() {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    fsio::write_atomic_str(&file, &text).map_err(|e| format!("{}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_stored_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let view = view(dir.path()).unwrap();
        assert!(!view.configured);
        assert_eq!(view.base_url, DEFAULT_BASE_URL);
        assert!(!view.has_key);
    }

    #[test]
    fn a_save_is_private_and_keeps_the_key() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), " https://example.org/v1/ ", "m137", Some("sk-137"), false).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(path(dir.path())).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        save(dir.path(), "https://example.org/v1", "other", None, false).unwrap();
        let stored = load(dir.path()).unwrap().unwrap();
        assert_eq!(stored, AgiloSettings { base_url: "https://example.org/v1".into(), model: "other".into(), api_key: Some("sk-137".into()) });
        let view = view(dir.path()).unwrap();
        assert!(view.configured && view.has_key);
        save(dir.path(), "http://localhost:11434/v1", "llama", Some(""), true).unwrap();
        assert_eq!(load(dir.path()).unwrap().unwrap().api_key, None);
    }

    #[test]
    fn bad_settings_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(save(dir.path(), "example.org", "m", None, false).unwrap_err().contains("https://"));
        assert!(save(dir.path(), "https://example.org", " ", None, false).unwrap_err().contains("model"));
        assert!(!path(dir.path()).exists());
    }
}
