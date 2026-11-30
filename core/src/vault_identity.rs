//! A vault's own id, kept in `.cerbo/vault.toml` so it travels with the vault
//! (git sync, another machine) instead of being minted by each local registry.
//!
//! ```toml
//! id = "b2c3bff2-312f-4636-b26b-ff2d8352b55c"
//! ```

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// File name inside `.cerbo/`.
pub const FILE_NAME: &str = "vault.toml";

#[derive(Debug, Serialize, Deserialize)]
struct VaultFile {
    id: String,
}

/// `<root>/.cerbo/vault.toml`.
pub fn file_path(root: &Path) -> PathBuf {
    root.join(".cerbo").join(FILE_NAME)
}

/// The id stored in the vault at `root`, or `None` when there is no
/// `vault.toml`. A file that does not parse, or whose id is not a UUID, is an
/// error: guessing a new id would silently split the vault's identity.
pub fn read(root: &Path) -> Result<Option<String>, String> {
    read_in(&root.join(".cerbo"))
}

/// [`read`] given the vault's `.cerbo/` directory itself.
pub fn read_in(cerbo_dir: &Path) -> Result<Option<String>, String> {
    let path = cerbo_dir.join(FILE_NAME);
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let file: VaultFile = toml::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    let id = Uuid::parse_str(file.id.trim())
        .map_err(|e| format!("{}: id {:?} is not a UUID: {e}", path.display(), file.id))?;
    Ok(Some(id.hyphenated().to_string()))
}

/// Write `id` as the vault's id. `.cerbo/` must exist.
pub fn write(root: &Path, id: &str) -> Result<(), String> {
    let id = Uuid::parse_str(id).map_err(|e| format!("vault id {id:?} is not a UUID: {e}"))?;
    let raw = toml::to_string(&VaultFile { id: id.hyphenated().to_string() })
        .map_err(|e| format!("vault.toml serialize: {e}"))?;
    let path = file_path(root);
    crate::fsio::write_atomic_str(&path, &raw).map_err(|e| format!("{}: {e}", path.display()))
}

/// The vault's id: the stored one, or — when `.cerbo/vault.toml` is missing —
/// `fallback()` written to it. Returns `None` for a folder without `.cerbo/`,
/// which is not a vault yet and is left untouched.
pub fn ensure(root: &Path, fallback: impl FnOnce() -> String) -> Result<Option<String>, String> {
    if !root.join(".cerbo").is_dir() {
        return Ok(None);
    }
    if let Some(id) = read(root)? {
        return Ok(Some(id));
    }
    let id = fallback();
    write(root, &id)?;
    Ok(Some(id))
}

/// A fresh vault id.
pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn vault() -> TempDir {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".cerbo")).unwrap();
        tmp
    }

    #[test]
    fn missing_file_reads_as_none() {
        assert_eq!(read(vault().path()).unwrap(), None);
    }

    #[test]
    fn write_then_read_round_trips() {
        let v = vault();
        let id = new_id();
        write(v.path(), &id).unwrap();
        assert_eq!(read(v.path()).unwrap(), Some(id.clone()));
        assert_eq!(std::fs::read_to_string(file_path(v.path())).unwrap(), format!("id = \"{id}\"\n"));
    }

    #[test]
    fn ensure_keeps_an_existing_id() {
        let v = vault();
        write(v.path(), "00000000-0000-4000-8000-000000000137").unwrap();
        let id = ensure(v.path(), || panic!("fallback must not run")).unwrap();
        assert_eq!(id.as_deref(), Some("00000000-0000-4000-8000-000000000137"));
    }

    #[test]
    fn ensure_writes_the_fallback_when_missing() {
        let v = vault();
        let id = ensure(v.path(), || "00000000-0000-4000-8000-000000000137".into()).unwrap();
        assert_eq!(id.as_deref(), Some("00000000-0000-4000-8000-000000000137"));
        assert_eq!(read(v.path()).unwrap(), id);
    }

    #[test]
    fn ensure_leaves_a_plain_folder_alone() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(ensure(tmp.path(), new_id).unwrap(), None);
        assert!(!tmp.path().join(".cerbo").exists());
    }

    #[test]
    fn malformed_file_is_an_error() {
        let v = vault();
        std::fs::write(file_path(v.path()), "id = \"not-a-uuid\"\n").unwrap();
        assert!(read(v.path()).unwrap_err().contains("not a UUID"));
        std::fs::write(file_path(v.path()), "id = [\n").unwrap();
        assert!(read(v.path()).is_err());
    }
}
