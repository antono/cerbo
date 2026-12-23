//! The vault trash: what `object_delete` moved into `trash/`, listed and
//! put back.
//!
//! Entries are named `<timestamp>-<uuid>` (a suffix `-<n>` when the same object
//! went twice in one instant), see `object::object_delete`. Nothing prunes
//! the trash on its own: [`empty`] runs only when a person asks (spec
//! `object-trash`, "Emptying the trash").

use crate::object::{object_path, trash_dir, ObjectMeta};
use crate::CerboContext;
use serde_json::{json, Value};
use std::path::PathBuf;

/// One trash entry on disk.
struct Entry {
    path: PathBuf,
    /// The entry's name, which sorts by deletion time.
    name: String,
    uuid: String,
}

/// `<timestamp>-<uuid>[-n]` into the object's UUID; other names are not ours.
pub(crate) fn uuid_of(name: &str) -> Option<String> {
    let (_stamp, rest) = name.split_once('-')?;
    let candidate = rest.get(..36)?;
    uuid::Uuid::parse_str(candidate).ok()?;
    let tail = &rest[36..];
    (tail.is_empty() || tail.strip_prefix('-').is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))).then(|| candidate.to_string())
}

fn entries(ctx: &CerboContext) -> Result<Vec<Entry>, String> {
    let dir = trash_dir(ctx);
    let read = match std::fs::read_dir(&dir) {
        Ok(read) => read,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut out: Vec<Entry> = read
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            uuid_of(&name).map(|uuid| Entry { path: e.path(), name, uuid })
        })
        .collect();
    // Newest first: the timestamp leads the name.
    out.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(out)
}

fn title_of(entry: &Entry) -> String {
    ObjectMeta::read_from_file(&entry.path.join("meta.ttl")).map(|m| m.title).unwrap_or_default()
}

/// The trash, newest first, as `{uuid, kind, title, deleted, entry}`: `kind`
/// is the object's type as `git_status` names it (`page` when its `meta.ttl`
/// does not read), `deleted` the timestamp in the entry's name (UTC,
/// `YYYYMMDDTHHMMSS…Z`) and `entry` that name.
pub fn list(ctx: &CerboContext) -> Result<Value, String> {
    let rows: Vec<Value> = entries(ctx)?
        .iter()
        .map(|e| {
            let meta = ObjectMeta::read_from_file(&e.path.join("meta.ttl")).ok();
            let kind = meta
                .as_ref()
                .map(|m| crate::git::ObjectKind::from_object_type(m.object_type.clone()))
                .unwrap_or(crate::git::ObjectKind::Page);
            json!({
                "uuid": e.uuid,
                "kind": kind.as_str(),
                "title": meta.map(|m| m.title).unwrap_or_default(),
                "deleted": e.name.split_once('-').map(|(stamp, _)| stamp).unwrap_or_default(),
                "entry": e.name,
            })
        })
        .collect();
    Ok(Value::Array(rows))
}

/// Make object `uuid` live again from `files` (every file of its folder, by
/// path relative to it), for an object that is neither live nor in the
/// trash: one removed for good that a commit still holds. Refuses when it is
/// live.
pub fn recreate(ctx: &CerboContext, uuid: &str, files: &std::collections::BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    uuid::Uuid::parse_str(uuid).map_err(|_| format!("not a page UUID: {uuid}"))?;
    let target = object_path(ctx, uuid);
    if target.exists() {
        return Err(format!("{uuid} already exists in the vault; nothing was brought back"));
    }
    for (path, bytes) in files {
        let file = target.join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot bring back {uuid}: {e}"))?;
        }
        crate::fsio::write_atomic(&file, bytes).map_err(|e| format!("cannot bring back {uuid}: {e}"))?;
    }
    crate::object::sync_index(ctx, uuid);
    crate::guide::after_structure_change(ctx);
    Ok(())
}

/// The name of the newest trash entry of `uuid`, when the trash holds one.
pub fn entry_of(ctx: &CerboContext, uuid: &str) -> Result<Option<String>, String> {
    Ok(entries(ctx)?.into_iter().find(|e| e.uuid == uuid).map(|e| e.name))
}

/// Remove every trash entry with all its files; how many were removed. Only
/// folders named as trash entries go: anything else in `trash/` stays. Live
/// objects and the index are not touched (trashed objects are in neither).
pub fn empty(ctx: &CerboContext) -> Result<usize, String> {
    let all = entries(ctx)?;
    let mut removed = 0;
    for entry in &all {
        std::fs::remove_dir_all(&entry.path)
            .map_err(|e| format!("cannot remove {} from the trash ({removed} removed before it): {e}", entry.name))?;
        removed += 1;
    }
    Ok(removed)
}

/// Put the newest trash entry of `uuid` back. Refuses when an object with that
/// UUID is live again, and when the trash holds none.
pub fn restore(ctx: &CerboContext, uuid: &str) -> Result<Value, String> {
    uuid::Uuid::parse_str(uuid).map_err(|_| format!("not a page UUID: {uuid}"))?;
    let target = object_path(ctx, uuid);
    if target.exists() {
        return Err(format!("{uuid} already exists in the vault; nothing was restored"));
    }
    let entry = entries(ctx)?
        .into_iter()
        .find(|e| e.uuid == uuid)
        .ok_or_else(|| format!("the trash holds nothing for {uuid}"))?;
    let title = title_of(&entry);
    std::fs::rename(&entry.path, &target).map_err(|e| format!("cannot restore {uuid}: {e}"))?;
    crate::object::sync_index(ctx, uuid);
    crate::guide::after_structure_change(ctx);
    Ok(json!({ "uuid": uuid, "title": title }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> (tempfile::TempDir, CerboContext) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("v");
        crate::layout::make_test_vault(&root);
        let ctx = CerboContext { config_dir: root, cache_dir: tmp.path().join("cache") };
        (tmp, ctx)
    }

    #[test]
    fn a_deleted_page_is_listed_and_can_be_restored() {
        let (_tmp, ctx) = ctx();
        let id = crate::page::page_create(&ctx, "Old idea".to_string()).unwrap();
        crate::page::page_write(&ctx, id.clone(), "# Old idea\n\ntext\n".to_string()).unwrap();
        crate::object::object_delete(&ctx, &id).unwrap();

        let listed = list(&ctx).unwrap();
        assert_eq!(listed[0]["uuid"], id.as_str());
        assert_eq!(listed[0]["title"], "Old idea");
        assert!(listed[0]["deleted"].as_str().unwrap().ends_with('Z'));
        assert!(!object_path(&ctx, &id).exists());

        let back = restore(&ctx, &id).unwrap();
        assert_eq!(back["title"], "Old idea");
        assert_eq!(std::fs::read_to_string(object_path(&ctx, &id).join("page.md")).unwrap(), "# Old idea\n\ntext\n");
        assert!(list(&ctx).unwrap().as_array().unwrap().is_empty());
    }

    #[test]
    fn the_newest_entry_wins_and_a_live_page_is_never_overwritten() {
        let (_tmp, ctx) = ctx();
        let id = crate::page::page_create(&ctx, "Twice".to_string()).unwrap();
        crate::page::page_write(&ctx, id.clone(), "newer\n".to_string()).unwrap();
        crate::object::object_delete(&ctx, &id).unwrap();
        // An older entry of the same object, as if it had been deleted before.
        let newer = entries(&ctx).unwrap().remove(0).path;
        let older = trash_dir(&ctx).join(format!("20200101T000000.000000Z-{id}"));
        std::fs::create_dir_all(&older).unwrap();
        for file in ["meta.ttl", "page.md"] {
            std::fs::copy(newer.join(file), older.join(file)).unwrap();
        }
        std::fs::write(older.join("page.md"), "older\n").unwrap();
        assert_eq!(list(&ctx).unwrap().as_array().unwrap().len(), 2);

        restore(&ctx, &id).unwrap();
        assert_eq!(std::fs::read_to_string(object_path(&ctx, &id).join("page.md")).unwrap(), "newer\n");
        // The older entry stays in the trash, and the page is live: refused.
        assert_eq!(list(&ctx).unwrap().as_array().unwrap().len(), 1);
        let err = restore(&ctx, &id).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(std::fs::read_to_string(object_path(&ctx, &id).join("page.md")).unwrap(), "newer\n");
    }

    /// Delete moves `vault/<uuid>/` to `trash/<stamp>-<uuid>/` byte for byte.
    #[test]
    fn delete_moves_the_object_from_vault_to_trash() {
        let (_tmp, ctx) = ctx();
        let id = crate::page::page_create(&ctx, "Moved".to_string()).unwrap();
        crate::page::page_write(&ctx, id.clone(), "# Moved\n\n137\n".to_string()).unwrap();
        let live = crate::layout::object_dir(&ctx.config_dir, &id);
        assert_eq!(live, ctx.config_dir.join("vault").join(&id));
        let before: Vec<(String, Vec<u8>)> = ["page.md", "meta.ttl"]
            .iter()
            .map(|f| (f.to_string(), std::fs::read(live.join(f)).unwrap()))
            .collect();

        crate::object::object_delete(&ctx, &id).unwrap();

        assert!(!live.exists());
        let entry = entries(&ctx).unwrap().remove(0).path;
        assert_eq!(entry.parent().unwrap(), ctx.config_dir.join("trash"));
        for (file, bytes) in before {
            assert_eq!(std::fs::read(entry.join(&file)).unwrap(), bytes, "{file}");
        }
    }

    #[test]
    fn nothing_to_restore_and_bad_ids_are_errors() {
        let (_tmp, ctx) = ctx();
        assert!(list(&ctx).unwrap().as_array().unwrap().is_empty());
        let none = restore(&ctx, "00000000-0000-4000-8000-000000000137").unwrap_err();
        assert!(none.contains("nothing"), "{none}");
        assert!(restore(&ctx, "../etc").is_err());
    }

    #[test]
    fn only_trash_names_are_read() {
        assert_eq!(
            uuid_of("20261120T101010.123456Z-00000000-0000-4000-8000-000000000137").as_deref(),
            Some("00000000-0000-4000-8000-000000000137")
        );
        assert!(uuid_of("20261120T101010.123456Z-00000000-0000-4000-8000-000000000137-2").is_some());
        assert!(uuid_of("20261120T101010.123456Z-00000000-0000-4000-8000-000000000137-x").is_none());
        assert!(uuid_of("notes").is_none());
    }

    #[test]
    fn the_list_names_the_type_and_the_entry() {
        let (_tmp, ctx) = ctx();
        let id = crate::page::page_create(&ctx, "Typed".to_string()).unwrap();
        crate::object::object_delete(&ctx, &id).unwrap();
        let listed = list(&ctx).unwrap();
        assert_eq!(listed[0]["kind"], "page");
        assert!(listed[0]["entry"].as_str().unwrap().ends_with(&id));
    }

    #[test]
    fn emptying_removes_every_entry_and_nothing_else() {
        let (_tmp, ctx) = ctx();
        let keep = crate::page::page_create(&ctx, "Keep".to_string()).unwrap();
        crate::page::page_write(&ctx, keep.clone(), "kept\n".to_string()).unwrap();
        for n in 0..137 {
            let id = crate::page::page_create(&ctx, format!("Gone {n}")).unwrap();
            crate::object::object_delete(&ctx, &id).unwrap();
        }
        // Not a trash entry: left alone.
        std::fs::write(trash_dir(&ctx).join("notes.txt"), "mine").unwrap();
        let started = std::time::Instant::now();
        assert_eq!(list(&ctx).unwrap().as_array().unwrap().len(), 137);
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "listing 137 entries took {:?}", started.elapsed());

        assert_eq!(empty(&ctx).unwrap(), 137);
        assert!(list(&ctx).unwrap().as_array().unwrap().is_empty());
        assert!(trash_dir(&ctx).join("notes.txt").exists());
        assert_eq!(std::fs::read_to_string(object_path(&ctx, &keep).join("page.md")).unwrap(), "kept\n");
        assert_eq!(empty(&ctx).unwrap(), 0);
    }
}
