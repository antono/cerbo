//! Status in vault terms (change `add-vault-git`, tasks 2.1–2.2; spec
//! `vault-git` "Status in vault terms"): changed paths grouped by object,
//! kind and title from `meta.ttl`, and change kinds derived from triple diffs.
//!
//! Every change is made through Cerbo's own operations where one exists, on a
//! vault made git-backed with `git::init`. No `git` program, no network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::{self, Change, FileChange, ObjectKind, ObjectStatus, VaultStatus};
use cerbo_core::object::{self, ObjectType};
use cerbo_core::{layout, page, CerboContext};
use git2::Signature;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

/// A git-backed vault with its first commit; `(tmp, ctx)`.
fn vault() -> (TempDir, CerboContext) {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    std::fs::create_dir_all(layout::objects_dir(&root)).unwrap();
    std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    let ctx = CerboContext { config_dir: root.clone(), cache_dir: tmp.path().join("cache") };
    git::init(&root, None, &author()).unwrap();
    (tmp, ctx)
}

fn root(ctx: &CerboContext) -> &Path {
    &ctx.config_dir
}

fn status(ctx: &CerboContext) -> VaultStatus {
    git::open(root(ctx)).unwrap().status().unwrap()
}

fn commit(ctx: &CerboContext) {
    git::open(root(ctx)).unwrap().commit_vault_data("test commit\n", &author()).unwrap();
    assert!(status(ctx).is_clean(), "status after a commit: {:?}", status(ctx));
}

/// The one object status lists, with no other object.
fn only_object(ctx: &CerboContext) -> ObjectStatus {
    let s = status(ctx);
    assert_eq!(s.objects.len(), 1, "objects: {:?}", s.objects);
    s.objects.into_iter().next().unwrap()
}

fn meta_path(ctx: &CerboContext, uuid: &str) -> PathBuf {
    layout::object_dir(root(ctx), uuid).join(layout::META_FILE)
}

/// A page created and committed, its `page.md` without a heading so a title
/// change touches `meta.ttl` only.
fn committed_page(ctx: &CerboContext, title: &str) -> String {
    let id = page::page_create(ctx, title.to_string()).unwrap();
    commit(ctx);
    id
}

#[test]
fn clean_vault_reports_no_changes() {
    let (_tmp, ctx) = vault();
    let s = status(&ctx);
    assert!(s.is_clean(), "{s:?}");
    assert!(s.objects.is_empty() && s.files.is_empty() && s.other_files.is_empty());
}

#[test]
fn created_page_is_one_object() {
    let (_tmp, ctx) = vault();
    let id = page::page_create(&ctx, "Packing list".to_string()).unwrap();
    let o = only_object(&ctx);
    assert_eq!(o.uuid, id);
    assert_eq!(o.kind, ObjectKind::Page);
    assert_eq!(o.title, "Packing list");
    assert_eq!(o.changes, vec![Change::Created]);
    assert_eq!(o.previous_title, None);
}

#[test]
fn edited_page_text() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Berlin trip");
    std::fs::write(layout::object_dir(root(&ctx), &id).join(layout::PAGE_FILE), "# Berlin trip\n\nTrains.\n").unwrap();
    let o = only_object(&ctx);
    assert_eq!((o.title.as_str(), o.changes), ("Berlin trip", vec![Change::Edited]));
}

/// Git's racy-git rule: a page rewritten with text of the same length in the
/// clock tick its index entry and the index file were written in keeps the
/// entry's size and mtime, and must still be hashed.
#[test]
fn same_size_rewrite_in_the_commit_tick_is_still_an_edit() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Berlin trip");
    let page_md = layout::object_dir(root(&ctx), &id).join(layout::PAGE_FILE);
    let rel = format!("{}/{id}/{}", layout::OBJECTS_DIR, layout::PAGE_FILE);
    let repo = git2::Repository::open(root(&ctx)).unwrap();
    let entry = repo.index().unwrap().get_path(Path::new(&rel), 0).unwrap();
    let old = std::fs::read(&page_md).unwrap();
    let mut new = old.clone();
    let last = new.iter().rposition(|b| b.is_ascii_alphanumeric()).expect("page.md has a letter");
    new[last] = if new[last] == b'x' { b'y' } else { b'x' };
    std::fs::write(&page_md, &new).unwrap();
    // The same tick: the file and the index file both get the entry's mtime.
    let tick = std::time::UNIX_EPOCH
        + std::time::Duration::new(entry.mtime.seconds() as u64, entry.mtime.nanoseconds());
    for path in [page_md.clone(), repo.path().join("index")] {
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(tick).unwrap();
    }
    let o = only_object(&ctx);
    assert_eq!(o.changes, vec![Change::Edited]);
}

#[test]
fn renamed_and_edited_page_is_one_object() {
    // Spec scenario "Edited and renamed page".
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Shopping");
    page::page_update_title(&ctx, id.clone(), "Groceries".to_string()).unwrap();
    page::page_write(&ctx, id.clone(), "# Groceries\n\nMilk, eggs.\n".to_string()).unwrap();
    let o = only_object(&ctx);
    assert_eq!(o.uuid, id);
    assert_eq!(o.title, "Groceries");
    assert_eq!(o.changes, vec![Change::Edited, Change::Renamed]);
    assert_eq!(o.previous_title.as_deref(), Some("Shopping"));
}

#[test]
fn renamed_only_when_just_the_title_changed() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Shopping");
    let mut meta = object::ObjectMeta::read_from_file(&meta_path(&ctx, &id)).unwrap();
    meta.title = "Groceries".to_string();
    meta.modified = "2026-12-05T10:00:00+00:00".to_string();
    meta.write_to_file(&meta_path(&ctx, &id), &id).unwrap();
    let o = only_object(&ctx);
    assert_eq!(o.changes, vec![Change::Renamed]);
    assert_eq!(o.previous_title.as_deref(), Some("Shopping"));
}

#[test]
fn moved_page_changes_its_folder_triple() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Groceries");
    page::page_update_virtual_path(&ctx, id, Some("Lists".to_string())).unwrap();
    assert_eq!(only_object(&ctx).changes, vec![Change::Moved]);
}

/// Add `rdf:type schema:Recipe` to a page's `meta.ttl`, as a hand edit or the
/// type picker does.
fn add_type(ctx: &CerboContext, uuid: &str) {
    let path = meta_path(ctx, uuid);
    let mut ttl = std::fs::read_to_string(&path).unwrap();
    ttl.push_str(&format!("<cerbo:///{uuid}> a <https://schema.org/Recipe> .\n"));
    std::fs::write(&path, ttl).unwrap();
}

#[test]
fn retyped_page() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Pancakes");
    add_type(&ctx, &id);
    assert_eq!(only_object(&ctx).changes, vec![Change::Retyped]);
}

#[test]
fn renamed_edited_and_retyped_lists_changes_in_spec_order() {
    // The commit-message scenario "Several changes on one page".
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Shopping");
    add_type(&ctx, &id);
    page::page_update_title(&ctx, id.clone(), "Groceries".to_string()).unwrap();
    page::page_write(&ctx, id.clone(), "# Groceries\n\nMilk.\n".to_string()).unwrap();
    let o = only_object(&ctx);
    assert_eq!(o.changes, vec![Change::Edited, Change::Renamed, Change::Retyped]);
    assert_eq!(o.previous_title.as_deref(), Some("Shopping"));
}

#[test]
fn annotated_page() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Berlin trip");
    let annotation = cerbo_core::annotations::Annotation {
        text: "Berlin".to_string(),
        prefix: "schema".to_string(),
        type_name: "Place".to_string(),
        line: 1,
        column: 2,
    };
    cerbo_core::annotations::annotations_write(&ctx, &id, &[annotation]).unwrap();
    assert_eq!(only_object(&ctx).changes, vec![Change::Annotated]);
}

/// The trash entry folders of `uuid`.
fn trash_entries(ctx: &CerboContext, uuid: &str) -> Vec<PathBuf> {
    std::fs::read_dir(layout::trash_dir(root(ctx)))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().unwrap().to_string_lossy().contains(uuid))
        .collect()
}

#[test]
fn trashed_page_is_not_a_deletion_and_a_creation() {
    // Spec scenario "Trashed page".
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Old note");
    object::object_delete(&ctx, &id).unwrap();
    assert_eq!(trash_entries(&ctx, &id).len(), 1);
    let o = only_object(&ctx);
    assert_eq!(o.uuid, id);
    assert_eq!(o.kind, ObjectKind::Page);
    assert_eq!(o.title, "Old note");
    assert_eq!(o.changes, vec![Change::Trashed]);
}

#[test]
fn trashed_page_takes_its_title_from_head() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Old note");
    object::object_delete(&ctx, &id).unwrap();
    // The trash entry's meta.ttl says something else; HEAD's title is shown.
    let entry = trash_entries(&ctx, &id).remove(0);
    let meta = entry.join(layout::META_FILE);
    let ttl = std::fs::read_to_string(&meta).unwrap().replace("Old note", "Scribbles");
    std::fs::write(&meta, ttl).unwrap();
    let o = only_object(&ctx);
    assert_eq!(o.title, "Old note");
    assert!(o.changes.contains(&Change::Trashed));
}

#[test]
fn restored_page() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Old note");
    object::object_delete(&ctx, &id).unwrap();
    commit(&ctx);
    cerbo_core::trash::restore(&ctx, &id).unwrap();
    let o = only_object(&ctx);
    assert_eq!((o.title.as_str(), o.changes), ("Old note", vec![Change::Restored]));
}

#[test]
fn emptied_from_the_trash_is_deleted_with_the_head_title() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Old note");
    object::object_delete(&ctx, &id).unwrap();
    commit(&ctx);
    for entry in trash_entries(&ctx, &id) {
        std::fs::remove_dir_all(entry).unwrap();
    }
    let o = only_object(&ctx);
    assert_eq!((o.title.as_str(), o.changes), ("Old note", vec![Change::Deleted]));
}

/// A second trash entry of `uuid`, newer than every other, copied from
/// `entry` with its title changed to `title`.
fn copy_trash_entry(ctx: &CerboContext, entry: &Path, uuid: &str, title: &str, old_title: &str) -> PathBuf {
    let copy = layout::trash_dir(root(ctx)).join(format!("29991231T235959.000000Z-{uuid}"));
    std::fs::create_dir_all(&copy).unwrap();
    for file in std::fs::read_dir(entry).unwrap().flatten() {
        let bytes = std::fs::read(file.path()).unwrap();
        let bytes = if file.file_name() == layout::META_FILE {
            String::from_utf8(bytes).unwrap().replace(old_title, title).into_bytes()
        } else {
            [bytes, b"\nOther text.\n".to_vec()].concat()
        };
        std::fs::write(copy.join(file.file_name()), bytes).unwrap();
    }
    copy
}

#[test]
fn emptying_the_newest_of_two_trash_entries_is_no_rename_or_deletion() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "First");
    object::object_delete(&ctx, &id).unwrap();
    let older = trash_entries(&ctx, &id).remove(0);
    let newer = copy_trash_entry(&ctx, &older, &id, "Second", "First");
    commit(&ctx);
    std::fs::remove_dir_all(&newer).unwrap();
    let o = only_object(&ctx);
    assert_eq!(o.uuid, id);
    assert_eq!(o.changes, vec![Change::Edited]);
    assert_eq!(o.previous_title, None);
}

#[test]
fn emptying_an_old_trash_entry_of_a_live_page_is_no_deletion() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Old note");
    object::object_delete(&ctx, &id).unwrap();
    commit(&ctx);
    // Back in the vault, with a copy of the old entry left in the trash.
    let entry = trash_entries(&ctx, &id).remove(0);
    let kept = copy_trash_entry(&ctx, &entry, &id, "Old note", "Old note");
    std::fs::rename(&kept, entry.with_file_name(format!("20000101T000000.000000Z-{id}"))).unwrap();
    cerbo_core::trash::restore(&ctx, &id).unwrap();
    assert!(layout::object_dir(root(&ctx), &id).is_dir());
    commit(&ctx);
    for entry in trash_entries(&ctx, &id) {
        std::fs::remove_dir_all(entry).unwrap();
    }
    let o = only_object(&ctx);
    assert_eq!((o.title.as_str(), o.changes), ("Old note", vec![Change::Edited]));
}

#[test]
fn created_and_trashed_before_a_commit() {
    let (_tmp, ctx) = vault();
    let id = page::page_create(&ctx, "Draft".to_string()).unwrap();
    object::object_delete(&ctx, &id).unwrap();
    let o = only_object(&ctx);
    assert_eq!((o.title.as_str(), o.changes), ("Draft", vec![Change::Created, Change::Trashed]));
}

#[test]
fn attachment_kind_and_lfs_aware_comparison() {
    let (_tmp, ctx) = vault();
    let id = object::attachment_add_bytes(&ctx, "map.png", b"\x89PNG one").unwrap();
    let o = only_object(&ctx);
    assert_eq!(o.kind, ObjectKind::Attachment);
    assert_eq!(o.title, "map.png");
    assert_eq!(o.changes, vec![Change::Created]);
    // Committed as an LFS pointer, the bytes on disk are not a change.
    commit(&ctx);
    let file = object::attachment_file_path(&ctx, &id).unwrap();
    // The same bytes written again (new modification time): still clean.
    std::fs::write(&file, b"\x89PNG one").unwrap();
    assert!(status(&ctx).is_clean(), "{:?}", status(&ctx));
    std::fs::write(&file, b"\x89PNG two").unwrap();
    let o = only_object(&ctx);
    assert_eq!((o.kind, o.changes), (ObjectKind::Attachment, vec![Change::Edited]));
}

#[test]
fn view_and_ontology_kinds() {
    let (_tmp, ctx) = vault();
    let view = object::object_create(&ctx, None, ObjectType::View, "Reading list".to_string()).unwrap();
    let onto = cerbo_core::ontology::create(&ctx, "home", Some("Home things")).unwrap();
    let s = status(&ctx);
    let kind_of = |uuid: &str| s.objects.iter().find(|o| o.uuid == uuid).map(|o| (o.kind, o.title.clone()));
    assert_eq!(kind_of(&view), Some((ObjectKind::View, "Reading list".to_string())));
    let onto_uuid = onto["uuid"].as_str().expect("ontology::create returns its uuid");
    assert_eq!(kind_of(onto_uuid), Some((ObjectKind::Ontology, "Home things".to_string())));
}

#[test]
fn root_files_are_listed_by_path_and_other_files_apart() {
    let (_tmp, ctx) = vault();
    std::fs::write(root(&ctx).join(layout::README_FILE), "# My notes\n").unwrap();
    std::fs::write(root(&ctx).join("notes.txt"), "stray").unwrap();
    let s = status(&ctx);
    assert!(s.objects.is_empty());
    assert_eq!(s.files.len(), 1, "{:?}", s.files);
    assert_eq!(s.files[0].path, "README.md");
    assert_eq!(s.files[0].change, FileChange::Created);
    assert_eq!(s.other_files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["notes.txt"]);
    commit(&ctx);
    // The stray file stays listed, and it does not make the vault unclean.
    let s = status(&ctx);
    assert!(s.is_clean());
    assert_eq!(s.other_files.len(), 1);
    std::fs::write(root(&ctx).join(layout::README_FILE), "# My notes\n\nMore.\n").unwrap();
    assert_eq!(status(&ctx).files[0].change, FileChange::Edited);
    std::fs::remove_file(root(&ctx).join(layout::README_FILE)).unwrap();
    assert_eq!(status(&ctx).files[0].change, FileChange::Deleted);
}

#[test]
fn status_changes_neither_index_nor_working_tree() {
    let (_tmp, ctx) = vault();
    let id = committed_page(&ctx, "Berlin trip");
    page::page_write(&ctx, id, "# Berlin trip\n\nTrains.\n".to_string()).unwrap();
    let git_dir = git::open(root(&ctx)).unwrap().git_dir().to_path_buf();
    let index = std::fs::read(git_dir.join("index")).unwrap();
    let _ = status(&ctx);
    assert_eq!(std::fs::read(git_dir.join("index")).unwrap(), index);
}
