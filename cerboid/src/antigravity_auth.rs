//! Antigravity's login hand-off into the sandbox.
//!
//! The Antigravity CLI (`agy acp`) keeps its OAuth token in the OS credential
//! store (Secret Service on Linux: service `gemini`, account `antigravity`) or,
//! when forced with `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`, in
//! `~/.gemini/antigravity-cli/antigravity-oauth-token`. The sandbox has no
//! D-Bus/Secret Service, so a session whose host login is only in the
//! credential store gets the token copied into its own home before launch and
//! the CLI is pointed at that file (see `sandbox::agent_env`).
//!
//! The token bytes are never logged or put into an error.

use crate::agents::ANTIGRAVITY_TOKEN_REL;
use cerbo_core::git::credentials::{ANTIGRAVITY_KEYRING_SERVICE, ANTIGRAVITY_KEYRING_USER, read_os_secret};
use serde_json::Value;
use std::path::Path;

/// Read Antigravity's login secret from the OS credential store.
pub fn token_from_keyring() -> Result<Option<Vec<u8>>, String> {
    read_os_secret(ANTIGRAVITY_KEYRING_SERVICE, ANTIGRAVITY_KEYRING_USER)
}

/// Whether the credential store has a non-empty Antigravity login.
pub fn keyring_login_available() -> bool {
    token_from_keyring().ok().flatten().is_some_and(|bytes| !bytes.is_empty())
}

/// Seed the agent home's file token from the OS credential store when the
/// host has no token file. Returns `true` when the agent home has a token
/// afterwards (newly written or an even newer one already there), `false`
/// when the credential store has none, and an error when the store is
/// unreadable or the file cannot be written.
pub fn prepare_login(agent_home: &Path) -> Result<bool, String> {
    seed_token(agent_home, token_from_keyring())
}

fn seed_token(agent_home: &Path, from_keyring: Result<Option<Vec<u8>>, String>) -> Result<bool, String> {
    let Some(secret) = from_keyring? else { return Ok(false) };
    if secret.is_empty() {
        return Ok(false);
    }
    let target = agent_home.join(ANTIGRAVITY_TOKEN_REL);
    if let Ok(existing) = std::fs::read(&target)
        && !expired_before(&existing, &secret)
    {
        return Ok(true);
    }
    write_token(&target, &secret)?;
    Ok(true)
}

/// Whether the existing token is at least as new as the offered one: both
/// must parse as JSON with a `token.expiry` timestamp. Without comparable
/// expiry the offered credential replaces the existing file.
fn expired_before(existing: &[u8], offered: &[u8]) -> bool {
    let Some(old) = expiry_of(existing) else { return true };
    let Some(new) = expiry_of(offered) else { return true };
    old < new
}

fn expiry_of(raw: &[u8]) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    let value: Value = serde_json::from_slice(raw).ok()?;
    let text = value.pointer("/token/expiry")?.as_str()?;
    chrono::DateTime::parse_from_rfc3339(text).ok()
}

fn write_token(target: &Path, secret: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    if let Some(parent) = target.parent() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)
            .map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    cerbo_core::fsio::write_atomic(target, secret).map_err(|e| format!("{}: {e}", target.display()))?;
    std::fs::set_permissions(target, std::fs::Permissions::from_mode(0o600)).map_err(|e| format!("{}: {e}", target.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn token(expiry: &str, label: &str) -> Vec<u8> {
        serde_json::json!({
            "token": {"access_token": label, "token_type": "Bearer", "refresh_token": "r", "expiry": expiry, "expires_in": 3600},
            "auth_method": "consumer",
            "writer_id": "test"
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn seeds_the_agent_home_with_mode_0600() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = token("2026-12-27T12:00:00Z", "fresh");
        assert!(seed_token(tmp.path(), Ok(Some(bytes.clone()))).unwrap());
        let target = tmp.path().join(ANTIGRAVITY_TOKEN_REL);
        assert_eq!(std::fs::read(&target).unwrap(), bytes);
        assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(target.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn keeps_a_newer_token_already_in_the_agent_home() {
        let tmp = tempfile::tempdir().unwrap();
        let newest = token("2026-12-27T18:00:00Z", "refreshed-in-sandbox");
        assert!(seed_token(tmp.path(), Ok(Some(newest.clone()))).unwrap());
        let older = token("2026-12-27T12:00:00Z", "host-older");
        assert!(seed_token(tmp.path(), Ok(Some(older))).unwrap());
        let target = tmp.path().join(ANTIGRAVITY_TOKEN_REL);
        assert_eq!(std::fs::read(&target).unwrap(), newest);
    }

    #[test]
    fn replaces_an_older_or_unreadable_token() {
        let tmp = tempfile::tempdir().unwrap();
        let older = token("2026-12-27T12:00:00Z", "old");
        assert!(seed_token(tmp.path(), Ok(Some(older))).unwrap());
        let newer = token("2026-12-27T18:00:00Z", "new");
        assert!(seed_token(tmp.path(), Ok(Some(newer.clone()))).unwrap());
        let target = tmp.path().join(ANTIGRAVITY_TOKEN_REL);
        assert_eq!(std::fs::read(&target).unwrap(), newer);

        std::fs::write(&target, b"not json").unwrap();
        let replacement = token("2026-12-27T19:00:00Z", "replacement");
        assert!(seed_token(tmp.path(), Ok(Some(replacement.clone()))).unwrap());
        assert_eq!(std::fs::read(&target).unwrap(), replacement);
    }

    #[test]
    fn no_keyring_login_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(!seed_token(tmp.path(), Ok(None)).unwrap());
        assert!(!seed_token(tmp.path(), Ok(Some(Vec::new()))).unwrap());
        assert!(!tmp.path().join(ANTIGRAVITY_TOKEN_REL).exists());
    }

    #[test]
    fn keyring_errors_do_not_leak_the_secret() {
        let tmp = tempfile::tempdir().unwrap();
        let err = seed_token(tmp.path(), Err("the credential store is locked".into())).unwrap_err();
        assert!(err.contains("locked"), "{err}");
        assert!(!err.contains("tok-"));
    }
}
