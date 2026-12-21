//! Enabling git and setting the remote through the daemon (change
//! `add-git-setup-in-vault-info`, task 1.2; spec `vault-git`, "Set the
//! remote"): both calls go through the vault's write queue, for a person's
//! client only. Remotes are local bare repositories; no network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::git::{self, fetch, git2};
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{self, Call, ClientKind};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::CerboContext;
use cerboid::{Config, Running};
use std::path::PathBuf;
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
    // Cerbo's own identity, for a machine whose git config has none.
    std::fs::create_dir_all(&ctx.config_dir).unwrap();
    std::fs::write(
        git::settings_path(&ctx.config_dir),
        "[user]\nname = \"Test User\"\nemail = \"test@example.com\"\n",
    )
    .unwrap();
    let paths = DaemonPaths::in_dir(tmp.path().join("run").join("cerbo"));
    Env { tmp, ctx, paths }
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

    fn person(&self) -> Client {
        Client::connect(&self.paths.socket, ClientKind::App, Some("cerbo-desktop")).unwrap()
    }

    /// A registered vault with one page, not git-backed: its id and root.
    fn vault(&self) -> (String, PathBuf) {
        let path = self.tmp.path().join("vaults").join("notes.cerbo");
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, "notes".to_string(), false).unwrap();
        let page_ctx = CerboContext { config_dir: vault.path.clone(), cache_dir: self.ctx.cache_dir.clone() };
        let berlin = cerbo_core::page::page_create(&page_ctx, "Berlin trip".to_string()).unwrap();
        cerbo_core::page::page_write(&page_ctx, berlin, "day one\n".to_string()).unwrap();
        (vault.id, vault.path)
    }

    /// An empty bare repository whose HEAD is `main`, as a local URL.
    fn bare(&self, name: &str) -> (PathBuf, String) {
        let bare = self.tmp.path().join("srv").join(name);
        git2::Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
        let url = bare.to_string_lossy().into_owned();
        (bare, url)
    }
}

fn origin(root: &std::path::Path) -> Option<String> {
    let repo = git2::Repository::open(root).unwrap();
    let url = repo.find_remote("origin").ok().and_then(|r| r.url().ok().map(str::to_string));
    url
}

#[test]
fn agents_may_neither_enable_git_nor_set_the_remote() {
    let env = env();
    let (id, root) = env.vault();
    let _daemon = env.start();
    agent::set_permission(&env.ctx, &id, AgentPermission::Auto).unwrap();
    let mut claude = Client::connect_bound(&env.paths.socket, ClientKind::Agent, Some("claude"), &id).unwrap();

    let err = claude.call(Call::GitInit { vault: id.clone(), remote: None }).unwrap_err();
    assert_eq!(err.code, rpc::CODE_FORBIDDEN, "{}", err.message);
    assert!(err.message.contains("ask the user to enable git"), "{}", err.message);
    assert!(!root.join(".git").exists(), "nothing was created");

    git::init(&root, None, &git2::Signature::now("Test User", "test@example.com").unwrap()).unwrap();
    let err = claude
        .call(Call::GitRemote { vault: id.clone(), url: "https://forge.example/u/notes.git".into() })
        .unwrap_err();
    assert_eq!(err.code, rpc::CODE_FORBIDDEN, "{}", err.message);
    assert!(err.message.contains("ask the user to set the vault's remote"), "{}", err.message);
    assert_eq!(origin(&root), None, "origin is unchanged");
}

#[test]
fn a_person_enables_git_sets_the_remote_and_syncs_through_the_daemon() {
    let env = env();
    let (id, root) = env.vault();
    let (bare, url) = env.bare("notes.git");
    let _daemon = env.start();
    let mut person = env.person();

    // The remote cannot be set before git is enabled.
    let err = person.call(Call::GitRemote { vault: id.clone(), url: url.clone() }).unwrap_err();
    assert!(err.message.contains("enable git"), "{}", err.message);

    let report = person.call(Call::GitInit { vault: id.clone(), remote: None }).unwrap();
    assert_eq!(report["branch"], "main", "{report}");
    assert_eq!(report["remote"], false, "{report}");
    assert!(git::is_git_backed(&root));
    let repo = git2::Repository::open(&root).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.id().to_string(), report["commit"].as_str().unwrap());
    assert!(head.author().name().is_ok_and(|n| !n.is_empty()));

    // A second init is refused and changes nothing.
    let err = person.call(Call::GitInit { vault: id.clone(), remote: None }).unwrap_err();
    assert!(err.message.contains("already a git repository"), "{}", err.message);

    // An SSH URL holding a password is refused and never echoed; origin
    // stays unset (change `add-ssh-remotes`: SSH itself is taken).
    let err = person
        .call(Call::GitRemote { vault: id.clone(), url: "ssh://git:tok137@forge.example/u/notes.git".into() })
        .unwrap_err();
    assert!(!err.message.contains("tok137"), "{}", err.message);
    assert_eq!(origin(&root), None);

    let set = person.call(Call::GitRemote { vault: id.clone(), url: url.clone() }).unwrap();
    assert_eq!(set, serde_json::json!({ "remote": url, "changed": true }));
    assert!(git2::Repository::open_bare(&bare).unwrap().refname_to_id("refs/heads/main").is_err(), "nothing pushed");
    let again = person.call(Call::GitRemote { vault: id.clone(), url: url.clone() }).unwrap();
    assert_eq!(again["changed"], false, "{again}");

    let synced = person.call(Call::GitSync { vault: id.clone(), merge_only: false, start: None, auth: None, ssh: None }).unwrap();
    assert_eq!(synced["status"], "merged", "{synced}");
    let pushed = git2::Repository::open_bare(&bare).unwrap().refname_to_id("refs/heads/main").unwrap();
    assert_eq!(pushed, head.id());

    // A new URL forgets the announced head of the old remote.
    fetch::record_announced(&env.ctx, &id, &pushed.to_string()).unwrap();
    let (_, other) = env.bare("other.git");
    let set = person.call(Call::GitRemote { vault: id.clone(), url: other.clone() }).unwrap();
    assert_eq!(set["changed"], true, "{set}");
    assert_eq!(origin(&root).as_deref(), Some(other.as_str()));
    assert!(!fetch::is_announced(&env.ctx, &id, &pushed.to_string()));
}

#[test]
fn git_init_with_a_remote_sets_origin_and_pushes_nothing() {
    let env = env();
    let (id, root) = env.vault();
    let (bare, url) = env.bare("notes.git");
    let _daemon = env.start();
    let mut person = env.person();

    let err = person
        .call(Call::GitInit { vault: id.clone(), remote: Some("https://token@forge.example/u/notes.git".into()) })
        .unwrap_err();
    assert!(err.message.contains("user name, password or token"), "{}", err.message);
    assert!(!err.message.contains("token@"), "the URL is never echoed");
    assert!(!root.join(".git").exists(), "nothing was created");

    let report = person.call(Call::GitInit { vault: id.clone(), remote: Some(url.clone()) }).unwrap();
    assert_eq!(report["remote"], true, "{report}");
    assert_eq!(origin(&root).as_deref(), Some(url.as_str()));
    assert!(git2::Repository::open_bare(&bare).unwrap().refname_to_id("refs/heads/main").is_err(), "nothing pushed");
}
