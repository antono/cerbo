//! Adding a vault by cloning (change `add-vault-git`, tasks 7.1–7.2; spec
//! `vault-git`, "Add a vault by cloning", "Cloning a repository that is not a
//! vault", "Cloning an old-layout vault", "Cloning a vault that is already
//! registered"). Remotes are local bare repositories, or `git http-backend`
//! behind an in-process HTTP server on 127.0.0.1 for the credential and
//! "before contacting the remote" cases. No network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

#[path = "support/mock_git_http.rs"]
mod mock_git_http;

use cerbo_core::git::credentials::{CredentialStore, MemoryStore, Prompt, PromptRequest};
use cerbo_core::git::{
    self, lfs, BasicAuth, CloneOptions, CloneOutcome, CloneProgress, CloneStage, Credentials, GitError, ProgressSink,
};
use cerbo_core::layout::{self, old};
use cerbo_core::{object, vault, CerboContext};
use git2::{IndexAddOption, Repository, Signature};
use mock_git_http::{basic, MockGitHttp};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";
const PAGE: &str = "7f3a9c1e-0000-4000-8000-000000000137";

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

/// The machine's Cerbo config and cache (the registry lives there).
fn machine(tmp: &Path) -> CerboContext {
    let ctx = CerboContext { config_dir: tmp.join("config"), cache_dir: tmp.join("cache") };
    std::fs::create_dir_all(&ctx.config_dir).unwrap();
    ctx
}

/// An empty bare repository `<tmp>/srv/<name>.git` whose HEAD is `main`.
fn bare(tmp: &Path, name: &str) -> PathBuf {
    let path = tmp.join("srv").join(format!("{name}.git"));
    let repo = Repository::init_bare(&path).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    path
}

fn url(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A flat vault with one page, made git-backed and pushed to `bare`. Returns
/// the source vault's root.
fn pushed_vault(tmp: &Path, bare: &Path) -> PathBuf {
    let root = tmp.join("source.cerbo");
    let object = layout::object_dir(&root, PAGE);
    std::fs::create_dir_all(&object).unwrap();
    std::fs::create_dir_all(layout::trash_dir(&root)).unwrap();
    std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    std::fs::write(object.join(layout::PAGE_FILE), "# Berlin trip\n").unwrap();
    std::fs::write(object.join(layout::META_FILE), "<urn:x> <urn:y> \"Berlin trip\" .\n").unwrap();
    git::init(&root, Some(&url(bare)), &author()).unwrap();
    git::open(&root).unwrap().push(None).unwrap();
    root
}

/// Commit `files` (path, content) to `bare`'s `main` through a scratch clone.
fn push_files(tmp: &Path, bare: &Path, files: &[(&str, &str)]) {
    let work = tmp.join(format!("work-{}", bare.file_name().unwrap().to_string_lossy()));
    let repo = Repository::init(&work).unwrap();
    for (rel, content) in files {
        let path = work.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let mut index = repo.index().unwrap();
    index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    repo.commit(Some("refs/heads/main"), &author(), &author(), "files", &tree, &[]).unwrap();
    repo.remote("origin", &url(bare)).unwrap().push(&["refs/heads/main:refs/heads/main"], None).unwrap();
}

/// Credentials with an in-memory store and no prompt.
fn no_prompt() -> Credentials {
    Credentials::new(Ok(Arc::new(MemoryStore::new())))
}

fn options() -> CloneOptions {
    CloneOptions { name: None, init_empty: true, register_old_layout: false, progress: None }
}

/// Everything below `dir`, as relative paths, sorted.
fn listing(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = walkdir::WalkDir::new(dir)
        .min_depth(1)
        .into_iter()
        .map(|e| e.unwrap().path().strip_prefix(dir).unwrap().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

fn registry(ctx: &CerboContext) -> Vec<(String, PathBuf)> {
    vault::list_all_vaults(ctx).unwrap().into_iter().map(|v| (v.id, v.path)).collect()
}

// ------------------------------------------------------------- clone (7.1)

#[test]
fn clone_checks_out_the_vault_and_registers_it_with_its_id() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "notes");
    pushed_vault(tmp.path(), &bare);
    let target = tmp.path().join("home").join("notes.cerbo");

    let outcome = git::clone_vault(&ctx, &url(&bare), &target, &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::Cloned { vault, initialised, gitattributes_written, .. } = outcome else {
        panic!("not cloned: {outcome:?}")
    };
    assert!(!initialised);
    assert!(!gitattributes_written, "a vault pushed by Cerbo already has its rules");
    assert_eq!(vault.id, VAULT_ID);
    assert_eq!(vault.name, "notes");
    assert_eq!(vault.path, target.canonicalize().unwrap());
    assert_eq!(registry(&ctx), vec![(VAULT_ID.to_string(), target.canonicalize().unwrap())]);
    assert_eq!(cerbo_core::state::load_state(&ctx).unwrap().active_vault_id.as_deref(), Some(VAULT_ID));

    assert_eq!(std::fs::read_to_string(layout::object_dir(&target, PAGE).join(layout::PAGE_FILE)).unwrap(), "# Berlin trip\n");
    let repo = git::open(&target).unwrap();
    assert_eq!(repo.require_on_branch().unwrap(), "main");
    assert!(repo.status().unwrap().is_clean());
    assert_eq!(repo.remote_url().unwrap().as_deref(), Some(url(&bare).as_str()));
}

#[test]
fn clone_downloads_the_attachments_lfs_objects() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "notes");
    let source = pushed_vault(tmp.path(), &bare);
    let source_ctx = CerboContext { config_dir: source.clone(), cache_dir: tmp.path().join("source-cache") };
    let bytes: Vec<u8> = (0..300u32).map(|i| (i as u8).wrapping_mul(37) ^ 0x80).collect();
    let id = object::attachment_add_bytes(&source_ctx, "map.png", &bytes).unwrap();
    git::open(&source).unwrap().commit_vault_data("attachment\n", &author()).unwrap();
    git::open(&source).unwrap().push(None).unwrap();
    let rel = object::attachment_file_path(&source_ctx, &id).unwrap().strip_prefix(&source).unwrap().to_path_buf();

    let target = tmp.path().join("notes.cerbo");
    let outcome = git::clone_vault(&ctx, &url(&bare), &target, &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::Cloned { lfs: report, .. } = outcome else { panic!("not cloned: {outcome:?}") };
    assert_eq!(report.downloaded.len(), 1, "{report:?}");
    assert!(report.not_downloaded.is_empty(), "{report:?}");
    assert_eq!(std::fs::read(target.join(&rel)).unwrap(), bytes);
    assert!(!lfs::is_not_downloaded(&target.join(&rel)));
    assert!(git::open(&target).unwrap().status().unwrap().is_clean());
}

/// Every progress update a clone sends (spec "Clone progress").
fn recorder() -> (CloneOptions, Arc<Mutex<Vec<CloneProgress>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = {
        let seen = seen.clone();
        ProgressSink::new(move |p| seen.lock().unwrap().push(p))
    };
    (CloneOptions { progress: Some(sink), ..options() }, seen)
}

#[test]
fn clone_reports_its_stages_in_order_and_counts_that_never_go_back() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "notes");
    let source = pushed_vault(tmp.path(), &bare);
    let source_ctx = CerboContext { config_dir: source.clone(), cache_dir: tmp.path().join("source-cache") };
    for name in ["a.png", "b.png", "c.png"] {
        let bytes: Vec<u8> = name.bytes().cycle().take(137).collect();
        object::attachment_add_bytes(&source_ctx, name, &bytes).unwrap();
    }
    git::open(&source).unwrap().commit_vault_data("attachments\n", &author()).unwrap();
    git::open(&source).unwrap().push(None).unwrap();

    let (options, seen) = recorder();
    let outcome = git::clone_vault(&ctx, &url(&bare), &tmp.path().join("notes.cerbo"), &options, &mut no_prompt()).unwrap();
    assert!(matches!(outcome, CloneOutcome::Cloned { .. }), "{outcome:?}");

    let seen = seen.lock().unwrap().clone();
    let stages: Vec<CloneStage> = seen.iter().map(|p| p.stage).collect();
    assert_eq!(stages.first(), Some(&CloneStage::Connecting), "{seen:?}");
    assert_eq!(stages.last(), Some(&CloneStage::Registering), "{seen:?}");
    assert!(stages.windows(2).all(|w| w[0] <= w[1]), "stages out of order: {stages:?}");
    for stage in [CloneStage::CheckingOut, CloneStage::Downloading] {
        assert!(stages.contains(&stage), "no {stage:?} in {stages:?}");
    }
    for pair in seen.windows(2).filter(|w| w[0].stage == w[1].stage && w[0].total == w[1].total) {
        assert!(pair[0].done <= pair[1].done, "went back: {pair:?}");
    }
    let last_download = seen.iter().rfind(|p| p.stage == CloneStage::Downloading).unwrap();
    assert_eq!((last_download.done, last_download.total), (3, Some(3)), "{seen:?}");
    assert_eq!(last_download.bytes, Some(3 * 137));
}

#[test]
fn clone_into_an_existing_empty_folder_works() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "notes");
    pushed_vault(tmp.path(), &bare);
    let target = tmp.path().join("empty.cerbo");
    std::fs::create_dir_all(&target).unwrap();
    let outcome = git::clone_vault(&ctx, &url(&bare), &target, &options(), &mut no_prompt()).unwrap();
    assert!(matches!(outcome, CloneOutcome::Cloned { .. }), "{outcome:?}");
    assert!(layout::is_vault(&target));
}

#[test]
fn clone_into_a_folder_that_is_not_empty_fails_before_contacting_the_remote() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let server = MockGitHttp::start(&tmp.path().join("srv"));
    let target = tmp.path().join("notes.cerbo");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("todo.txt"), "137\n").unwrap();

    let err = git::clone_vault(&ctx, &server.url("notes.git"), &target, &options(), &mut no_prompt()).unwrap_err();
    assert!(err.to_string().contains("not empty"), "{err}");
    assert!(server.with(|s| s.log.is_empty()), "the remote was contacted: {:?}", server.with(|s| s.log.clone()));
    assert_eq!(listing(&target), vec!["todo.txt"]);
    assert!(registry(&ctx).is_empty());
}

#[test]
fn clone_of_an_empty_repository_initialises_a_new_vault_left_uncommitted() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "fresh");
    let target = tmp.path().join("fresh.cerbo");

    let outcome = git::clone_vault(&ctx, &url(&bare), &target, &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::Cloned { vault, initialised, gitattributes_written, .. } = outcome else {
        panic!("not cloned: {outcome:?}")
    };
    assert!(initialised);
    assert!(gitattributes_written);
    assert!(layout::is_vault(&target));
    let id = cerbo_core::vault_identity::read(&target).unwrap().unwrap();
    assert_eq!(vault.id, id);
    assert_eq!(registry(&ctx), vec![(id, target.canonicalize().unwrap())]);

    // Nothing committed: the repository is still empty, on `main`, and the
    // init changes are waiting.
    let repo = git::open(&target).unwrap();
    assert_eq!(repo.require_on_branch().unwrap(), "main");
    assert_eq!(repo.repository().head().err().map(|e| e.code()), Some(git2::ErrorCode::UnbornBranch));
    assert!(repo.repository().references().unwrap().next().is_none());
    let status = repo.status().unwrap();
    assert!(!status.is_clean());
    let files: Vec<&str> = status.files.iter().map(|f| f.path.as_str()).collect();
    for expected in [layout::CONFIG_FILE, layout::GITIGNORE_FILE, layout::GITATTRIBUTES_FILE] {
        assert!(files.contains(&expected), "{files:?}");
    }
    // The branch tracks `origin`, so the first sync pushes it there.
    let config = repo.repository().config().unwrap();
    assert_eq!(config.get_string("branch.main.remote").unwrap(), "origin");
    assert_eq!(config.get_string("branch.main.merge").unwrap(), "refs/heads/main");
}

#[test]
fn empty_repository_can_be_left_for_the_person_to_confirm() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "fresh");
    let target = tmp.path().join("deep").join("fresh.cerbo");
    let ask_first = CloneOptions { init_empty: false, ..options() };

    let outcome = git::clone_vault(&ctx, &url(&bare), &target, &ask_first, &mut no_prompt()).unwrap();
    assert!(matches!(outcome, CloneOutcome::EmptyRepository), "{outcome:?}");
    assert!(!tmp.path().join("deep").exists(), "the folders the clone created are gone");
    assert!(registry(&ctx).is_empty());
}

// ----------------------------------------------------------- refusals (7.2)

#[test]
fn repository_that_is_not_a_vault_is_refused_and_the_target_left_as_before() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "code");
    push_files(tmp.path(), &bare, &[("src/main.rs", "fn main() {}\n"), ("README.md", "# code\n")]);

    // A missing target is missing again.
    let missing = tmp.path().join("code.cerbo");
    let err = git::clone_vault(&ctx, &url(&bare), &missing, &options(), &mut no_prompt()).unwrap_err();
    assert!(matches!(err, GitError::NotAVault(_)), "{err:?}");
    assert!(err.to_string().contains("holds only vault data"), "{err}");
    assert!(!missing.exists());

    // An empty target stays empty.
    let empty = tmp.path().join("empty.cerbo");
    std::fs::create_dir_all(&empty).unwrap();
    git::clone_vault(&ctx, &url(&bare), &empty, &options(), &mut no_prompt()).unwrap_err();
    assert!(empty.is_dir());
    assert!(listing(&empty).is_empty());
    assert!(registry(&ctx).is_empty());
}

#[test]
fn vault_already_registered_is_refused_naming_its_folder() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "notes");
    let source = pushed_vault(tmp.path(), &bare);
    vault::vault_add(&ctx, "Notes".to_string(), source.to_string_lossy().into_owned()).unwrap();
    let before = std::fs::read_to_string(ctx.config_dir.join("vaults.toml")).unwrap();

    let target = tmp.path().join("notes2.cerbo");
    let err = git::clone_vault(&ctx, &url(&bare), &target, &options(), &mut no_prompt()).unwrap_err();
    let message = err.to_string();
    assert!(message.contains(&source.display().to_string()), "{message}");
    assert!(message.contains(VAULT_ID), "{message}");
    assert!(!target.exists(), "the clone was removed");
    assert_eq!(std::fs::read_to_string(ctx.config_dir.join("vaults.toml")).unwrap(), before);
}

/// A repository in the old `.cerbo/` layout, as an older Cerbo with git
/// (or a person) pushed it.
fn push_old_layout(tmp: &Path, bare: &Path) {
    let page = format!(".cerbo/objects/{PAGE}/page.md");
    let meta = format!(".cerbo/objects/{PAGE}/meta.ttl");
    let vault_toml = format!("id = \"{VAULT_ID}\"\n");
    push_files(
        tmp,
        bare,
        &[
            (".cerbo/vault.toml", vault_toml.as_str()),
            (page.as_str(), "# Berlin trip\n"),
            (meta.as_str(), "<urn:x> <urn:y> \"Berlin trip\" .\n"),
            (".gitignore", "/cerbo/\n"),
        ],
    );
}

#[test]
fn old_layout_clone_is_kept_unregistered_and_can_be_migrated_with_git() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "old");
    push_old_layout(tmp.path(), &bare);
    let target = tmp.path().join("old.cerbo");

    let outcome = git::clone_vault(&ctx, &url(&bare), &target, &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::OldLayout { path, vault, .. } = outcome else { panic!("{outcome:?}") };
    assert_eq!(path, target.canonicalize().unwrap());
    assert!(vault.is_none());
    assert!(registry(&ctx).is_empty(), "an old-layout vault is not opened");
    assert!(old::vault_file(&target).is_file(), "the checkout is kept");
    assert_eq!(layout::detect(&target), layout::Layout::Old);

    // `cerbo migrate --git` on the clone: the migration is one commit on the
    // cloned branch, ahead of `origin/main`, for the next sync to push.
    let outcome = git::migrate::migrate(&ctx.cache_dir, &target, cerbo_core::vault_identity::new_id, Some(("Test User", "test@example.com"))).unwrap();
    let git::migrate::GitMigrationOutcome::Migrated { git: migration, .. } = outcome else { panic!("{outcome:?}") };
    assert!(!migration.repository_created);
    assert!(migration.migration_commit.is_some());
    assert_eq!(cerbo_core::vault_identity::read(&target).unwrap().as_deref(), Some(VAULT_ID));
    let repo = Repository::open(&target).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap().id();
    let remote = repo.refname_to_id("refs/remotes/origin/main").unwrap();
    assert!(repo.graph_descendant_of(head, remote).unwrap());

    // "After migration, the migration commit SHALL be pushed by the next
    // sync": the remote's main becomes the migration commit, flat layout.
    let report = git::sync::sync(&target, &mut no_prompt(), Some(("Test User", "test@example.com")), Default::default())
        .unwrap();
    assert!(report.pushed.is_some(), "{report:?}");
    let server = Repository::open_bare(&bare).unwrap();
    let pushed = server.refname_to_id("refs/heads/main").unwrap();
    assert_eq!(pushed, head);
    let tree = server.find_commit(pushed).unwrap().tree().unwrap();
    assert!(tree.get_name(layout::CONFIG_FILE).is_some(), "cerbo.toml at the root of the pushed tree");
    assert!(tree.get_path(Path::new(".cerbo/vault.toml")).is_err(), "the old layout is gone from the remote");
}

#[test]
fn old_layout_clone_is_registered_under_its_old_id_for_the_desktop_dialog() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "old");
    push_old_layout(tmp.path(), &bare);
    let target = tmp.path().join("old.cerbo");
    let desktop = CloneOptions { name: Some("Old notes".to_string()), init_empty: false, register_old_layout: true, progress: None };

    let outcome = git::clone_vault(&ctx, &url(&bare), &target, &desktop, &mut no_prompt()).unwrap();
    let CloneOutcome::OldLayout { vault: Some(vault), .. } = outcome else { panic!("{outcome:?}") };
    assert_eq!(vault.id, VAULT_ID);
    assert_eq!(vault.name, "Old notes");
    assert_eq!(cerbo_core::layout_migration::check(&target).map(|c| c.path), Some(target.canonicalize().unwrap()));
    assert!(!layout::config_file(&target).exists(), "registering wrote no cerbo.toml into the old layout");
}

// -------------------------------------------------------- credentials (7.1)

/// A prompt that answers from a list and counts the questions.
struct Scripted {
    answers: Vec<BasicAuth>,
    asked: Arc<Mutex<usize>>,
}

impl Prompt for Scripted {
    fn ask(&mut self, _request: &PromptRequest) -> Option<BasicAuth> {
        *self.asked.lock().unwrap() += 1;
        if self.answers.is_empty() { None } else { Some(self.answers.remove(0)) }
    }
}

fn auth(user: &str, token: &str) -> BasicAuth {
    BasicAuth { username: user.to_string(), password: token.to_string() }
}

#[test]
fn private_clone_asks_once_and_stores_the_credentials_after_success() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "notes");
    pushed_vault(tmp.path(), &bare);
    let server = MockGitHttp::start(bare.parent().unwrap());
    server.with(|s| s.require_auth = Some(basic("ann", "tok137")));
    let store = Arc::new(MemoryStore::new());
    let asked = Arc::new(Mutex::new(0));
    let mut creds = Credentials::new(Ok(store.clone() as Arc<dyn CredentialStore>))
        .with_prompt(Box::new(Scripted { answers: vec![auth("ann", "tok137")], asked: asked.clone() }));
    let target = tmp.path().join("notes.cerbo");

    let outcome = git::clone_vault(&ctx, &server.url("notes.git"), &target, &options(), &mut creds).unwrap();
    assert!(matches!(outcome, CloneOutcome::Cloned { .. }), "{outcome:?}");
    assert_eq!(*asked.lock().unwrap(), 1);
    let key = git::credentials::key_for_url(&server.url("notes.git")).unwrap();
    assert_eq!(store.get(&key).unwrap(), Some(auth("ann", "tok137")));
    // The token is in the store, not in the clone's config.
    let config = std::fs::read_to_string(Repository::open(&target).unwrap().path().join("config")).unwrap();
    assert!(!config.contains("tok137") && !config.contains("ann@"), "{config}");
}

#[test]
fn wrong_token_fails_stores_nothing_and_leaves_the_target_as_before() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "notes");
    pushed_vault(tmp.path(), &bare);
    let server = MockGitHttp::start(bare.parent().unwrap());
    server.with(|s| s.require_auth = Some(basic("ann", "tok137")));
    let store = Arc::new(MemoryStore::new());
    let mut creds = Credentials::new(Ok(store.clone() as Arc<dyn CredentialStore>)).with_prompt(Box::new(Scripted {
        answers: vec![auth("ann", "wrong-secret")],
        asked: Arc::new(Mutex::new(0)),
    }));
    let target = tmp.path().join("notes.cerbo");

    let err = git::clone_vault(&ctx, &server.url("notes.git"), &target, &options(), &mut creds).unwrap_err();
    assert!(err.is_auth(), "{err:?}");
    assert!(!err.to_string().contains("wrong-secret"), "{err}");
    assert!(!target.exists());
    let key = git::credentials::key_for_url(&server.url("notes.git")).unwrap();
    assert_eq!(store.get(&key).unwrap(), None);
    assert!(registry(&ctx).is_empty());
}

#[test]
fn ssh_and_token_urls_are_refused_before_anything_changes() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let target = tmp.path().join("notes.cerbo");
    let mut bad_urls = vec!["https://ann:tok137@forge.example/u/notes.git", "ssh://git:tok137@forge.example/u/notes.git"];
    if !git::ssh::SUPPORTED {
        bad_urls.push("git@forge.example:u/notes.git");
    }
    for bad in bad_urls {
        let err = git::clone_vault(&ctx, bad, &target, &options(), &mut no_prompt()).unwrap_err();
        assert!(matches!(err, GitError::BadRemote(_)), "{err:?}");
        assert!(!err.to_string().contains("tok137"), "{err}");
        assert!(!target.exists());
    }
}

#[test]
fn refused_clone_does_not_store_the_credentials_asked_for() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "code");
    push_files(tmp.path(), &bare, &[("src/main.rs", "fn main() {}\n")]);
    let server = MockGitHttp::start(bare.parent().unwrap());
    server.with(|s| s.require_auth = Some(basic("ann", "tok137")));
    let store = Arc::new(MemoryStore::new());
    let asked = Arc::new(Mutex::new(0));
    let mut creds = Credentials::new(Ok(store.clone() as Arc<dyn CredentialStore>))
        .with_prompt(Box::new(Scripted { answers: vec![auth("ann", "tok137")], asked: asked.clone() }));
    let target = tmp.path().join("code.cerbo");

    let err = git::clone_vault(&ctx, &server.url("code.git"), &target, &options(), &mut creds).unwrap_err();
    assert!(matches!(err, GitError::NotAVault(_)), "{err:?}");
    assert_eq!(*asked.lock().unwrap(), 1);
    let key = git::credentials::key_for_url(&server.url("code.git")).unwrap();
    assert_eq!(store.get(&key).unwrap(), None, "credentials were stored for a refused clone");
    assert!(!target.exists());
    assert!(registry(&ctx).is_empty());
}

// ------------------------------------------------ remote HEAD not on main

#[test]
fn clone_checks_out_main_when_the_remote_head_names_another_branch() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "notes");
    pushed_vault(tmp.path(), &bare);
    // `git init --bare` with the default branch `master`: HEAD names a
    // branch the remote does not have.
    Repository::open_bare(&bare).unwrap().set_head("refs/heads/master").unwrap();
    let target = tmp.path().join("notes.cerbo");

    let outcome = git::clone_vault(&ctx, &url(&bare), &target, &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::Cloned { vault, initialised, .. } = outcome else { panic!("not cloned: {outcome:?}") };
    assert!(!initialised);
    assert_eq!(vault.id, VAULT_ID);
    assert_eq!(std::fs::read_to_string(layout::object_dir(&target, PAGE).join(layout::PAGE_FILE)).unwrap(), "# Berlin trip\n");
    let repo = git::open(&target).unwrap();
    assert_eq!(repo.require_on_branch().unwrap(), "main");
    assert!(repo.status().unwrap().is_clean());
    let config = Repository::open(&target).unwrap().config().unwrap().snapshot().unwrap();
    assert_eq!(config.get_str("branch.main.remote").unwrap(), "origin");
    assert_eq!(config.get_str("branch.main.merge").unwrap(), "refs/heads/main");
}

// ------------------------------------------- registry unchanged on error

#[test]
fn a_failure_to_set_the_active_vault_leaves_the_registry_unchanged() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "notes");
    pushed_vault(tmp.path(), &bare);
    // An unreadable state file makes the step after saving the registry fail.
    std::fs::create_dir_all(&ctx.cache_dir).unwrap();
    std::fs::write(ctx.cache_dir.join("state.toml"), "this is = = not toml\n").unwrap();
    let target = tmp.path().join("notes.cerbo");

    let err = git::clone_vault(&ctx, &url(&bare), &target, &options(), &mut no_prompt()).unwrap_err();
    assert!(err.to_string().contains("load_state"), "{err}");
    assert!(!target.exists());
    assert!(registry(&ctx).is_empty(), "{:?}", registry(&ctx));
}

// ------------------------------------------- clone into storage (vault-storage 1.4)

/// A machine whose `storage.toml` points the vault storage at `<tmp>/storage`.
fn machine_with_storage(tmp: &Path) -> (CerboContext, PathBuf) {
    let ctx = machine(tmp);
    let storage = tmp.join("storage");
    std::fs::write(
        cerbo_core::storage::settings_path(&ctx.config_dir),
        format!("vaults_dir = {:?}\n", storage.display().to_string()),
    )
    .unwrap();
    (ctx, storage)
}

#[test]
fn clone_without_a_path_lands_in_storage_named_after_the_url() {
    // Scenario "Clone without a path".
    let tmp = TempDir::new().unwrap();
    let (ctx, storage) = machine_with_storage(tmp.path());
    let bare = bare(tmp.path(), "braindump");
    pushed_vault(tmp.path(), &bare);

    let outcome = git::clone_vault_to_storage(&ctx, &url(&bare), &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::Cloned { vault, initialised, .. } = outcome else { panic!("not cloned: {outcome:?}") };
    assert!(!initialised);
    let root = storage.canonicalize().unwrap().join("braindump.cerbo");
    assert_eq!(vault.id, VAULT_ID);
    assert_eq!(vault.name, "braindump", "the URL's last segment without .git");
    assert_eq!(vault.path, root);
    assert_eq!(registry(&ctx), vec![(VAULT_ID.to_string(), root.clone())]);
    assert_eq!(listing(&storage).into_iter().filter(|p| !p.contains('/')).collect::<Vec<_>>(), ["braindump.cerbo"]);

    assert_eq!(std::fs::read_to_string(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE)).unwrap(), "# Berlin trip\n");
    let repo = git::open(&root).unwrap();
    assert_eq!(repo.require_on_branch().unwrap(), "main");
    assert!(repo.status().unwrap().is_clean());
    assert_eq!(repo.remote_url().unwrap().as_deref(), Some(url(&bare).as_str()));
    assert_eq!(Repository::open(&root).unwrap().path(), root.join(".git"));
}

#[test]
fn clone_into_storage_takes_the_given_name() {
    let tmp = TempDir::new().unwrap();
    let (ctx, storage) = machine_with_storage(tmp.path());
    let bare = bare(tmp.path(), "braindump");
    pushed_vault(tmp.path(), &bare);
    let named = CloneOptions { name: Some("My notes".to_string()), ..options() };

    let outcome = git::clone_vault_to_storage(&ctx, &url(&bare), &named, &mut no_prompt()).unwrap();
    let CloneOutcome::Cloned { vault, .. } = outcome else { panic!("{outcome:?}") };
    assert_eq!(vault.name, "My notes");
    assert_eq!(vault.path, storage.canonicalize().unwrap().join("my-notes.cerbo"), "the folder is named after the given name");
}

#[test]
fn duplicate_id_in_storage_clone_names_the_existing_folder_and_leaves_nothing() {
    // Scenario "Duplicate id".
    let tmp = TempDir::new().unwrap();
    let (ctx, storage) = machine_with_storage(tmp.path());
    let bare = bare(tmp.path(), "notes");
    let source = pushed_vault(tmp.path(), &bare);
    vault::vault_add(&ctx, "Notes".to_string(), source.to_string_lossy().into_owned()).unwrap();
    let before = std::fs::read_to_string(ctx.config_dir.join("vaults.toml")).unwrap();

    let err = git::clone_vault_to_storage(&ctx, &url(&bare), &options(), &mut no_prompt()).unwrap_err();
    let message = err.to_string();
    assert!(message.contains(&source.display().to_string()), "{message}");
    assert!(message.contains(VAULT_ID), "{message}");
    assert!(listing(&storage).is_empty(), "{:?}", listing(&storage));
    assert_eq!(std::fs::read_to_string(ctx.config_dir.join("vaults.toml")).unwrap(), before);
}

#[test]
fn an_existing_folder_with_the_slug_in_storage_is_never_replaced() {
    // Spec `vault-storage`, "Vault folder in storage": a taken `<slug>.cerbo`
    // makes the clone go to `<slug>-2.cerbo`; the existing folder is untouched.
    let tmp = TempDir::new().unwrap();
    let (ctx, storage) = machine_with_storage(tmp.path());
    let bare = bare(tmp.path(), "notes");
    pushed_vault(tmp.path(), &bare);
    let existing = storage.join("notes.cerbo");
    std::fs::create_dir_all(&existing).unwrap();
    std::fs::write(existing.join("keep.md"), "137\n").unwrap();

    let outcome = git::clone_vault_to_storage(&ctx, &url(&bare), &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::Cloned { vault, .. } = outcome else { panic!("not cloned: {outcome:?}") };
    let second = storage.canonicalize().unwrap().join("notes-2.cerbo");
    assert_eq!(vault.path, second);
    assert_eq!(listing(&existing), ["keep.md"]);
    assert_eq!(registry(&ctx), vec![(VAULT_ID.to_string(), second)]);
}

#[test]
fn every_failed_clone_into_storage_leaves_storage_empty() {
    let tmp = TempDir::new().unwrap();
    let (ctx, storage) = machine_with_storage(tmp.path());

    // Not a vault repository.
    let code = bare(tmp.path(), "code");
    push_files(tmp.path(), &code, &[("src/main.rs", "fn main() {}\n")]);
    let err = git::clone_vault_to_storage(&ctx, &url(&code), &options(), &mut no_prompt()).unwrap_err();
    assert!(matches!(err, GitError::NotAVault(_)), "{err:?}");
    assert!(listing(&storage).is_empty(), "{:?}", listing(&storage));

    // A repository that does not exist: the clone itself fails.
    let missing = tmp.path().join("srv").join("missing.git");
    git::clone_vault_to_storage(&ctx, &url(&missing), &options(), &mut no_prompt()).unwrap_err();
    assert!(listing(&storage).is_empty(), "{:?}", listing(&storage));

    // Registration fails after the rename to `<storage>/<slug>.cerbo`.
    let notes = bare(tmp.path(), "notes");
    pushed_vault(tmp.path(), &notes);
    std::fs::create_dir_all(&ctx.cache_dir).unwrap();
    std::fs::write(ctx.cache_dir.join("state.toml"), "this is = = not toml\n").unwrap();
    git::clone_vault_to_storage(&ctx, &url(&notes), &options(), &mut no_prompt()).unwrap_err();
    assert!(listing(&storage).is_empty(), "{:?}", listing(&storage));
    assert!(registry(&ctx).is_empty());
}

#[test]
fn a_broken_storage_toml_fails_the_clone_before_anything_is_cloned() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    std::fs::write(cerbo_core::storage::settings_path(&ctx.config_dir), "vaults_dir = [").unwrap();
    let bare = bare(tmp.path(), "notes");
    pushed_vault(tmp.path(), &bare);
    let err = git::clone_vault_to_storage(&ctx, &url(&bare), &options(), &mut no_prompt()).unwrap_err();
    assert!(err.to_string().contains(cerbo_core::storage::SETTINGS_FILE), "{err}");
    assert!(registry(&ctx).is_empty());
}

#[test]
fn empty_repository_cloned_into_storage_gets_a_new_id_and_its_name() {
    let tmp = TempDir::new().unwrap();
    let (ctx, storage) = machine_with_storage(tmp.path());
    let bare = bare(tmp.path(), "fresh");

    // Asked to confirm first: nothing is kept.
    let ask_first = CloneOptions { init_empty: false, ..options() };
    let outcome = git::clone_vault_to_storage(&ctx, &url(&bare), &ask_first, &mut no_prompt()).unwrap();
    assert!(matches!(outcome, CloneOutcome::EmptyRepository), "{outcome:?}");
    assert!(listing(&storage).is_empty(), "{:?}", listing(&storage));

    let outcome = git::clone_vault_to_storage(&ctx, &url(&bare), &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::Cloned { vault, initialised, .. } = outcome else { panic!("{outcome:?}") };
    assert!(initialised);
    assert_eq!(vault.name, "fresh");
    let root = storage.canonicalize().unwrap().join("fresh.cerbo");
    assert_eq!(vault.path, root);
    assert_eq!(cerbo_core::vault_identity::read(&root).unwrap().as_deref(), Some(vault.id.as_str()));
    let readme = std::fs::read_to_string(root.join(layout::README_FILE)).unwrap();
    assert!(readme.contains("\n# fresh\n"), "headed by the registry name, not the staging folder: {readme}");
    assert!(!readme.contains(".clone-"), "{readme}");
    assert_eq!(git::open(&root).unwrap().remote_url().unwrap().as_deref(), Some(url(&bare).as_str()));
}

#[test]
fn old_layout_cloned_into_storage_is_kept_in_a_folder_named_after_the_url() {
    let tmp = TempDir::new().unwrap();
    let (ctx, storage) = machine_with_storage(tmp.path());
    let bare = bare(tmp.path(), "old");
    push_old_layout(tmp.path(), &bare);

    let outcome = git::clone_vault_to_storage(&ctx, &url(&bare), &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::OldLayout { path, vault, .. } = outcome else { panic!("{outcome:?}") };
    assert_eq!(path, storage.canonicalize().unwrap().join("old.cerbo"));
    assert!(vault.is_none());
    assert_eq!(layout::detect(&path), layout::Layout::Old);
    assert!(registry(&ctx).is_empty());
}

#[test]
fn old_layout_without_id_cloned_into_storage_keeps_the_id_the_clone_gave_it_after_migration() {
    let tmp = TempDir::new().unwrap();
    let (ctx, storage) = machine_with_storage(tmp.path());
    let bare = bare(tmp.path(), "old");
    // A vault from before vault ids: `.cerbo/objects/` and no `.cerbo/vault.toml`.
    let page = format!(".cerbo/objects/{PAGE}/page.md");
    push_files(tmp.path(), &bare, &[(page.as_str(), "# Berlin trip\n"), (".gitignore", "/cerbo/\n")]);

    let outcome = git::clone_vault_to_storage(&ctx, &url(&bare), &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::OldLayout { path, vault, .. } = outcome else { panic!("{outcome:?}") };
    assert!(vault.is_none());
    assert!(registry(&ctx).is_empty());
    assert_eq!(layout::detect(&path), layout::Layout::Old);
    assert_eq!(path.parent(), Some(storage.canonicalize().unwrap().as_path()));
    assert_eq!(path.file_name().unwrap(), "old.cerbo");
    // The clone wrote a new id into the old layout's `.cerbo/vault.toml`.
    let written = std::fs::read_to_string(old::vault_file(&path)).unwrap();
    let id = written.trim().strip_prefix("id = \"").and_then(|s| s.strip_suffix('"')).unwrap().to_string();

    // `cerbo migrate --git` with no registry entry: the fallback id is never
    // used, the vault keeps the id the clone gave it.
    let outcome = git::migrate::migrate(
        &ctx.cache_dir,
        &path,
        || panic!("the clone gave the vault its id"),
        Some(("Test User", "test@example.com")),
    )
    .unwrap();
    assert!(matches!(outcome, git::migrate::GitMigrationOutcome::Migrated { .. }), "{outcome:?}");
    assert_eq!(cerbo_core::vault_identity::read(&path).unwrap().as_deref(), Some(id.as_str()));
}

#[test]
fn name_from_url_is_the_last_segment_without_dot_git_and_dot_cerbo() {
    for (url, name) in [
        ("https://forge.example/antono/braindump.git", "braindump"),
        ("https://forge.example/antono/braindump", "braindump"),
        ("https://forge.example/antono/braindump.git/", "braindump"),
        ("git@forge.example:antono/braindump.git", "braindump"),
        ("git@forge.example:braindump.git", "braindump"),
        ("ssh://git@forge.example:2222/antono/notes-137.git", "notes-137"),
        ("/srv/git/notes.git", "notes"),
        ("https://forge.example/a/b.git?ref=main", "b"),
        ("https://forge.example/antono/braindump.cerbo.git", "braindump"),
        ("https://forge.example/antono/braindump.cerbo", "braindump"),
        (".git", "Vault"),
        ("", "Vault"),
    ] {
        assert_eq!(git::name_from_url(url), name, "{url}");
    }
}

#[test]
fn clone_into_a_folder_without_the_cerbo_suffix_is_refused_before_anything_changes() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "notes");
    pushed_vault(tmp.path(), &bare);
    let target = tmp.path().join("notes");

    let err = git::clone_vault(&ctx, &url(&bare), &target, &options(), &mut no_prompt()).unwrap_err();
    assert!(err.to_string().contains("must end in .cerbo"), "{err}");
    assert!(err.to_string().contains("notes.cerbo"), "names the folder to use: {err}");
    assert!(!target.exists());
    assert!(registry(&ctx).is_empty());
}

#[test]
fn clone_into_a_given_folder_takes_the_folder_name_without_the_suffix() {
    let tmp = TempDir::new().unwrap();
    let ctx = machine(tmp.path());
    let bare = bare(tmp.path(), "braindump");
    pushed_vault(tmp.path(), &bare);
    let target = tmp.path().join("my-notes.cerbo");

    let outcome = git::clone_vault(&ctx, &url(&bare), &target, &options(), &mut no_prompt()).unwrap();
    let CloneOutcome::Cloned { vault, .. } = outcome else { panic!("not cloned: {outcome:?}") };
    assert_eq!(vault.name, "my-notes");
}
