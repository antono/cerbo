//! Manual sync, Turtle merge, conflicts, resolve and abort (change
//! `add-vault-git`, tasks 8.4–8.5; spec `vault-git` "Manual sync", "Pushed
//! history is kept", "Triple-level merge of Turtle files", "Conflicts stop
//! sync"; spec `vault-git-commit-message` "Merge commit message"). Remotes are
//! local bare repositories; no network, no `git` program.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::credentials::MemoryStore;
use cerbo_core::git::sync::{self, SyncHooks};
use cerbo_core::git::{
    self, Choice, ConflictKind, Credentials, GitError, MergeOutcome, MergeStep, Side, SyncReport,
};
use cerbo_core::layout;
use git2::{Repository, Signature};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";
const BERLIN: &str = "7f3a9c1e-0000-4000-8000-000000000137";
const VISA: &str = "7f3a9c1e-0000-4000-8000-000000000138";
const SHOP: &str = "7f3a9c1e-0000-4000-8000-000000000139";
const ID: Option<(&str, &str)> = Some(("Test User", "test@example.com"));

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

fn creds() -> Credentials {
    Credentials::new(Ok(Arc::new(MemoryStore::new())))
}

fn url(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A page's `meta.ttl` with full IRIs.
fn meta(uuid: &str, title: &str, modified: &str, extra: &str) -> String {
    format!(
        "<cerbo:///{uuid}> a <https://schema.org/NoteDigitalDocument> ;\n    \
         <https://schema.org/name> \"{title}\" ;\n    \
         <https://schema.org/dateModified> \"{modified}\"^^<http://www.w3.org/2001/XMLSchema#dateTime>{extra} .\n"
    )
}

fn write_page(root: &Path, uuid: &str, title: &str, text: &str, modified: &str) {
    let dir = layout::object_dir(root, uuid);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(layout::PAGE_FILE), text).unwrap();
    std::fs::write(dir.join(layout::META_FILE), meta(uuid, title, modified, "")).unwrap();
}

fn page_text(root: &Path, uuid: &str) -> String {
    std::fs::read_to_string(layout::object_dir(root, uuid).join(layout::PAGE_FILE)).unwrap()
}

fn meta_text(root: &Path, uuid: &str) -> String {
    std::fs::read_to_string(layout::object_dir(root, uuid).join(layout::META_FILE)).unwrap()
}

/// Move a page to the trash, as Cerbo's trash does.
fn trash(root: &Path, uuid: &str) -> PathBuf {
    let entry = layout::trash_dir(root).join(format!("20261205T101010.123456Z-{uuid}"));
    std::fs::create_dir_all(layout::trash_dir(root)).unwrap();
    std::fs::rename(layout::object_dir(root, uuid), &entry).unwrap();
    entry
}

/// Two machines on one bare repository: `laptop` (the vault under test) and
/// `desktop` (another machine), both holding the pages Berlin trip, Visa and
/// Shopping.
struct Setup {
    _tmp: TempDir,
    bare: PathBuf,
    laptop: PathBuf,
    desktop: PathBuf,
}

fn setup() -> Setup {
    let tmp = TempDir::new().unwrap();
    let bare = tmp.path().join("srv").join("notes.git");
    Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
    let laptop = tmp.path().join("laptop");
    std::fs::create_dir_all(&laptop).unwrap();
    std::fs::write(layout::config_file(&laptop), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    write_page(&laptop, BERLIN, "Berlin trip", "day one\nday two\nday three\n", "2026-12-01T10:00:00Z");
    write_page(&laptop, VISA, "Visa", "apply\n", "2026-12-01T10:00:00Z");
    write_page(&laptop, SHOP, "Shopping", "milk\n", "2026-12-01T10:00:00Z");
    git::init(&laptop, Some(&url(&bare)), &author()).unwrap();
    git::open(&laptop).unwrap().push(None).unwrap();
    let desktop = tmp.path().join("desktop");
    Repository::clone(&url(&bare), &desktop).unwrap();
    Setup { _tmp: tmp, bare, laptop, desktop }
}

/// Commit everything on `root` with `subject` (no push).
fn commit(root: &Path, subject: &str) -> String {
    git::open(root).unwrap().commit_vault_data(subject, &author()).unwrap().unwrap().to_string()
}

fn commit_and_push(root: &Path, subject: &str) -> String {
    let id = commit(root, subject);
    git::open(root).unwrap().push(None).unwrap();
    id
}

fn run(root: &Path) -> Result<SyncReport, GitError> {
    sync::sync(root, &mut creds(), ID, SyncHooks::default())
}

fn head(root: &Path) -> git2::Oid {
    Repository::open(root).unwrap().head().unwrap().peel_to_commit().unwrap().id()
}

fn remote_head(bare: &Path) -> git2::Oid {
    Repository::open_bare(bare).unwrap().refname_to_id("refs/heads/main").unwrap()
}

fn head_message(root: &Path) -> String {
    Repository::open(root).unwrap().head().unwrap().peel_to_commit().unwrap().message().unwrap().to_string()
}

/// Every file under `root` except the git directory, with its bytes.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .filter_entry(|e| e.file_name() != ".git")
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().is_file())
        .map(|e| (e.path().strip_prefix(root).unwrap().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap()))
        .collect()
}

fn is_clean(root: &Path) -> bool {
    git::open(root).unwrap().status().unwrap().is_clean()
}

fn conflicts(step: &MergeStep) -> &[git::Conflict] {
    match step {
        MergeStep::Conflicts { conflicts, .. } => conflicts,
        other => panic!("expected conflicts, got {other:?}"),
    }
}

// ------------------------------------------------------------------ 8.4

#[test]
fn sync_refuses_uncommitted_changes_before_fetching() {
    let s = setup();
    std::fs::write(layout::object_dir(&s.desktop, VISA).join(layout::PAGE_FILE), "apply\npay\n").unwrap();
    commit_and_push(&s.desktop, "Edit Visa");
    let before_ref = Repository::open(&s.laptop).unwrap().refname_to_id("refs/remotes/origin/main").unwrap();

    std::fs::write(layout::object_dir(&s.laptop, BERLIN).join(layout::PAGE_FILE), "draft\n").unwrap();
    let err = run(&s.laptop).unwrap_err();
    assert!(matches!(err, GitError::Uncommitted { objects: 1, files: 0 }), "{err:?}");
    assert!(err.to_string().contains("commit first"), "{err}");
    let after_ref = Repository::open(&s.laptop).unwrap().refname_to_id("refs/remotes/origin/main").unwrap();
    assert_eq!(before_ref, after_ref, "nothing was fetched");
    assert_eq!(page_text(&s.laptop, VISA), "apply\n", "nothing was merged");
    assert_eq!(page_text(&s.laptop, BERLIN), "draft\n");
}

#[test]
fn sync_fast_forwards_and_pushes_nothing() {
    let s = setup();
    std::fs::write(layout::object_dir(&s.desktop, VISA).join(layout::PAGE_FILE), "apply\npay\n").unwrap();
    write_page(&s.desktop, "7f3a9c1e-0000-4000-8000-000000000140", "Packing list", "socks\n", "2026-12-02T10:00:00Z");
    let remote = commit_and_push(&s.desktop, "Create Packing list; edit Visa");

    let report = run(&s.laptop).unwrap();
    match &report.step {
        MergeStep::Merged { outcome, remote_commits, merge_commit, needs_push, head: h, .. } => {
            assert_eq!(*outcome, MergeOutcome::FastForward);
            assert_eq!(*remote_commits, 1);
            assert_eq!(*merge_commit, None);
            assert!(!needs_push);
            assert_eq!(h, &remote);
        }
        other => panic!("{other:?}"),
    }
    assert!(report.pushed.is_none(), "a fast-forward pushes nothing");
    assert_eq!(head(&s.laptop).to_string(), remote);
    assert_eq!(remote_head(&s.bare).to_string(), remote);
    assert_eq!(page_text(&s.laptop, VISA), "apply\npay\n");
    assert_eq!(page_text(&s.laptop, "7f3a9c1e-0000-4000-8000-000000000140"), "socks\n");
    assert!(is_clean(&s.laptop));

    // Nothing new: up to date, nothing pushed.
    let again = run(&s.laptop).unwrap();
    assert!(matches!(again.step, MergeStep::Merged { outcome: MergeOutcome::UpToDate, needs_push: false, .. }));
    assert!(again.pushed.is_none());
}

#[test]
fn sync_pushes_local_commits_when_the_remote_has_nothing_new() {
    let s = setup();
    std::fs::write(layout::object_dir(&s.laptop, VISA).join(layout::PAGE_FILE), "apply\npay\n").unwrap();
    let local = commit(&s.laptop, "Edit Visa");
    let report = run(&s.laptop).unwrap();
    assert!(matches!(report.step, MergeStep::Merged { outcome: MergeOutcome::UpToDate, needs_push: true, .. }));
    assert_eq!(report.pushed.as_ref().unwrap().commit, local);
    assert_eq!(remote_head(&s.bare).to_string(), local);
}

#[test]
fn both_sides_with_commits_merge_into_a_pushed_merge_commit() {
    let s = setup();
    std::fs::write(layout::object_dir(&s.desktop, VISA).join(layout::PAGE_FILE), "apply\npay\n").unwrap();
    let remote = commit_and_push(&s.desktop, "Edit Visa");
    std::fs::write(layout::object_dir(&s.laptop, SHOP).join(layout::PAGE_FILE), "milk\nbread\n").unwrap();
    let local = commit(&s.laptop, "Edit Shopping");

    let report = run(&s.laptop).unwrap();
    let merge = match &report.step {
        MergeStep::Merged { outcome: MergeOutcome::Merged, merge_commit: Some(c), remote_commits: 1, .. } => c.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(report.pushed.as_ref().unwrap().commit, merge);
    assert_eq!(remote_head(&s.bare).to_string(), merge);
    let repo = Repository::open(&s.laptop).unwrap();
    let commit = repo.find_commit(head(&s.laptop)).unwrap();
    let parents: Vec<String> = commit.parent_ids().map(|p| p.to_string()).collect();
    assert_eq!(parents, vec![local, remote]);
    let message = head_message(&s.laptop);
    assert!(message.starts_with("Merge 1 remote commit into main\n\n"), "{message}");
    assert!(message.contains("Cerbo-Trigger: sync\n"), "{message}");
    // Only the object the merge brought (differs from the local parent).
    assert!(message.contains(&format!("Cerbo-Object: page {VISA} edited \"Visa\"\n")), "{message}");
    assert!(!message.contains(SHOP), "{message}");
    assert_eq!(page_text(&s.laptop, VISA), "apply\npay\n");
    assert_eq!(page_text(&s.laptop, SHOP), "milk\nbread\n");
    assert!(is_clean(&s.laptop));
    // A stray file is never in the way.
    std::fs::write(s.laptop.join("notes.txt"), "mine\n").unwrap();
    assert!(run(&s.laptop).is_ok());
}

#[test]
fn turtle_files_edited_on_both_sides_merge_as_triples() {
    let s = setup();
    // Desktop renames the page and edits it later; laptop adds a type.
    let desktop_meta = meta(BERLIN, "Berlin 2027", "2026-12-03T12:00:00Z", "");
    std::fs::write(layout::object_dir(&s.desktop, BERLIN).join(layout::META_FILE), &desktop_meta).unwrap();
    commit_and_push(&s.desktop, "Rename Berlin trip to Berlin 2027");
    let laptop_meta = meta(BERLIN, "Berlin trip", "2026-12-02T09:00:00Z", " ;\n    a <https://schema.org/Event>");
    std::fs::write(layout::object_dir(&s.laptop, BERLIN).join(layout::META_FILE), &laptop_meta).unwrap();
    commit(&s.laptop, "Retype Berlin trip");

    let report = run(&s.laptop).unwrap();
    assert!(matches!(report.step, MergeStep::Merged { outcome: MergeOutcome::Merged, .. }), "{report:?}");
    let merged = meta_text(&s.laptop, BERLIN);
    let triples = cerbo_core::rdf::parse(&merged).unwrap();
    let has = |needle: &str| triples.iter().any(|t| t.to_string().contains(needle));
    assert!(has("\"Berlin 2027\""), "{merged}");
    assert!(!has("\"Berlin trip\""), "{merged}");
    assert!(has("<https://schema.org/Event>"), "{merged}");
    assert!(has("2026-12-03T12:00:00Z"), "the later dateModified: {merged}");
    assert!(!has("2026-12-02T09:00:00Z"), "{merged}");
    assert!(is_clean(&s.laptop));
}

/// Both machines add a row to the same table (spec `database-editing`,
/// "Tables merge by row in sync"): no conflict, both rows kept.
#[test]
fn rows_added_to_a_table_on_both_sides_merge_without_a_conflict() {
    let s = setup();
    const DB: &str = "db000137-0000-4000-8000-000000000137";
    let table = |root: &Path| layout::object_dir(root, DB).join("tables").join("books.csv");
    let write = |root: &Path, text: &str| {
        let dir = layout::object_dir(root, DB);
        std::fs::create_dir_all(dir.join("tables")).unwrap();
        std::fs::write(dir.join(layout::META_FILE), meta(DB, "Library", "2026-12-01T10:00:00Z", "")).unwrap();
        std::fs::write(table(root), text).unwrap();
    };
    write(&s.laptop, "id,title\n01,Solaris\n");
    commit_and_push(&s.laptop, "Add Library");
    // The desktop takes the table first.
    run(&s.desktop).unwrap();
    write(&s.desktop, "id,title\n01,Solaris\n03,Eden\n");
    commit_and_push(&s.desktop, "Add Eden");
    write(&s.laptop, "id,title\n01,Solaris\n02,Dune\n");
    commit(&s.laptop, "Add Dune");

    let report = run(&s.laptop).unwrap();
    assert!(matches!(report.step, MergeStep::Merged { outcome: MergeOutcome::Merged, .. }), "{report:?}");
    assert_eq!(std::fs::read_to_string(table(&s.laptop)).unwrap(), "id,title\n01,Solaris\n02,Dune\n03,Eden\n");
    assert!(is_clean(&s.laptop));
    // Committed as text, not as an LFS pointer.
    let repo = Repository::open(&s.laptop).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let entry = tree.get_path(Path::new(&format!("vault/{DB}/tables/books.csv"))).unwrap();
    let blob = repo.find_blob(entry.id()).unwrap();
    assert!(blob.content().starts_with(b"id,title"), "{:?}", String::from_utf8_lossy(blob.content()));
}

/// Two machines move different cards of one canvas (spec `canvas-object`,
/// "Canvases merge by card in sync"): no conflict, both moves kept.
#[test]
fn cards_moved_on_a_canvas_on_both_sides_merge_without_a_conflict() {
    let s = setup();
    const BOARD: &str = "ca000137-0000-4000-8000-000000000137";
    let file = |root: &Path| layout::object_dir(root, BOARD).join("canvas.json");
    let write = |root: &Path, a: (i32, i32), b: (i32, i32)| {
        let dir = layout::object_dir(root, BOARD);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(layout::META_FILE), meta(BOARD, "Board", "2026-12-01T10:00:00Z", "")).unwrap();
        let card = |id: &str, (x, y): (i32, i32)| {
            format!(r#"{{"id":"{id}","type":"text","x":{x},"y":{y},"width":250,"height":60,"text":"{id}"}}"#)
        };
        let text = format!(
            "{{\n\"nodes\": [\n{},\n{}\n],\n\"edges\": [\n{{\"id\":\"e1\",\"fromNode\":\"a\",\"toNode\":\"b\"}}\n]\n}}\n",
            card("a", a),
            card("b", b)
        );
        std::fs::write(file(root), text).unwrap();
    };
    write(&s.laptop, (0, 0), (300, 0));
    commit_and_push(&s.laptop, "Add Board");
    run(&s.desktop).unwrap();
    write(&s.desktop, (0, 0), (300, 137));
    commit_and_push(&s.desktop, "Move b");
    write(&s.laptop, (137, 0), (300, 0));
    commit(&s.laptop, "Move a");

    let report = run(&s.laptop).unwrap();
    assert!(matches!(report.step, MergeStep::Merged { outcome: MergeOutcome::Merged, .. }), "{report:?}");
    let merged = std::fs::read_to_string(file(&s.laptop)).unwrap();
    assert!(merged.contains(r#"{"id":"a","type":"text","x":137,"y":0,"#), "{merged}");
    assert!(merged.contains(r#"{"id":"b","type":"text","x":300,"y":137,"#), "{merged}");
    assert!(is_clean(&s.laptop));
    // Committed as text, not as an LFS pointer.
    let repo = Repository::open(&s.laptop).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let entry = tree.get_path(Path::new(&format!("vault/{BOARD}/canvas.json"))).unwrap();
    assert_eq!(repo.find_blob(entry.id()).unwrap().content(), merged.as_bytes());
}

#[test]
fn a_push_rejected_once_is_retried_after_another_fetch_and_merge() {
    let s = setup();
    std::fs::write(layout::object_dir(&s.laptop, VISA).join(layout::PAGE_FILE), "apply\npay\n").unwrap();
    commit(&s.laptop, "Edit Visa");
    let desktop = s.desktop.clone();
    let mut pushes = 0;
    let mut race = || {
        pushes += 1;
        if pushes == 1 {
            std::fs::write(layout::object_dir(&desktop, SHOP).join(layout::PAGE_FILE), "milk\neggs\n").unwrap();
            commit_and_push(&desktop, "Edit Shopping");
        }
    };
    let report =
        sync::sync(&s.laptop, &mut creds(), ID, SyncHooks { before_push: Some(&mut race) }).unwrap();
    assert!(report.retried);
    assert!(matches!(report.step, MergeStep::Merged { outcome: MergeOutcome::Merged, .. }), "{report:?}");
    assert_eq!(remote_head(&s.bare), head(&s.laptop));
    assert_eq!(page_text(&s.laptop, SHOP), "milk\neggs\n");
    assert_eq!(page_text(&s.laptop, VISA), "apply\npay\n");
}

#[test]
fn a_push_rejected_twice_stops_without_forcing_and_keeps_the_local_commits() {
    let s = setup();
    std::fs::write(layout::object_dir(&s.laptop, VISA).join(layout::PAGE_FILE), "apply\npay\n").unwrap();
    let local = commit(&s.laptop, "Edit Visa");
    let desktop = s.desktop.clone();
    let mut n = 0;
    let mut race = || {
        n += 1;
        std::fs::write(layout::object_dir(&desktop, SHOP).join(layout::PAGE_FILE), format!("milk\n{n}\n")).unwrap();
        commit_and_push(&desktop, &format!("Edit Shopping {n}"));
    };
    let err = sync::sync(&s.laptop, &mut creds(), ID, SyncHooks { before_push: Some(&mut race) }).unwrap_err();
    assert!(matches!(err, GitError::PushRejected(_)), "{err:?}");
    assert!(err.to_string().contains("kept"), "{err}");
    // The remote holds the other machine's work, not ours: nothing forced.
    let bare = Repository::open_bare(&s.bare).unwrap();
    let tip = remote_head(&s.bare);
    assert_eq!(bare.find_commit(tip).unwrap().summary().unwrap(), Some("Edit Shopping 2"));
    assert!(bare.find_commit(git2::Oid::from_str(&local).unwrap()).is_err(), "our commit never reached the remote");
    // Locally the merge commits and our commit are kept.
    let repo = Repository::open(&s.laptop).unwrap();
    let mine = repo.find_commit(head(&s.laptop)).unwrap();
    assert_eq!(mine.parent_count(), 2);
    assert!(repo.graph_descendant_of(mine.id(), git2::Oid::from_str(&local).unwrap()).unwrap());
    assert!(is_clean(&s.laptop));
}

// ------------------------------------------------------------------ 8.5

/// Both machines change the same lines of Berlin trip.
fn text_conflict(s: &Setup) -> (git2::Oid, BTreeMap<String, Vec<u8>>) {
    std::fs::write(layout::object_dir(&s.desktop, BERLIN).join(layout::PAGE_FILE), "day one\nday 2 (desktop)\nday three\n")
        .unwrap();
    commit_and_push(&s.desktop, "Edit Berlin trip");
    std::fs::write(layout::object_dir(&s.laptop, BERLIN).join(layout::PAGE_FILE), "day one\nday 2 (laptop)\nday three\n")
        .unwrap();
    // The remote also brings an unrelated page edit, merged cleanly.
    commit(&s.laptop, "Edit Berlin trip");
    (head(&s.laptop), files(&s.laptop))
}

#[test]
fn a_text_conflict_stops_sync_and_abort_restores_the_vault() {
    let s = setup();
    std::fs::write(layout::object_dir(&s.desktop, VISA).join(layout::PAGE_FILE), "apply\npay\n").unwrap();
    let (before_head, before_files) = text_conflict(&s);
    let remote_before = remote_head(&s.bare);

    let report = run(&s.laptop).unwrap();
    let list = conflicts(&report.step);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].object, BERLIN);
    assert_eq!(list[0].title, "Berlin trip");
    assert_eq!(list[0].kind, ConflictKind::Text);
    assert!(report.pushed.is_none());
    assert_eq!(remote_head(&s.bare), remote_before, "nothing pushed");
    assert_eq!(head(&s.laptop), before_head, "no merge commit");
    let text = page_text(&s.laptop, BERLIN);
    assert!(text.contains("<<<<<<<") && text.contains("day 2 (desktop)") && text.contains("day 2 (laptop)"), "{text}");
    assert_eq!(page_text(&s.laptop, VISA), "apply\npay\n", "the clean part is merged in the working tree");
    let repo = git::open(&s.laptop).unwrap();
    assert!(repo.git_dir().join(git::SYNC_STATE_FILE).is_file());

    // Commit is refused while the sync waits.
    let err = repo
        .commit(&git::CommitRequest { trigger: git::Trigger::User, body: None, journal: None, fallback_identity: ID, deadline: None })
        .unwrap_err();
    assert_eq!(err, GitError::SyncInProgress);

    let aborted = repo.abort_sync().unwrap();
    assert_eq!(aborted.head, before_head.to_string());
    assert_eq!(head(&s.laptop), before_head);
    assert_eq!(files(&s.laptop), before_files, "the working tree is exactly as before sync");
    assert!(!repo.git_dir().join(git::SYNC_STATE_FILE).exists());
    assert!(is_clean(&s.laptop));
    assert_eq!(repo.abort_sync().unwrap_err(), GitError::NoSyncInProgress);
}

#[test]
fn abort_after_a_first_merge_restores_the_head_before_sync_started() {
    let s = setup();
    std::fs::write(layout::object_dir(&s.laptop, BERLIN).join(layout::PAGE_FILE), "day one\nday 2 (laptop)\nday three\n")
        .unwrap();
    let before = commit(&s.laptop, "Edit Berlin trip");
    let before_files = files(&s.laptop);
    // The first push meets a remote that moved on with a conflicting edit.
    let desktop = s.desktop.clone();
    let mut race = || {
        if !Repository::open(&desktop).unwrap().head().unwrap().peel_to_commit().unwrap().summary().unwrap().unwrap().contains("Berlin") {
            std::fs::write(layout::object_dir(&desktop, BERLIN).join(layout::PAGE_FILE), "day one\nday 2 (desktop)\nday three\n")
                .unwrap();
            commit_and_push(&desktop, "Edit Berlin trip on desktop");
        }
    };
    // The desktop also edits Visa first, so the first sync makes a merge commit.
    std::fs::write(layout::object_dir(&s.desktop, VISA).join(layout::PAGE_FILE), "apply\npay\n").unwrap();
    commit_and_push(&s.desktop, "Edit Visa");
    let report = sync::sync(&s.laptop, &mut creds(), ID, SyncHooks { before_push: Some(&mut race) }).unwrap();
    assert!(report.retried);
    assert_eq!(conflicts(&report.step).len(), 1);
    assert_ne!(head(&s.laptop).to_string(), before, "the first merge commit is local");

    git::open(&s.laptop).unwrap().abort_sync().unwrap();
    assert_eq!(head(&s.laptop).to_string(), before);
    assert_eq!(files(&s.laptop), before_files);
}

#[test]
fn a_resolved_text_conflict_is_committed_by_the_next_sync_after_a_restart() {
    let s = setup();
    text_conflict(&s);
    let report = run(&s.laptop).unwrap();
    assert_eq!(conflicts(&report.step).len(), 1);

    // A "restart": a new process reads the state again and reports the same.
    let again = run(&s.laptop).unwrap();
    assert_eq!(conflicts(&again.step), conflicts(&report.step));

    // A page written meanwhile is not part of the merge commit.
    std::fs::write(layout::object_dir(&s.laptop, SHOP).join(layout::PAGE_FILE), "milk\nwritten during the conflict\n")
        .unwrap();

    let repo = git::open(&s.laptop).unwrap();
    let wrong = repo.resolve(BERLIN, Some(ConflictKind::Title), &Choice::Ours, None).unwrap_err();
    assert!(wrong.to_string().contains("no open conflict"), "{wrong}");
    let resolved = repo
        .resolve(BERLIN, None, &Choice::Content("day one\nday 2 (both)\nday three\n".into()), Some("claude"))
        .unwrap();
    assert!(resolved.remaining.is_empty());
    assert_eq!(page_text(&s.laptop, BERLIN), "day one\nday 2 (both)\nday three\n");
    drop(repo);

    let done = run(&s.laptop).unwrap();
    let merge = match &done.step {
        MergeStep::Merged { outcome: MergeOutcome::Merged, merge_commit: Some(c), .. } => c.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(remote_head(&s.bare).to_string(), merge);
    let message = head_message(&s.laptop);
    assert!(message.starts_with("Merge 1 remote commit into main\n"), "{message}");
    assert!(message.contains(&format!("Cerbo-Resolved: {BERLIN} text edited by claude\n")), "{message}");
    assert!(message.contains("Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>"), "{message}");
    assert!(!git::open(&s.laptop).unwrap().git_dir().join(git::SYNC_STATE_FILE).exists());
    // The committed page is the resolution; the page written meanwhile is not.
    let repo = Repository::open(&s.laptop).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let blob = |rel: String| {
        let entry = tree.get_path(Path::new(&rel)).unwrap();
        String::from_utf8(repo.find_blob(entry.id()).unwrap().content().to_vec()).unwrap()
    };
    assert_eq!(blob(format!("vault/{BERLIN}/page.md")), "day one\nday 2 (both)\nday three\n");
    assert_eq!(blob(format!("vault/{SHOP}/page.md")), "milk\n");
    let status = git::open(&s.laptop).unwrap().status().unwrap();
    assert_eq!(status.objects.len(), 1, "{status:?}");
    assert_eq!(status.objects[0].uuid, SHOP);
}

#[test]
fn renamed_differently_on_both_sides_is_a_title_conflict_resolved_by_taking_theirs() {
    let s = setup();
    std::fs::write(
        layout::object_dir(&s.desktop, BERLIN).join(layout::META_FILE),
        meta(BERLIN, "Berlin 2027", "2026-12-03T12:00:00Z", ""),
    )
    .unwrap();
    commit_and_push(&s.desktop, "Rename Berlin trip to Berlin 2027");
    std::fs::write(
        layout::object_dir(&s.laptop, BERLIN).join(layout::META_FILE),
        meta(BERLIN, "Berlin winter", "2026-12-02T09:00:00Z", ""),
    )
    .unwrap();
    commit(&s.laptop, "Rename Berlin trip to Berlin winter");

    let report = run(&s.laptop).unwrap();
    let list = conflicts(&report.step);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].kind, ConflictKind::Title);
    assert_eq!(list[0].properties, vec!["https://schema.org/name".to_string()]);
    // The file stays valid Turtle, holding this machine's title meanwhile.
    let during = meta_text(&s.laptop, BERLIN);
    assert!(cerbo_core::rdf::parse(&during).is_ok(), "{during}");
    assert!(during.contains("Berlin winter"), "{during}");
    let err = git::open(&s.laptop).unwrap().resolve(BERLIN, None, &Choice::Content("x".into()), None).unwrap_err();
    assert!(err.to_string().contains("only a text conflict"), "{err}");

    git::open(&s.laptop).unwrap().resolve(BERLIN, None, &Choice::Theirs, None).unwrap();
    let after = meta_text(&s.laptop, BERLIN);
    assert!(after.contains("Berlin 2027") && !after.contains("Berlin winter"), "{after}");
    assert!(after.contains("2026-12-03T12:00:00Z"), "{after}");

    let done = run(&s.laptop).unwrap();
    assert!(done.pushed.is_some());
    let message = head_message(&s.laptop);
    assert!(message.contains(&format!("Cerbo-Resolved: {BERLIN} title theirs by user\n")), "{message}");
    assert!(message.contains(&format!("Cerbo-Object: page {BERLIN} renamed \"Berlin 2027\" was \"Berlin winter\"")), "{message}");
}

#[test]
fn trashed_on_one_side_and_edited_on_the_other_is_a_deleted_conflict() {
    // Taking the trashing side trashes the page.
    let s = setup();
    std::fs::write(layout::object_dir(&s.desktop, BERLIN).join(layout::PAGE_FILE), "day one\nday two\nday three\nday four\n")
        .unwrap();
    commit_and_push(&s.desktop, "Edit Berlin trip");
    let entry = trash(&s.laptop, BERLIN);
    commit(&s.laptop, "Trash Berlin trip");

    let report = run(&s.laptop).unwrap();
    let list = conflicts(&report.step);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].kind, ConflictKind::Deleted);
    assert_eq!(list[0].deleted_on, Some(Side::Ours));
    assert_eq!(list[0].title, "Berlin trip");
    // Meanwhile the vault holds this machine's state: the page in the trash.
    assert!(!layout::object_dir(&s.laptop, BERLIN).exists());
    assert!(entry.join(layout::PAGE_FILE).is_file());

    git::open(&s.laptop).unwrap().resolve(BERLIN, None, &Choice::Ours, None).unwrap();
    let done = run(&s.laptop).unwrap();
    assert!(done.pushed.is_some());
    assert!(!layout::object_dir(&s.laptop, BERLIN).exists());
    assert!(entry.join(layout::PAGE_FILE).is_file());
    let message = head_message(&s.laptop);
    assert!(message.contains(&format!("Cerbo-Resolved: {BERLIN} deleted ours by user\n")), "{message}");
    assert!(is_clean(&s.laptop));
}

#[test]
fn trashed_vs_edited_can_keep_the_edited_page() {
    let s = setup();
    // This machine edits; the other trashes.
    trash(&s.desktop, BERLIN);
    commit_and_push(&s.desktop, "Trash Berlin trip");
    std::fs::write(layout::object_dir(&s.laptop, BERLIN).join(layout::PAGE_FILE), "day one\nday two\nday three\nday four\n")
        .unwrap();
    commit(&s.laptop, "Edit Berlin trip");

    let report = run(&s.laptop).unwrap();
    let list = conflicts(&report.step);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].kind, ConflictKind::Deleted);
    assert_eq!(list[0].deleted_on, Some(Side::Theirs));
    // Until resolved, the edited page stays and no trash entry appears.
    assert_eq!(page_text(&s.laptop, BERLIN), "day one\nday two\nday three\nday four\n");
    assert!(!layout::trash_dir(&s.laptop).join(format!("20261205T101010.123456Z-{BERLIN}")).exists());

    git::open(&s.laptop).unwrap().resolve(BERLIN, Some(ConflictKind::Deleted), &Choice::Ours, None).unwrap();
    run(&s.laptop).unwrap();
    assert_eq!(page_text(&s.laptop, BERLIN), "day one\nday two\nday three\nday four\n");
    assert!(!layout::trash_dir(&s.laptop).join(format!("20261205T101010.123456Z-{BERLIN}")).exists());
    assert_eq!(remote_head(&s.bare), head(&s.laptop));
    assert!(is_clean(&s.laptop));
}

#[test]
fn trashed_vs_edited_can_take_the_trash_from_the_remote() {
    let s = setup();
    let entry = trash(&s.desktop, BERLIN);
    let entry_name = entry.file_name().unwrap().to_owned();
    commit_and_push(&s.desktop, "Trash Berlin trip");
    std::fs::write(layout::object_dir(&s.laptop, BERLIN).join(layout::PAGE_FILE), "edited\n").unwrap();
    commit(&s.laptop, "Edit Berlin trip");
    run(&s.laptop).unwrap();
    git::open(&s.laptop).unwrap().resolve(BERLIN, None, &Choice::Theirs, None).unwrap();
    run(&s.laptop).unwrap();
    assert!(!layout::object_dir(&s.laptop, BERLIN).exists());
    assert!(layout::trash_dir(&s.laptop).join(&entry_name).join(layout::PAGE_FILE).is_file());
    assert!(is_clean(&s.laptop));
}

#[test]
fn resolve_and_abort_without_a_stopped_sync_fail() {
    let s = setup();
    let repo = git::open(&s.laptop).unwrap();
    assert_eq!(repo.resolve(BERLIN, None, &Choice::Ours, None).unwrap_err(), GitError::NoSyncInProgress);
    assert_eq!(repo.abort_sync().unwrap_err(), GitError::NoSyncInProgress);
}

// ------------------------------------------------------------ review fixes

/// Put a commit on the bare remote's `main` whose root tree is the current
/// one plus `extra` (name, mode, object), written as raw tree bytes, as a
/// crafted push would: libgit2's tree builder refuses names like `.git`.
fn push_crafted_tree(bare: &Path, extra: Vec<(String, String, git2::Oid)>) -> git2::Oid {
    let repo = Repository::open_bare(bare).unwrap();
    let parent = repo.find_commit(repo.refname_to_id("refs/heads/main").unwrap()).unwrap();
    let mut entries: Vec<(String, String, git2::Oid)> = parent
        .tree()
        .unwrap()
        .iter()
        .map(|e| (e.name().unwrap().to_string(), format!("{:o}", e.filemode()), e.id()))
        .collect();
    entries.extend(extra);
    // Git's order: a tree sorts as if its name ended with '/'.
    let key = |(name, mode, _): &(String, String, git2::Oid)| {
        if mode == "40000" { format!("{name}/") } else { name.clone() }
    };
    entries.sort_by_key(key);
    let mut raw = Vec::new();
    for (name, mode, id) in &entries {
        raw.extend_from_slice(format!("{mode} {name}\0").as_bytes());
        raw.extend_from_slice(id.as_bytes());
    }
    let tree_id = repo.odb().unwrap().write(git2::ObjectType::Tree, &raw).unwrap();
    let tree = repo.find_tree(tree_id).unwrap();
    let id = repo.commit(None, &author(), &author(), "Crafted\n", &tree, &[&parent]).unwrap();
    repo.reference("refs/heads/main", id, true, "crafted").unwrap();
    id
}

#[test]
fn a_remote_tree_with_a_git_directory_entry_is_refused_before_anything_is_written() {
    let s = setup();
    let repo = Repository::open_bare(&s.bare).unwrap();
    let hook = repo.blob(b"#!/bin/sh\necho owned\n").unwrap();
    let config = repo.blob(b"[core]\n\tfsmonitor = touch /tmp/owned-137\n").unwrap();
    let mut hooks = repo.treebuilder(None).unwrap();
    hooks.insert("post-checkout", hook, 0o100755).unwrap();
    let hooks_id = hooks.write().unwrap();
    drop(hooks);
    let mut dot_git = repo.treebuilder(None).unwrap();
    dot_git.insert("config", config, 0o100644).unwrap();
    dot_git.insert("hooks", hooks_id, 0o040000).unwrap();
    let dot_git_id = dot_git.write().unwrap();
    drop(dot_git);
    // Also a visible change, so the sync would fast-forward.
    let note = repo.blob(b"hello\n").unwrap();
    drop(repo);
    push_crafted_tree(&s.bare, vec![(".GIT".to_string(), "40000".to_string(), dot_git_id), ("x.txt".into(), "100644".into(), note)]);

    let git_dir = Repository::open(&s.laptop).unwrap().path().to_path_buf();
    let config_before = std::fs::read(git_dir.join("config")).unwrap();
    let before = (head(&s.laptop), files(&s.laptop));
    let err = run(&s.laptop).unwrap_err();
    assert!(err.to_string().contains("does not write"), "{err}");
    assert_eq!(std::fs::read(git_dir.join("config")).unwrap(), config_before, "the git config is untouched");
    assert!(!git_dir.join("hooks").join("post-checkout").exists());
    assert!(!s.laptop.join(".GIT").exists());
    assert_eq!((head(&s.laptop), files(&s.laptop)), before, "nothing changed");
    assert!(!git_dir.join(git::SYNC_STATE_FILE).exists(), "no sync is left open");
}

#[test]
fn abort_never_drops_a_commit_made_after_the_sync_took_its_start() {
    let s = setup();
    let start = head(&s.laptop);
    let (_, _) = text_conflict(&s);
    // The CLI took `start` before its fetch; the Berlin commit landed after.
    let c1 = head(&s.laptop);
    assert_ne!(c1, start);
    git::fetch::fetch_with(&s.laptop, &mut creds()).unwrap();
    let repo = git::open(&s.laptop).unwrap();
    let step = repo.merge_remote(Some(start), ID, None).unwrap();
    assert_eq!(conflicts(&step).len(), 1);
    let state = repo.sync_state().unwrap().unwrap();
    assert_eq!(state.pre_sync_head, c1.to_string(), "the start is the head the merge met");

    let aborted = repo.abort_sync().unwrap();
    assert_eq!(aborted.head, c1.to_string());
    assert_eq!(head(&s.laptop), c1, "the commit is kept");
    assert_eq!(page_text(&s.laptop, BERLIN), "day one\nday 2 (laptop)\nday three\n");
    assert!(is_clean(&s.laptop));
}

#[test]
fn a_stale_start_in_the_sync_state_is_not_restored_past_other_commits() {
    let s = setup();
    let start = head(&s.laptop);
    text_conflict(&s);
    let c1 = head(&s.laptop);
    let repo = git::open(&s.laptop).unwrap();
    git::fetch::fetch_with(&s.laptop, &mut creds()).unwrap();
    repo.merge_remote(None, ID, None).unwrap();
    // A sync state naming an older start (written by hand or by an old run).
    let path = repo.git_dir().join(git::SYNC_STATE_FILE);
    let text = std::fs::read_to_string(&path).unwrap().replace(&c1.to_string(), &start.to_string());
    let text = text.replacen(&format!("ours = \"{start}\""), &format!("ours = \"{c1}\""), 1);
    std::fs::write(&path, text).unwrap();
    assert_eq!(repo.sync_state().unwrap().unwrap().pre_sync_head, start.to_string());

    repo.abort_sync().unwrap();
    assert_eq!(head(&s.laptop), c1, "the user's commit is kept");
    assert_eq!(page_text(&s.laptop, BERLIN), "day one\nday 2 (laptop)\nday three\n");
}

#[cfg(unix)]
#[test]
fn a_step_that_fails_half_way_can_be_aborted() {
    use std::os::unix::fs::PermissionsExt;
    const NEW: &str = "7f3a9c1e-0000-4000-8000-000000000140";
    let s = setup();
    std::fs::write(layout::object_dir(&s.desktop, BERLIN).join(layout::PAGE_FILE), "day one\nday 2 (desktop)\nday three\n")
        .unwrap();
    write_page(&s.desktop, NEW, "Packing", "socks\n", "2026-12-01T10:00:00Z");
    commit_and_push(&s.desktop, "Edit Berlin trip, add Packing");
    let before = (head(&s.laptop), files(&s.laptop));

    // The Berlin page is written first; the new object's folder cannot be made.
    let objects = layout::objects_dir(&s.laptop);
    std::fs::set_permissions(&objects, std::fs::Permissions::from_mode(0o555)).unwrap();
    let err = run(&s.laptop);
    std::fs::set_permissions(&objects, std::fs::Permissions::from_mode(0o755)).unwrap();
    let err = err.unwrap_err();
    assert!(err.to_string().contains("cannot create"), "{err}");
    assert_eq!(page_text(&s.laptop, BERLIN), "day one\nday 2 (desktop)\nday three\n", "half-way");

    let repo = git::open(&s.laptop).unwrap();
    let state = repo.sync_state().unwrap().expect("the sync state was written first");
    assert!(state.updating);
    let again = run(&s.laptop).unwrap_err();
    assert!(again.to_string().contains("cerbo git abort"), "{again}");
    let commit = repo
        .commit(&git::CommitRequest { trigger: git::Trigger::User, body: None, journal: None, fallback_identity: ID, deadline: None })
        .unwrap_err();
    assert_eq!(commit, GitError::SyncInProgress);

    repo.abort_sync().unwrap();
    assert_eq!((head(&s.laptop), files(&s.laptop)), before, "abort restored the vault");
    assert!(is_clean(&s.laptop));
    let report = run(&s.laptop).unwrap();
    assert!(matches!(report.step, MergeStep::Merged { outcome: MergeOutcome::FastForward, .. }), "{report:?}");
    assert_eq!(page_text(&s.laptop, NEW), "socks\n");
}

#[test]
fn sync_refuses_to_overwrite_a_local_file_that_is_not_vault_data() {
    let s = setup();
    // Someone commits a non-vault file with plain git.
    std::fs::write(s.desktop.join("notes.txt"), "from the desktop\n").unwrap();
    let repo = Repository::open(&s.desktop).unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("notes.txt")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().unwrap().peel_to_commit().unwrap();
    repo.commit(Some("HEAD"), &author(), &author(), "Add notes\n", &tree, &[&parent]).unwrap();
    git::open(&s.desktop).unwrap().push(None).unwrap();

    std::fs::write(s.laptop.join("notes.txt"), "mine, not committed\n").unwrap();
    let before = head(&s.laptop);
    let err = run(&s.laptop).unwrap_err();
    assert!(err.to_string().contains("notes.txt"), "{err}");
    assert_eq!(std::fs::read_to_string(s.laptop.join("notes.txt")).unwrap(), "mine, not committed\n");
    assert_eq!(head(&s.laptop), before);
    assert!(git::open(&s.laptop).unwrap().sync_state().unwrap().is_none());

    // Once it is moved away, sync goes on.
    std::fs::remove_file(s.laptop.join("notes.txt")).unwrap();
    run(&s.laptop).unwrap();
    assert_eq!(std::fs::read_to_string(s.laptop.join("notes.txt")).unwrap(), "from the desktop\n");
}

#[test]
fn an_attachment_changed_on_both_sides_takes_a_side_never_new_content() {
    let s = setup();
    let attachment = layout::object_dir(&s.laptop, BERLIN).join("map.png");
    std::fs::write(&attachment, [0x89, b'P', b'N', b'G', 1]).unwrap();
    commit_and_push(&s.laptop, "Add map");
    run(&s.desktop).unwrap();
    std::fs::write(layout::object_dir(&s.desktop, BERLIN).join("map.png"), [0x89, b'P', b'N', b'G', 2]).unwrap();
    commit_and_push(&s.desktop, "Edit map on desktop");
    std::fs::write(&attachment, [0x89, b'P', b'N', b'G', 3]).unwrap();
    commit(&s.laptop, "Edit map on laptop");

    let report = run(&s.laptop).unwrap();
    let list = conflicts(&report.step);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].paths.len(), 1);
    let repo = git::open(&s.laptop).unwrap();
    let err = repo.resolve(BERLIN, None, &Choice::Content("raw bytes".to_string()), None).unwrap_err();
    assert!(err.to_string().contains("attachment"), "{err}");
    assert_eq!(std::fs::read(&attachment).unwrap(), [0x89, b'P', b'N', b'G', 3], "nothing written");

    repo.resolve(BERLIN, None, &Choice::Theirs, None).unwrap();
    let report = run(&s.laptop).unwrap();
    assert!(matches!(report.step, MergeStep::Merged { outcome: MergeOutcome::Merged, .. }), "{report:?}");
    // Only a pointer is committed at the attachment's path.
    let head_repo = Repository::open(&s.laptop).unwrap();
    let tree = head_repo.head().unwrap().peel_to_tree().unwrap();
    let rel = format!("{}/{BERLIN}/map.png", layout::OBJECTS_DIR);
    let blob = head_repo.find_blob(tree.get_path(Path::new(&rel)).unwrap().id()).unwrap();
    assert!(blob.content().starts_with(b"version https://git-lfs.github.com/spec/v1"), "{:?}", blob.content());
    assert_eq!(std::fs::read(&attachment).unwrap(), [0x89, b'P', b'N', b'G', 2]);
}
