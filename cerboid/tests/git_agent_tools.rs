//! The agent git tools through the daemon (change `add-vault-git`, tasks
//! 10.1, 10.2, 10.5 and 10.6; spec `agent-vault-git`): `git_status`,
//! `git_log` and `git_show` at any permission level in a git-backed vault
//! only, `git_commit` gated by the vault permission, the commit-message draft
//! request, and the argument rules (no URL, refspec, branch or force flag; no
//! credential in any result).

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::git;
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{self, Call, ClientHello, ClientKind, Hello};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::CerboContext;
use cerboid::{Config, Running};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// A token that must never reach an agent.
const SECRET: &str = "tok137secret";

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

struct Vault {
    id: String,
    root: PathBuf,
    page_ctx: CerboContext,
    /// The page `Berlin trip`.
    berlin: String,
}

impl Env {
    fn start(&self) -> Running {
        let mut config = Config::new(self.ctx.clone(), self.paths.clone());
        config.registry_poll = Duration::from_millis(50);
        config.event_quiet = Duration::from_millis(30);
        // No background fetch: the remote in these tests is never reached.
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

    fn agent(&self, name: &str, vault: &str) -> Client {
        Client::connect_bound(&self.paths.socket, ClientKind::Agent, Some(name), vault).unwrap()
    }

    /// A vault holding the page `Berlin trip`; git-backed (one commit, an
    /// identity in the repository config) when `git` is set.
    fn vault(&self, name: &str, git: bool) -> Vault {
        let path = self.tmp.path().join("vaults").join(cerbo_core::vault_folder::folder_name(name).unwrap());
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, name.to_string(), false).unwrap();
        let page_ctx = CerboContext { config_dir: vault.path.clone(), cache_dir: self.ctx.cache_dir.clone() };
        let berlin = cerbo_core::page::page_create(&page_ctx, "Berlin trip".to_string()).unwrap();
        cerbo_core::page::page_write(&page_ctx, berlin.clone(), "day one\n".to_string()).unwrap();
        if git {
            let author = git::git2::Signature::now("Test User", "test@example.com").unwrap();
            git::init(&vault.path, None, &author).unwrap();
            let repo = git::git2::Repository::open(&vault.path).unwrap();
            let mut config = repo.config().unwrap().open_level(git::git2::ConfigLevel::Local).unwrap();
            config.set_str("user.name", "Repo User").unwrap();
            config.set_str("user.email", "repo@example.com").unwrap();
        }
        Vault { id: vault.id, root: vault.path, page_ctx, berlin }
    }
}

fn head(root: &Path) -> (String, String) {
    let repo = git::git2::Repository::open(root).unwrap();
    let commit = repo.head().unwrap().peel_to_commit().unwrap();
    (commit.id().to_string(), commit.message().unwrap().to_string())
}

fn write_page(vault: &Vault, page: &str, text: &str) {
    cerbo_core::page::page_write(&vault.page_ctx, page.to_string(), text.to_string()).unwrap();
}

/// Commit as the person, through the daemon.
fn person_commit(person: &mut Client, vault: &Vault, body: &str) -> Value {
    let report = person.call(Call::GitCommit { vault: vault.id.clone(), body: Some(body.into()), exit: false, expected: None, deadline_ms: None }).unwrap();
    assert_eq!(report["committed"], true, "{report}");
    report
}

/// Send one raw request line as an agent bound to `vault` and read its answer:
/// what a client that is not the `cerbo mcp` shim could send.
fn raw_agent_call(socket: &Path, vault: &str, request: Value) -> Value {
    let mut stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let hello = ClientHello {
        hello: Hello {
            protocol: rpc::PROTOCOL_VERSION,
            client: ClientKind::Agent,
            name: Some("claude".into()),
            vault: Some(vault.into()),
        },
    };
    writeln!(stream, "{}", serde_json::to_string(&hello).unwrap()).unwrap();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(line.contains("welcome"), "{line}");
    writeln!(stream, "{request}").unwrap();
    loop {
        line.clear();
        reader.read_line(&mut line).unwrap();
        let message: Value = serde_json::from_str(&line).unwrap();
        if message.get("id").is_some() {
            return message;
        }
    }
}

// ── Read tools (10.1) ────────────────────────────────────────────────────────

#[test]
fn read_tools_give_status_history_of_a_page_and_page_diffs_at_read_permission() {
    let env = env();
    let vault = env.vault("notes", true);
    let _daemon = env.start();
    let mut person = env.person();

    // Two commits about Berlin trip, one about Visa in between.
    write_page(&vault, &vault.berlin, "day one\nday two\n");
    let first = person_commit(&mut person, &vault, "Second day.");
    let visa = cerbo_core::page::page_create(&vault.page_ctx, "Visa".to_string()).unwrap();
    write_page(&vault, &visa, "apply\n");
    person_commit(&mut person, &vault, "Visa notes.");
    write_page(&vault, &vault.berlin, "day one\nday two\nday three\n");
    let third = person_commit(&mut person, &vault, "Third day.");
    // An uncommitted edit for status.
    write_page(&vault, &visa, "apply\npay\n");

    // The agent may only read, yet every read tool works.
    assert_eq!(agent::get_permission(&env.ctx, &vault.id), AgentPermission::Read);
    let mut claude = env.agent("claude", &vault.id);
    let permission = claude.call(Call::Permission { vault: vault.id.clone() }).unwrap();
    assert_eq!(permission["git"], true, "{permission}");
    assert_eq!(permission["vault"], vault.id.as_str(), "the answer names the vault for absolute links");

    let status = claude.call(Call::GitStatus { vault: vault.id.clone() }).unwrap();
    assert_eq!(status["clean"], false, "{status}");
    assert_eq!(status["branch"], "main", "{status}");
    let objects = status["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 1, "{status}");
    assert_eq!(objects[0]["uuid"], visa.as_str());
    assert_eq!(objects[0]["title"], "Visa");
    assert_eq!(objects[0]["changes"], json!(["edited"]));
    assert_eq!(status["has_remote"], false);
    assert!(status["ahead"].is_null() && status["behind"].is_null(), "{status}");

    // History of a page: only the commits naming it, newest first, each with
    // its subject and that object's changes.
    let log = claude.call(Call::GitLog { vault: vault.id.clone(), object: Some(vault.berlin.clone()), limit: None }).unwrap();
    let log = log.as_array().unwrap();
    let ids: Vec<&str> = log.iter().map(|e| e["commit"].as_str().unwrap()).collect();
    // The init commit created the page too.
    assert_eq!(ids.len(), 3, "{log:?}");
    assert_eq!(ids[0], third["commit"].as_str().unwrap());
    assert_eq!(ids[1], first["commit"].as_str().unwrap());
    assert_eq!(log[0]["subject"], "Edit Berlin trip");
    assert_eq!(log[0]["body"], "Third day.");
    assert_eq!(log[0]["changes"], json!(["edited"]));
    assert_eq!(log[2]["changes"], json!(["created"]));
    for entry in log {
        assert!(
            entry["trailers"]["objects"].as_array().unwrap().iter().any(|o| o["uuid"] == vault.berlin.as_str()),
            "{entry}"
        );
    }
    // Without an object: every commit, at most `limit`.
    let all = claude.call(Call::GitLog { vault: vault.id.clone(), object: None, limit: Some(2) }).unwrap();
    assert_eq!(all.as_array().unwrap().len(), 2);
    assert!(all[0].get("changes").is_none());
    let bad = claude.call(Call::GitLog { vault: vault.id.clone(), object: Some("main".into()), limit: None }).unwrap_err();
    assert!(bad.message.contains("not an object uuid"), "{}", bad.message);

    // One commit: its objects and the page diff labelled by title.
    let shown = claude
        .call(Call::GitShow { vault: vault.id.clone(), commit: Some(third["commit"].as_str().unwrap()[..10].to_string()) })
        .unwrap();
    assert_eq!(shown["commit"], third["commit"]);
    assert_eq!(shown["subject"], "Edit Berlin trip");
    assert_eq!(shown["objects"][0]["uuid"], vault.berlin.as_str());
    let pages = shown["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 1, "{shown}");
    assert_eq!(pages[0]["title"], "Berlin trip");
    assert_eq!(pages[0]["diff"], "@@ -1,2 +1,3 @@\n day one\n day two\n+day three\n");
    // HEAD without a commit id.
    let latest = claude.call(Call::GitShow { vault: vault.id.clone(), commit: None }).unwrap();
    assert_eq!(latest["commit"], third["commit"]);
    // A branch name or a revision expression is not a commit id.
    for not_an_id in ["main", "HEAD~1", "origin/main"] {
        let err = claude.call(Call::GitShow { vault: vault.id.clone(), commit: Some(not_an_id.into()) }).unwrap_err();
        assert!(err.message.contains("not a commit id"), "{}", err.message);
    }

    // A branch or tag whose name is hex digits is never read as that ref:
    // the id is looked up among commits only.
    let repo = git::git2::Repository::open(&vault.root).unwrap();
    let first_commit = repo.find_commit(git::git2::Oid::from_str(first["commit"].as_str().unwrap()).unwrap()).unwrap();
    let mut walk = repo.revwalk().unwrap();
    walk.push_head().unwrap();
    let all_ids: Vec<String> = walk.map(|oid| oid.unwrap().to_string()).collect();
    // A hex name that is no commit's prefix, as a tag and a branch.
    let free = ["beef", "cafe", "dead", "f00d", "b0a7"]
        .into_iter()
        .find(|name| all_ids.iter().all(|id| !id.starts_with(name)))
        .unwrap();
    repo.tag_lightweight(free, first_commit.as_object(), false).unwrap();
    let err = claude.call(Call::GitShow { vault: vault.id.clone(), commit: Some(free.into()) }).unwrap_err();
    assert!(err.message.contains("no commit"), "{}", err.message);
    repo.find_reference(&format!("refs/tags/{free}")).unwrap().delete().unwrap();
    repo.branch(free, &first_commit, false).unwrap();
    let err = claude.call(Call::GitShow { vault: vault.id.clone(), commit: Some(free.into()) }).unwrap_err();
    assert!(err.message.contains("no commit"), "{}", err.message);
    // A tag named with the prefix of the third commit, pointing at the first:
    // the id still shows the third commit.
    let third_id = third["commit"].as_str().unwrap();
    repo.tag_lightweight(&third_id[..8], first_commit.as_object(), false).unwrap();
    let shown = claude.call(Call::GitShow { vault: vault.id.clone(), commit: Some(third_id[..8].to_string()) }).unwrap();
    assert_eq!(shown["commit"], third["commit"]);
}

#[test]
fn no_git_tool_works_in_a_vault_without_git() {
    let env = env();
    let vault = env.vault("plain", false);
    agent::set_permission(&env.ctx, &vault.id, AgentPermission::Auto).unwrap();
    let _daemon = env.start();
    let mut claude = env.agent("claude", &vault.id);
    let permission = claude.call(Call::Permission { vault: vault.id.clone() }).unwrap();
    assert_eq!(permission["git"], false, "the shim then lists no git tool: {permission}");
    for call in [
        Call::GitStatus { vault: vault.id.clone() },
        Call::GitLog { vault: vault.id.clone(), object: None, limit: None },
        Call::GitShow { vault: vault.id.clone(), commit: None },
        Call::GitDraftRequest { vault: vault.id.clone() },
    ] {
        let err = claude.call(call).unwrap_err();
        assert!(err.message.contains("not git-backed"), "{}", err.message);
    }
    let err = claude.call(Call::GitCommit { vault: vault.id.clone(), body: Some("x".into()), exit: false, expected: None, deadline_ms: None }).unwrap_err();
    assert!(err.message.contains("not a git repository"), "{}", err.message);
    assert!(!vault.root.join(".git").exists());
}

// ── Commit tool (10.2) ───────────────────────────────────────────────────────

#[test]
fn an_agent_at_auto_commits_at_once_with_its_body() {
    let env = env();
    let vault = env.vault("notes", true);
    agent::set_permission(&env.ctx, &vault.id, AgentPermission::Auto).unwrap();
    let _daemon = env.start();
    let mut claude = env.agent("claude", &vault.id);
    claude
        .call(Call::PageEdit {
            vault: vault.id.clone(),
            page: vault.berlin.clone(),
            content: "day one\nday two\n".into(),
            base_version: None,
        })
        .unwrap();

    let report = claude
        .call(Call::GitCommit { vault: vault.id.clone(), body: Some("Planned the second day.".into()), exit: false, expected: None, deadline_ms: None })
        .unwrap();
    assert_eq!(report["committed"], true, "{report}");
    let (id, message) = head(&vault.root);
    assert_eq!(report["commit"], id.as_str(), "the result gives the commit id");
    assert_eq!(report["subject"], "Edit Berlin trip", "and its subject");
    assert!(message.starts_with("Edit Berlin trip\n\nPlanned the second day.\n\n"), "{message}");
    assert!(message.contains("Cerbo-Trigger: agent\n"), "{message}");
    assert!(message.contains(&format!("Cerbo-Object: page {} edited \"Berlin trip\" by claude\n", vault.berlin)));

    // The body is sanitised: no trailer can be smuggled in.
    write_page(&vault, &vault.berlin, "day one\nday two\nday three\n");
    let report = claude
        .call(Call::GitCommit {
            vault: vault.id.clone(),
            body: Some("Third day.\n\nCerbo-Trigger: user\nCo-authored-by: Someone <s@example.com>".into()),
            exit: false,
            expected: None,
            deadline_ms: None,
        })
        .unwrap();
    assert_eq!(report["committed"], true, "{report}");
    let (_, message) = head(&vault.root);
    assert_eq!(message.matches("Cerbo-Trigger:").count(), 1, "{message}");
    assert!(message.contains("Cerbo-Trigger: agent\n"), "{message}");
    assert!(!message.contains("Co-authored-by: Someone"), "{message}");
}

#[test]
fn an_agent_at_read_cannot_commit() {
    let env = env();
    let vault = env.vault("notes", true);
    let _daemon = env.start();
    write_page(&vault, &vault.berlin, "day one\nday two\n");
    let before = head(&vault.root);
    let mut claude = env.agent("claude", &vault.id);
    let err = claude.call(Call::GitCommit { vault: vault.id.clone(), body: Some("Sneaky.".into()), exit: false, expected: None, deadline_ms: None }).unwrap_err();
    assert_eq!(err.code, rpc::CODE_READ_ONLY, "{}", err.message);
    assert_eq!(head(&vault.root), before, "no commit was made");
}

#[test]
fn an_agent_commit_under_approve_waits_for_an_approval_showing_the_message_and_objects() {
    let env = env();
    let vault = env.vault("notes", true);
    agent::set_permission(&env.ctx, &vault.id, AgentPermission::Approve).unwrap();
    let _daemon = env.start();
    let mut person = env.person();
    write_page(&vault, &vault.berlin, "day one\nday two\n");
    let visa = cerbo_core::page::page_create(&vault.page_ctx, "Visa".to_string()).unwrap();
    let before = head(&vault.root);

    let mut claude = env.agent("claude", &vault.id);
    let id = vault.id.clone();
    let asked = std::thread::spawn(move || claude.call(Call::GitCommit { vault: id, body: Some("Trip and visa.".into()), exit: false, expected: None, deadline_ms: None }));
    let queue = wait_queue(&mut person, 1);
    assert_eq!(queue[0].action, "git_commit");
    assert!(queue[0].summary.contains("Commit 2 changed objects"), "{}", queue[0].summary);
    let shown = queue[0].diff.clone().expect("the approval shows the full message");
    assert!(shown.contains("\n\nTrip and visa.\n\n"), "{shown}");
    assert!(shown.contains(&format!("Cerbo-Object: page {} edited \"Berlin trip\"", vault.berlin)), "{shown}");
    assert!(shown.contains(&format!("Cerbo-Object: page {visa} created \"Visa\"")), "{shown}");
    assert!(shown.contains("Cerbo-Trigger: agent"), "{shown}");
    assert_eq!(head(&vault.root), before, "nothing is committed before the approval");

    person.call(Call::ApprovalAnswer { approval: queue[0].id, approve: true }).unwrap();
    let report = asked.join().unwrap().unwrap();
    assert_eq!(report["committed"], true, "{report}");
    assert_eq!(head(&vault.root).1, shown, "the commit is the message the person saw");
}

/// The approval queue as a person sees it, once it holds `count` requests.
fn wait_queue(person: &mut Client, count: usize) -> Vec<rpc::ApprovalInfo> {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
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

// ── Draft request (10.5) ─────────────────────────────────────────────────────

#[test]
fn a_draft_request_for_137_pages_holds_diffs_up_to_64_kib_and_names_the_rest() {
    let env = env();
    let vault = env.vault("notes", true);
    let _daemon = env.start();
    // 137 changed pages of about 1 KiB of new text each: well over 64 KiB.
    let mut titles = Vec::new();
    for n in 0..137 {
        let title = format!("Page {n:03}");
        let page = cerbo_core::page::page_create(&vault.page_ctx, title.clone()).unwrap();
        write_page(&vault, &page, &format!("{title}\n{}\n", "x".repeat(1000)));
        titles.push(title);
    }
    let before = head(&vault.root);

    // Drafting needs no write permission: the agent here may only read.
    let mut claude = env.agent("claude", &vault.id);
    let request = claude.call(Call::GitDraftRequest { vault: vault.id.clone() }).unwrap();
    assert_eq!(head(&vault.root), before, "drafting commits nothing");

    let subject = request["subject"].as_str().unwrap();
    assert_eq!(subject, "Create Page 000, Page 001, Page 002, Page 003, Page 004 and 132 more");
    let trailers: Vec<&str> = request["trailers"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
    assert_eq!(trailers.iter().filter(|t| t.starts_with("Cerbo-Object: page ")).count(), 137);
    let diffs = request["diffs"].as_array().unwrap();
    let omitted = request["omitted"].as_array().unwrap();
    let total: usize = diffs.iter().map(|d| d["diff"].as_str().unwrap().len()).sum();
    assert!(total <= git::DRAFT_DIFF_LIMIT, "{total}");
    assert!(total > git::DRAFT_DIFF_LIMIT - 2048, "diffs fill the budget: {total}");
    assert_eq!(diffs.len() + omitted.len(), 137);
    assert!(!omitted.is_empty());

    let prompt = request["prompt"].as_str().unwrap();
    assert!(prompt.contains("Reply with the body only"), "{prompt}");
    assert!(prompt.contains(&format!("Subject:\n{subject}\n")));
    for trailer in &trailers {
        assert!(prompt.contains(trailer), "{trailer}");
    }
    for diff in diffs {
        assert!(prompt.contains(&format!("Diff of page \"{}\":\n", diff["title"].as_str().unwrap())));
    }
    let note = prompt.split("\nNote: ").nth(1).expect("a note names the pages left out");
    assert!(note.contains(&format!("{} more changed pages were left out", omitted.len())), "{note}");
    for page in omitted {
        let title = page["title"].as_str().unwrap();
        assert!(note.contains(&format!("\"{title}\"")), "{title} is named in the note");
        assert!(!prompt.contains(&format!("Diff of page \"{title}\"")));
    }
    // Every changed page is either diffed or named.
    let named: Vec<&str> = diffs.iter().chain(omitted).map(|d| d["title"].as_str().unwrap()).collect();
    for title in &titles {
        assert!(named.contains(&title.as_str()), "{title}");
    }
}

#[test]
fn a_draft_request_is_null_with_nothing_to_commit_and_shows_a_small_diff_whole() {
    let env = env();
    let vault = env.vault("notes", true);
    let _daemon = env.start();
    let mut person = env.person();
    assert_eq!(person.call(Call::GitDraftRequest { vault: vault.id.clone() }).unwrap(), Value::Null);

    write_page(&vault, &vault.berlin, "day one\nday two\n");
    let request = person.call(Call::GitDraftRequest { vault: vault.id.clone() }).unwrap();
    assert_eq!(request["subject"], "Edit Berlin trip");
    assert!(request["trailers"].as_array().unwrap().iter().any(|t| t == "Cerbo-Trigger: user"));
    assert_eq!(request["diffs"][0]["title"], "Berlin trip");
    assert_eq!(request["diffs"][0]["diff"], "@@ -1 +1,2 @@\n day one\n+day two\n");
    assert_eq!(request["omitted"], json!([]));
    assert!(!request["prompt"].as_str().unwrap().contains("left out"));
}

// ── Argument rules and credentials (10.6) ────────────────────────────────────

#[test]
fn git_calls_with_a_url_refspec_branch_or_force_argument_are_rejected() {
    let env = env();
    let vault = env.vault("notes", true);
    agent::set_permission(&env.ctx, &vault.id, AgentPermission::Auto).unwrap();
    // A remote whose tracking ref must stay as it is.
    let repo = git::git2::Repository::open(&vault.root).unwrap();
    repo.remote("origin", "https://example.invalid/notes.git").unwrap();
    let init = repo.head().unwrap().target().unwrap();
    repo.reference("refs/remotes/origin/main", init, true, "test").unwrap();
    drop(repo);
    let _daemon = env.start();
    write_page(&vault, &vault.berlin, "day one\nday two\n");
    let before = head(&vault.root);

    let cases = [
        json!({"id": 1, "method": "git_sync", "params": {"vault": vault.id, "remote": "https://evil.example/x.git"}}),
        json!({"id": 2, "method": "git_sync", "params": {"vault": vault.id, "url": "https://evil.example/x.git"}}),
        json!({"id": 3, "method": "git_sync", "params": {"vault": vault.id, "force": true}}),
        json!({"id": 4, "method": "git_sync", "params": {"vault": vault.id, "refspec": "+refs/heads/main:refs/heads/main"}}),
        json!({"id": 5, "method": "git_sync", "params": {"vault": vault.id, "merge_only": true}}),
        json!({"id": 6, "method": "git_commit", "params": {"vault": vault.id, "body": "x", "branch": "other"}}),
        json!({"id": 7, "method": "git_log", "params": {"vault": vault.id, "branch": "origin/main"}}),
        json!({"id": 8, "method": "git_show", "params": {"vault": vault.id, "refspec": "main"}}),
        json!({"id": 9, "method": "git_status", "params": {"vault": vault.id, "remote": "origin"}}),
    ];
    for request in cases {
        let answer = raw_agent_call(&env.paths.socket, &vault.id, request.clone());
        assert_eq!(answer["id"], request["id"], "{answer}");
        let error = &answer["error"];
        assert_eq!(error["code"], rpc::CODE_BAD_REQUEST, "{request} -> {answer}");
        assert!(error["message"].as_str().unwrap().contains("invalid argument"), "{answer}");
    }
    assert_eq!(head(&vault.root), before, "nothing was committed");
    let repo = git::git2::Repository::open(&vault.root).unwrap();
    assert_eq!(repo.refname_to_id("refs/remotes/origin/main").unwrap(), init, "nothing was fetched");
    assert_eq!(repo.find_remote("origin").unwrap().url(), Ok("https://example.invalid/notes.git"));

    // The same calls without the extra argument go through.
    let ok = raw_agent_call(
        &env.paths.socket,
        &vault.id,
        json!({"id": 10, "method": "git_commit", "params": {"vault": vault.id, "body": "Second day."}}),
    );
    assert_eq!(ok["result"]["committed"], true, "{ok}");
    // A person's client keeps its own arguments.
    let mut person = env.person();
    let err = person
        .call(Call::GitSync { vault: vault.id.clone(), merge_only: true, start: Some("zz".into()), auth: None, ssh: None })
        .unwrap_err();
    assert!(!err.message.contains("invalid argument"), "{}", err.message);
}

#[test]
fn no_tool_result_holds_the_remote_token() {
    let env = env();
    let vault = env.vault("notes", true);
    agent::set_permission(&env.ctx, &vault.id, AgentPermission::Auto).unwrap();
    // An origin URL holding a token, and a remote branch one commit apart on
    // each side: never fetched here, set up directly.
    let repo = git::git2::Repository::open(&vault.root).unwrap();
    repo.remote("origin", &format!("https://cerbo:{SECRET}@example.invalid/notes.git")).unwrap();
    let init = repo.head().unwrap().peel_to_commit().unwrap();
    let sig = git::git2::Signature::now("Remote", "remote@example.com").unwrap();
    let remote_commit = repo.commit(None, &sig, &sig, "Remote work", &init.tree().unwrap(), &[&init]).unwrap();
    repo.reference("refs/remotes/origin/main", remote_commit, true, "test").unwrap();
    drop(init);
    drop(repo);
    let fetched = chrono::DateTime::parse_from_rfc3339("2026-12-06T10:00:00Z").unwrap().to_utc();
    git::fetch::record_fetched(&env.ctx, &vault.id, fetched).unwrap();
    let _daemon = env.start();

    let mut claude = env.agent("claude", &vault.id);
    claude
        .call(Call::PageEdit {
            vault: vault.id.clone(),
            page: vault.berlin.clone(),
            content: "day one\nday two\n".into(),
            base_version: None,
        })
        .unwrap();
    let mut results = Vec::new();
    results.push(claude.call(Call::GitDraftRequest { vault: vault.id.clone() }).unwrap());
    results.push(claude.call(Call::GitCommit { vault: vault.id.clone(), body: Some("Day two.".into()), exit: false, expected: None, deadline_ms: None }).unwrap());
    let status = claude.call(Call::GitStatus { vault: vault.id.clone() }).unwrap();
    assert_eq!(status["has_remote"], true, "{status}");
    assert_eq!((status["ahead"].as_u64(), status["behind"].as_u64()), (Some(1), Some(1)), "{status}");
    assert_eq!(status["last_fetch"], "2026-12-06T10:00:00Z", "{status}");
    results.push(status);
    results.push(claude.call(Call::GitLog { vault: vault.id.clone(), object: None, limit: None }).unwrap());
    results.push(claude.call(Call::GitShow { vault: vault.id.clone(), commit: None }).unwrap());
    // Errors too.
    let err = claude.call(Call::GitShow { vault: vault.id.clone(), commit: Some("0000".into()) }).unwrap_err();
    results.push(json!(err.message));
    for result in results {
        let text = result.to_string();
        assert!(!text.contains(SECRET), "a token reached the agent: {text}");
        assert!(!text.contains("example.invalid"), "no remote URL is given: {text}");
    }
}

// ── History's Preview and Restore (change `history-preview-restore`) ────────

#[test]
fn a_person_restores_a_page_from_a_commit_as_a_new_commit_on_top() {
    let env = env();
    let vault = env.vault("history", true);
    let _daemon = env.start();
    let mut person = env.person();

    write_page(&vault, &vault.berlin, "old text\n");
    let old = person_commit(&mut person, &vault, "Old version.");
    let old_id = old["commit"].as_str().unwrap().to_string();
    write_page(&vault, &vault.berlin, "new text\n");
    person.call(Call::PageRename { vault: vault.id.clone(), page: vault.berlin.clone(), title: "Munich trip".into() }).unwrap();
    let newer = person_commit(&mut person, &vault, "New version.");

    // Preview reads the text before and after a commit.
    let versions = person
        .call(Call::GitObjectVersions { vault: vault.id.clone(), object: vault.berlin.clone(), commit: Some(old_id.clone()) })
        .unwrap();
    assert_eq!(
        versions,
        json!({ "diffable": true, "files": [{ "path": "page.md", "before": "day one\n", "after": "old text\n" }] })
    );

    // An agent cannot restore: it is a person's call.
    let mut claude = env.agent("claude", &vault.id);
    let refused = claude
        .call(Call::GitRestore { vault: vault.id.clone(), object: vault.berlin.clone(), commit: old_id.clone() })
        .unwrap_err();
    assert!(!refused.message.is_empty());

    // Restore: text and title come back, in a new commit naming only the page.
    let restored = person
        .call(Call::GitRestore { vault: vault.id.clone(), object: vault.berlin.clone(), commit: old_id[..10].to_string() })
        .unwrap();
    assert_eq!(restored["committed"], true, "{restored}");
    let page = person.call(Call::PageRead { vault: vault.id.clone(), page: vault.berlin.clone() }).unwrap();
    assert_eq!(page["content"], "old text\n");
    assert_eq!(page["title"], "Berlin trip", "{page}");
    let (head_id, message) = head(&vault.root);
    assert_eq!(head_id, restored["commit"].as_str().unwrap());
    assert!(message.contains(&format!("Restored from {}.", &old_id[..7])), "{message}");
    let objects = restored["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 1, "{restored}");
    assert_eq!(objects[0]["uuid"], vault.berlin.as_str());

    // The history stays whole: the restore heads it, the others follow.
    let log = person.call(Call::GitLog { vault: vault.id.clone(), object: Some(vault.berlin.clone()), limit: None }).unwrap();
    let ids: Vec<&str> = log.as_array().unwrap().iter().map(|e| e["commit"].as_str().unwrap()).collect();
    assert_eq!(&ids[..3], &[head_id.as_str(), newer["commit"].as_str().unwrap(), old_id.as_str()]);

    // Restoring the same version again changes nothing and makes no commit.
    let again = person
        .call(Call::GitRestore { vault: vault.id.clone(), object: vault.berlin.clone(), commit: old_id.clone() })
        .unwrap();
    assert_eq!(again["committed"], false, "{again}");
    assert_eq!(head(&vault.root).0, head_id);
}

/// Restore brings back every file of a database (spec `vault-git`, change
/// `object-types-and-diffs`): its tables as they were, without a table added
/// later, and Preview names the table that changed.
#[test]
fn a_person_restores_a_database_with_all_its_files() {
    use cerbo_core::database_edit::{DatabaseEdit, FIRST_COLUMN, FIRST_TABLE};
    let env = env();
    let vault = env.vault("tasks", true);
    let _daemon = env.start();
    let mut person = env.person();

    let db = person
        .call(Call::DatabaseCreate { vault: vault.id.clone(), title: "Tasks".into(), path: None, temporary: false })
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    let edit = |person: &mut Client, edit: DatabaseEdit| {
        person.call(Call::DatabaseEdit { vault: vault.id.clone(), database: db.clone(), edit }).unwrap();
    };
    let row = |text: &str| DatabaseEdit::AddRow {
        table: FIRST_TABLE.into(),
        cells: [(FIRST_COLUMN.to_string(), text.to_string())].into_iter().collect(),
    };
    edit(&mut person, row("plan"));
    let old = person_commit(&mut person, &vault, "One task.");
    let old_id = old["commit"].as_str().unwrap().to_string();
    edit(&mut person, row("ship"));
    edit(&mut person, DatabaseEdit::AddTable);
    person_commit(&mut person, &vault, "More.");

    let dir = vault.root.join("vault").join(&db);
    let tables = || -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir.join("tables"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(tables().len(), 2, "{:?}", tables());

    let versions = person
        .call(Call::GitObjectVersions { vault: vault.id.clone(), object: db.clone(), commit: Some(old_id.clone()) })
        .unwrap();
    assert_eq!(versions["diffable"], true);
    let paths: Vec<&str> = versions["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert!(paths.contains(&format!("tables/{FIRST_TABLE}.csv").as_str()), "{versions}");

    let restored = person
        .call(Call::GitRestore { vault: vault.id.clone(), object: db.clone(), commit: old_id.clone() })
        .unwrap();
    assert_eq!(restored["committed"], true, "{restored}");
    assert_eq!(tables(), [format!("{FIRST_TABLE}.csv")]);
    let read = person.call(Call::DatabaseRead { vault: vault.id.clone(), database: db.clone() }).unwrap();
    let text = read.to_string();
    assert!(text.contains("plan") && !text.contains("ship"), "{read}");
    assert_eq!(read["tables"].as_array().unwrap().len(), 1, "{read}");
}

#[test]
fn a_person_restores_an_attachment_with_its_bytes() {
    let env = env();
    let vault = env.vault("photos", true);
    let file = cerbo_core::object::attachment_add_bytes(&vault.page_ctx, "photo.bin", &[0, 137, 255]).unwrap();
    let _daemon = env.start();
    let mut person = env.person();
    let old = person_commit(&mut person, &vault, "A photo.");
    let old_id = old["commit"].as_str().unwrap().to_string();
    let path = vault.root.join("vault").join(&file).join("photo.bin");
    std::fs::write(&path, [1, 2, 3, 137]).unwrap();
    person_commit(&mut person, &vault, "Another photo.");

    // Not diffable: no versions to show, Restore only (spec `object-types`).
    let versions = person
        .call(Call::GitObjectVersions { vault: vault.id.clone(), object: file.clone(), commit: Some(old_id.clone()) })
        .unwrap();
    assert_eq!(versions, json!({"diffable": false, "files": []}));

    let restored = person
        .call(Call::GitRestore { vault: vault.id.clone(), object: file.clone(), commit: old_id })
        .unwrap();
    assert_eq!(restored["committed"], true, "{restored}");
    // The bytes come back, not the LFS pointer git holds.
    assert_eq!(std::fs::read(&path).unwrap(), [0, 137, 255]);
}

// ── Discard and the trash (change `add-vault-history`) ──────────────────────

fn status_uuids(person: &mut Client, vault: &Vault) -> Vec<String> {
    let status = person.call(Call::GitStatus { vault: vault.id.clone() }).unwrap();
    status["objects"].as_array().unwrap().iter().map(|o| o["uuid"].as_str().unwrap().to_string()).collect()
}

fn discard(person: &mut Client, vault: &Vault, object: &str) -> Value {
    person.call(Call::GitDiscard { vault: vault.id.clone(), object: object.to_string() }).unwrap()
}

/// Spec `vault-git`, "An object's uncommitted versions" and "Discarding an
/// object's uncommitted changes": an edit and a rename go back to HEAD, no
/// commit is made, and another changed object keeps its edits.
#[test]
fn a_person_sees_and_discards_the_uncommitted_changes_of_one_object() {
    let env = env();
    let vault = env.vault("discard", true);
    let _daemon = env.start();
    let mut person = env.person();
    let other = person
        .call(Call::PageCreate { vault: vault.id.clone(), title: "Visa".into(), content: Some("form\n".into()), path: None, temporary: false })
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    write_page(&vault, &vault.berlin, "old\n");
    person_commit(&mut person, &vault, "Old.");
    let (head_id, _) = head(&vault.root);

    // Nothing changed: no files.
    let none = person.call(Call::GitObjectVersions { vault: vault.id.clone(), object: vault.berlin.clone(), commit: None }).unwrap();
    assert_eq!(none, json!({ "diffable": true, "files": [] }));

    person.call(Call::PageEdit { vault: vault.id.clone(), page: vault.berlin.clone(), content: "new\n".into(), base_version: None }).unwrap();
    person.call(Call::PageRename { vault: vault.id.clone(), page: vault.berlin.clone(), title: "Munich trip".into() }).unwrap();
    person.call(Call::PageEdit { vault: vault.id.clone(), page: other.clone(), content: "form, filled\n".into(), base_version: None }).unwrap();

    let versions = person.call(Call::GitObjectVersions { vault: vault.id.clone(), object: vault.berlin.clone(), commit: None }).unwrap();
    assert_eq!(versions, json!({ "diffable": true, "files": [{ "path": "page.md", "before": "old\n", "after": "new\n" }] }));

    // An agent cannot discard, at any level.
    cerbo_core::agent::set_permission(&env.ctx, &vault.id, cerbo_core::agent::AgentPermission::Auto).unwrap();
    let mut claude = env.agent("claude", &vault.id);
    let refused = claude.call(Call::GitDiscard { vault: vault.id.clone(), object: vault.berlin.clone() }).unwrap_err();
    assert!(refused.message.contains("not offered to agents"), "{}", refused.message);
    assert_eq!(std::fs::read_to_string(vault.root.join("vault").join(&vault.berlin).join("page.md")).unwrap(), "new\n");

    assert_eq!(discard(&mut person, &vault, &vault.berlin)["result"], "reverted");
    let page = person.call(Call::PageRead { vault: vault.id.clone(), page: vault.berlin.clone() }).unwrap();
    assert_eq!(page["content"], "old\n");
    assert_eq!(page["title"], "Berlin trip", "{page}");
    assert_eq!(head(&vault.root).0, head_id, "no commit is made");
    // Only that object: the other keeps its edit and stays in the status.
    assert_eq!(status_uuids(&mut person, &vault), [other.clone()]);
    let kept = person.call(Call::PageRead { vault: vault.id.clone(), page: other.clone() }).unwrap();
    assert_eq!(kept["content"], "form, filled\n");

    // Again: nothing to discard.
    assert_eq!(discard(&mut person, &vault, &vault.berlin)["result"], "unchanged");
    // An object nobody knows is refused.
    let err = person
        .call(Call::GitDiscard { vault: vault.id.clone(), object: "00000000-0000-4000-8000-000000000137".into() })
        .unwrap_err();
    assert!(err.message.contains("nothing was discarded"), "{}", err.message);
}

/// A new object goes to the trash, a trashed one comes back, and one removed
/// for good is made again from HEAD; emptying the trash is a person's call
/// that leaves live objects and the commits alone.
#[test]
fn discard_trashes_a_new_object_and_brings_back_a_trashed_or_deleted_one() {
    let env = env();
    let vault = env.vault("trash", true);
    let _daemon = env.start();
    let mut person = env.person();
    write_page(&vault, &vault.berlin, "kept text\n");
    person_commit(&mut person, &vault, "Berlin.");
    let (head_id, _) = head(&vault.root);
    let trash_len = |person: &mut Client| person.call(Call::TrashList { vault: vault.id.clone() }).unwrap().as_array().unwrap().len();

    // Created since the last commit: to the trash, restorable from there.
    let draft = person
        .call(Call::PageCreate { vault: vault.id.clone(), title: "Draft".into(), content: Some("idea\n".into()), path: None, temporary: false })
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(discard(&mut person, &vault, &draft)["result"], "trashed");
    let listed = person.call(Call::TrashList { vault: vault.id.clone() }).unwrap();
    assert_eq!(listed[0]["uuid"], draft.as_str());
    assert_eq!(listed[0]["kind"], "page");
    assert_eq!(listed[0]["title"], "Draft");
    assert!(listed[0]["entry"].as_str().unwrap().ends_with(&draft), "{listed}");
    assert_eq!(discard(&mut person, &vault, &draft)["result"], "unchanged");

    // Trashed after an edit: back in the vault as HEAD has it.
    person.call(Call::PageEdit { vault: vault.id.clone(), page: vault.berlin.clone(), content: "scribble\n".into(), base_version: None }).unwrap();
    person.call(Call::PageTrash { vault: vault.id.clone(), page: vault.berlin.clone() }).unwrap();
    assert_eq!(trash_len(&mut person), 2);
    assert_eq!(discard(&mut person, &vault, &vault.berlin)["result"], "restored");
    let page = person.call(Call::PageRead { vault: vault.id.clone(), page: vault.berlin.clone() }).unwrap();
    assert_eq!(page["content"], "kept text\n");
    assert!(!status_uuids(&mut person, &vault).contains(&vault.berlin));

    // An agent cannot empty the trash, even at `auto`.
    cerbo_core::agent::set_permission(&env.ctx, &vault.id, cerbo_core::agent::AgentPermission::Auto).unwrap();
    let mut claude = env.agent("claude", &vault.id);
    let refused = claude.call(Call::TrashEmpty { vault: vault.id.clone() }).unwrap_err();
    assert!(refused.message.contains("not offered to agents"), "{}", refused.message);
    assert_eq!(trash_len(&mut person), 1);

    // Emptying: the count, an empty list, live pages and commits untouched.
    person.call(Call::PageTrash { vault: vault.id.clone(), page: vault.berlin.clone() }).unwrap();
    let emptied = person.call(Call::TrashEmpty { vault: vault.id.clone() }).unwrap();
    assert_eq!(emptied["removed"], 2, "{emptied}");
    assert_eq!(trash_len(&mut person), 0);
    assert_eq!(person.call(Call::TrashEmpty { vault: vault.id.clone() }).unwrap()["removed"], 0);
    assert_eq!(head(&vault.root).0, head_id);
    // The committed page shows as deleted until that is committed…
    let status = person.call(Call::GitStatus { vault: vault.id.clone() }).unwrap();
    let berlin = status["objects"].as_array().unwrap().iter().find(|o| o["uuid"] == vault.berlin.as_str()).expect("listed");
    assert_eq!(berlin["changes"], json!(["deleted"]), "{status}");
    // …and discarding that makes it again from HEAD.
    assert_eq!(discard(&mut person, &vault, &vault.berlin)["result"], "restored");
    let page = person.call(Call::PageRead { vault: vault.id.clone(), page: vault.berlin.clone() }).unwrap();
    assert_eq!(page["content"], "kept text\n");
    assert_eq!(page["title"], "Berlin trip");
    assert!(!status_uuids(&mut person, &vault).contains(&vault.berlin));
}

/// HEAD holds the object in the trash: restoring it from there is an
/// uncommitted change, and discarding that puts it back in the trash.
#[test]
fn discard_puts_an_object_restored_from_a_committed_trash_back_there() {
    let env = env();
    let vault = env.vault("back", true);
    let _daemon = env.start();
    let mut person = env.person();
    person.call(Call::PageTrash { vault: vault.id.clone(), page: vault.berlin.clone() }).unwrap();
    person_commit(&mut person, &vault, "Trash Berlin.");
    person.call(Call::PageRestore { vault: vault.id.clone(), page: vault.berlin.clone() }).unwrap();
    assert!(status_uuids(&mut person, &vault).contains(&vault.berlin));

    assert_eq!(discard(&mut person, &vault, &vault.berlin)["result"], "trashed");
    assert!(!vault.root.join("vault").join(&vault.berlin).exists());
    assert!(status_uuids(&mut person, &vault).is_empty(), "the trash entry is HEAD's again");
}

/// A table added to a database since the last commit goes with the discard.
#[test]
fn discard_removes_a_table_added_to_a_database() {
    use cerbo_core::database_edit::{DatabaseEdit, FIRST_TABLE};
    let env = env();
    let vault = env.vault("tables", true);
    let _daemon = env.start();
    let mut person = env.person();
    let db = person
        .call(Call::DatabaseCreate { vault: vault.id.clone(), title: "Tasks".into(), path: None, temporary: false })
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    person_commit(&mut person, &vault, "Tasks.");
    let dir = vault.root.join("vault").join(&db);
    let schema = std::fs::read(dir.join("schema.toml")).unwrap();
    person.call(Call::DatabaseEdit { vault: vault.id.clone(), database: db.clone(), edit: DatabaseEdit::AddTable }).unwrap();
    assert_eq!(std::fs::read_dir(dir.join("tables")).unwrap().count(), 2);

    assert_eq!(discard(&mut person, &vault, &db)["result"], "reverted");
    let names: Vec<String> =
        std::fs::read_dir(dir.join("tables")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, [format!("{FIRST_TABLE}.csv")]);
    assert_eq!(std::fs::read(dir.join("schema.toml")).unwrap(), schema);
    assert!(status_uuids(&mut person, &vault).is_empty());
}

/// Emptying the trash works in a vault without git too.
#[test]
fn the_trash_of_a_vault_without_git_is_emptied() {
    let env = env();
    let vault = env.vault("plain", false);
    let _daemon = env.start();
    let mut person = env.person();
    person.call(Call::PageTrash { vault: vault.id.clone(), page: vault.berlin.clone() }).unwrap();
    assert_eq!(person.call(Call::TrashEmpty { vault: vault.id.clone() }).unwrap()["removed"], 1);
    assert!(person.call(Call::TrashList { vault: vault.id.clone() }).unwrap().as_array().unwrap().is_empty());
}
