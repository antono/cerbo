//! Credentials for git remotes (change `add-vault-git`, tasks 6.1–6.2; spec
//! `vault-git-credentials`): the token from the store, the environment or a
//! prompt goes to git (libgit2's credential callback) and to LFS alike, is
//! stored only after the operation worked, and never lands in `.git/config`
//! or an error. The git server is `git http-backend` behind an in-process
//! HTTP server on 127.0.0.1 that demands basic auth; the LFS server is the
//! in-process mock. No network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

#[path = "support/mock_git_http.rs"]
mod mock_git_http;
#[path = "support/mock_lfs.rs"]
mod mock_lfs;

use cerbo_core::git::credentials::{self, CredentialStore, KeyringStore, MemoryStore, Prompt, PromptRequest};
use cerbo_core::git::{self, Access, BasicAuth, Credentials, GitError};
use cerbo_core::{layout, object, page, CerboContext};
use git2::{Repository, Signature};
use mock_git_http::{basic, MockGitHttp};
use mock_lfs::MockLfs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";
const TOKEN: &str = "tok137secret";

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

fn auth(user: &str, token: &str) -> BasicAuth {
    BasicAuth { username: user.to_string(), password: token.to_string() }
}

/// An empty bare repository `<tmp>/srv/vault.git` on `main`.
fn bare(tmp: &Path) -> PathBuf {
    let path = tmp.join("srv").join("vault.git");
    let repo = Repository::init_bare(&path).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    path
}

/// A git-backed vault at `<tmp>/notes` with `origin` at `remote`.
fn vault(tmp: &Path, remote: &str) -> CerboContext {
    let root = tmp.join("notes");
    std::fs::create_dir_all(layout::objects_dir(&root)).unwrap();
    std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    git::init(&root, Some(remote), &author()).unwrap();
    CerboContext { config_dir: root, cache_dir: tmp.join("cache") }
}

fn set_config(root: &Path, key: &str, value: &str) {
    let repo = Repository::open(root).unwrap();
    repo.config().unwrap().open_level(git2::ConfigLevel::Local).unwrap().set_str(key, value).unwrap();
}

fn commit(ctx: &CerboContext) -> git2::Oid {
    git::open(&ctx.config_dir).unwrap().commit_vault_data("test commit\n", &author()).unwrap().expect("a commit")
}

fn remote_main(bare: &Path) -> Option<git2::Oid> {
    Repository::open_bare(bare).unwrap().refname_to_id("refs/heads/main").ok()
}

/// A prompt that answers from a list and records what it was asked.
struct Scripted {
    answers: Vec<BasicAuth>,
    asked: Arc<Mutex<Vec<PromptRequest>>>,
}

impl Prompt for Scripted {
    fn ask(&mut self, request: &PromptRequest) -> Option<BasicAuth> {
        self.asked.lock().unwrap().push(request.clone());
        if self.answers.is_empty() { None } else { Some(self.answers.remove(0)) }
    }
}

fn prompt(answers: Vec<BasicAuth>) -> (Box<dyn Prompt>, Arc<Mutex<Vec<PromptRequest>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    (Box::new(Scripted { answers, asked: asked.clone() }), asked)
}

/// A prompt that must not be used.
struct Never;

impl Prompt for Never {
    fn ask(&mut self, request: &PromptRequest) -> Option<BasicAuth> {
        panic!("asked for credentials for {}", request.origin)
    }
}

/// The OS-store adapter over keyring-core's mock store.
fn keyring() -> Arc<dyn CredentialStore> {
    Arc::new(KeyringStore::new(keyring_core::mock::Store::new().unwrap()))
}

/// `.git/config` of the vault, as text.
fn git_config(root: &Path) -> String {
    let repo = Repository::open(root).unwrap();
    std::fs::read_to_string(repo.path().join("config")).unwrap()
}

#[test]
fn push_asks_once_stores_after_success_and_lfs_gets_the_same_credentials() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let server = MockGitHttp::start(bare.parent().unwrap());
    let header = basic("ann", TOKEN);
    server.with(|s| s.require_auth = Some(header.clone()));
    let lfs = MockLfs::start();
    lfs.with(|s| s.require_auth = Some(header.clone()));
    let ctx = vault(tmp.path(), &server.url("vault.git"));
    set_config(&ctx.config_dir, "lfs.url", &lfs.url);
    object::attachment_add_bytes(&ctx, "map.png", &[0x80, 1, 2, 3, 137]).unwrap();
    let head = commit(&ctx);

    let store = keyring();
    let key = credentials::key_for_url(&server.base).unwrap();
    let (asker, asked) = prompt(vec![auth("ann", TOKEN)]);
    let mut creds = Credentials::new(Ok(store.clone())).with_prompt(asker);
    let report = git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap();

    assert_eq!(report.commit, head.to_string());
    assert_eq!(remote_main(&bare), Some(head));
    assert_eq!(
        *asked.lock().unwrap(),
        vec![PromptRequest { origin: key.clone(), access: Access::Write, rejected: false, remembered: true }]
    );
    assert_eq!(store.get(&key).unwrap(), Some(auth("ann", TOKEN)));
    // The LFS upload and the git push carried the same credentials.
    assert!(lfs.with(|s| s.auth_headers.contains(&header)));
    assert!(server.with(|s| s.auth_headers.contains(&header)));
    assert_eq!(lfs.with(|s| s.objects.len()), 1);
    // Token not in the URL: `.git/config` holds no user name or token.
    let config = git_config(&ctx.config_dir);
    assert!(!config.contains(TOKEN) && !config.contains("ann@"), "{config}");
    assert_eq!(git::open(&ctx.config_dir).unwrap().remote_url().unwrap(), Some(server.url("vault.git")));

    // The next push, in a new run, takes them from the store and never asks.
    page::page_create(&ctx, "Packing list".to_string()).unwrap();
    let head = commit(&ctx);
    let mut creds = Credentials::new(Ok(store.clone())).with_prompt(Box::new(Never));
    git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap();
    assert_eq!(remote_main(&bare), Some(head));
}

#[test]
fn wrong_token_fails_stores_nothing_and_names_write_access() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let server = MockGitHttp::start(bare.parent().unwrap());
    server.with(|s| s.require_auth = Some(basic("ann", TOKEN)));
    let ctx = vault(tmp.path(), &server.url("vault.git"));

    let store = keyring();
    let (asker, asked) = prompt(vec![auth("ann", "wrong137")]);
    let mut creds = Credentials::new(Ok(store.clone())).with_prompt(asker);
    let err = git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap_err();

    assert!(matches!(err, GitError::Auth(_)), "{err:?}");
    let message = err.to_string();
    assert!(message.contains("refused"), "{message}");
    assert!(message.contains("write access"), "{message}");
    assert!(!message.contains("wrong137") && !format!("{err:?}").contains("wrong137"), "{message}");
    assert_eq!(asked.lock().unwrap().len(), 1);
    assert_eq!(store.get(&credentials::key_for_url(&server.base).unwrap()).unwrap(), None);
    assert_eq!(remote_main(&bare), None);
}

#[test]
fn stale_stored_token_is_replaced_by_the_one_asked_for() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let server = MockGitHttp::start(bare.parent().unwrap());
    server.with(|s| s.require_auth = Some(basic("ann", TOKEN)));
    let ctx = vault(tmp.path(), &server.url("vault.git"));
    let store = keyring();
    let key = credentials::key_for_url(&server.base).unwrap();
    store.set(&key, &auth("ann", "expired")).unwrap();

    let (asker, asked) = prompt(vec![auth("ann", TOKEN)]);
    let mut creds = Credentials::new(Ok(store.clone())).with_prompt(asker);
    git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap();
    assert!(asked.lock().unwrap()[0].rejected);
    assert_eq!(store.get(&key).unwrap(), Some(auth("ann", TOKEN)));
    assert!(remote_main(&bare).is_some());
}

#[test]
fn environment_credentials_push_without_asking_and_are_not_stored() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let server = MockGitHttp::start(bare.parent().unwrap());
    server.with(|s| s.require_auth = Some(basic("ci", TOKEN)));
    let ctx = vault(tmp.path(), &server.url("vault.git"));

    let store = keyring();
    let mut creds = Credentials::new(Ok(store.clone())).with_env(Some(auth("ci", TOKEN))).with_prompt(Box::new(Never));
    git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap();
    assert!(remote_main(&bare).is_some());
    assert_eq!(store.get(&credentials::key_for_url(&server.base).unwrap()).unwrap(), None);

    // Refused environment credentials fail at once: no prompt.
    page::page_create(&ctx, "Second".to_string()).unwrap();
    commit(&ctx);
    let mut creds = Credentials::new(Ok(store)).with_env(Some(auth("ci", "bad137"))).with_prompt(Box::new(Never));
    let err = git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap_err();
    assert!(err.is_auth(), "{err:?}");
}

#[test]
fn public_remote_needs_no_credentials() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let server = MockGitHttp::start(bare.parent().unwrap());
    let ctx = vault(tmp.path(), &server.url("vault.git"));

    let store = keyring();
    let mut creds = Credentials::new(Ok(store.clone())).with_prompt(Box::new(Never));
    git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap();
    assert!(remote_main(&bare).is_some());
    assert!(server.with(|s| s.auth_headers.is_empty()));
    assert_eq!(store.get(&credentials::key_for_url(&server.base).unwrap()).unwrap(), None);
}

#[test]
fn missing_credentials_without_a_prompt_fail_with_the_hint() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let server = MockGitHttp::start(bare.parent().unwrap());
    server.with(|s| s.require_auth = Some(basic("ann", TOKEN)));
    let ctx = vault(tmp.path(), &server.url("vault.git"));

    let mut creds = Credentials::new(Ok(keyring())).with_hint("Set CERBO_GIT_USERNAME and CERBO_GIT_TOKEN");
    let err = git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap_err();
    let message = err.to_string();
    assert!(err.is_auth(), "{err:?}");
    assert!(message.contains("none were given") && message.contains("CERBO_GIT_TOKEN"), "{message}");
}

#[test]
fn logout_forgets_the_host_and_the_next_push_asks_again() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let server = MockGitHttp::start(bare.parent().unwrap());
    server.with(|s| s.require_auth = Some(basic("ann", TOKEN)));
    let ctx = vault(tmp.path(), &server.url("vault.git"));
    let store = keyring();
    let key = credentials::key_for_url(&server.base).unwrap();
    store.set(&key, &auth("ann", TOKEN)).unwrap();

    assert_eq!(credentials::forget(store.as_ref(), &server.base).unwrap(), (key.clone(), true));
    assert_eq!(store.get(&key).unwrap(), None);

    let (asker, asked) = prompt(vec![auth("ann", TOKEN)]);
    let mut creds = Credentials::new(Ok(store.clone())).with_prompt(asker);
    git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 1);
}

#[test]
fn without_a_credential_store_the_token_serves_this_run_only() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let server = MockGitHttp::start(bare.parent().unwrap());
    server.with(|s| s.require_auth = Some(basic("ann", TOKEN)));
    let lfs = MockLfs::start();
    lfs.with(|s| s.require_auth = Some(basic("ann", TOKEN)));
    let ctx = vault(tmp.path(), &server.url("vault.git"));
    set_config(&ctx.config_dir, "lfs.url", &lfs.url);
    object::attachment_add_bytes(&ctx, "map.png", &[0x80, 7, 137]).unwrap();
    commit(&ctx);

    let (asker, asked) = prompt(vec![auth("ann", TOKEN)]);
    let mut creds = Credentials::new(Err("no Secret Service on the session bus".to_string())).with_prompt(asker);
    let repo = git::open(&ctx.config_dir).unwrap();
    repo.push_with(&mut creds).unwrap();
    assert!(!asked.lock().unwrap()[0].remembered);
    assert!(creds.notes().iter().any(|n| n.contains("will not be remembered")), "{:?}", creds.notes());
    assert!(creds.notes().iter().all(|n| !n.contains(TOKEN)));
    assert_eq!(lfs.with(|s| s.objects.len()), 1);
    // Later transfers of the same run use them without asking.
    assert_eq!(creds.lookup(&server.base), Some(auth("ann", TOKEN)));
    repo.smudge_with(&mut creds).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 1);
}

#[test]
fn shown_remote_url_has_no_user_info() {
    let tmp = TempDir::new().unwrap();
    let ctx = vault(tmp.path(), "https://forge.example/u/notes.git");
    // Set by hand (Cerbo refuses such a URL): the token must still not show.
    set_config(&ctx.config_dir, "remote.origin.url", &format!("https://ann:{TOKEN}@forge.example/u/notes.git"));
    let repo = git::open(&ctx.config_dir).unwrap();
    assert_eq!(repo.remote_url_shown().unwrap().as_deref(), Some("https://forge.example/u/notes.git"));
    assert_eq!(credentials::key_for_url(&repo.remote_url().unwrap().unwrap()).as_deref(), Some("https://forge.example"));
}

#[test]
fn local_remote_gets_no_credentials() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), bare.to_str().unwrap());
    let mut creds = Credentials::new(Ok(Arc::new(MemoryStore::new()) as Arc<dyn CredentialStore>))
        .with_env(Some(auth("ci", TOKEN)))
        .with_prompt(Box::new(Never));
    git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap();
    assert!(remote_main(&bare).is_some());
}

#[test]
fn overview_lists_the_hosts_of_vault_remotes_and_what_is_stored() {
    let tmp = TempDir::new().unwrap();
    let a = vault(tmp.path(), "https://forge.example/u/notes.git");
    let b_root = tmp.path().join("b");
    std::fs::create_dir_all(layout::objects_dir(&b_root)).unwrap();
    std::fs::write(layout::config_file(&b_root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    git::init(&b_root, Some("https://Forge.Example/u/work.git"), &author()).unwrap();
    let c_root = tmp.path().join("c");
    std::fs::create_dir_all(layout::objects_dir(&c_root)).unwrap();
    std::fs::write(layout::config_file(&c_root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    git::init(&c_root, Some("https://other.example/x.git"), &author()).unwrap();
    let plain = tmp.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();

    let store = keyring();
    store.set("https://forge.example", &auth("ann", TOKEN)).unwrap();
    let vaults = vec![
        ("Notes".to_string(), a.config_dir.clone()),
        ("Work".to_string(), b_root),
        ("Other".to_string(), c_root),
        ("Plain".to_string(), plain),
    ];
    // A detached HEAD stays detached: the overview only reads.
    let detached = Repository::open(&a.config_dir).unwrap();
    let head = detached.head().unwrap().peel_to_commit().unwrap().id();
    detached.set_head_detached(head).unwrap();

    let overview = credentials::overview(&vaults, Ok(store));
    assert!(detached.head_detached().unwrap(), "the overview attached HEAD");
    assert!(overview.available);
    assert_eq!(overview.error, None);
    assert_eq!(
        overview.hosts,
        vec![
            credentials::HostCredentials { host: "https://forge.example".into(), vaults: vec!["Notes".into(), "Work".into()], stored: true },
            credentials::HostCredentials { host: "https://other.example".into(), vaults: vec!["Other".into()], stored: false },
        ]
    );
    assert!(!serde_json::to_string(&overview).unwrap().contains(TOKEN));

    let none = credentials::overview(&vaults, Err("no Secret Service".into()));
    assert!(!none.available);
    assert_eq!(none.error.as_deref(), Some("no Secret Service"));
    assert!(none.hosts.iter().all(|h| !h.stored));
}

#[test]
fn read_only_stored_token_is_refused_on_push_and_replaced_by_the_one_asked_for() {
    // Forgejo, Gitea and GitHub answer a push with a token without write
    // access with 403, not 401: that is a wrong token too.
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let server = MockGitHttp::start(bare.parent().unwrap());
    server.with(|s| {
        s.require_auth = Some(basic("ann", TOKEN));
        s.read_only = Some(basic("ann", "read137"));
    });
    let ctx = vault(tmp.path(), &server.url("vault.git"));
    let store = keyring();
    let key = credentials::key_for_url(&server.base).unwrap();
    store.set(&key, &auth("ann", "read137")).unwrap();

    // No prompt: the push fails on credentials and names write access.
    let mut creds = Credentials::new(Ok(store.clone()));
    let err = git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap_err();
    assert!(matches!(err, GitError::Auth(_)), "{err:?}");
    let message = err.to_string();
    assert!(message.contains("refused") && message.contains("write access"), "{message}");
    assert!(!format!("{err:?}").contains("read137"), "{err:?}");
    assert!(server.with(|s| s.log.iter().any(|l| l.starts_with("403 "))));
    assert_eq!(remote_main(&bare), None);

    // With a prompt: asked once (as a refusal), and the token with write
    // access replaces the stored one.
    let (asker, asked) = prompt(vec![auth("ann", TOKEN)]);
    let mut creds = Credentials::new(Ok(store.clone())).with_prompt(asker);
    git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap();
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].rejected && asked[0].access == Access::Write);
    assert_eq!(store.get(&key).unwrap(), Some(auth("ann", TOKEN)));
    assert!(remote_main(&bare).is_some());
}

#[test]
fn a_redirect_to_another_host_gets_no_credentials() {
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    // The other host serves the same repository and asks for credentials.
    let other = MockGitHttp::start(bare.parent().unwrap());
    other.with(|s| s.require_auth = Some(basic("ann", TOKEN)));
    let server = MockGitHttp::start(bare.parent().unwrap());
    let other_base = other.base.clone();
    server.with(|s| s.redirect_to = Some(other_base.clone()));
    assert_ne!(credentials::key_for_url(&server.base), credentials::key_for_url(&other_base));
    let ctx = vault(tmp.path(), &server.url("vault.git"));
    let store = keyring();
    store.set(&credentials::key_for_url(&server.base).unwrap(), &auth("ann", TOKEN)).unwrap();

    let mut creds = Credentials::new(Ok(store.clone())).with_prompt(Box::new(Never));
    let err = git::open(&ctx.config_dir).unwrap().push_with(&mut creds).unwrap_err();
    assert!(!err.is_auth(), "{err:?}");
    assert!(err.to_string().contains("redirected to another host"), "{err}");
    assert!(server.with(|s| s.log.iter().any(|l| l.starts_with("302 "))), "the server redirected");
    assert!(other.with(|s| !s.log.is_empty()), "libgit2 followed the redirect");
    assert!(other.with(|s| s.auth_headers.is_empty()), "the other host got credentials");
    assert_eq!(remote_main(&bare), None);
}

#[test]
fn a_submodule_with_a_relative_url_is_fetched_with_the_projects_remote_credentials() {
    // `.gitmodules` says `../vault.git`, the project's origin is the forge:
    // the fetch goes to `<forge>/vault.git` and the forge's stored
    // credentials go with it.
    let tmp = TempDir::new().unwrap();
    let bare = bare(tmp.path());
    let ctx = vault(tmp.path(), bare.to_str().unwrap());
    let head = Repository::open(&ctx.config_dir).unwrap().refname_to_id("HEAD").unwrap();
    git::open(&ctx.config_dir).unwrap().push(None).unwrap();
    assert_eq!(remote_main(&bare), Some(head));
    let server = MockGitHttp::start(bare.parent().unwrap());
    let header = basic("ann", TOKEN);
    server.with(|s| s.require_auth = Some(header.clone()));

    // A code project whose `notes/` is the vault, as cloned without
    // `--recursive`: registered, empty.
    let project = tmp.path().join("myproject");
    let repo = Repository::init(&project).unwrap();
    std::fs::write(project.join(".gitmodules"), "[submodule \"notes\"]\n\tpath = notes\n\turl = ../vault.git\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new(".gitmodules")).unwrap();
    index
        .add(&git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o160000,
            uid: 0,
            gid: 0,
            file_size: 0,
            id: head,
            flags: 0,
            flags_extended: 0,
            path: b"notes".to_vec(),
        })
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    repo.commit(Some("HEAD"), &author(), &author(), "Add notes", &tree, &[]).unwrap();
    repo.remote("origin", &server.url("myproject.git")).unwrap();
    let root = project.join("notes");
    std::fs::create_dir_all(&root).unwrap();

    assert_eq!(git::submodule_url(&root).unwrap(), Some(server.url("vault.git")));
    let store = keyring();
    store.set(&credentials::key_for_url(&server.base).unwrap(), &auth("ann", TOKEN)).unwrap();
    let mut creds = Credentials::new(Ok(store)).with_prompt(Box::new(Never));
    let fetched = git::fetch_submodule(&root, &mut creds).unwrap();
    assert_eq!(fetched.vault.head_state(), &git::HeadState::Attached { branch: "main".into(), moved: false });
    assert!(layout::is_vault(&root));
    assert!(server.with(|s| s.auth_headers.contains(&header)), "the forge got the credentials");
}
