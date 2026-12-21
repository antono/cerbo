//! The agent sync and resolve tools through the daemon (change
//! `add-vault-git`, tasks 10.3, 10.4 and 10.8; spec `agent-vault-git` "Sync
//! tool", "Resolve conflict tool"; spec `vault-git-lfs` "Missing attachment
//! content"): `git_sync` pushes without asking at `auto` and asks once
//! before the push at `approve`, conflicts reach the agent with their texts,
//! `git_resolve` waits for an approval showing both sides and is recorded as
//! resolved by the agent, and attachment reads name an attachment whose
//! bytes were never downloaded. Remotes are local bare repositories; no
//! network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::git::{self, git2};
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{self, Call, ClientKind};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::{layout, CerboContext};
use cerboid::{Config, Running};
use serde_json::json;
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

/// The daemon's vault (`desktop`), another machine's clone (`laptop`), the
/// bare remote, and the pages both have.
struct Vaults {
    id: String,
    desktop: PathBuf,
    page_ctx: CerboContext,
    laptop: PathBuf,
    bare: PathBuf,
    berlin: String,
    visa: String,
}

impl Env {
    fn start(&self) -> Running {
        let mut config = Config::new(self.ctx.clone(), self.paths.clone());
        config.registry_poll = Duration::from_millis(50);
        config.event_quiet = Duration::from_millis(30);
        config.git_fetch = cerboid::fetch::Interval::Every(Duration::from_secs(3600));
        config.embedder = Arc::new(|_| {
            let dim = cerbo_core::semantic::Embedder::dim(&MockEmbedder::default());
            LazyEmbedder::new(dim, || Ok(Box::new(MockEmbedder::default())))
        });
        cerboid::spawn(config).unwrap().expect("no other daemon runs")
    }

    fn person(&self) -> Client {
        Client::connect(&self.paths.socket, ClientKind::Cli, Some("cerbo")).unwrap()
    }

    fn agent(&self, vault: &str) -> Client {
        Client::connect_bound(&self.paths.socket, ClientKind::Agent, Some("claude"), vault).unwrap()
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
        Vaults { id: vault.id, desktop: vault.path, page_ctx, laptop, bare, berlin, visa }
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

fn head_message(root: &Path) -> String {
    git2::Repository::open(root).unwrap().head().unwrap().peel_to_commit().unwrap().message().unwrap().to_string()
}

fn edit(person: &mut Client, v: &Vaults, page: &str, text: &str) {
    person
        .call(Call::PageEdit { vault: v.id.clone(), page: page.to_string(), content: text.into(), base_version: None })
        .unwrap();
}

/// The approval queue as a person sees it, once it holds `count` requests.
fn wait_queue(person: &mut Client, count: usize) -> Vec<rpc::ApprovalInfo> {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while std::time::Instant::now() < deadline {
        let list: Vec<rpc::ApprovalInfo> =
            serde_json::from_value(person.call(Call::ApprovalList { vault: None }).unwrap()).unwrap();
        if list.len() == count {
            return list;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("the approval queue never held {count} requests");
}

fn approvals(person: &mut Client) -> usize {
    person.call(Call::ApprovalList { vault: None }).unwrap().as_array().unwrap().len()
}

fn sync_call(v: &Vaults) -> Call {
    Call::GitSync { vault: v.id.clone(), merge_only: false, start: None, auth: None, ssh: None }
}

/// The laptop and the desktop both changed `Berlin trip`: the desktop's sync
/// stops on a text conflict. The desktop's change is committed.
fn text_conflict(person: &mut Client, v: &Vaults) {
    std::fs::write(page_file(&v.laptop, &v.berlin), "day one\nmuseum (laptop)\n").unwrap();
    commit_and_push(&v.laptop, "Edit Berlin trip");
    edit(person, v, &v.berlin, "day one\nbeach (desktop)\n");
    person.call(Call::GitCommit { vault: v.id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();
}

// ── Sync tool (10.3) ─────────────────────────────────────────────────────────

#[test]
fn an_agent_at_auto_syncs_and_pushes_without_an_approval_request() {
    let env = env();
    let v = env.vaults();
    // A remote change and a local one: the sync merges and pushes.
    std::fs::write(page_file(&v.laptop, &v.berlin), "day one\nday two\n").unwrap();
    commit_and_push(&v.laptop, "Edit Berlin trip");
    agent::set_permission(&env.ctx, &v.id, AgentPermission::Auto).unwrap();
    let _daemon = env.start();
    let mut person = env.person();
    let mut claude = env.agent(&v.id);
    claude
        .call(Call::PageEdit { vault: v.id.clone(), page: v.visa.clone(), content: "apply\npay\n".into(), base_version: None })
        .unwrap();

    // Uncommitted changes are refused first, and nothing is fetched.
    let err = claude.call(sync_call(&v)).unwrap_err();
    assert!(err.message.contains("uncommitted"), "{}", err.message);
    claude.call(Call::GitCommit { vault: v.id.clone(), body: Some("Paid the visa.".into()), exit: false, expected: None, deadline_ms: None }).unwrap();

    let report = claude.call(sync_call(&v)).unwrap();
    assert_eq!(report["status"], "merged", "{report}");
    assert_eq!(report["outcome"], "merged", "{report}");
    assert!(report["pushed"].is_object(), "the push happened at once: {report}");
    assert_eq!(approvals(&mut person), 0, "no approval was asked");
    assert_eq!(remote_head(&v.bare), head_commit(&v.desktop));
    assert_eq!(std::fs::read_to_string(page_file(&v.desktop, &v.berlin)).unwrap(), "day one\nday two\n");
    assert!(head_message(&v.desktop).contains("Cerbo-Trigger: sync"), "{}", head_message(&v.desktop));
    assert!(!report.to_string().contains(v.bare.to_string_lossy().as_ref()), "no remote URL: {report}");
}

#[test]
fn an_agent_at_approve_syncs_only_after_an_approval_listing_the_commits_to_push() {
    let env = env();
    let v = env.vaults();
    agent::set_permission(&env.ctx, &v.id, AgentPermission::Approve).unwrap();
    let _daemon = env.start();
    let mut person = env.person();
    // Two local commits the remote lacks.
    edit(&mut person, &v, &v.berlin, "day one\nday two\n");
    person.call(Call::GitCommit { vault: v.id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();
    edit(&mut person, &v, &v.visa, "apply\npay\n");
    person.call(Call::GitCommit { vault: v.id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();
    let before = remote_head(&v.bare);
    let local = head_commit(&v.desktop);

    // Rejected: nothing is pushed.
    let mut claude = env.agent(&v.id);
    let call = sync_call(&v);
    let asked = std::thread::spawn(move || claude.call(call));
    let queue = wait_queue(&mut person, 1);
    assert_eq!(queue[0].action, "git_sync");
    assert!(queue[0].summary.starts_with("Push 2 commits to the remote branch main"), "{}", queue[0].summary);
    let listed = queue[0].diff.clone().expect("the approval lists the commits");
    assert!(listed.contains("Edit Berlin trip") && listed.contains("Edit Visa"), "{listed}");
    assert!(listed.contains(&local[..10]), "{listed}");
    assert_eq!(remote_head(&v.bare), before, "nothing is pushed before the approval");
    person.call(Call::ApprovalAnswer { approval: queue[0].id, approve: false }).unwrap();
    let err = asked.join().unwrap().unwrap_err();
    assert_eq!(err.code, rpc::CODE_REJECTED, "{}", err.message);
    assert_eq!(remote_head(&v.bare), before, "a rejected push pushes nothing");

    // Approved: exactly those commits are pushed.
    let mut claude = env.agent(&v.id);
    let call = sync_call(&v);
    let asked = std::thread::spawn(move || claude.call(call));
    let queue = wait_queue(&mut person, 1);
    assert_eq!(remote_head(&v.bare), before);
    person.call(Call::ApprovalAnswer { approval: queue[0].id, approve: true }).unwrap();
    let report = asked.join().unwrap().unwrap();
    assert_eq!(report["status"], "merged", "{report}");
    assert_eq!(report["pushed"]["commit"], local.as_str(), "{report}");
    assert_eq!(remote_head(&v.bare), local);

    // Nothing left to push: no approval is asked.
    let mut claude = env.agent(&v.id);
    let report = claude.call(sync_call(&v)).unwrap();
    assert_eq!(report["outcome"], "up_to_date", "{report}");
    assert!(report.get("pushed").is_none(), "{report}");
    assert_eq!(approvals(&mut person), 0);
}

#[test]
fn an_approved_push_is_not_made_when_the_branch_moved_meanwhile() {
    let env = env();
    let v = env.vaults();
    agent::set_permission(&env.ctx, &v.id, AgentPermission::Approve).unwrap();
    let _daemon = env.start();
    let mut person = env.person();
    edit(&mut person, &v, &v.berlin, "day one\nday two\n");
    person.call(Call::GitCommit { vault: v.id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();
    let before = remote_head(&v.bare);

    let mut claude = env.agent(&v.id);
    let call = sync_call(&v);
    let asked = std::thread::spawn(move || claude.call(call));
    let queue = wait_queue(&mut person, 1);
    // The person commits another change the approval did not show.
    edit(&mut person, &v, &v.visa, "apply\nsecret plan\n");
    person.call(Call::GitCommit { vault: v.id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();
    person.call(Call::ApprovalAnswer { approval: queue[0].id, approve: true }).unwrap();
    let err = asked.join().unwrap().unwrap_err();
    assert_eq!(err.code, rpc::CODE_CONFLICT, "{}", err.message);
    assert!(err.message.contains("nothing was pushed"), "{}", err.message);
    assert_eq!(remote_head(&v.bare), before);
}

#[test]
fn an_agent_at_read_cannot_sync_or_resolve() {
    let env = env();
    let v = env.vaults();
    std::fs::write(page_file(&v.laptop, &v.berlin), "day one\nday two\n").unwrap();
    commit_and_push(&v.laptop, "Edit Berlin trip");
    let _daemon = env.start();
    let mut claude = env.agent(&v.id);
    let before = head_commit(&v.desktop);
    let err = claude.call(sync_call(&v)).unwrap_err();
    assert_eq!(err.code, rpc::CODE_READ_ONLY, "{}", err.message);
    let err = claude
        .call(Call::GitResolve {
            vault: v.id.clone(),
            object: v.berlin.clone(),
            resolution: Some("ours".into()),
            content: None,
            kind: None,
        })
        .unwrap_err();
    assert_eq!(err.code, rpc::CODE_READ_ONLY, "{}", err.message);
    assert_eq!(head_commit(&v.desktop), before, "nothing was merged");
    assert_eq!(std::fs::read_to_string(page_file(&v.desktop, &v.berlin)).unwrap(), "day one\n");
}

#[test]
fn conflicts_reach_the_agent_with_kind_and_base_local_and_remote_texts() {
    let env = env();
    let v = env.vaults();
    agent::set_permission(&env.ctx, &v.id, AgentPermission::Auto).unwrap();
    let _daemon = env.start();
    let mut person = env.person();
    text_conflict(&mut person, &v);
    let before = remote_head(&v.bare);

    let mut claude = env.agent(&v.id);
    let report = claude.call(sync_call(&v)).unwrap();
    assert_eq!(report["status"], "conflicts", "{report}");
    let conflicts = report["conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 1, "{report}");
    let c = &conflicts[0];
    assert_eq!(c["object"], v.berlin.as_str());
    assert_eq!(c["title"], "Berlin trip");
    assert_eq!(c["kind"], "text");
    assert_eq!(c["base"], "day one\n");
    assert_eq!(c["local"], "day one\nbeach (desktop)\n");
    assert_eq!(c["remote"], "day one\nmuseum (laptop)\n");
    let page_path = format!("vault/{}/page.md", v.berlin);
    let file = c["files"].as_array().unwrap().iter().find(|f| f["path"] == page_path.as_str()).unwrap();
    assert_eq!(file["remote"], "day one\nmuseum (laptop)\n");
    assert!(report["next"].as_str().unwrap().contains("git_resolve"), "{report}");
    assert_eq!(remote_head(&v.bare), before, "nothing was pushed");

    // Calling sync again while it is open answers the same conflicts.
    let again = claude.call(sync_call(&v)).unwrap();
    assert_eq!(again["status"], "conflicts");
    assert_eq!(again["conflicts"][0]["local"], "day one\nbeach (desktop)\n");

    // An agent cannot abort; a person can.
    let err = claude.call(Call::GitAbort { vault: v.id.clone() }).unwrap_err();
    assert_eq!(err.code, rpc::CODE_FORBIDDEN, "{}", err.message);
    assert!(git::open(&v.desktop).unwrap().sync_state().unwrap().is_some(), "the sync is still open");

    // At auto a resolution applies at once and is recorded as the agent's.
    let resolved = claude
        .call(Call::GitResolve {
            vault: v.id.clone(),
            object: v.berlin.clone(),
            resolution: Some("theirs".into()),
            content: None,
            kind: None,
        })
        .unwrap();
    assert_eq!(resolved["remaining"], json!([]), "{resolved}");
    assert_eq!(resolved["resolved"][0]["resolved_by"], "claude", "{resolved}");
    let report = claude.call(sync_call(&v)).unwrap();
    assert_eq!(report["status"], "merged", "{report}");
    assert!(report["pushed"].is_object(), "{report}");
    let message = head_message(&v.desktop);
    assert!(message.contains(&format!("Cerbo-Resolved: {} text theirs by claude", v.berlin)), "{message}");
    assert_eq!(remote_head(&v.bare), head_commit(&v.desktop));
}

// ── Resolve tool (10.4) ──────────────────────────────────────────────────────

#[test]
fn an_agent_at_approve_merges_both_texts_after_an_approval_showing_both_sides() {
    let env = env();
    let v = env.vaults();
    agent::set_permission(&env.ctx, &v.id, AgentPermission::Approve).unwrap();
    let _daemon = env.start();
    let mut person = env.person();
    text_conflict(&mut person, &v);

    // The sync stops on the conflict at once: no approval for the merge.
    let mut claude = env.agent(&v.id);
    let report = claude.call(sync_call(&v)).unwrap();
    assert_eq!(report["status"], "conflicts", "{report}");
    assert_eq!(approvals(&mut person), 0);

    // The agent merges both texts.
    let merged = "day one\nbeach (desktop)\nmuseum (laptop)\n";
    let id = v.id.clone();
    let berlin = v.berlin.clone();
    let asked = std::thread::spawn(move || {
        claude.call(Call::GitResolve {
            vault: id,
            object: berlin,
            resolution: None,
            content: Some(merged.into()),
            kind: None,
        })
    });
    let queue = wait_queue(&mut person, 1);
    assert_eq!(queue[0].action, "git_resolve");
    assert_eq!(queue[0].page.as_deref(), Some(v.berlin.as_str()));
    assert_eq!(queue[0].summary, "Resolve the text conflict on \"Berlin trip\" with new content");
    let diff = queue[0].diff.clone().unwrap();
    let (local, remote) = diff.split_once("Against the remote side").expect("a diff against each side");
    assert!(local.contains("Against the local side"), "{diff}");
    assert!(local.contains("+museum (laptop)") && !local.contains("+beach"), "against local: {diff}");
    assert!(remote.contains("+beach (desktop)") && !remote.contains("+museum"), "against remote: {diff}");
    assert!(git::open(&v.desktop).unwrap().sync_state().unwrap().unwrap().conflicts[0].is_open(), "not resolved yet");

    person.call(Call::ApprovalAnswer { approval: queue[0].id, approve: true }).unwrap();
    let resolved = asked.join().unwrap().unwrap();
    assert_eq!(resolved["remaining"], json!([]), "{resolved}");
    assert_eq!(std::fs::read_to_string(page_file(&v.desktop, &v.berlin)).unwrap(), merged, "the page holds that content");

    // The next sync makes the merge commit and asks before pushing it.
    let mut claude = env.agent(&v.id);
    let call = sync_call(&v);
    let asked = std::thread::spawn(move || claude.call(call));
    let queue = wait_queue(&mut person, 1);
    assert_eq!(queue[0].action, "git_sync");
    let message = head_message(&v.desktop);
    assert!(
        message.contains(&format!("Cerbo-Resolved: {} text edited by claude", v.berlin)),
        "the merge commit records the agent: {message}"
    );
    person.call(Call::ApprovalAnswer { approval: queue[0].id, approve: true }).unwrap();
    let report = asked.join().unwrap().unwrap();
    assert!(report["pushed"].is_object(), "{report}");
    assert_eq!(remote_head(&v.bare), head_commit(&v.desktop));
    let committed = {
        let repo = git2::Repository::open(&v.desktop).unwrap();
        let tree = repo.head().unwrap().peel_to_tree().unwrap();
        let entry = tree.get_path(Path::new(&format!("vault/{}/page.md", v.berlin))).unwrap();
        String::from_utf8(repo.find_blob(entry.id()).unwrap().content().to_vec()).unwrap()
    };
    assert_eq!(committed, merged);
}

#[test]
fn an_approved_resolution_is_refused_when_the_conflict_changed_meanwhile() {
    let env = env();
    let v = env.vaults();
    agent::set_permission(&env.ctx, &v.id, AgentPermission::Approve).unwrap();
    let _daemon = env.start();
    let mut person = env.person();
    text_conflict(&mut person, &v);
    let mut claude = env.agent(&v.id);
    assert_eq!(claude.call(sync_call(&v)).unwrap()["status"], "conflicts");

    let id = v.id.clone();
    let berlin = v.berlin.clone();
    let asked = std::thread::spawn(move || {
        claude.call(Call::GitResolve {
            vault: id,
            object: berlin,
            resolution: Some("ours".into()),
            content: None,
            kind: None,
        })
    });
    let queue = wait_queue(&mut person, 1);
    assert_eq!(queue[0].summary, "Resolve the text conflict on \"Berlin trip\" by keeping the local side");
    // The person resolves it first.
    person
        .call(Call::GitResolve {
            vault: v.id.clone(),
            object: v.berlin.clone(),
            resolution: Some("theirs".into()),
            content: None,
            kind: None,
        })
        .unwrap();
    person.call(Call::ApprovalAnswer { approval: queue[0].id, approve: true }).unwrap();
    let err = asked.join().unwrap().unwrap_err();
    assert_eq!(err.code, rpc::CODE_CONFLICT, "{}", err.message);
    let state = git::open(&v.desktop).unwrap().sync_state().unwrap().unwrap();
    assert_eq!(state.conflicts[0].resolved, Some(git::Outcome::Theirs));
    assert_eq!(state.conflicts[0].resolved_by, None, "the person's resolution stands");
}

#[test]
fn an_approved_resolution_is_refused_when_the_page_was_edited_meanwhile() {
    let env = env();
    let v = env.vaults();
    agent::set_permission(&env.ctx, &v.id, AgentPermission::Approve).unwrap();
    let _daemon = env.start();
    let mut person = env.person();
    text_conflict(&mut person, &v);
    let mut claude = env.agent(&v.id);
    assert_eq!(claude.call(sync_call(&v)).unwrap()["status"], "conflicts");

    let id = v.id.clone();
    let berlin = v.berlin.clone();
    let asked = std::thread::spawn(move || {
        claude.call(Call::GitResolve {
            vault: id,
            object: berlin,
            resolution: Some("ours".into()),
            content: None,
            kind: None,
        })
    });
    let queue = wait_queue(&mut person, 1);
    // While the card waits, the person merges the texts by hand.
    let merged = "day one\nmuseum, then beach (merged by hand)\n";
    edit(&mut person, &v, &v.berlin, merged);
    person.call(Call::ApprovalAnswer { approval: queue[0].id, approve: true }).unwrap();
    let err = asked.join().unwrap().unwrap_err();
    assert_eq!(err.code, rpc::CODE_CONFLICT, "{}", err.message);
    let on_disk = std::fs::read_to_string(page_file(&v.desktop, &v.berlin)).unwrap();
    assert!(on_disk.contains("merged by hand"), "the person's edit survives: {on_disk}");
    let state = git::open(&v.desktop).unwrap().sync_state().unwrap().unwrap();
    assert!(state.conflicts[0].is_open(), "nothing was resolved");
}

// ── Attachments not downloaded (10.8) ────────────────────────────────────────

#[test]
fn attachment_reads_report_an_attachment_that_was_not_downloaded() {
    let env = env();
    let v = env.vaults();
    // A page with two attachments; one of them holds only its LFS pointer,
    // as after a merge with an unreachable LFS server.
    let here = cerbo_core::object::attachment_add_bytes(&v.page_ctx, "here.pdf", b"%PDF real bytes").unwrap();
    let missing = cerbo_core::object::attachment_add_bytes(&v.page_ctx, "scan.pdf", b"%PDF other bytes").unwrap();
    cerbo_core::page::page_write(
        &v.page_ctx,
        v.visa.clone(),
        format!("apply\n[here](cerbo:///{here}) [scan](cerbo:///{missing})\n"),
    )
    .unwrap();
    let pointer = git::lfs::Pointer { oid: "a".repeat(64), size: 137 }.text();
    let file = cerbo_core::object::attachment_file_path(&v.page_ctx, &missing).unwrap();
    std::fs::write(&file, &pointer).unwrap();
    assert!(git::lfs::is_not_downloaded(&file));
    let _daemon = env.start();
    let mut claude = env.agent(&v.id);

    for list in [
        claude.call(Call::AttachmentList { vault: v.id.clone(), page: Some(v.visa.clone()) }).unwrap(),
        claude.call(Call::AttachmentList { vault: v.id.clone(), page: None }).unwrap(),
    ] {
        let items = list.as_array().unwrap();
        assert_eq!(items.len(), 2, "{list}");
        let scan = items.iter().find(|a| a["uuid"] == missing.as_str()).unwrap();
        assert_eq!(scan["state"], "not downloaded", "{list}");
        assert_eq!(scan["not_downloaded"], true);
        let fine = items.iter().find(|a| a["uuid"] == here.as_str()).unwrap();
        assert!(fine.get("state").is_none(), "{list}");
        assert!(!list.to_string().contains("sha256"), "never the pointer text: {list}");
    }
    let info = claude.call(Call::AttachmentInfo { vault: v.id.clone(), attachment: missing.clone() }).unwrap();
    assert_eq!(info["state"], "not downloaded", "{info}");
    assert!(info.get("path").is_none(), "no path to a pointer file: {info}");
    assert!(!info.to_string().contains("sha256"), "{info}");
    let info = claude.call(Call::AttachmentInfo { vault: v.id.clone(), attachment: here.clone() }).unwrap();
    assert!(info.get("state").is_none(), "{info}");
    assert_eq!(std::fs::read(info["path"].as_str().unwrap()).unwrap(), b"%PDF real bytes");
}
