//! Setting the remote (change `add-git-setup-in-vault-info`, task 1.1; spec
//! `vault-git`, "Set the remote"). Remotes are local bare repositories; no
//! network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::{self, fetch, GitError};
use cerbo_core::{layout, CerboContext};
use git2::{Repository, Signature};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";
const PAGE: &str = "7f3a9c1e-0000-4000-8000-000000000137";
const FORGE: &str = "https://forge.example/u/notes.git";
const OLD: &str = "https://old.example/u/notes.git";

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

/// A flat vault with one page at `<tmp>/notes`, not git-backed.
fn vault(tmp: &Path) -> PathBuf {
    let root = tmp.join("notes");
    let object = layout::object_dir(&root, PAGE);
    std::fs::create_dir_all(&object).unwrap();
    std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    std::fs::write(object.join(layout::PAGE_FILE), "# Berlin trip\n").unwrap();
    root
}

/// The raw `origin` URL in the vault's repository.
fn origin(root: &Path) -> Option<String> {
    let repo = Repository::open(root).unwrap();
    let url = repo.find_remote("origin").ok().and_then(|r| r.url().ok().map(str::to_string));
    url
}

/// Every ref under `refs/remotes/origin/`.
fn tracking_refs(root: &Path) -> Vec<String> {
    let repo = Repository::open(root).unwrap();
    let names = repo
        .references_glob("refs/remotes/origin/*")
        .unwrap()
        .map(|r| r.unwrap().name().unwrap().to_string())
        .collect();
    names
}

#[test]
fn a_remote_is_added_to_a_vault_without_origin_and_nothing_is_pushed() {
    let tmp = TempDir::new().unwrap();
    let root = vault(tmp.path());
    git::init(&root, None, &author()).unwrap();
    assert_eq!(git::remote_url(&root).unwrap(), None);

    let change = git::set_remote(&root, FORGE).unwrap();
    assert_eq!(change, git::RemoteChange { remote: FORGE.to_string(), changed: true, replaced: false });
    assert_eq!(origin(&root).as_deref(), Some(FORGE));
    assert_eq!(git::remote_url(&root).unwrap().as_deref(), Some(FORGE));
    assert!(tracking_refs(&root).is_empty(), "nothing was fetched");
}

#[test]
fn the_same_url_changes_nothing() {
    let tmp = TempDir::new().unwrap();
    let root = vault(tmp.path());
    git::init(&root, Some(FORGE), &author()).unwrap();
    let config = std::fs::read(root.join(".git/config")).unwrap();

    let change = git::set_remote(&root, &format!("  {FORGE} ")).unwrap();
    assert_eq!(change, git::RemoteChange { remote: FORGE.to_string(), changed: false, replaced: false });
    assert_eq!(std::fs::read(root.join(".git/config")).unwrap(), config, "the config is not rewritten");
}

#[test]
fn a_changed_url_drops_the_old_remote_tracking_refs() {
    let tmp = TempDir::new().unwrap();
    // The old remote is a local bare repository the vault was pushed to and
    // fetched from, so `refs/remotes/origin/main` exists.
    let old = tmp.path().join("srv").join("old.git");
    Repository::init_bare(&old).unwrap().set_head("refs/heads/main").unwrap();
    let root = vault(tmp.path());
    git::init(&root, Some(&old.to_string_lossy()), &author()).unwrap();
    git::open(&root).unwrap().push(None).unwrap();
    fetch::fetch(&root, None).unwrap();
    assert!(tracking_refs(&root).contains(&"refs/remotes/origin/main".to_string()));
    let head = Repository::open(&root).unwrap().head().unwrap().target().unwrap();

    let change = git::set_remote(&root, FORGE).unwrap();
    assert_eq!(change, git::RemoteChange { remote: FORGE.to_string(), changed: true, replaced: true });
    assert_eq!(origin(&root).as_deref(), Some(FORGE));
    assert!(tracking_refs(&root).is_empty(), "no ref of the old remote is left: {:?}", tracking_refs(&root));
    let repo = Repository::open(&root).unwrap();
    assert_eq!(repo.head().unwrap().target().unwrap(), head, "the local branch is untouched");
    let specs = repo.find_remote("origin").unwrap().fetch_refspecs().unwrap();
    assert_eq!(specs.get(0).unwrap(), Some("+refs/heads/*:refs/remotes/origin/*"));
}

#[test]
fn a_replaced_url_is_announced_again() {
    let tmp = TempDir::new().unwrap();
    let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
    fetch::record_announced(&ctx, VAULT_ID, "137").unwrap();
    assert!(fetch::is_announced(&ctx, VAULT_ID, "137"));
    fetch::forget_announced(&ctx, VAULT_ID).unwrap();
    assert!(!fetch::is_announced(&ctx, VAULT_ID, "137"));
    // Forgetting a vault with nothing announced is fine.
    fetch::forget_announced(&ctx, "another-vault").unwrap();
}

#[test]
fn ssh_and_user_info_urls_are_refused_and_origin_is_unchanged() {
    let tmp = TempDir::new().unwrap();
    let root = vault(tmp.path());
    git::init(&root, Some(OLD), &author()).unwrap();
    let mut bad_urls = vec!["https://token@forge.example/u/notes.git", "ssh://git:token@forge.example/u/notes.git", " "];
    if !git::ssh::SUPPORTED {
        bad_urls.extend(["git@forge.example:u/notes.git", "ssh://git@forge.example/u/notes.git"]);
    }
    for bad in bad_urls {
        let err = git::set_remote(&root, bad).unwrap_err();
        assert!(matches!(err, GitError::BadRemote(_)), "{bad}: {err:?}");
        // The same error as `cerbo git init --remote`.
        assert_eq!(err, git::check_remote_url(bad).unwrap_err());
        assert!(!err.to_string().contains("token@"), "the URL is never echoed");
        assert_eq!(origin(&root).as_deref(), Some(OLD));
    }
}

#[test]
fn an_ssh_remote_is_set_as_given_on_the_desktop() {
    if !git::ssh::SUPPORTED {
        return;
    }
    let tmp = TempDir::new().unwrap();
    let root = vault(tmp.path());
    git::init(&root, Some(OLD), &author()).unwrap();
    let change = git::set_remote(&root, "git@forge.example:u/notes.git").unwrap();
    assert!(change.changed && change.replaced);
    assert_eq!(change.remote, "git@forge.example:u/notes.git");
    assert_eq!(origin(&root).as_deref(), Some("git@forge.example:u/notes.git"));
    // The SSH user is shown: it names the account, not a secret.
    let change = git::set_remote(&root, "ssh://ann@forge.example:2222/u/notes.git").unwrap();
    assert_eq!(change.remote, "ssh://ann@forge.example:2222/u/notes.git");
}

#[test]
fn a_vault_that_is_not_git_backed_is_told_to_enable_git() {
    let tmp = TempDir::new().unwrap();
    let root = vault(tmp.path());
    let err = git::set_remote(&root, FORGE).unwrap_err();
    assert!(matches!(err, GitError::NotARepository(_)), "{err:?}");
    assert!(err.to_string().contains("enable git"), "{err}");
    assert!(!root.join(".git").exists());
    assert!(matches!(git::remote_url(&root).unwrap_err(), GitError::NotARepository(_)));
}

#[test]
fn a_stopped_sync_refuses_a_remote_change() {
    let tmp = TempDir::new().unwrap();
    let root = vault(tmp.path());
    git::init(&root, Some(OLD), &author()).unwrap();
    let git_dir = git::open(&root).unwrap().git_dir().to_path_buf();
    std::fs::write(git_dir.join(git::SYNC_STATE_FILE), "pre_sync_head = \"0\"\n").unwrap();

    assert_eq!(git::set_remote(&root, FORGE).unwrap_err(), GitError::SyncInProgress);
    assert_eq!(origin(&root).as_deref(), Some(OLD));
}
