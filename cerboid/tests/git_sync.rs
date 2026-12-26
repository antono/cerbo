//! Sync through the daemon's write queue (change `add-vault-git`, tasks
//! 8.4–8.6; spec `vault-git` "Git operations do not race vault writes"): a
//! page write requested while a sync merges lands after the merge and stays
//! uncommitted. Remotes are local bare repositories; no network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::git::{self, git2};
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{Call, ClientKind, Event};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::{layout, CerboContext};
use cerboid::{Config, Running};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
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

/// The daemon's vault (`desktop`), another machine's clone (`laptop`), the
/// bare remote, and two pages both have.
struct Vaults {
    id: String,
    desktop: PathBuf,
    laptop: PathBuf,
    bare: PathBuf,
    berlin: String,
    visa: String,
}

impl Env {
    /// Start the daemon; with `slow_first_write`, the first queued write
    /// waits 600 ms before it runs, so a later request meets it running.
    fn start(&self, slow_first_write: bool) -> Running {
        let mut config = Config::new(self.ctx.clone(), self.paths.clone());
        config.registry_poll = Duration::from_millis(50);
        config.event_quiet = Duration::from_millis(30);
        config.embedder = Arc::new(|_| {
            let dim = cerbo_core::semantic::Embedder::dim(&MockEmbedder::default());
            LazyEmbedder::new(dim, || Ok(Box::new(MockEmbedder::default())))
        });
        if slow_first_write {
            let first = Arc::new(AtomicBool::new(true));
            config.before_write = Some(Arc::new(move || {
                if first.swap(false, Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(600));
                }
            }));
        }
        cerboid::spawn(config).unwrap().expect("no other daemon runs")
    }

    fn person(&self) -> Client {
        Client::connect(&self.paths.socket, ClientKind::Cli, Some("cerbo")).unwrap()
    }

    fn vaults(&self) -> Vaults {
        let bare = self.tmp.path().join("srv").join("notes.git");
        git2::Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
        let url = bare.to_string_lossy().into_owned();
        let path = self.tmp.path().join("vaults").join("desktop.cerbo");
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, "notes".to_string(), false).unwrap();
        let page_ctx = CerboContext { config_dir: vault.path.clone(), cache_dir: self.ctx.cache_dir.clone() };
        let berlin = cerbo_core::page::page_create(&page_ctx, "Berlin trip".to_string()).unwrap();
        cerbo_core::page::page_write(&page_ctx, berlin.clone(), "day one\n".to_string()).unwrap();
        let visa = cerbo_core::page::page_create(&page_ctx, "Visa".to_string()).unwrap();
        cerbo_core::page::page_write(&page_ctx, visa.clone(), "apply\n".to_string()).unwrap();
        git::init(&vault.path, Some(&url), &author()).unwrap();
        let repo = git2::Repository::open(&vault.path).unwrap();
        let mut config = repo.config().unwrap().open_level(git2::ConfigLevel::Local).unwrap();
        config.set_str("user.name", "Repo User").unwrap();
        config.set_str("user.email", "repo@example.com").unwrap();
        git::open(&vault.path).unwrap().push(None).unwrap();
        let laptop = self.tmp.path().join("laptop");
        git2::Repository::clone(&url, &laptop).unwrap();
        Vaults { id: vault.id, desktop: vault.path, laptop, bare, berlin, visa }
    }
}

fn page_file(root: &Path, uuid: &str) -> PathBuf {
    layout::object_dir(root, uuid).join(layout::PAGE_FILE)
}

fn commit_and_push(root: &Path, subject: &str) {
    let repo = git::open(root).unwrap();
    repo.commit_vault_data(subject, &author()).unwrap().unwrap();
    repo.push(None).unwrap();
}

fn remote_head(bare: &Path) -> String {
    git2::Repository::open_bare(bare).unwrap().refname_to_id("refs/heads/main").unwrap().to_string()
}

fn head_commit(root: &Path) -> String {
    git2::Repository::open(root).unwrap().head().unwrap().peel_to_commit().unwrap().id().to_string()
}

fn committed_text(root: &Path, uuid: &str) -> String {
    let repo = git2::Repository::open(root).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let entry = tree.get_path(Path::new(&format!("vault/{uuid}/page.md"))).unwrap();
    String::from_utf8(repo.find_blob(entry.id()).unwrap().content().to_vec()).unwrap()
}

#[test]
fn a_page_write_during_sync_lands_after_the_merge_and_stays_uncommitted() {
    let env = env();
    let v = env.vaults();
    // The other machine edits Berlin trip; this one commits a Visa edit, so
    // the sync makes a merge commit.
    std::fs::write(page_file(&v.laptop, &v.berlin), "day one\nday two\n").unwrap();
    commit_and_push(&v.laptop, "Edit Berlin trip");
    std::fs::write(page_file(&v.desktop, &v.visa), "apply\npay\n").unwrap();
    git::open(&v.desktop).unwrap().commit_vault_data("Edit Visa", &author()).unwrap().unwrap();
    // The sync is the first, slow write.
    let _daemon = env.start(true);
    let mut person = env.person();

    // Sync and, while it runs, a write of the same page.
    let mut syncer = env.person();
    let id = v.id.clone();
    let sync = std::thread::spawn(move || syncer.call(Call::GitSync { vault: id, merge_only: false, start: None, auth: None, ssh: None }));
    std::thread::sleep(Duration::from_millis(150));
    person
        .call(Call::PageEdit { vault: v.id.clone(), page: v.visa.clone(), content: "apply\npay\nwritten during sync\n".into(), base_version: None })
        .unwrap();
    let report = sync.join().unwrap().unwrap();
    assert_eq!(report["status"], "merged", "{report}");
    assert_eq!(report["outcome"], "merged", "{report}");

    // The write landed after the merge, and is not in the merge commit.
    assert_eq!(std::fs::read_to_string(page_file(&v.desktop, &v.visa)).unwrap(), "apply\npay\nwritten during sync\n");
    assert_eq!(std::fs::read_to_string(page_file(&v.desktop, &v.berlin)).unwrap(), "day one\nday two\n");
    assert_eq!(committed_text(&v.desktop, &v.visa), "apply\npay\n");
    assert_eq!(remote_head(&v.bare), head_commit(&v.desktop));
    let status = git::open(&v.desktop).unwrap().status().unwrap();
    assert_eq!(status.objects.len(), 1, "{status:?}");
    assert_eq!(status.objects[0].uuid, v.visa);
}

#[test]
fn a_page_write_requested_during_a_sync_waits_for_it() {
    let env = env();
    let v = env.vaults();
    std::fs::write(page_file(&v.laptop, &v.berlin), "day one\nday two\n").unwrap();
    commit_and_push(&v.laptop, "Edit Berlin trip");
    // The sync is the first, slow write; the page write is queued behind it.
    let _daemon = env.start(true);
    let mut syncer = env.person();
    let id = v.id.clone();
    let sync = std::thread::spawn(move || syncer.call(Call::GitSync { vault: id, merge_only: false, start: None, auth: None, ssh: None }));
    std::thread::sleep(Duration::from_millis(150));
    let mut person = env.person();
    person
        .call(Call::PageEdit { vault: v.id.clone(), page: v.visa.clone(), content: "apply\nlate\n".into(), base_version: None })
        .unwrap();
    // The write's answer came after the sync finished: the sync never saw
    // an uncommitted change and fast-forwarded.
    let report = sync.join().unwrap().unwrap();
    assert_eq!(report["outcome"], "fast_forward", "{report}");
    assert_eq!(std::fs::read_to_string(page_file(&v.desktop, &v.visa)).unwrap(), "apply\nlate\n");
    assert_eq!(std::fs::read_to_string(page_file(&v.desktop, &v.berlin)).unwrap(), "day one\nday two\n");
    assert_eq!(committed_text(&v.desktop, &v.visa), "apply\n");
}

#[test]
fn conflicts_through_the_daemon_are_resolved_then_synced_or_aborted() {
    let env = env();
    let v = env.vaults();
    std::fs::write(page_file(&v.laptop, &v.berlin), "day 1 (laptop)\n").unwrap();
    commit_and_push(&v.laptop, "Edit Berlin trip");
    let _daemon = env.start(false);
    let mut person = env.person();
    person
        .call(Call::PageEdit { vault: v.id.clone(), page: v.berlin.clone(), content: "day 1 (desktop)\n".into(), base_version: None })
        .unwrap();
    person.call(Call::GitCommit { vault: v.id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();

    // Uncommitted changes are refused first.
    person
        .call(Call::PageEdit { vault: v.id.clone(), page: v.visa.clone(), content: "draft\n".into(), base_version: None })
        .unwrap();
    let err = person.call(Call::GitSync { vault: v.id.clone(), merge_only: false, start: None, auth: None, ssh: None }).unwrap_err();
    assert!(err.message.contains("uncommitted"), "{}", err.message);
    person.call(Call::GitCommit { vault: v.id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();
    let before = head_commit(&v.desktop);

    let report = person.call(Call::GitSync { vault: v.id.clone(), merge_only: false, start: None, auth: None, ssh: None }).unwrap();
    assert_eq!(report["status"], "conflicts", "{report}");
    assert_eq!(report["conflicts"][0]["object"], v.berlin.as_str());
    assert_eq!(report["conflicts"][0]["kind"], "text");

    // While the sync waits on conflicts nothing is discarded and the trash
    // is not emptied (change `add-vault-history`).
    let err = person.call(Call::GitDiscard { vault: v.id.clone(), object: v.visa.clone() }).unwrap_err();
    assert!(err.message.contains("waiting on conflicts"), "{}", err.message);
    let err = person.call(Call::TrashEmpty { vault: v.id.clone() }).unwrap_err();
    assert!(err.message.contains("waiting on conflicts"), "{}", err.message);

    // An agent cannot abort (its sync and resolve tools are in
    // `git_agent_sync.rs`).
    agent::set_permission(&env.ctx, &v.id, AgentPermission::Auto).unwrap();
    let mut claude = Client::connect_bound(&env.paths.socket, ClientKind::Agent, Some("claude"), &v.id).unwrap();
    assert!(claude.call(Call::GitAbort { vault: v.id.clone() }).is_err());

    // Abort restores; a second sync stops again; theirs resolves and syncs.
    let aborted = person.call(Call::GitAbort { vault: v.id.clone() }).unwrap();
    assert_eq!(aborted["head"], before.as_str());
    assert_eq!(std::fs::read_to_string(page_file(&v.desktop, &v.berlin)).unwrap(), "day 1 (desktop)\n");
    let report = person.call(Call::GitSync { vault: v.id.clone(), merge_only: false, start: None, auth: None, ssh: None }).unwrap();
    assert_eq!(report["status"], "conflicts", "{report}");
    let resolved = person
        .call(Call::GitResolve {
            vault: v.id.clone(),
            object: v.berlin.clone(),
            resolution: Some("theirs".into()),
            content: None,
            kind: None,
        })
        .unwrap();
    assert_eq!(resolved["remaining"], serde_json::json!([]), "{resolved}");
    let report = person.call(Call::GitSync { vault: v.id.clone(), merge_only: false, start: None, auth: None, ssh: None }).unwrap();
    assert_eq!(report["status"], "merged", "{report}");
    assert!(report["pushed"].is_object(), "{report}");
    assert_eq!(std::fs::read_to_string(page_file(&v.desktop, &v.berlin)).unwrap(), "day 1 (laptop)\n");
    assert_eq!(remote_head(&v.bare), head_commit(&v.desktop));
}

#[test]
fn merge_only_runs_the_local_step_on_what_was_fetched() {
    let env = env();
    let v = env.vaults();
    std::fs::write(page_file(&v.laptop, &v.berlin), "day one\nday two\n").unwrap();
    commit_and_push(&v.laptop, "Edit Berlin trip");
    let _daemon = env.start(false);
    let mut person = env.person();
    // Nothing fetched yet from this client's point of view: the CLI fetches
    // itself, then asks the daemon to merge.
    git::fetch::fetch(&v.desktop, None).unwrap();
    let start = head_commit(&v.desktop);
    let step = person.call(Call::GitSync { vault: v.id.clone(), merge_only: true, start: Some(start), auth: None, ssh: None }).unwrap();
    assert_eq!(step["status"], "merged", "{step}");
    assert_eq!(step["outcome"], "fast_forward", "{step}");
    assert_eq!(step["needs_push"], false, "{step}");
    assert!(step.get("pushed").is_none(), "the local step never pushes: {step}");
    assert_eq!(std::fs::read_to_string(page_file(&v.desktop, &v.berlin)).unwrap(), "day one\nday two\n");
}

/// The `SyncConflict` events `client` hears within `within`.
fn sync_conflict_events(client: &mut Client, within: Duration) -> Vec<Event> {
    let deadline = std::time::Instant::now() + within;
    let mut out = Vec::new();
    while std::time::Instant::now() < deadline {
        if let Some(event) = client.next_event(Duration::from_millis(100)).unwrap()
            && matches!(event, Event::SyncConflict { .. })
        {
            out.push(event);
        }
    }
    out
}

#[test]
fn a_sync_that_stops_on_conflicts_is_announced_to_people_not_agents() {
    let env = env();
    let v = env.vaults();
    std::fs::write(page_file(&v.laptop, &v.berlin), "day 1 (laptop)\n").unwrap();
    commit_and_push(&v.laptop, "Edit Berlin trip");
    let _daemon = env.start(false);
    let mut person = env.person();
    person
        .call(Call::PageEdit { vault: v.id.clone(), page: v.berlin.clone(), content: "day 1 (desktop)\n".into(), base_version: None })
        .unwrap();
    person.call(Call::GitCommit { vault: v.id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();

    // The desktop app listens; so does an agent of the vault.
    let mut app = Client::connect(&env.paths.socket, ClientKind::App, Some("desktop")).unwrap();
    app.call(Call::Subscribe { vault: None, remote_changes: false }).unwrap();
    agent::set_permission(&env.ctx, &v.id, AgentPermission::Auto).unwrap();
    let mut claude = Client::connect_bound(&env.paths.socket, ClientKind::Agent, Some("claude"), &v.id).unwrap();
    claude.call(Call::Subscribe { vault: None, remote_changes: false }).unwrap();

    // The CLI runs the sync: it fetches itself and asks for the local step.
    git::fetch::fetch(&v.desktop, None).unwrap();
    let step = person
        .call(Call::GitSync { vault: v.id.clone(), merge_only: true, start: Some(head_commit(&v.desktop)), auth: None, ssh: None })
        .unwrap();
    assert_eq!(step["status"], "conflicts", "{step}");

    let heard = sync_conflict_events(&mut app, Duration::from_secs(2));
    let [Event::SyncConflict { vault, branch, remote_commits, conflicts }] = heard.as_slice() else {
        panic!("expected one SyncConflict, got {heard:?}")
    };
    assert_eq!(vault, &v.id);
    assert_eq!(branch, "main");
    assert_eq!(*remote_commits, 1);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].object, v.berlin);
    assert_eq!(conflicts[0].title, "Berlin trip");
    assert_eq!(conflicts[0].kind, git::ConflictKind::Text);
    let heard = sync_conflict_events(&mut claude, Duration::from_millis(300));
    assert!(heard.is_empty(), "an agent connection got {heard:?}");

    // A full sync through the daemon that stops again is announced too.
    person.call(Call::GitAbort { vault: v.id.clone() }).unwrap();
    let report = person.call(Call::GitSync { vault: v.id.clone(), merge_only: false, start: None, auth: None, ssh: None }).unwrap();
    assert_eq!(report["status"], "conflicts", "{report}");
    assert_eq!(sync_conflict_events(&mut app, Duration::from_secs(2)).len(), 1);
}

#[test]
fn the_conflict_list_of_a_stopped_sync_holds_each_side_and_the_merged_page() {
    // add-vault-git 9.4: the desktop's conflict list reads the stopped sync
    // with `git_conflicts`, also after a restart, without fetching.
    let env = env();
    let v = env.vaults();
    std::fs::write(page_file(&v.laptop, &v.berlin), "day 1 (laptop)\n").unwrap();
    commit_and_push(&v.laptop, "Edit Berlin trip");
    let _daemon = env.start(false);
    let mut person = env.person();
    assert_eq!(person.call(Call::GitConflicts { vault: v.id.clone() }).unwrap(), serde_json::Value::Null);
    person
        .call(Call::PageEdit { vault: v.id.clone(), page: v.berlin.clone(), content: "day 1 (desktop)\n".into(), base_version: None })
        .unwrap();
    person.call(Call::GitCommit { vault: v.id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();
    let report = person.call(Call::GitSync { vault: v.id.clone(), merge_only: false, start: None, auth: None, ssh: None }).unwrap();
    assert_eq!(report["status"], "conflicts", "{report}");

    let list = person.call(Call::GitConflicts { vault: v.id.clone() }).unwrap();
    assert_eq!(list["branch"], "main", "{list}");
    assert_eq!(list["remote_commits"], 1, "{list}");
    assert_eq!(list["interrupted"], false, "{list}");
    let [conflict] = list["conflicts"].as_array().unwrap().as_slice() else { panic!("{list}") };
    assert_eq!(conflict["object"], v.berlin.as_str());
    assert_eq!(conflict["title"], "Berlin trip");
    assert_eq!(conflict["kind"], "text");
    assert_eq!(conflict["base"], "day one\n");
    assert_eq!(conflict["local"], "day 1 (desktop)\n");
    assert_eq!(conflict["remote"], "day 1 (laptop)\n");
    let merged = conflict["merged"].as_str().unwrap();
    assert!(merged.contains("<<<<<<<") && merged.contains("day 1 (desktop)") && merged.contains("day 1 (laptop)"), "{merged}");

    // Edited content resolves it; the list then holds no open conflict, and
    // the sync goes on.
    person
        .call(Call::GitResolve {
            vault: v.id.clone(),
            object: v.berlin.clone(),
            resolution: None,
            content: Some("day 1 (both)\n".into()),
            kind: None,
        })
        .unwrap();
    let list = person.call(Call::GitConflicts { vault: v.id.clone() }).unwrap();
    assert_eq!(list["conflicts"], serde_json::json!([]), "{list}");
    let report = person.call(Call::GitSync { vault: v.id.clone(), merge_only: false, start: None, auth: None, ssh: None }).unwrap();
    assert_eq!(report["status"], "merged", "{report}");
    assert_eq!(person.call(Call::GitConflicts { vault: v.id.clone() }).unwrap(), serde_json::Value::Null);
    assert_eq!(committed_text(&v.desktop, &v.berlin), "day 1 (both)\n");
    assert_eq!(remote_head(&v.bare), head_commit(&v.desktop));
}
