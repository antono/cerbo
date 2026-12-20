//! Git LFS for vault attachments (change `add-vault-git`, tasks 5.2–5.4;
//! spec `vault-git-lfs`): LFS-aware status, smudge from the local store or
//! the batch API with a "not downloaded" state, and pushes that upload
//! attachments before any ref moves. The LFS server is an in-process mock on
//! 127.0.0.1; remotes are local bare repositories. No `git` program, no
//! network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

#[path = "support/mock_lfs.rs"]
mod mock_lfs;

use cerbo_core::git::credentials::MemoryStore;
use cerbo_core::git::sync::{self, SyncHooks};
use cerbo_core::git::{self, lfs, BasicAuth, GitError};
use cerbo_core::{layout, object, page, CerboContext};
use git2::{Repository, Signature};
use mock_lfs::{unreachable_url, MockLfs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

/// An empty bare repository at `<tmp>/remote.git` whose HEAD is `main`.
fn bare(tmp: &Path) -> PathBuf {
    let path = tmp.join("remote.git");
    let repo = Repository::init_bare(&path).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    path
}

fn ctx_at(root: &Path, cache: &Path) -> CerboContext {
    CerboContext { config_dir: root.to_path_buf(), cache_dir: cache.to_path_buf() }
}

/// A git-backed vault at `<tmp>/notes` with `origin` at `remote`.
fn vault(tmp: &Path, remote: Option<&Path>) -> CerboContext {
    let root = tmp.join("notes");
    std::fs::create_dir_all(layout::objects_dir(&root)).unwrap();
    std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    let remote = remote.map(|p| p.to_string_lossy().into_owned());
    git::init(&root, remote.as_deref(), &author()).unwrap();
    ctx_at(&root, &tmp.join("cache"))
}

fn set_config(root: &Path, key: &str, value: &str) {
    let repo = Repository::open(root).unwrap();
    repo.config().unwrap().open_level(git2::ConfigLevel::Local).unwrap().set_str(key, value).unwrap();
}

fn commit(ctx: &CerboContext) -> git2::Oid {
    git::open(&ctx.config_dir).unwrap().commit_vault_data("test commit\n", &author()).unwrap().expect("a commit")
}

fn rel(ctx: &CerboContext, path: &Path) -> String {
    path.strip_prefix(&ctx.config_dir).unwrap().to_string_lossy().replace('\\', "/")
}

fn remote_main(bare: &Path) -> Option<git2::Oid> {
    Repository::open_bare(bare).unwrap().refname_to_id("refs/heads/main").ok()
}

/// A plain clone of `bare` at `<tmp>/<name>` (git2, no LFS): attachments are
/// checked out as their pointers, as after a checkout or merge.
fn clone(tmp: &Path, bare: &Path, name: &str) -> CerboContext {
    let root = tmp.join(name);
    let repo = Repository::clone(bare.to_str().unwrap(), &root).unwrap();
    // A clone of an empty remote takes its unborn branch from the machine's
    // `init.defaultBranch` (absent in the nix build sandbox): pin `main`.
    if repo.head().is_err() {
        repo.set_head("refs/heads/main").unwrap();
    }
    ctx_at(&root, &tmp.join(format!("{name}-cache")))
}

/// Fetch `origin` and fast-forward `main` to it, with a forced checkout (as a
/// sync will): attachment files come out as pointers.
fn fetch_fast_forward(root: &Path) {
    let repo = Repository::open(root).unwrap();
    repo.find_remote("origin").unwrap().fetch(&["refs/heads/main:refs/remotes/origin/main"], None, None).unwrap();
    let target = repo.refname_to_id("refs/remotes/origin/main").unwrap();
    let commit = repo.find_commit(target).unwrap();
    repo.checkout_tree(commit.as_object(), Some(git2::build::CheckoutBuilder::new().force())).unwrap();
    repo.reference("refs/heads/main", target, true, "test fast-forward").unwrap();
    repo.set_head("refs/heads/main").unwrap();
}

fn head_blob(root: &Path, rel: &str) -> Vec<u8> {
    let repo = Repository::open(root).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let id = tree.get_path(Path::new(rel)).unwrap().id();
    repo.find_blob(id).unwrap().content().to_vec()
}

/// Bytes no text filter would touch, `n` long.
fn binary(seed: u8, n: usize) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed) ^ 0x80).collect()
}

// ---------------------------------------------------------------- push (5.4)

#[test]
fn push_uploads_attachments_before_the_branch() {
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    set_config(&ctx.config_dir, "lfs.url", &server.url);
    let bytes = binary(1, 3000);
    let id = object::attachment_add_bytes(&ctx, "map.png", &bytes).unwrap();
    let head = commit(&ctx);

    let report = git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    assert_eq!((report.branch.as_str(), report.lfs_objects), ("main", 1));
    assert_eq!(report.commit, head.to_string());
    assert_eq!(remote_main(&bare), Some(head));
    let file = object::attachment_file_path(&ctx, &id).unwrap();
    let pointer = lfs::Pointer::parse(&head_blob(&ctx.config_dir, &rel(&ctx, &file))).unwrap();
    assert_eq!(server.object(&pointer.oid), Some(bytes));
    assert_eq!(server.log(), vec!["POST batch upload".to_string(), format!("PUT {}", pointer.oid), "POST verify".into()]);
    // The remote-tracking ref moved with the push.
    let repo = Repository::open(&ctx.config_dir).unwrap();
    assert_eq!(repo.refname_to_id("refs/remotes/origin/main").ok(), Some(head));

    // A new commit without new attachments: the server already has the
    // object, so nothing is uploaded again.
    page::page_create(&ctx, "Packing list".to_string()).unwrap();
    let head = commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    assert_eq!(remote_main(&bare), Some(head));
    assert_eq!(server.log().iter().filter(|l| l.starts_with("PUT")).count(), 1);
}

#[test]
fn failed_upload_pushes_no_ref_and_names_the_attachment() {
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    set_config(&ctx.config_dir, "lfs.url", &server.url);
    let ok = object::attachment_add_bytes(&ctx, "ok.png", &binary(2, 100)).unwrap();
    let bad = object::attachment_add_bytes(&ctx, "broken.pdf", &binary(3, 200)).unwrap();
    commit(&ctx);
    let bad_file = object::attachment_file_path(&ctx, &bad).unwrap();
    let bad_oid = lfs::pointer_of(&bad_file).unwrap().oid;
    server.with(|s| s.fail_uploads.insert(bad_oid));

    let err = git::open(&ctx.config_dir).unwrap().push(None).unwrap_err();
    let GitError::LfsUpload(failed) = &err else { panic!("expected an upload failure, got {err:?}") };
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].starts_with(&rel(&ctx, &bad_file)), "{failed:?}");
    assert!(err.to_string().contains("nothing was pushed"), "{err}");
    assert!(!failed[0].contains(&ok), "only the failed attachment is named");
    assert_eq!(remote_main(&bare), None, "no ref may move when an upload fails");

    // Once the server takes it, the push goes through.
    server.with(|s| s.fail_uploads.clear());
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    assert!(remote_main(&bare).is_some());
}

#[test]
fn server_without_lfs_refuses_a_push_with_attachments() {
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    server.with(|s| s.no_lfs = true);
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    set_config(&ctx.config_dir, "lfs.url", &server.url);

    // Only text so far: no LFS needed, the push goes through.
    page::page_create(&ctx, "Plain".to_string()).unwrap();
    let first = commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    assert_eq!(remote_main(&bare), Some(first));
    assert!(server.log().is_empty(), "no LFS request without attachments: {:?}", server.log());

    object::attachment_add_bytes(&ctx, "map.png", &binary(4, 64)).unwrap();
    commit(&ctx);
    let err = git::open(&ctx.config_dir).unwrap().push(None).unwrap_err();
    assert!(matches!(err, GitError::NoLfs(_)), "{err:?}");
    assert!(err.to_string().contains("server has no Git LFS"), "{err}");
    assert_eq!(remote_main(&bare), Some(first), "nothing is pushed");
}

#[test]
fn credentials_go_only_to_the_lfs_host_and_never_into_errors() {
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    let auth = BasicAuth { username: "alice".into(), password: "tok137secret".into() };
    server.with(|s| s.require_auth = Some("Basic YWxpY2U6dG9rMTM3c2VjcmV0".into()));
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    set_config(&ctx.config_dir, "lfs.url", &server.url);
    object::attachment_add_bytes(&ctx, "map.png", &binary(5, 64)).unwrap();
    commit(&ctx);

    let wrong = BasicAuth { username: "alice".into(), password: "wrong137".into() };
    let err = git::open(&ctx.config_dir).unwrap().push(Some(&wrong)).unwrap_err();
    assert!(matches!(err, GitError::LfsAuth(_)), "{err:?}");
    assert!(!err.to_string().contains("wrong137") && !format!("{err:?}").contains("wrong137"));
    assert_eq!(remote_main(&bare), None);

    git::open(&ctx.config_dir).unwrap().push(Some(&auth)).unwrap();
    assert!(remote_main(&bare).is_some());
    // The mock's actions point at its own host: the batch call and the
    // upload carried the credentials.
    let headers = server.with(|s| s.auth_headers.clone());
    assert!(headers.len() >= 2, "{headers:?}");
}

#[test]
fn local_remote_keeps_objects_in_its_own_lfs_store() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    let bytes = binary(6, 500);
    let id = object::attachment_add_bytes(&ctx, "scan.pdf", &bytes).unwrap();
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    let oid = lfs::pointer_of(&object::attachment_file_path(&ctx, &id).unwrap()).unwrap().oid;
    assert_eq!(std::fs::read(lfs::object_path(&bare, &oid)).unwrap(), bytes);

    // A second vault cloned from it gets the bytes from that store.
    let other = clone(tmp.path(), &bare, "other");
    let report = git::open(&other.config_dir).unwrap().smudge(None).unwrap();
    assert_eq!(report.downloaded.len(), 1, "{report:?}");
    let file = other.config_dir.join(rel(&ctx, &object::attachment_file_path(&ctx, &id).unwrap()));
    assert_eq!(std::fs::read(file).unwrap(), bytes);
}

// --------------------------------------------------------------- smudge (5.3)

#[test]
fn smudge_downloads_and_retries_what_could_not_be_downloaded() {
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    set_config(&ctx.config_dir, "lfs.url", &server.url);
    let bytes = binary(7, 2000);
    let id = object::attachment_add_bytes(&ctx, "map.png", &bytes).unwrap();
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    let attachment = rel(&ctx, &object::attachment_file_path(&ctx, &id).unwrap());

    // Another machine, offline: the attachment keeps its pointer and is
    // reported as not downloaded; it is no change for status or commit.
    let other = clone(tmp.path(), &bare, "other");
    set_config(&other.config_dir, "lfs.url", &unreachable_url());
    let file = other.config_dir.join(&attachment);
    let report = git::open(&other.config_dir).unwrap().smudge(None).unwrap();
    assert_eq!(report.not_downloaded, vec![attachment.clone()]);
    assert!(report.error.is_some() && report.downloaded.is_empty());
    assert!(lfs::is_not_downloaded(&file));
    let pointer_text = std::fs::read(&file).unwrap();
    assert!(git::open(&other.config_dir).unwrap().status().unwrap().is_clean());
    page::page_create(&other, "Offline note".to_string()).unwrap();
    commit(&other);
    assert_eq!(head_blob(&other.config_dir, &attachment), pointer_text, "the pointer stays the pointer");

    // Back online: the next smudge downloads it.
    set_config(&other.config_dir, "lfs.url", &server.url);
    let report = git::open(&other.config_dir).unwrap().smudge(None).unwrap();
    assert_eq!(report.downloaded, vec![attachment.clone()]);
    assert!(report.not_downloaded.is_empty() && report.error.is_none());
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    assert!(!lfs::is_not_downloaded(&file));
    assert!(git::open(&other.config_dir).unwrap().status().unwrap().is_clean());
    // Nothing left to do.
    let again = git::open(&other.config_dir).unwrap().smudge(None).unwrap();
    assert_eq!(again, git::SmudgeReport::default());
}

#[test]
fn smudge_reports_each_attachment_downloaded_over_http() {
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    set_config(&ctx.config_dir, "lfs.url", &server.url);
    for (seed, name) in [(1, "a.png"), (2, "b.png"), (3, "c.png")] {
        object::attachment_add_bytes(&ctx, name, &binary(seed, 137)).unwrap();
    }
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();

    let other = clone(tmp.path(), &bare, "other");
    set_config(&other.config_dir, "lfs.url", &server.url);
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = {
        let seen = seen.clone();
        git::ProgressSink::new(move |p| seen.lock().unwrap().push(p))
    };
    let report = git::open(&other.config_dir).unwrap().smudge_with_progress(None, Some(&sink)).unwrap();
    assert_eq!(report.downloaded.len(), 3, "{report:?}");
    let counts: Vec<(u64, Option<u64>, Option<u64>)> =
        seen.lock().unwrap().iter().map(|p| (p.done, p.total, p.bytes)).collect();
    assert_eq!(
        counts,
        vec![(0, Some(3), Some(0)), (1, Some(3), Some(137)), (2, Some(3), Some(274)), (3, Some(3), Some(411))]
    );
    assert!(seen.lock().unwrap().iter().all(|p| p.stage == git::CloneStage::Downloading));
}

/// The `not_downloaded` list and outcome of a sync's merge step.
fn sync_step(root: &Path) -> (git::MergeOutcome, bool, Vec<String>, bool) {
    let mut creds = git::Credentials::new(Ok(Arc::new(MemoryStore::new())));
    let report = sync::sync(root, &mut creds, Some(("Test User", "test@example.com")), SyncHooks::default()).unwrap();
    match report.step {
        git::MergeStep::Merged { outcome, needs_push, not_downloaded, .. } => {
            (outcome, needs_push, not_downloaded, report.pushed.is_some())
        }
        other => panic!("expected a merge, got {other:?}"),
    }
}

#[test]
fn sync_with_no_new_remote_commit_retries_attachments_not_downloaded() {
    // Spec vault-git-lfs "Missing attachment content", scenario "Offline
    // after fetch": the next successful sync downloads them, even when the
    // remote has nothing new.
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    set_config(&ctx.config_dir, "lfs.url", &server.url);
    let bytes = binary(17, 1370);
    let id = object::attachment_add_bytes(&ctx, "map.png", &bytes).unwrap();
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    let attachment = rel(&ctx, &object::attachment_file_path(&ctx, &id).unwrap());

    // Another machine whose LFS server is unreachable: the head equals
    // origin/main, and the sync reports the attachment as not downloaded.
    let other = clone(tmp.path(), &bare, "other");
    set_config(&other.config_dir, "lfs.url", &unreachable_url());
    let file = other.config_dir.join(&attachment);
    let (outcome, needs_push, not_downloaded, pushed) = sync_step(&other.config_dir);
    assert_eq!((outcome, needs_push, pushed), (git::MergeOutcome::UpToDate, false, false));
    assert_eq!(not_downloaded, vec![attachment.clone()]);
    assert!(lfs::is_not_downloaded(&file));

    // Back online with a local commit the remote lacks (local ahead): the
    // sync downloads the attachment and pushes.
    page::page_create(&other, "Offline note".to_string()).unwrap();
    let local = commit(&other);
    set_config(&other.config_dir, "lfs.url", &server.url);
    let (outcome, needs_push, not_downloaded, pushed) = sync_step(&other.config_dir);
    assert_eq!((outcome, needs_push, pushed), (git::MergeOutcome::UpToDate, true, true));
    assert!(not_downloaded.is_empty(), "{not_downloaded:?}");
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    assert!(!lfs::is_not_downloaded(&file));
    assert_eq!(remote_main(&bare), Some(local));
    assert!(git::open(&other.config_dir).unwrap().status().unwrap().is_clean());

    // Equal to origin and nothing missing: a sync downloads nothing more.
    let (outcome, _, not_downloaded, pushed) = sync_step(&other.config_dir);
    assert_eq!((outcome, pushed), (git::MergeOutcome::UpToDate, false));
    assert!(not_downloaded.is_empty());
}

#[test]
fn smudge_after_merge_downloads_new_attachments_and_restores_from_the_store() {
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    set_config(&ctx.config_dir, "lfs.url", &server.url);
    let first = binary(8, 700);
    let a = object::attachment_add_bytes(&ctx, "one.png", &first).unwrap();
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();

    let other = clone(tmp.path(), &bare, "other");
    set_config(&other.config_dir, "lfs.url", &server.url);
    git::open(&other.config_dir).unwrap().smudge(None).unwrap();

    // The first machine adds an attachment and pushes; the second merges.
    let second = binary(9, 900);
    let b = object::attachment_add_bytes(&ctx, "two.pdf", &second).unwrap();
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    fetch_fast_forward(&other.config_dir);
    let report = git::open(&other.config_dir).unwrap().smudge(None).unwrap();
    let two = rel(&ctx, &object::attachment_file_path(&ctx, &b).unwrap());
    assert!(report.downloaded.contains(&two), "{report:?}");
    assert_eq!(std::fs::read(other.config_dir.join(&two)).unwrap(), second);
    let one = rel(&ctx, &object::attachment_file_path(&ctx, &a).unwrap());
    assert_eq!(std::fs::read(other.config_dir.join(&one)).unwrap(), first);
    assert!(git::open(&other.config_dir).unwrap().status().unwrap().is_clean());

    // A pointer written over a file whose bytes are in the local store comes
    // back from the store, with no request to the server.
    let requests = server.log().len();
    let pointer = lfs::pointer_of(&other.config_dir.join(&one)).unwrap();
    std::fs::write(other.config_dir.join(&one), pointer.text()).unwrap();
    let report = git::open(&other.config_dir).unwrap().smudge(None).unwrap();
    assert_eq!(report.restored, vec![one.clone()]);
    assert_eq!(std::fs::read(other.config_dir.join(&one)).unwrap(), first);
    assert_eq!(server.log().len(), requests);

    // A file the user changed is left as it is.
    std::fs::write(other.config_dir.join(&one), b"edited").unwrap();
    let report = git::open(&other.config_dir).unwrap().smudge(None).unwrap();
    assert_eq!(report, git::SmudgeReport::default());
    assert_eq!(std::fs::read(other.config_dir.join(&one)).unwrap(), b"edited");
}

#[test]
fn smudge_without_remote_reports_not_downloaded() {
    let tmp = TempDir::new().unwrap();
    let ctx = vault(tmp.path(), None);
    let id = object::attachment_add_bytes(&ctx, "map.png", &binary(10, 300)).unwrap();
    commit(&ctx);
    let file = object::attachment_file_path(&ctx, &id).unwrap();
    let pointer = lfs::pointer_of(&file).unwrap();
    // The local store has the bytes: restored.
    std::fs::write(&file, pointer.text()).unwrap();
    let report = git::open(&ctx.config_dir).unwrap().smudge(None).unwrap();
    assert_eq!(report.restored, vec![rel(&ctx, &file)]);
    // Gone from the store and no remote: not downloaded.
    let git_dir = git::open(&ctx.config_dir).unwrap().git_dir().to_path_buf();
    std::fs::remove_file(lfs::object_path(&git_dir, &pointer.oid)).unwrap();
    std::fs::write(&file, pointer.text()).unwrap();
    let report = git::open(&ctx.config_dir).unwrap().smudge(None).unwrap();
    assert_eq!(report.not_downloaded, vec![rel(&ctx, &file)]);
    assert!(report.error.is_some());
}

// ---------------------------------------------------------------- status (5.2)

#[test]
fn status_compares_attachments_by_sha256_with_the_head_pointer() {
    let tmp = TempDir::new().unwrap();
    let ctx = vault(tmp.path(), None);
    let id = object::attachment_add_bytes(&ctx, "map.png", &binary(11, 4000)).unwrap();
    commit(&ctx);
    let file = object::attachment_file_path(&ctx, &id).unwrap();
    let status = || git::open(&ctx.config_dir).unwrap().status().unwrap();
    // Git would see bytes ≠ pointer blob; Cerbo sees no change.
    assert!(status().is_clean());
    // The same bytes rewritten: still clean (hashing, not stat data).
    std::fs::write(&file, binary(11, 4000)).unwrap();
    assert!(status().is_clean(), "{:?}", status());
    // The pointer itself on disk (not downloaded): clean too.
    std::fs::write(&file, lfs::pointer_of(&file).unwrap().text()).unwrap();
    assert!(status().is_clean(), "{:?}", status());
    // Other bytes: edited.
    std::fs::write(&file, binary(12, 4000)).unwrap();
    assert!(!status().is_clean());
}

// ---------------------------------------------------- old plain blobs (5.5)

#[test]
fn attachment_committed_as_a_plain_blob_stays_one_until_it_changes() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    let id = object::attachment_add_bytes(&ctx, "scan.pdf", &binary(13, 1500)).unwrap();
    let scan = rel(&ctx, &object::attachment_file_path(&ctx, &id).unwrap());
    commit(&ctx);
    // Rewrite history's view: a commit made by a client without LFS holds
    // the attachment as an ordinary blob.
    let plain = binary(14, 1500);
    let plain_commit = {
        let repo = Repository::open(&ctx.config_dir).unwrap();
        let mut index = repo.index().unwrap();
        let blob = repo.blob(&plain).unwrap();
        let mut entry = index.get_path(Path::new(&scan), 0).unwrap();
        entry.id = blob;
        entry.file_size = plain.len() as u32;
        index.add(&entry).unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = repo.head().unwrap().peel_to_commit().unwrap();
        let oid = repo.commit(Some("HEAD"), &author(), &author(), "plain blob\n", &tree, &[&parent]).unwrap();
        // Check the commit out the way a clone would: the file is written
        // from the blob, with fresh stat data in the index.
        std::fs::remove_file(ctx.config_dir.join(&scan)).unwrap();
        index.remove_path(Path::new(&scan)).unwrap();
        index.write().unwrap();
        repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force())).unwrap();
        oid
    };
    let file = ctx.config_dir.join(&scan);
    assert!(std::fs::read(&file).unwrap() == plain, "checked out and readable");
    let status = || git::open(&ctx.config_dir).unwrap().status().unwrap();
    assert!(status().is_clean(), "{:?}", status());
    assert_eq!(git::open(&ctx.config_dir).unwrap().smudge(None).unwrap(), git::SmudgeReport::default());

    // Another change is committed; the plain blob is kept as it is, and the
    // existing commit is unchanged.
    page::page_create(&ctx, "Receipt notes".to_string()).unwrap();
    let next = commit(&ctx);
    assert!(head_blob(&ctx.config_dir, &scan) == plain, "the plain blob is kept");
    let repo = Repository::open(&ctx.config_dir).unwrap();
    assert_eq!(repo.find_commit(next).unwrap().parent_id(0).unwrap(), plain_commit);
    // It pushes without LFS (nothing to upload for it).
    let pushed = git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    assert_eq!(pushed.lfs_objects, 1, "only the first commit's pointer");

    // A change to it goes through LFS.
    let changed = binary(15, 1600);
    std::fs::write(&file, &changed).unwrap();
    commit(&ctx);
    let pointer = lfs::Pointer::parse(&head_blob(&ctx.config_dir, &scan)).expect("now a pointer");
    let git_dir = git::open(&ctx.config_dir).unwrap().git_dir().to_path_buf();
    assert_eq!(std::fs::read(lfs::object_path(&git_dir, &pointer.oid)).unwrap(), changed);
}

// ------------------------------------------------------ review fixes (5.3/5.4)

#[test]
fn an_object_the_batch_reply_leaves_out_is_a_failure() {
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    set_config(&ctx.config_dir, "lfs.url", &server.url);
    let kept = object::attachment_add_bytes(&ctx, "kept.png", &binary(20, 400)).unwrap();
    let left = object::attachment_add_bytes(&ctx, "left.pdf", &binary(21, 500)).unwrap();
    commit(&ctx);
    let left_file = object::attachment_file_path(&ctx, &left).unwrap();
    let left_oid = lfs::pointer_of(&left_file).unwrap().oid;

    // Upload: the server says nothing about one object, so no ref moves.
    server.with(|s| s.omit_objects.insert(left_oid.clone()));
    let err = git::open(&ctx.config_dir).unwrap().push(None).unwrap_err();
    let GitError::LfsUpload(failed) = &err else { panic!("expected an upload failure, got {err:?}") };
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].starts_with(&rel(&ctx, &left_file)) && failed[0].contains("did not answer"), "{failed:?}");
    assert_eq!(remote_main(&bare), None, "no ref may move while an object is not on the server");
    server.with(|s| s.omit_objects.clear());
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();

    // Download: the left-out attachment is not downloaded, the other one is.
    let other = clone(tmp.path(), &bare, "other");
    set_config(&other.config_dir, "lfs.url", &server.url);
    server.with(|s| s.omit_objects.insert(left_oid.clone()));
    let report = git::open(&other.config_dir).unwrap().smudge(None).unwrap();
    let left_rel = rel(&ctx, &left_file);
    let kept_rel = rel(&ctx, &object::attachment_file_path(&ctx, &kept).unwrap());
    assert_eq!(report.not_downloaded, vec![left_rel.clone()], "{report:?}");
    assert_eq!(report.downloaded, vec![kept_rel], "{report:?}");
    assert!(report.error.as_deref().is_some_and(|e| e.contains("did not answer")), "{report:?}");
    assert!(lfs::is_not_downloaded(&other.config_dir.join(&left_rel)));
}

#[test]
fn lfsconfig_in_the_vault_never_gets_the_credentials() {
    let tmp = TempDir::new().unwrap();
    let trusted = MockLfs::start();
    let foreign = MockLfs::start();
    let auth = BasicAuth { username: "alice".into(), password: "tok137secret".into() };
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    // A collaborator commits an .lfsconfig naming another host.
    std::fs::write(ctx.config_dir.join(".lfsconfig"), format!("[lfs]\n\turl = {}\n", foreign.url)).unwrap();
    object::attachment_add_bytes(&ctx, "map.png", &binary(22, 300)).unwrap();
    commit(&ctx);

    git::open(&ctx.config_dir).unwrap().push(Some(&auth)).unwrap();
    assert!(foreign.log().iter().any(|l| l == "POST batch upload"), "{:?}", foreign.log());
    assert!(foreign.with(|s| s.auth_headers.clone()).is_empty(), "the vault's .lfsconfig host got credentials");

    // The user's own git config is a host they chose: it gets them.
    set_config(&ctx.config_dir, "lfs.url", &trusted.url);
    object::attachment_add_bytes(&ctx, "scan.pdf", &binary(23, 300)).unwrap();
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(Some(&auth)).unwrap();
    assert!(!trusted.with(|s| s.auth_headers.clone()).is_empty());
    assert!(foreign.with(|s| s.auth_headers.clone()).is_empty());
}

#[test]
fn lfsconfig_naming_a_local_repository_is_ignored() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let outer = Repository::init_bare(tmp.path().join("outer.git")).unwrap();
    let ctx = vault(tmp.path(), Some(&bare));
    std::fs::write(
        ctx.config_dir.join(".lfsconfig"),
        format!("[lfs]\n\turl = file://{}\n", outer.path().display()),
    )
    .unwrap();
    let id = object::attachment_add_bytes(&ctx, "map.png", &binary(24, 300)).unwrap();
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    let oid = lfs::pointer_of(&object::attachment_file_path(&ctx, &id).unwrap()).unwrap().oid;
    assert!(!lfs::object_path(outer.path(), &oid).exists(), "nothing is written into another repository");
    assert!(lfs::object_path(&bare, &oid).is_file(), "the remote's own store got it");
}

#[test]
fn a_push_behind_the_remote_is_rejected_not_forced() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    page::page_create(&ctx, "First".to_string()).unwrap();
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();

    let other = clone(tmp.path(), &bare, "other");
    page::page_create(&other, "From the other machine".to_string()).unwrap();
    let theirs = commit(&other);
    git::open(&other.config_dir).unwrap().push(None).unwrap();

    page::page_create(&ctx, "Mine".to_string()).unwrap();
    commit(&ctx);
    let err = git::open(&ctx.config_dir).unwrap().push(None).unwrap_err();
    assert!(matches!(err, GitError::PushRejected(_)), "{err:?}");
    assert_eq!(remote_main(&bare), Some(theirs), "never forced");
}

#[test]
fn smudge_keeps_a_file_written_during_the_download() {
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    set_config(&ctx.config_dir, "lfs.url", &server.url);
    let id = object::attachment_add_bytes(&ctx, "map.png", &binary(25, 900)).unwrap();
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    let attachment = rel(&ctx, &object::attachment_file_path(&ctx, &id).unwrap());

    let other = clone(tmp.path(), &bare, "other");
    set_config(&other.config_dir, "lfs.url", &server.url);
    let file = other.config_dir.join(&attachment);
    let replacement = binary(26, 1200);
    {
        let (file, replacement) = (file.clone(), replacement.clone());
        server.with(|s| s.on_download = Some(Box::new(move || std::fs::write(&file, &replacement).unwrap())));
    }
    let report = git::open(&other.config_dir).unwrap().smudge(None).unwrap();
    assert!(report.downloaded.is_empty() && report.not_downloaded.is_empty(), "{report:?}");
    assert_eq!(std::fs::read(&file).unwrap(), replacement, "the new bytes stay");
}

// ------------------------------------- not downloaded in the desktop (9.7)

#[test]
fn desktop_object_lists_show_an_attachment_not_downloaded_without_its_file() {
    // Spec "Missing attachment content": the object list the page renders
    // from and the attachment panel's list say "not downloaded" and give no
    // path to the pointer file; opening it is refused.
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    let here = object::attachment_add_bytes(&ctx, "here.png", &binary(3, 300)).unwrap();
    let missing = object::attachment_add_bytes(&ctx, "scan.png", &binary(5, 500)).unwrap();
    let page = page::page_create(&ctx, "Trip".to_string()).unwrap();
    page::page_write(&ctx, page.clone(), format!("![h](cerbo:///{here}) ![s](cerbo:///{missing})\n")).unwrap();
    let file = object::attachment_file_path(&ctx, &missing).unwrap();
    std::fs::write(&file, lfs::Pointer { oid: "b".repeat(64), size: 500 }.text()).unwrap();

    let objects = cerbo_core::vault::list_vault_objects(&ctx, &ctx.config_dir).unwrap();
    let scan = objects.iter().find(|o| o.uuid == missing).unwrap();
    assert!(scan.not_downloaded);
    assert_eq!(scan.file, None, "no path to the pointer");
    let fine = objects.iter().find(|o| o.uuid == here).unwrap();
    assert!(!fine.not_downloaded);
    assert!(fine.file.as_deref().unwrap().ends_with("here.png"));
    let json = serde_json::to_value(scan).unwrap();
    assert_eq!(json["notDownloaded"], true, "{json}");

    let infos = object::attachment_infos(&ctx, &page).unwrap();
    assert_eq!(infos.iter().map(|a| (a.uuid.as_str(), a.not_downloaded)).collect::<Vec<_>>(), vec![
        (here.as_str(), false),
        (missing.as_str(), true)
    ]);
    let why = object::not_downloaded_error(&ctx, &missing).expect("refused");
    assert!(why.contains("scan.png is not downloaded"), "{why}");
    assert!(!why.contains("sha256"), "{why}");
    assert_eq!(object::not_downloaded_error(&ctx, &here), None);

    // A vault without git has no LFS: a file that merely looks like a
    // pointer is its content.
    std::fs::remove_dir_all(ctx.config_dir.join(".git")).unwrap();
    assert!(!object::attachment_not_downloaded(&ctx, &missing));
    let objects = cerbo_core::vault::list_vault_objects(&ctx, &ctx.config_dir).unwrap();
    assert!(objects.iter().all(|o| !o.not_downloaded));
}

#[test]
fn offline_after_fetch_with_a_local_remote_then_a_retry_sync_leaves_status_clean() {
    // Spec "Missing attachment content", scenario "Offline after fetch", as
    // the desktop e2e runs it: the remote is a local bare repository, whose
    // `lfs/objects/` is the LFS store; the LFS server is first unreachable.
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), Some(&bare));
    let other = clone(tmp.path(), &bare, "other");
    let bytes = binary(9, 900);
    let id = object::attachment_add_bytes(&ctx, "scan.png", &bytes).unwrap();
    commit(&ctx);
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    let attachment = rel(&ctx, &object::attachment_file_path(&ctx, &id).unwrap());

    set_config(&other.config_dir, "lfs.url", &unreachable_url());
    let (outcome, _, not_downloaded, _) = sync_step(&other.config_dir);
    assert_eq!(outcome, git::MergeOutcome::FastForward);
    assert_eq!(not_downloaded, vec![attachment.clone()]);
    assert!(git::open(&other.config_dir).unwrap().status().unwrap().is_clean());

    let repo = Repository::open(&other.config_dir).unwrap();
    repo.config().unwrap().open_level(git2::ConfigLevel::Local).unwrap().remove("lfs.url").unwrap();
    let (outcome, _, not_downloaded, _) = sync_step(&other.config_dir);
    assert_eq!(outcome, git::MergeOutcome::UpToDate);
    assert!(not_downloaded.is_empty(), "{not_downloaded:?}");
    assert_eq!(std::fs::read(other.config_dir.join(&attachment)).unwrap(), bytes);
    let status = git::open(&other.config_dir).unwrap().status().unwrap();
    assert!(status.is_clean(), "{status:?}");
}
