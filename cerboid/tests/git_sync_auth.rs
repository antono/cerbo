//! A person's sync through the daemon asks for credentials (change
//! `add-vault-git`; spec `vault-git-credentials` "Asking for credentials",
//! design D7): a remote that wants a user name and token, with none stored,
//! answers `auth_required`; the desktop then calls again with what the person
//! typed, and the daemon stores it only after the sync worked. An agent is
//! never asked and may not pass credentials. The remote is an in-process git
//! smart-HTTP server on 127.0.0.1 (`git http-backend`); no network.
//!
//! Its own test binary: it points the credential store at a file through the
//! process environment.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

#[path = "../../core/tests/support/mock_git_http.rs"]
mod mock_git_http;

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::git::{self, git2};
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{self, Call, ClientKind, GitAuth};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::{layout, CerboContext};
use cerboid::Config;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const TOKEN: &str = "tok-137-secret";

fn author() -> git2::Signature<'static> {
    git2::Signature::now("Test User", "test@example.com").unwrap()
}

fn remote_head(bare: &Path) -> String {
    git2::Repository::open_bare(bare).unwrap().refname_to_id("refs/heads/main").unwrap().to_string()
}

fn head_commit(root: &Path) -> String {
    git2::Repository::open(root).unwrap().head().unwrap().peel_to_commit().unwrap().id().to_string()
}

fn sync(auth: Option<GitAuth>, vault: &str) -> Call {
    Call::GitSync { vault: vault.to_string(), merge_only: false, start: None, auth, ssh: None }
}

#[test]
fn a_person_s_sync_asks_for_credentials_and_stores_them_after_it_worked() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join("credentials.json");
    // SAFETY: this test binary holds this one test, so no other thread reads
    // the environment meanwhile.
    unsafe {
        std::env::set_var(cerbo_core::git::credentials::TEST_STORE_ENV, &store);
        std::env::remove_var("CERBO_GIT_USERNAME");
        std::env::remove_var("CERBO_GIT_TOKEN");
    }
    let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
    let paths = DaemonPaths::in_dir(tmp.path().join("run").join("cerbo"));

    // A vault pushed to a bare repository, whose `origin` is then a forge
    // that demands basic auth; one local commit waits to be pushed.
    let bare = tmp.path().join("srv").join("notes.git");
    git2::Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
    let path = tmp.path().join("vaults").join("desktop.cerbo");
    let (vault, _) = cerbo_core::vault::vault_create(&ctx, &path, "notes".to_string(), false).unwrap();
    let page_ctx = CerboContext { config_dir: vault.path.clone(), cache_dir: ctx.cache_dir.clone() };
    let page = cerbo_core::page::page_create(&page_ctx, "Berlin trip".to_string()).unwrap();
    cerbo_core::page::page_write(&page_ctx, page.clone(), "day one\n".to_string()).unwrap();
    git::init(&vault.path, Some(&bare.to_string_lossy()), &author()).unwrap();
    git::open(&vault.path).unwrap().push(None).unwrap();
    std::fs::write(layout::object_dir(&vault.path, &page).join(layout::PAGE_FILE), "day one\nday two\n").unwrap();
    git::open(&vault.path).unwrap().commit_vault_data("Edit Berlin trip", &author()).unwrap().unwrap();
    let server = mock_git_http::MockGitHttp::start(bare.parent().unwrap());
    let header = mock_git_http::basic("ann", TOKEN);
    server.with(|s| s.require_auth = Some(header.clone()));
    let url = server.url("notes.git");
    git2::Repository::open(&vault.path).unwrap().remote_set_url("origin", &url).unwrap();
    let pushed_before = remote_head(&bare);

    let mut config = Config::new(ctx.clone(), paths.clone());
    config.registry_poll = Duration::from_millis(50);
    config.event_quiet = Duration::from_millis(30);
    config.embedder = Arc::new(|_| {
        let dim = cerbo_core::semantic::Embedder::dim(&MockEmbedder::default());
        LazyEmbedder::new(dim, || Ok(Box::new(MockEmbedder::default())))
    });
    let _daemon = cerboid::spawn(config).unwrap().expect("no other daemon runs");
    let mut app = Client::connect(&paths.socket, ClientKind::App, Some("cerbo-desktop")).unwrap();
    let stored = || std::fs::read_to_string(&store).unwrap_or_default();

    // Nothing stored: the desktop is told the remote wants credentials.
    let err = app.call(sync(None, &vault.id)).unwrap_err();
    assert_eq!(err.code, rpc::CODE_AUTH_REQUIRED, "{err:?}");
    assert!(err.message.contains("needs a user name and a personal access token"), "{}", err.message);
    assert_eq!(remote_head(&bare), pushed_before);

    // A token the remote refuses: auth_required again, nothing stored, and
    // the error says a token with write access is needed to push.
    let wrong = GitAuth { username: "ann".into(), token: "not-the-token".into() };
    let err = app.call(sync(Some(wrong), &vault.id)).unwrap_err();
    assert_eq!(err.code, rpc::CODE_AUTH_REQUIRED, "{err:?}");
    assert!(err.message.contains("refused the user name and token"), "{}", err.message);
    assert!(err.message.contains("write access"), "{}", err.message);
    assert!(!err.message.contains("not-the-token"), "{}", err.message);
    assert!(!stored().contains("not-the-token"), "refused credentials are not stored");

    // A token that may read but not push: the fetch works, the push is
    // refused, and the token is not remembered either.
    server.with(|s| s.read_only = Some(mock_git_http::basic("ann", "read-only-137")));
    let read_only = GitAuth { username: "ann".into(), token: "read-only-137".into() };
    let err = app.call(sync(Some(read_only), &vault.id)).unwrap_err();
    assert_eq!(err.code, rpc::CODE_AUTH_REQUIRED, "{err:?}");
    assert!(err.message.contains("write access"), "{}", err.message);
    assert!(!stored().contains("read-only-137"), "a token that could not push is not stored: {}", stored());
    assert_eq!(remote_head(&bare), pushed_before);

    // The right ones: the sync pushes, and only now are they stored.
    let right = GitAuth { username: "ann".into(), token: TOKEN.into() };
    let report = app.call(sync(Some(right), &vault.id)).unwrap();
    assert_eq!(report["status"], "merged", "{report}");
    assert!(!report.to_string().contains(TOKEN), "the token never comes back: {report}");
    assert_eq!(remote_head(&bare), head_commit(&vault.path), "the local commit was pushed over HTTP");
    let held: serde_json::Value = serde_json::from_str(&stored()).unwrap();
    let key = git::credentials::key_for_url(&url).unwrap();
    assert_eq!(held[&key]["username"], "ann", "{held}");
    assert_eq!(held[&key]["token"], TOKEN);
    assert!(server.with(|s| s.auth_headers.contains(&header)));

    // The next sync uses the stored ones without asking.
    let report = app.call(sync(None, &vault.id)).unwrap();
    assert_eq!(report["status"], "merged", "{report}");

    // An agent may not pass credentials, and is never asked: with the stored
    // ones gone, its sync fails as a plain failure, not auth_required.
    std::fs::write(&store, "{}").unwrap();
    agent::set_permission(&ctx, &vault.id, AgentPermission::Auto).unwrap();
    let mut claude = Client::connect_bound(&paths.socket, ClientKind::Agent, Some("claude"), &vault.id).unwrap();
    let given = GitAuth { username: "ann".into(), token: TOKEN.into() };
    let err = claude.call(sync(Some(given), &vault.id)).unwrap_err();
    assert_eq!(err.code, rpc::CODE_BAD_REQUEST, "{err:?}");
    let err = claude.call(sync(None, &vault.id)).unwrap_err();
    assert_eq!(err.code, rpc::CODE_FAILED, "{err:?}");
    assert!(err.message.contains("authentication failed"), "{}", err.message);
    assert_eq!(stored(), "{}", "nothing was stored for the agent");
}
