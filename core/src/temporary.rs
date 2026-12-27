//! Temporary objects (spec `temporary-objects`): objects an agent makes to
//! show a detailed answer in the main area. They live outside the vault, in
//! `<cache>/temporary/<vault-id>/vault/<uuid>/`, until the person saves them.
//!
//! The store has the vault's own shape (a root with `vault/` in it) but no
//! `cerbo.toml`, so every object function works on it through
//! [`ctx`] while the index, the guide files and git never see it.

use crate::object::{self, ObjectEntry, ObjectType};
use crate::{layout, CerboContext};
use std::fs;
use std::path::{Path, PathBuf};

/// Folder of every vault's temporary objects, under the cache directory.
const DIR: &str = "temporary";

/// The object types that can be temporary: the ones shown in the main area
/// whose identity is only their UUID.
pub const TYPES: [ObjectType; 3] = [ObjectType::Note, ObjectType::Database, ObjectType::Canvas];

/// `<cache>/temporary/`, which holds one store per vault.
fn stores_dir(cache_dir: &Path) -> PathBuf {
    cache_dir.join(DIR)
}

/// The root of vault `vault_id`'s store. Not created here.
pub fn root(cache_dir: &Path, vault_id: &str) -> PathBuf {
    stores_dir(cache_dir).join(vault_id)
}

/// The context object functions take to work on vault `vault_id`'s temporary
/// objects. Its root exists afterwards.
pub fn ctx(cache_dir: &Path, vault_id: &str) -> Result<CerboContext, String> {
    let root = root(cache_dir, vault_id);
    fs::create_dir_all(&root).map_err(|e| format!("cannot create {}: {e}", root.display()))?;
    Ok(CerboContext { config_dir: root, cache_dir: cache_dir.to_path_buf() })
}

/// Whether `uuid` is a temporary object of the store `temp`.
pub fn holds(temp: &CerboContext, uuid: &str) -> bool {
    is_uuid(uuid) && object::object_path(temp, uuid).join("meta.ttl").is_file()
}

/// Only a UUID names an object folder: nothing else is joined to a path.
fn is_uuid(uuid: &str) -> bool {
    uuid::Uuid::parse_str(uuid).is_ok()
}

/// The temporary objects of the store, oldest first.
pub fn list(temp: &CerboContext) -> Result<Vec<ObjectEntry>, String> {
    if !object::objects_dir(temp).is_dir() {
        return Ok(Vec::new());
    }
    let mut entries = object::object_list(temp)?;
    entries.retain(|e| TYPES.contains(&e.object_type));
    let created = |e: &ObjectEntry| {
        object::ObjectMeta::read_from_file(&object::object_path(temp, &e.uuid).join("meta.ttl"))
            .map(|m| m.created)
            .unwrap_or_default()
    };
    entries.sort_by_cached_key(|e| (created(e), e.uuid.clone()));
    Ok(entries)
}

/// Make temporary object `uuid` an object of the vault `vault`, with the same
/// UUID and files. The folder is renamed; across filesystems it is copied to
/// `vault/<uuid>.saving/` and renamed from there, so the vault never holds
/// half an object. The temporary folder goes only after that.
pub fn save(temp: &CerboContext, vault: &CerboContext, uuid: &str) -> Result<(), String> {
    if !holds(temp, uuid) {
        return Err(format!("Temporary object not found: {uuid}"));
    }
    layout::require_vault(&vault.config_dir)?;
    let from = object::object_path(temp, uuid);
    let to = object::object_path(vault, uuid);
    if to.exists() {
        return Err(format!("The vault already has an object {uuid}"));
    }
    let objects = object::objects_dir(vault);
    fs::create_dir_all(&objects).map_err(|e| format!("cannot create {}: {e}", objects.display()))?;
    if fs::rename(&from, &to).is_err() {
        // Another filesystem (or a rename the system refused): copy, then
        // rename inside the vault.
        let staging = objects.join(format!("{uuid}.saving"));
        let _ = fs::remove_dir_all(&staging);
        let copied = copy_tree(&from, &staging).and_then(|()| {
            fs::rename(&staging, &to).map_err(|e| format!("cannot move the object into the vault: {e}"))
        });
        if let Err(e) = copied {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
        let _ = fs::remove_dir_all(&from);
    }
    object::sync_index(vault, uuid);
    crate::guide::after_structure_change(vault);
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    let failed = |what: &Path, e: std::io::Error| format!("cannot copy {}: {e}", what.display());
    fs::create_dir_all(to).map_err(|e| failed(to, e))?;
    for entry in fs::read_dir(from).map_err(|e| failed(from, e))? {
        let entry = entry.map_err(|e| failed(from, e))?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().map_err(|e| failed(&src, e))?.is_dir() {
            copy_tree(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).map_err(|e| failed(&src, e))?;
        }
    }
    Ok(())
}

/// Delete temporary object `uuid` at once; there is no trash for it.
pub fn discard(temp: &CerboContext, uuid: &str) -> Result<(), String> {
    if !holds(temp, uuid) {
        return Err(format!("Temporary object not found: {uuid}"));
    }
    fs::remove_dir_all(object::object_path(temp, uuid)).map_err(|e| format!("cannot delete the temporary object: {e}"))?;
    remember_gone(&temp.cache_dir, &[uuid.to_string()]);
    Ok(())
}

/// Delete every vault's temporary objects (the app quits or starts).
pub fn clear(cache_dir: &Path) -> Result<(), String> {
    let dir = stores_dir(cache_dir);
    let mut gone = Vec::new();
    for store in fs::read_dir(&dir).into_iter().flatten().flatten() {
        for object in fs::read_dir(layout::objects_dir(&store.path())).into_iter().flatten().flatten() {
            gone.push(object.file_name().to_string_lossy().into_owned());
        }
    }
    match fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot delete {}: {e}", dir.display())),
    }
    remember_gone(cache_dir, &gone);
    Ok(())
}

/// How many deleted temporary objects are remembered ([`was_temporary`]).
const GONE_KEPT: usize = 1000;

/// The UUIDs of deleted temporary objects, one per line, newest last.
fn gone_file(cache_dir: &Path) -> PathBuf {
    cache_dir.join("temporary-gone")
}

/// Remember that `uuids` were temporary objects, so a link to one can say so
/// later. Best effort: a failure only makes that message less exact.
fn remember_gone(cache_dir: &Path, uuids: &[String]) {
    if uuids.is_empty() {
        return;
    }
    let file = gone_file(cache_dir);
    let mut all: Vec<String> = fs::read_to_string(&file).unwrap_or_default().lines().map(str::to_string).collect();
    all.extend(uuids.iter().cloned());
    let from = all.len().saturating_sub(GONE_KEPT);
    let _ = crate::fsio::write_atomic_str(&file, &(all[from..].join("\n") + "\n"));
}

/// Whether `uuid` was a temporary object that was deleted (discarded, or
/// cleared when the app closed or started) and never saved to a vault.
pub fn was_temporary(cache_dir: &Path, uuid: &str) -> bool {
    fs::read_to_string(gone_file(cache_dir)).unwrap_or_default().lines().any(|line| line.eq_ignore_ascii_case(uuid))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VAULT_ID: &str = "v137";

    /// A vault and a cache directory, and the vault's contexts.
    fn fixture() -> (tempfile::TempDir, CerboContext, CerboContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("notes.cerbo");
        let cache = dir.path().join("cache");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&cache).unwrap();
        crate::vault_identity::ensure(&root, crate::vault_identity::new_id).ok();
        fs::write(layout::config_file(&root), fs::read(layout::config_file(&root)).unwrap_or_default()).unwrap();
        let vault = CerboContext { config_dir: root, cache_dir: cache.clone() };
        let temp = ctx(&cache, VAULT_ID).unwrap();
        (dir, vault, temp)
    }

    fn vault_files(vault: &CerboContext) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut stack = vec![vault.config_dir.clone()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).unwrap().flatten() {
                if entry.path().is_dir() {
                    stack.push(entry.path());
                } else {
                    found.push(entry.path());
                }
            }
        }
        found.sort();
        found
    }

    #[test]
    fn a_temporary_note_is_read_and_changed_outside_the_vault() {
        let (_dir, vault, temp) = fixture();
        let before = vault_files(&vault);
        let id = crate::page::page_create(&temp, "Q4 report".into()).unwrap();
        crate::page::page_write(&temp, id.clone(), "# Q4\n\nlong".into()).unwrap();
        assert_eq!(object::object_read(&temp, &id).unwrap(), "# Q4\n\nlong");
        assert!(holds(&temp, &id));
        assert!(!object::object_path(&vault, &id).exists());
        assert_eq!(vault_files(&vault), before, "the vault gained no file");
    }

    #[test]
    fn a_temporary_database_and_canvas_work_like_vault_ones() {
        let (_dir, vault, temp) = fixture();
        let before = vault_files(&vault);
        let db = crate::database_edit::database_create(&temp, "Costs", None).unwrap();
        assert_eq!(crate::database::database_read(&temp, &db).unwrap().uuid, db);
        let canvas = crate::canvas::canvas_create(&temp, "Flow", None).unwrap();
        assert_eq!(crate::canvas::canvas_read(&temp, &canvas).unwrap().uuid, canvas);
        assert_eq!(vault_files(&vault), before);
        let titles: Vec<String> = list(&temp).unwrap().into_iter().map(|e| e.title).collect();
        assert_eq!(titles, ["Costs", "Flow"]);
    }

    #[test]
    fn the_vault_does_not_list_a_temporary_object() {
        let (_dir, vault, temp) = fixture();
        crate::page::page_create(&vault, "Kept".into()).unwrap();
        crate::page::page_create(&temp, "Q4 report".into()).unwrap();
        let titles: Vec<String> = object::object_list(&vault).unwrap().into_iter().map(|e| e.title).collect();
        assert_eq!(titles, ["Kept"]);
    }

    #[test]
    fn save_keeps_uuid_title_path_and_files() {
        let (_dir, vault, temp) = fixture();
        let id = crate::page::page_create_with_metadata(&temp, "Q4 report".into(), None, Some("reports".into())).unwrap();
        crate::page::page_write(&temp, id.clone(), "body".into()).unwrap();
        save(&temp, &vault, &id).unwrap();
        assert!(!holds(&temp, &id));
        assert!(list(&temp).unwrap().is_empty());
        assert_eq!(object::object_read(&vault, &id).unwrap(), "body");
        let meta = object::ObjectMeta::read_from_file(&object::object_path(&vault, &id).join("meta.ttl")).unwrap();
        assert_eq!((meta.title.as_str(), meta.virtual_path.as_deref()), ("Q4 report", Some("reports")));
    }

    #[test]
    fn copying_moves_a_whole_database() {
        let (_dir, vault, temp) = fixture();
        let id = crate::database_edit::database_create(&temp, "Costs", None).unwrap();
        let staging = object::objects_dir(&vault).join("staging");
        copy_tree(&object::object_path(&temp, &id), &staging).unwrap();
        assert!(staging.join("meta.ttl").is_file());
        assert!(staging.join("schema.toml").is_file());
        assert!(fs::read_dir(staging.join("tables")).unwrap().count() > 0);
    }

    #[test]
    fn save_refuses_what_is_not_temporary() {
        let (_dir, vault, temp) = fixture();
        assert!(save(&temp, &vault, "not-a-uuid").is_err());
        assert!(save(&temp, &vault, "00000000-0000-4000-8000-000000000137").is_err());
    }

    #[test]
    fn discard_deletes_without_a_trash() {
        let (_dir, vault, temp) = fixture();
        let id = crate::page::page_create(&temp, "Q4 report".into()).unwrap();
        discard(&temp, &id).unwrap();
        assert!(!holds(&temp, &id));
        assert!(!object::trash_dir(&temp).exists() || fs::read_dir(object::trash_dir(&temp)).unwrap().count() == 0);
        assert!(!object::trash_dir(&vault).exists() || fs::read_dir(object::trash_dir(&vault)).unwrap().count() == 0);
        assert!(discard(&temp, &id).is_err());
    }

    #[test]
    fn clear_removes_every_vaults_store() {
        let (_dir, vault, temp) = fixture();
        let other = ctx(&vault.cache_dir, "other").unwrap();
        crate::page::page_create(&temp, "A".into()).unwrap();
        crate::page::page_create(&other, "B".into()).unwrap();
        clear(&vault.cache_dir).unwrap();
        assert!(list(&temp).unwrap().is_empty());
        assert!(list(&other).unwrap().is_empty());
        clear(&vault.cache_dir).unwrap();
    }

    #[test]
    fn a_deleted_temporary_object_is_remembered_as_one() {
        let (_dir, vault, temp) = fixture();
        let discarded = crate::page::page_create(&temp, "Draft".into()).unwrap();
        let cleared = crate::page::page_create(&temp, "Q4 report".into()).unwrap();
        let saved = crate::page::page_create(&temp, "Kept".into()).unwrap();
        save(&temp, &vault, &saved).unwrap();
        assert!(!was_temporary(&temp.cache_dir, &discarded));

        discard(&temp, &discarded).unwrap();
        clear(&temp.cache_dir).unwrap();

        assert!(was_temporary(&temp.cache_dir, &discarded));
        assert!(was_temporary(&temp.cache_dir, &cleared));
        assert!(!was_temporary(&temp.cache_dir, &saved));
        assert!(!was_temporary(&temp.cache_dir, "0000"));
    }
}
