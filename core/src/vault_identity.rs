//! A vault's own id, kept as `id` in its `cerbo.toml` so it travels with the
//! vault (git sync, another machine) instead of being minted by each local
//! registry.
//!
//! ```toml
//! id = "b2c3bff2-312f-4636-b26b-ff2d8352b55c"
//! ```

use crate::cerbo_toml::CerboToml;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// File name of the vault's own file, at its root.
pub const FILE_NAME: &str = crate::layout::CONFIG_FILE;

/// `<root>/cerbo.toml`.
pub fn file_path(root: &Path) -> PathBuf {
    crate::layout::config_file(root)
}

/// The id stored in the vault at `root`, or `None` when there is no
/// `cerbo.toml`. A file that does not parse, has no id, or whose id is not a
/// UUID is an error naming it: guessing a new id would silently split the
/// vault's identity.
pub fn read(root: &Path) -> Result<Option<String>, String> {
    match CerboToml::read(root)? {
        Some(file) => file.require_id().map(Some),
        None => Ok(None),
    }
}

/// Write `id` as the vault's id, keeping everything else in `cerbo.toml`.
pub fn write(root: &Path, id: &str) -> Result<(), String> {
    let mut file = CerboToml::read_or_new(root)?;
    file.set_id(id)?;
    file.write()
}

/// The vault's id: the stored one, or — when a folder with `vault/` has no
/// `cerbo.toml` — `fallback()` written to a new one. Returns `None` for a
/// folder that has neither, which is not a vault yet and is left untouched.
pub fn ensure(root: &Path, fallback: impl FnOnce() -> String) -> Result<Option<String>, String> {
    if file_path(root).exists() {
        return read(root);
    }
    // Only a vault in the current layout gets a `cerbo.toml`: writing one into
    // an old-layout vault (say one that has gained a `vault/` folder) would
    // make it look flat and hide its `.cerbo/objects/` from the migration.
    if !crate::layout::objects_dir(root).is_dir() || crate::layout::detect(root) == crate::layout::Layout::Old {
        return Ok(None);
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
        std::fs::create_dir_all(crate::layout::objects_dir(tmp.path())).unwrap();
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
        assert!(!file_path(tmp.path()).exists());
    }

    #[test]
    fn malformed_file_is_an_error() {
        let v = vault();
        std::fs::write(file_path(v.path()), "id = \"not-a-uuid\"\n").unwrap();
        assert!(read(v.path()).unwrap_err().contains("not a UUID"));
        std::fs::write(file_path(v.path()), "id = [\n").unwrap();
        assert!(read(v.path()).unwrap_err().contains("cerbo.toml"));
        std::fs::write(file_path(v.path()), "[prefixes]\n").unwrap();
        assert!(read(v.path()).unwrap_err().contains("no id"));
    }

    #[test]
    fn write_keeps_the_prefixes() {
        let v = vault();
        std::fs::write(file_path(v.path()), "[prefixes.ex]\nnamespace = \"https://example.org/#\"\n").unwrap();
        write(v.path(), "00000000-0000-4000-8000-000000000137").unwrap();
        let file = CerboToml::read(v.path()).unwrap().unwrap();
        assert_eq!(file.prefixes().unwrap()["ex"].namespace.as_deref(), Some("https://example.org/#"));
        assert_eq!(read(v.path()).unwrap().as_deref(), Some("00000000-0000-4000-8000-000000000137"));
    }

    #[test]
    fn ensure_leaves_an_old_layout_alone() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(crate::layout::old::objects_dir(tmp.path())).unwrap();
        assert_eq!(ensure(tmp.path(), new_id).unwrap(), None);
        assert!(!file_path(tmp.path()).exists());
    }

    #[test]
    fn ensure_leaves_an_old_layout_with_a_vault_folder_alone() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(crate::layout::old::objects_dir(tmp.path())).unwrap();
        std::fs::create_dir_all(crate::layout::objects_dir(tmp.path())).unwrap();
        assert_eq!(ensure(tmp.path(), new_id).unwrap(), None);
        assert!(!file_path(tmp.path()).exists());
        assert_eq!(crate::layout::detect(tmp.path()), crate::layout::Layout::Old);
    }
}
