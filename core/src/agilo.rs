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
    /// The stored key masked for display (`sk-or-v1-…a7fd`), never the key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_hint: Option<String>,
    /// Whether `agilo.toml` exists (Agilo is set up).
    pub configured: bool,
}

/// Prefixes shown in front of a masked key, longest first.
const KEY_PREFIXES: [&str; 4] = ["sk-or-v1-", "sk-proj-", "sk-ant-", "sk-"];

/// `key` masked for display: its known prefix (else its first 3 characters),
/// an ellipsis and its last 4 characters; only dots under 12 characters.
pub fn key_hint(key: &str) -> String {
    let chars: Vec<char> = key.trim().chars().collect();
    if chars.len() < 12 {
        return "••••".to_string();
    }
    let text: String = chars.iter().collect();
    let prefix = KEY_PREFIXES
        .iter()
        .find(|p| text.starts_with(*p))
        .map(|p| p.to_string())
        .unwrap_or_else(|| chars[..3].iter().collect());
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}…{tail}")
}

/// Whether `base_url` is OpenRouter's API.
pub fn is_openrouter(base_url: &str) -> bool {
    let rest = base_url.trim().split_once("://").map_or("", |(_, r)| r);
    let host = rest.split(['/', ':', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    host == "openrouter.ai" || host.ends_with(".openrouter.ai")
}

/// The address `check_key` asks: OpenRouter's key info, else the model list.
pub fn check_url(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if is_openrouter(base) { format!("{base}/key") } else { format!("{base}/models") }
}

/// Check `key` against the API at `base_url` with a request that runs no
/// model, so it spends no tokens: `GET <base>/key` on OpenRouter (the key's
/// own info), `GET <base>/models` elsewhere. A 401 or 403 is a refused key, no
/// answer an unreachable API; any other answer counts as accepted (a gateway
/// without `/models`).
pub fn check_key(base_url: &str, key: &str, timeout: std::time::Duration) -> Result<(), String> {
    let url = check_url(base_url);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into();
    let response = agent
        .get(&url)
        .header("Authorization", &format!("Bearer {}", key.trim()))
        .call()
        .map_err(|e| format!("Could not reach the API to check the key ({url}): {e}"))?;
    match response.status().as_u16() {
        401 | 403 => Err(format!("The API refused this key ({url} answered {})", response.status().as_u16())),
        _ => Ok(()),
    }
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
            key_hint: s.api_key.as_deref().filter(|k| !k.is_empty()).map(key_hint),
            configured: true,
        },
        None => AgiloSettingsView {
            base_url: DEFAULT_BASE_URL.to_string(),
            model: String::new(),
            has_key: false,
            key_hint: None,
            configured: false,
        },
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
/// `clear_key` removes it. OpenRouter needs a key, so an OpenRouter set-up
/// left without one removes the settings: Agilo is not set up again.
pub fn save(config_dir: &Path, base_url: &str, model: &str, api_key: Option<&str>, clear_key: bool) -> Result<(), String> {
    let (base_url, model) = normalize(base_url, model)?;
    let old_key = load(config_dir).ok().flatten().and_then(|s| s.api_key);
    let new_key = api_key.map(str::trim).filter(|k| !k.is_empty()).map(str::to_string);
    let api_key = if clear_key { None } else { new_key.or(old_key) };
    let file = path(config_dir);
    if api_key.is_none() && is_openrouter(&base_url) {
        return match std::fs::remove_file(&file) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        };
    }
    let settings = AgiloSettings { base_url, model, api_key };
    let text = toml::to_string(&settings).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(config_dir).map_err(|e| format!("{}: {e}", config_dir.display()))?;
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
    fn a_key_is_masked_to_its_prefix_and_last_four() {
        assert_eq!(key_hint("sk-or-v1-0f62799019924c12cf4c83cf0a7fd137"), "sk-or-v1-…d137");
        assert_eq!(key_hint("sk-proj-abcdefghijkl1370"), "sk-proj-…1370");
        assert_eq!(key_hint("gsk_abcdefghij1370"), "gsk…1370");
        assert_eq!(key_hint("sk-137"), "••••");
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), "https://example.org/v1", "m", Some("sk-e2e-abcdef-137"), false).unwrap();
        let shown = view(dir.path()).unwrap();
        assert_eq!(shown.key_hint.as_deref(), Some("sk-…-137"));
        assert!(!serde_json::to_string(&shown).unwrap().contains("abcdef"));
    }

    #[test]
    fn openrouter_without_a_key_is_not_set_up() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), "https://openrouter.ai/api/v1", "openrouter/auto", Some("sk-or-v1-137137137137"), false).unwrap();
        assert!(view(dir.path()).unwrap().configured);
        save(dir.path(), "https://openrouter.ai/api/v1", "openrouter/auto", None, true).unwrap();
        assert!(!path(dir.path()).exists());
        assert!(!view(dir.path()).unwrap().configured);
        // Another API keeps its settings without a key (a local server).
        save(dir.path(), "http://localhost:11434/v1", "llama", Some("sk-137"), false).unwrap();
        save(dir.path(), "http://localhost:11434/v1", "llama", None, true).unwrap();
        assert!(view(dir.path()).unwrap().configured);
    }

    #[test]
    fn openrouter_is_known_by_its_host() {
        assert!(is_openrouter("https://openrouter.ai/api/v1"));
        assert!(is_openrouter("https://eu.openrouter.ai/api/v1/"));
        assert!(!is_openrouter("https://openrouter.ai.example.org/v1"));
        assert!(!is_openrouter("https://api.openai.com/v1"));
        assert_eq!(check_url("https://openrouter.ai/api/v1/"), "https://openrouter.ai/api/v1/key");
        assert_eq!(check_url("https://api.openai.com/v1"), "https://api.openai.com/v1/models");
    }

    /// Answers one request with `status` on a local port; the request line and
    /// the authorization header come back through the channel.
    fn serve_once(status: &'static str) -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 2048];
            let n = stream.read(&mut request).unwrap_or(0);
            let _ = tx.send(String::from_utf8_lossy(&request[..n]).to_string());
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
            stream.write_all(head.as_bytes()).unwrap();
        });
        (format!("http://{addr}/v1"), rx)
    }

    const WAIT: std::time::Duration = std::time::Duration::from_secs(5);

    #[test]
    fn a_key_is_checked_with_the_model_list() {
        let (base, rx) = serve_once("200 OK");
        check_key(&base, " sk-137 ", WAIT).unwrap();
        let request = rx.recv().unwrap();
        assert!(request.starts_with("GET /v1/models "), "{request}");
        assert!(request.to_ascii_lowercase().contains("authorization: bearer sk-137"), "{request}");
    }

    #[test]
    fn a_refused_key_is_an_error_and_a_missing_list_is_not() {
        let (base, _rx) = serve_once("401 Unauthorized");
        assert!(check_key(&base, "sk-137", WAIT).unwrap_err().contains("refused"));
        let (base, _rx) = serve_once("403 Forbidden");
        assert!(check_key(&base, "sk-137", WAIT).unwrap_err().contains("refused"));
        let (base, _rx) = serve_once("404 Not Found");
        check_key(&base, "sk-137", WAIT).unwrap();
    }

    #[test]
    fn an_unreachable_api_is_an_error() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let err = check_key(&format!("http://127.0.0.1:{port}/v1"), "sk-137", WAIT).unwrap_err();
        assert!(err.contains("Could not reach"), "{err}");
    }

    #[test]
    fn bad_settings_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(save(dir.path(), "example.org", "m", None, false).unwrap_err().contains("https://"));
        assert!(save(dir.path(), "https://example.org", " ", None, false).unwrap_err().contains("model"));
        assert!(!path(dir.path()).exists());
    }
}
