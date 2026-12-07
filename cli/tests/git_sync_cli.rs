//! `cerbo git sync`, `resolve`, `abort` and `merge-ttl` (change
//! `add-vault-git`, task 8.7). Remotes are local bare repositories (one served
//! by an in-process HTTP server on 127.0.0.1 that runs `git http-backend`);
//! no daemon runs, so the CLI works on the files. No network.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::git2::{Repository, Signature};
use cerbo_core::{git, layout};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

#[path = "../../core/tests/support/mock_git_http.rs"]
mod mock_git_http;

const ID: &str = "00000000-0000-4000-8000-000000000137";
const PAGE: &str = "7f3a9c1e-0000-4000-8000-000000000137";
const OTHER: &str = "7f3a9c1e-0000-4000-8000-000000000138";

struct Env {
    xdg: TempDir,
    home: TempDir,
    tmp: TempDir,
}

impl Env {
    fn new() -> Self {
        let home = TempDir::new().unwrap();
        std::fs::write(home.path().join(".gitconfig"), "[user]\n\tname = Test User\n\temail = test@example.com\n").unwrap();
        Self { xdg: TempDir::new().unwrap(), home, tmp: TempDir::new().unwrap() }
    }

    fn run(&self, vault: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cerbo"))
            .env("HOME", self.home.path())
            .env("XDG_CONFIG_HOME", self.xdg.path().join("config"))
            .env("XDG_CACHE_HOME", self.xdg.path().join("cache"))
            .env("XDG_RUNTIME_DIR", self.xdg.path().join("run"))
            .env_remove("CERBO_GIT_USERNAME")
            .env_remove("CERBO_GIT_TOKEN")
            .current_dir(self.tmp.path())
            .arg("git")
            .arg("--vault")
            .arg(vault)
            .args(args)
            .output()
            .unwrap()
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.tmp.path().join(rel)
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

fn meta(uuid: &str, title: &str) -> String {
    format!("<cerbo:///{uuid}> a <https://schema.org/NoteDigitalDocument> ; <https://schema.org/name> \"{title}\" .\n")
}

fn set_page(root: &Path, uuid: &str, text: &str) {
    std::fs::write(layout::object_dir(root, uuid).join(layout::PAGE_FILE), text).unwrap();
}

fn page(root: &Path, uuid: &str) -> String {
    std::fs::read_to_string(layout::object_dir(root, uuid).join(layout::PAGE_FILE)).unwrap()
}

/// A bare remote, the vault under test (`laptop`, pushed) and another
/// machine's clone (`desktop`).
fn machines(env: &Env) -> (PathBuf, PathBuf, PathBuf) {
    let bare = env.path("srv/notes.git");
    Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
    let laptop = env.path("laptop");
    for (uuid, title) in [(PAGE, "Berlin trip"), (OTHER, "Visa")] {
        let dir = layout::object_dir(&laptop, uuid);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(layout::PAGE_FILE), "one\ntwo\nthree\n").unwrap();
        std::fs::write(dir.join(layout::META_FILE), meta(uuid, title)).unwrap();
    }
    std::fs::write(layout::config_file(&laptop), format!("id = \"{ID}\"\n")).unwrap();
    git::init(&laptop, Some(&bare.to_string_lossy()), &author()).unwrap();
    git::open(&laptop).unwrap().push(None).unwrap();
    let desktop = env.path("desktop");
    Repository::clone(&bare.to_string_lossy(), &desktop).unwrap();
    (bare, laptop, desktop)
}

fn commit(root: &Path, subject: &str, push: bool) {
    let repo = git::open(root).unwrap();
    repo.commit_vault_data(subject, &author()).unwrap().unwrap();
    if push {
        repo.push(None).unwrap();
    }
}

fn head(root: &Path) -> String {
    Repository::open(root).unwrap().head().unwrap().peel_to_commit().unwrap().id().to_string()
}

fn remote_head(bare: &Path) -> String {
    Repository::open_bare(bare).unwrap().refname_to_id("refs/heads/main").unwrap().to_string()
}

#[test]
fn sync_fast_forwards_and_refuses_uncommitted_changes() {
    let env = Env::new();
    let (bare, laptop, desktop) = machines(&env);
    set_page(&desktop, OTHER, "one\ntwo\nthree\nfour\n");
    commit(&desktop, "Edit Visa", true);

    set_page(&laptop, PAGE, "draft\n");
    let out = env.run(&laptop, &["sync"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("uncommitted change"), "{}", stderr(&out));
    assert_eq!(page(&laptop, OTHER), "one\ntwo\nthree\n", "nothing merged");
    set_page(&laptop, PAGE, "one\ntwo\nthree\n");

    let out = env.run(&laptop, &["sync"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("Fast-forwarded main"), "{}", stdout(&out));
    assert!(stdout(&out).contains("Nothing to push"), "{}", stdout(&out));
    assert_eq!(page(&laptop, OTHER), "one\ntwo\nthree\nfour\n");
    assert_eq!(head(&laptop), remote_head(&bare));
}

#[test]
fn sync_merges_both_sides_and_pushes_the_merge_commit() {
    let env = Env::new();
    let (bare, laptop, desktop) = machines(&env);
    set_page(&desktop, OTHER, "one\ntwo\nthree\nfour\n");
    commit(&desktop, "Edit Visa", true);
    set_page(&laptop, PAGE, "one\ntwo\nthree\nzero\n");
    commit(&laptop, "Edit Berlin trip", false);

    let out = env.run(&laptop, &["sync", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(report["status"], "merged");
    assert_eq!(report["outcome"], "merged");
    assert_eq!(report["remote_commits"], 1);
    assert_eq!(report["pushed"]["commit"], report["merge_commit"]);
    assert_eq!(remote_head(&bare), head(&laptop));
    let message = Repository::open(&laptop).unwrap().head().unwrap().peel_to_commit().unwrap().message().unwrap().to_string();
    assert!(message.starts_with("Merge 1 remote commit into main"), "{message}");
}

#[test]
fn conflicts_stop_sync_and_resolve_finishes_it() {
    let env = Env::new();
    let (bare, laptop, desktop) = machines(&env);
    set_page(&desktop, PAGE, "one\nTWO (desktop)\nthree\n");
    commit(&desktop, "Edit Berlin trip", true);
    set_page(&laptop, PAGE, "one\nTWO (laptop)\nthree\n");
    commit(&laptop, "Edit Berlin trip", false);
    let remote_before = remote_head(&bare);

    let out = env.run(&laptop, &["sync"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Sync stopped on 1 conflict(s)"), "{text}");
    assert!(text.contains(&format!("Berlin trip ({PAGE}): text changed on both sides")), "{text}");
    assert_eq!(remote_head(&bare), remote_before, "nothing pushed");

    // Commit is refused while the sync waits.
    let out = env.run(&laptop, &["commit"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("cerbo git resolve"), "{}", stderr(&out));

    let resolution = env.path("resolved.md");
    std::fs::write(&resolution, "one\nTWO (both)\nthree\n").unwrap();
    let out = env.run(&laptop, &["resolve", PAGE, "--content", &resolution.to_string_lossy(), "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(report["remaining"], serde_json::json!([]));
    assert_eq!(report["sync"]["status"], "merged");
    assert_eq!(page(&laptop, PAGE), "one\nTWO (both)\nthree\n");
    assert_eq!(remote_head(&bare), head(&laptop));
    let message = Repository::open(&laptop).unwrap().head().unwrap().peel_to_commit().unwrap().message().unwrap().to_string();
    assert!(message.contains(&format!("Cerbo-Resolved: {PAGE} text edited by user\n")), "{message}");
}

#[test]
fn abort_restores_the_vault_from_before_the_sync() {
    let env = Env::new();
    let (_bare, laptop, desktop) = machines(&env);
    set_page(&desktop, PAGE, "one\nTWO (desktop)\nthree\n");
    commit(&desktop, "Edit Berlin trip", true);
    set_page(&laptop, PAGE, "one\nTWO (laptop)\nthree\n");
    commit(&laptop, "Edit Berlin trip", false);
    let before = head(&laptop);

    assert_eq!(env.run(&laptop, &["sync"]).status.code(), Some(1));
    assert!(page(&laptop, PAGE).contains("<<<<<<<"));
    let out = env.run(&laptop, &["abort"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("Aborted the sync"), "{}", stdout(&out));
    assert_eq!(head(&laptop), before);
    assert_eq!(page(&laptop, PAGE), "one\nTWO (laptop)\nthree\n");

    let out = env.run(&laptop, &["abort"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("no sync is waiting"), "{}", stderr(&out));
}

#[test]
fn resolve_takes_a_side_of_a_trashed_vs_edited_conflict() {
    let env = Env::new();
    let (_bare, laptop, desktop) = machines(&env);
    std::fs::create_dir_all(layout::trash_dir(&desktop)).unwrap();
    std::fs::rename(
        layout::object_dir(&desktop, PAGE),
        layout::trash_dir(&desktop).join(format!("20261205T101010.123456Z-{PAGE}")),
    )
    .unwrap();
    commit(&desktop, "Trash Berlin trip", true);
    set_page(&laptop, PAGE, "one\ntwo\nthree\nfour\n");
    commit(&laptop, "Edit Berlin trip", false);

    let out = env.run(&laptop, &["sync"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout(&out).contains("'theirs' trashes it"), "{}", stdout(&out));
    let out = env.run(&laptop, &["resolve", PAGE, "theirs"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("Pushed main"), "{}", stdout(&out));
    assert!(!layout::object_dir(&laptop, PAGE).exists());
}

#[test]
fn merge_ttl_merges_triples_into_ours_and_reports_conflicts() {
    let env = Env::new();
    let dir = env.path("ttl");
    std::fs::create_dir_all(&dir).unwrap();
    let (base, ours, theirs) = (dir.join("base.ttl"), dir.join("ours.ttl"), dir.join("theirs.ttl"));
    std::fs::write(&base, meta(PAGE, "Trip")).unwrap();
    std::fs::write(&ours, format!("{}<cerbo:///{PAGE}> a <https://schema.org/Event> .\n", meta(PAGE, "Trip"))).unwrap();
    std::fs::write(&theirs, meta(PAGE, "Berlin")).unwrap();
    let run = |args: &[&Path]| {
        Command::new(env!("CARGO_BIN_EXE_cerbo"))
            .env("HOME", env.home.path())
            .env("XDG_CONFIG_HOME", env.xdg.path().join("config"))
            .arg("git")
            .arg("merge-ttl")
            .args(args)
            .output()
            .unwrap()
    };
    let out = run(&[&base, &ours, &theirs]);
    assert!(out.status.success(), "{}", stderr(&out));
    let merged = std::fs::read_to_string(&ours).unwrap();
    assert!(merged.contains("Berlin") && merged.contains("Event") && !merged.contains("\"Trip\""), "{merged}");

    // Both renamed: a conflict, ours keeps its title.
    std::fs::write(&ours, meta(PAGE, "Munich")).unwrap();
    let out = run(&[&base, &ours, &theirs]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("Conflict"), "{}", stderr(&out));
    assert!(std::fs::read_to_string(&ours).unwrap().contains("Munich"));

    std::fs::write(&theirs, "not turtle {").unwrap();
    let before = std::fs::read_to_string(&ours).unwrap();
    let out = run(&[&base, &ours, &theirs]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(std::fs::read_to_string(&ours).unwrap(), before);
}

#[test]
fn headless_sync_takes_the_environment_credentials_and_never_prompts() {
    const TOKEN: &str = "tok-137-secret";
    let env = Env::new();
    let (bare, laptop, desktop) = machines(&env);
    set_page(&desktop, OTHER, "one\ntwo\nthree\nfour\n");
    commit(&desktop, "Edit Visa", true);
    set_page(&laptop, PAGE, "one\ntwo\nthree\nzero\n");
    commit(&laptop, "Edit Berlin trip", false);
    // The laptop's remote is now a forge that demands basic auth.
    let server = mock_git_http::MockGitHttp::start(bare.parent().unwrap());
    let header = mock_git_http::basic("ann", TOKEN);
    server.with(|s| s.require_auth = Some(header.clone()));
    Repository::open(&laptop).unwrap().remote_set_url("origin", &server.url("notes.git")).unwrap();
    let store = env.path("credentials.json");

    // Standard input is not a terminal (`output()` gives none).
    let out = Command::new(env!("CARGO_BIN_EXE_cerbo"))
        .env("HOME", env.home.path())
        .env("XDG_CONFIG_HOME", env.xdg.path().join("config"))
        .env("XDG_CACHE_HOME", env.xdg.path().join("cache"))
        .env("XDG_RUNTIME_DIR", env.xdg.path().join("run"))
        .env("CERBO_TEST_CREDENTIAL_FILE", &store)
        .env("CERBO_GIT_USERNAME", "ann")
        .env("CERBO_GIT_TOKEN", TOKEN)
        .current_dir(env.tmp.path())
        .args(["git", "--vault"])
        .arg(&laptop)
        .arg("sync")
        .output()
        .unwrap();
    let (text, err) = (stdout(&out), stderr(&out));
    assert!(out.status.success(), "{err}");
    assert!(text.contains("Merged 1 remote commit(s) into main"), "{text}");
    assert_eq!(remote_head(&bare), head(&laptop), "the merge commit was pushed over HTTP");
    assert!(server.with(|s| s.auth_headers.contains(&header)), "the environment credentials were sent");
    assert!(!err.contains("Username for") && !err.contains("Token for"), "nothing is prompted: {err}");
    assert!(!text.contains(TOKEN) && !err.contains(TOKEN), "the token is never printed");
    // Environment credentials are not stored.
    let stored = std::fs::read_to_string(&store).unwrap_or_default();
    assert!(!stored.contains(TOKEN), "{stored}");
}
