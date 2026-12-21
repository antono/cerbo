//! A registered vault that is an uninitialised submodule of a code project
//! (change `add-vault-git`, task 9.6; spec `vault-git`, "Uninitialised
//! submodule"): cerboid does not serve it, a call about it says its data is
//! not fetched, and `vault_fetch` fetches only that submodule and serves it.
//! Every repository is a local one made with libgit2; no network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::git::{self, git2};
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{self, Call, ClientKind};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::{layout, CerboContext};
use cerboid::{Config, Running};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

struct Env {
    tmp: tempfile::TempDir,
    ctx: CerboContext,
    paths: DaemonPaths,
}

fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
    let paths = DaemonPaths::in_dir(tmp.path().join("run").join("cerbo"));
    Env { tmp, ctx, paths }
}

fn author() -> git2::Signature<'static> {
    git2::Signature::now("Test User", "test@example.com").unwrap()
}

/// Commit every file of `repo`'s working tree.
fn commit_all(repo: &git2::Repository, message: &str) {
    let mut index = repo.index().unwrap();
    index.add_all(["*"], git2::IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().ok().map(|h| h.peel_to_commit().unwrap());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repo.commit(Some("HEAD"), &author(), &author(), message, &tree, &parents).unwrap();
}

impl Env {
    fn start(&self) -> Running {
        let mut config = Config::new(self.ctx.clone(), self.paths.clone());
        config.registry_poll = Duration::from_millis(50);
        config.event_quiet = Duration::from_millis(30);
        config.embedder = Arc::new(|_| {
            let dim = cerbo_core::semantic::Embedder::dim(&MockEmbedder::default());
            LazyEmbedder::new(dim, || Ok(Box::new(MockEmbedder::default())))
        });
        cerboid::spawn(config).unwrap().expect("no other daemon runs")
    }

    fn app(&self) -> Client {
        Client::connect(&self.paths.socket, ClientKind::App, Some("desktop")).unwrap()
    }

    /// A git-backed vault with one page, as a bare repository; a code project
    /// with it as the submodule `notes/`; and a clone of the project made
    /// without `--recursive`, whose empty `notes/` is registered. Answers
    /// (the registered id, the vault's own id, the registered folder).
    fn unfetched_vault(&self) -> (String, String, PathBuf) {
        let src = self.tmp.path().join("vault-src.cerbo");
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &src, "src".to_string(), false).unwrap();
        let page_ctx = CerboContext { config_dir: vault.path.clone(), cache_dir: self.ctx.cache_dir.clone() };
        let page = cerbo_core::page::page_create(&page_ctx, "Berlin trip".to_string()).unwrap();
        cerbo_core::page::page_write(&page_ctx, page, "day one\n".to_string()).unwrap();
        git::init(&src, None, &author()).unwrap();
        // Only the submodule's copy is registered.
        cerbo_core::vault::vault_remove(&self.ctx, vault.id.clone()).unwrap();
        let bare = self.tmp.path().join("vault.git");
        git2::build::RepoBuilder::new().bare(true).clone(src.to_str().unwrap(), &bare).unwrap();

        let project = self.tmp.path().join("myproject");
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
        let repo = git2::Repository::init(&project).unwrap();
        commit_all(&repo, "Start the project");
        let mut sub = repo.submodule(bare.to_str().unwrap(), Path::new("notes"), true).unwrap();
        sub.clone(None).unwrap();
        sub.add_finalize().unwrap();
        commit_all(&repo, "Add notes submodule");

        let clone = self.tmp.path().join("clone");
        git2::Repository::clone(project.to_str().unwrap(), &clone).unwrap();
        let root = clone.join("notes");
        std::fs::create_dir_all(&root).unwrap();
        let registered =
            cerbo_core::vault::vault_add(&self.ctx, "notes".to_string(), root.to_string_lossy().into_owned()).unwrap();
        assert!(std::fs::read_dir(&root).unwrap().next().is_none(), "registering wrote nothing into it");
        (registered.id, vault.id, root)
    }
}

#[test]
fn an_unfetched_submodule_vault_is_reported_not_fetched_and_fetched_on_request() {
    let env = env();
    let (registered, own_id, root) = env.unfetched_vault();
    let _daemon = env.start();
    let mut app = env.app();

    // Not served, and a call about it says why and how to fetch it.
    assert_eq!(app.call(Call::Vaults).unwrap(), serde_json::json!([]));
    let err = app.call(Call::PageList { vault: registered.clone() }).unwrap_err();
    assert_eq!(err.code, rpc::CODE_NOT_FETCHED, "{}", err.message);
    assert!(err.message.contains("not fetched"), "{}", err.message);
    assert!(std::fs::read_dir(&root).unwrap().next().is_none(), "nothing was created in the project");
    // An agent cannot bind to it.
    let refused = Client::connect_bound(&env.paths.socket, ClientKind::Agent, Some("claude"), &registered);
    assert!(refused.is_err());

    // Fetch it: only that submodule is checked out, and it is served under
    // the id of its own `cerbo.toml`.
    let fetched = app.call(Call::VaultFetch { vault: registered.clone(), auth: None, ssh: None }).unwrap();
    assert_eq!(fetched["vault"], own_id.as_str(), "{fetched}");
    assert_eq!(fetched["not_downloaded"], serde_json::json!([]), "{fetched}");
    assert!(layout::is_vault(&root));
    assert!(matches!(git::detect(&root).unwrap(), git::GitState::Backed(git::RepoKind::Submodule { .. })));
    let served = app.call(Call::Vaults).unwrap();
    assert_eq!(served.as_array().unwrap().len(), 1, "{served}");
    assert_eq!(served[0]["id"], own_id.as_str(), "{served}");
    let pages = app.call(Call::PageList { vault: own_id.clone() }).unwrap();
    assert!(pages.to_string().contains("Berlin trip"), "{pages}");

    // A second fetch is refused and changes nothing.
    let err = app.call(Call::VaultFetch { vault: own_id.clone(), auth: None, ssh: None }).unwrap_err();
    assert!(err.message.contains("already fetched"), "{}", err.message);
    // An unknown vault is just unknown.
    let err = app.call(Call::VaultFetch { vault: "no-such-vault".to_string(), auth: None, ssh: None }).unwrap_err();
    assert_eq!(err.code, rpc::CODE_UNKNOWN_VAULT);
}

#[test]
fn agents_cannot_fetch_a_vault() {
    let env = env();
    let (registered, _, root) = env.unfetched_vault();
    // A served vault the agent is bound to.
    let other = env.tmp.path().join("other.cerbo");
    let (vault, _) = cerbo_core::vault::vault_create(&env.ctx, &other, "other".to_string(), false).unwrap();
    let _daemon = env.start();
    let mut agent = Client::connect_bound(&env.paths.socket, ClientKind::Agent, Some("claude"), &vault.id).unwrap();
    let err = agent.call(Call::VaultFetch { vault: registered, auth: None, ssh: None }).unwrap_err();
    assert_eq!(err.code, rpc::CODE_FORBIDDEN, "{}", err.message);
    assert!(std::fs::read_dir(&root).unwrap().next().is_none());
}

#[test]
fn a_vault_being_fetched_is_not_served_and_a_failed_fetch_can_be_retried() {
    use cerboid::registry::{Registry, WatchSettings};
    let env = env();
    let (registered, own_id, root) = env.unfetched_vault();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _entered = runtime.enter();
    let (events, _rx) = tokio::sync::broadcast::channel(16);
    let registry = Registry::new(
        env.ctx.clone(),
        WatchSettings {
            events,
            tracker: Arc::new(cerboid::watch::WriteTracker::default()),
            quiet: Duration::from_millis(30),
            fetch: cerboid::fetch::Interval::Every(Duration::from_secs(3600)),
        },
    )
    .unwrap();
    assert!(registry.list().is_empty());

    // One fetch at a time.
    registry.begin_fetch(&root).unwrap();
    let err = registry.begin_fetch(&root).unwrap_err();
    assert!(err.contains("being fetched"), "{err}");

    // The checkout has written the vault's data, but the fetch (LFS, say)
    // is not over: the registry's checks do not serve it yet.
    git::init_submodule(&root, None).unwrap();
    assert!(layout::is_vault(&root));
    registry.refresh().unwrap();
    assert!(registry.list().is_empty(), "a vault being fetched is not served");
    assert!(registry.resolve(&own_id).is_none());
    assert!(registry.resolve(&registered).is_none());

    // The fetch failed and emptied the folder: still not served, and it can
    // be fetched again.
    for entry in std::fs::read_dir(&root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { std::fs::remove_dir_all(&path).unwrap() } else { std::fs::remove_file(&path).unwrap() }
    }
    registry.end_fetch(&root);
    registry.refresh().unwrap();
    assert!(registry.list().is_empty());
    registry.begin_fetch(&root).unwrap();
    registry.end_fetch(&root);
}

#[test]
fn a_served_vault_whose_folder_was_emptied_is_no_longer_served() {
    use cerboid::registry::{Registry, WatchSettings};
    let env = env();
    let (_, own_id, root) = env.unfetched_vault();
    git::init_submodule(&root, None).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _entered = runtime.enter();
    let (events, _rx) = tokio::sync::broadcast::channel(16);
    let registry = Registry::new(
        env.ctx.clone(),
        WatchSettings {
            events,
            tracker: Arc::new(cerboid::watch::WriteTracker::default()),
            quiet: Duration::from_millis(30),
            fetch: cerboid::fetch::Interval::Every(Duration::from_secs(3600)),
        },
    )
    .unwrap();
    assert_eq!(registry.list().len(), 1);
    assert!(registry.begin_fetch(&root).unwrap_err().contains("already fetched"));

    for entry in std::fs::read_dir(&root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { std::fs::remove_dir_all(&path).unwrap() } else { std::fs::remove_file(&path).unwrap() }
    }
    // The next full check (here forced by a fetch mark ending) drops it.
    registry.end_fetch(&root);
    registry.refresh().unwrap();
    assert!(registry.list().is_empty());
    assert!(registry.resolve(&own_id).is_none());
}
