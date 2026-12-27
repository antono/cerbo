//! Background fetch (change `add-vault-git`, tasks 8.1–8.2; spec `vault-git`,
//! "Background fetch", "Notify about remote changes"). Remotes are local bare
//! repositories; no network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::{self, fetch, GitError};
use cerbo_core::{layout, state, CerboContext};
use git2::{Repository, Signature};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";
const PAGE: &str = "7f3a9c1e-0000-4000-8000-000000000137";

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

fn url(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// An empty bare repository `<tmp>/srv/notes.git` whose HEAD is `main`.
fn bare(tmp: &Path) -> PathBuf {
    let path = tmp.join("srv").join("notes.git");
    let repo = Repository::init_bare(&path).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    path
}

/// A flat vault with one page at `<tmp>/<name>`, git-backed, pushed to `bare`.
fn pushed_vault(tmp: &Path, name: &str, bare: &Path) -> PathBuf {
    let root = tmp.join(name);
    let object = layout::object_dir(&root, PAGE);
    std::fs::create_dir_all(&object).unwrap();
    std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    std::fs::write(object.join(layout::PAGE_FILE), "# Berlin trip\n").unwrap();
    std::fs::write(object.join(layout::META_FILE), "<urn:x> <urn:y> \"Berlin trip\" .\n").unwrap();
    git::init(&root, Some(&url(bare)), &author()).unwrap();
    git::open(&root).unwrap().push(None).unwrap();
    root
}

/// A second machine: a plain git clone of `bare` at `<tmp>/<name>`.
fn clone(tmp: &Path, name: &str, bare: &Path) -> PathBuf {
    let root = tmp.join(name);
    Repository::clone(&url(bare), &root).unwrap();
    root
}

/// Change the page on `root`, commit with `subject` and push.
fn commit_and_push(root: &Path, text: &str, subject: &str) -> String {
    std::fs::write(layout::object_dir(root, PAGE).join(layout::PAGE_FILE), text).unwrap();
    let repo = git::open(root).unwrap();
    let id = repo.commit_vault_data(subject, &author()).unwrap().unwrap();
    repo.push(None).unwrap();
    id.to_string()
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

/// What a fetch must not change: files, HEAD, local branches, the index.
#[derive(Debug, PartialEq)]
struct Local {
    files: BTreeMap<String, Vec<u8>>,
    head: String,
    head_target: Option<String>,
    branches: BTreeMap<String, String>,
    index: Vec<u8>,
    fetch_head: bool,
}

fn local(root: &Path) -> Local {
    let repo = Repository::open(root).unwrap();
    let head_ref = repo.find_reference("HEAD").unwrap();
    Local {
        files: files(root),
        head: repo.head().unwrap().peel_to_commit().unwrap().id().to_string(),
        head_target: head_ref.symbolic_target().ok().flatten().map(str::to_string),
        branches: repo
            .references_glob("refs/heads/*")
            .unwrap()
            .map(|r| {
                let r = r.unwrap();
                (r.name().unwrap().to_string(), r.target().unwrap().to_string())
            })
            .collect(),
        index: std::fs::read(repo.path().join("index")).unwrap(),
        fetch_head: repo.path().join("FETCH_HEAD").exists(),
    }
}

fn remote_ref(root: &Path) -> String {
    Repository::open(root).unwrap().refname_to_id("refs/remotes/origin/main").unwrap().to_string()
}

fn machine(tmp: &Path) -> CerboContext {
    CerboContext { config_dir: tmp.join("config"), cache_dir: tmp.join("cache") }
}

// ------------------------------------------------------------------ fetch (8.1)

#[test]
fn fetch_updates_only_the_remote_tracking_refs() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let source = pushed_vault(tmp.path(), "laptop", &bare);
    let vault = clone(tmp.path(), "desktop", &bare);
    // An uncommitted local edit stays as it is too.
    std::fs::write(layout::object_dir(&vault, PAGE).join(layout::PAGE_FILE), "# Local draft\n").unwrap();
    let before = local(&vault);
    let old_remote = remote_ref(&vault);

    commit_and_push(&source, "# Berlin trip\n\nDay 1\n", "Edit \"Berlin trip\"");
    let new_head = commit_and_push(&source, "# Berlin trip\n\nDay 1\nDay 2\n", "Edit \"Berlin trip\" again");

    let report = fetch::fetch(&vault, None).unwrap().expect("the vault has an origin");
    assert_eq!(local(&vault), before, "fetch changed the working tree, HEAD, a branch or the index");
    assert_ne!(remote_ref(&vault), old_remote);
    assert_eq!(remote_ref(&vault), new_head);
    assert_eq!(report.branch.as_deref(), Some("main"));
    assert_eq!(report.remote_head.as_deref(), Some(new_head.as_str()));
    let ahead = report.ahead.expect("the remote is ahead");
    assert_eq!(ahead.count, 2);
    assert_eq!(ahead.head, new_head);
    assert_eq!(ahead.branch, "main");
    assert_eq!(ahead.subjects, vec!["Edit \"Berlin trip\" again", "Edit \"Berlin trip\""]);
    assert_eq!(fetch::remote_ahead(&vault).unwrap(), Some(ahead));
}

#[test]
fn fetch_fetches_no_tags() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let source = pushed_vault(tmp.path(), "laptop", &bare);
    let vault = clone(tmp.path(), "desktop", &bare);
    let head = commit_and_push(&source, "# Tagged\n", "Tagged");
    let src = Repository::open(&source).unwrap();
    src.tag_lightweight("v137", &src.find_object(git2::Oid::from_str(&head).unwrap(), None).unwrap(), false).unwrap();
    src.find_remote("origin").unwrap().push(&["refs/tags/v137:refs/tags/v137"], None).unwrap();

    fetch::fetch(&vault, None).unwrap();
    assert!(Repository::open(&vault).unwrap().find_reference("refs/tags/v137").is_err());
}

#[test]
fn nothing_ahead_when_the_local_branch_has_the_remote_head() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let vault = pushed_vault(tmp.path(), "laptop", &bare);

    let report = fetch::fetch(&vault, None).unwrap().unwrap();
    assert_eq!(report.ahead, None);
    // Local commits the remote lacks are not "remote ahead" either.
    std::fs::write(layout::object_dir(&vault, PAGE).join(layout::PAGE_FILE), "# Local\n").unwrap();
    git::open(&vault).unwrap().commit_vault_data("Local", &author()).unwrap();
    assert_eq!(fetch::fetch(&vault, None).unwrap().unwrap().ahead, None);
}

/// The lock file git takes to update `origin/main`.
fn remote_ref_lock(root: &Path) -> PathBuf {
    root.join(".git/refs/remotes/origin/main.lock")
}

#[test]
fn a_fetch_waits_for_another_one_to_release_the_ref() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let source = pushed_vault(tmp.path(), "laptop", &bare);
    let vault = clone(tmp.path(), "desktop", &bare);
    let new_head = commit_and_push(&source, "# Day 1\n", "Day 1");

    let lock = remote_ref_lock(&vault);
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "").unwrap();
    let other = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        std::fs::remove_file(lock).unwrap();
    });
    let report = fetch::fetch(&vault, None).unwrap().unwrap();
    other.join().unwrap();
    assert_eq!(report.remote_head.as_deref(), Some(new_head.as_str()));
    assert_eq!(remote_ref(&vault), new_head);
}

#[test]
fn a_lock_that_stays_fails_the_fetch_and_is_kept() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let source = pushed_vault(tmp.path(), "laptop", &bare);
    let vault = clone(tmp.path(), "desktop", &bare);
    commit_and_push(&source, "# Day 1\n", "Day 1");
    let old_remote = remote_ref(&vault);

    let lock = remote_ref_lock(&vault);
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "").unwrap();
    let error = fetch::fetch(&vault, None).unwrap_err().to_string();
    assert!(error.contains("main.lock"), "{error}");
    assert!(lock.exists(), "the lock belongs to someone else");
    assert_eq!(remote_ref(&vault), old_remote);
}

#[test]
fn fetches_at_the_same_moment_all_succeed() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let source = pushed_vault(tmp.path(), "laptop", &bare);
    let vault = clone(tmp.path(), "desktop", &bare);
    for round in 0..10 {
        let new_head = commit_and_push(&source, &format!("# Round {round}\n"), "Round");
        let start = std::sync::Barrier::new(4);
        std::thread::scope(|scope| {
            let all: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        fetch::fetch(&vault, None)
                    })
                })
                .collect();
            for one in all {
                one.join().unwrap().unwrap();
            }
        });
        assert_eq!(remote_ref(&vault), new_head);
    }
}

#[test]
fn a_vault_without_origin_is_not_fetched() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("solo");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    git::init(&root, None, &author()).unwrap();
    assert_eq!(fetch::fetch(&root, None).unwrap(), None);
    assert_eq!(fetch::fetch_background(&root).unwrap(), None);
}

#[test]
fn a_vault_that_is_not_git_backed_is_refused() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("plain");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    assert!(matches!(fetch::fetch(&root, None), Err(GitError::NotARepository(_))));
}

#[test]
fn an_unreachable_remote_fails_and_changes_nothing() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    pushed_vault(tmp.path(), "laptop", &bare);
    let vault = clone(tmp.path(), "desktop", &bare);
    let before = local(&vault);
    let old_remote = remote_ref(&vault);
    std::fs::rename(&bare, tmp.path().join("gone.git")).unwrap();

    assert!(fetch::fetch_background(&vault).is_err());
    assert_eq!(local(&vault), before);
    assert_eq!(remote_ref(&vault), old_remote);
}

#[test]
fn a_detached_head_is_left_detached() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let source = pushed_vault(tmp.path(), "laptop", &bare);
    let vault = clone(tmp.path(), "desktop", &bare);
    let repo = Repository::open(&vault).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap().id();
    repo.set_head_detached(head).unwrap();
    let before = local(&vault);
    commit_and_push(&source, "# Moved on\n", "Moved on");

    let report = fetch::fetch(&vault, None).unwrap().unwrap();
    assert_eq!(local(&vault), before);
    assert!(Repository::open(&vault).unwrap().head_detached().unwrap());
    assert_eq!(report.ahead.map(|a| a.count), Some(1));
}

#[test]
fn fetch_interval_comes_from_cerbo_toml() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let set = |text: &str| std::fs::write(layout::config_file(root), format!("id = \"{VAULT_ID}\"\n{text}")).unwrap();
    set("");
    assert_eq!(fetch::fetch_interval_minutes(root), 15);
    set("[git]\nfetch_interval_minutes = 0\n");
    assert_eq!(fetch::fetch_interval_minutes(root), 0);
    set("[git]\nfetch_interval_minutes = 137\n");
    assert_eq!(fetch::fetch_interval_minutes(root), 137);
    set("[git]\nfetch_interval_minutes = -1\n");
    assert_eq!(fetch::fetch_interval_minutes(root), 15);
    set("[git]\nfetch_interval_minutes = \"often\"\n");
    assert_eq!(fetch::fetch_interval_minutes(root), 15);
}

// ---------------------------------------------------------- announcement (8.2)

#[test]
fn a_remote_head_is_announced_once() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let head = "1111111111111111111111111111111111111137";
    let next = "2222222222222222222222222222222222222137";

    assert!(!fetch::is_announced(&ctx, VAULT_ID, head));
    fetch::record_announced(&ctx, VAULT_ID, head).unwrap();
    assert!(fetch::is_announced(&ctx, VAULT_ID, head));
    assert!(!fetch::is_announced(&ctx, "another-vault", head));
    assert!(!fetch::is_announced(&ctx, VAULT_ID, next), "a new remote head is announced again");
    fetch::record_announced(&ctx, VAULT_ID, next).unwrap();
    assert!(fetch::is_announced(&ctx, VAULT_ID, next));
    assert!(!fetch::is_announced(&ctx, VAULT_ID, head));
}

#[test]
fn announcement_and_fetch_time_keep_the_rest_of_state_toml() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let mut st = state::State { active_vault_id: Some(VAULT_ID.into()), ..Default::default() };
    st.vault_states.entry(VAULT_ID.into()).or_default().last_open_page = Some(PAGE.into());
    state::save_state(&ctx, &st).unwrap();

    fetch::record_announced(&ctx, VAULT_ID, "abc").unwrap();
    let at = chrono::DateTime::parse_from_rfc3339("2026-12-05T13:07:00Z").unwrap().to_utc();
    fetch::record_fetched(&ctx, VAULT_ID, at).unwrap();

    let st = state::load_state(&ctx).unwrap();
    assert_eq!(st.active_vault_id.as_deref(), Some(VAULT_ID));
    let vault = &st.vault_states[VAULT_ID];
    assert_eq!(vault.last_open_page.as_deref(), Some(PAGE));
    assert_eq!(vault.git_announced_head.as_deref(), Some("abc"));
    assert_eq!(fetch::last_fetched(&ctx, VAULT_ID).as_deref(), Some("2026-12-05T13:07:00Z"));
}

#[test]
fn an_unreadable_state_file_counts_as_nothing_announced() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    std::fs::create_dir_all(&ctx.cache_dir).unwrap();
    std::fs::write(ctx.cache_dir.join("state.toml"), "not = = toml\n").unwrap();
    assert!(!fetch::is_announced(&ctx, VAULT_ID, "abc"));
    assert!(fetch::record_announced(&ctx, VAULT_ID, "abc").is_err(), "a broken state file is not overwritten");
    assert_eq!(std::fs::read_to_string(ctx.cache_dir.join("state.toml")).unwrap(), "not = = toml\n");
}
