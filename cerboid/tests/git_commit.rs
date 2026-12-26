//! Commit through the daemon and the agent attribution journal (change
//! `add-vault-git`, tasks 4.1–4.2, design D9): an agent's write is noted in
//! `<cache>/<vault-id>/git-journal.toml`, the note survives a restart of the
//! daemon, and the next commit names the agent and clears the note.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::git::{self, journal};
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{Call, ClientKind};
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
        Client::connect(&self.paths.socket, ClientKind::Cli, Some("cerbo")).unwrap()
    }

    fn agent(&self, name: &str, vault: &str) -> Client {
        Client::connect_bound(&self.paths.socket, ClientKind::Agent, Some(name), vault).unwrap()
    }

    /// A git-backed vault holding one committed page, with an identity in the
    /// repository's own config; `(vault id, root, page id)`.
    fn git_vault(&self) -> (String, PathBuf, String) {
        let path = self.tmp.path().join("vaults").join("notes.cerbo");
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, "notes".to_string(), false).unwrap();
        let page_ctx = CerboContext { config_dir: vault.path.clone(), cache_dir: self.ctx.cache_dir.clone() };
        let page = cerbo_core::page::page_create(&page_ctx, "Berlin trip".to_string()).unwrap();
        cerbo_core::page::page_write(&page_ctx, page.clone(), "day one\n".to_string()).unwrap();
        let author = git::git2::Signature::now("Test User", "test@example.com").unwrap();
        git::init(&vault.path, None, &author).unwrap();
        let repo = git::git2::Repository::open(&vault.path).unwrap();
        let mut config = repo.config().unwrap().open_level(git::git2::ConfigLevel::Local).unwrap();
        config.set_str("user.name", "Repo User").unwrap();
        config.set_str("user.email", "repo@example.com").unwrap();
        (vault.id, vault.path, page)
    }
}

fn head_message(root: &std::path::Path) -> String {
    let repo = git::git2::Repository::open(root).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    head.message().unwrap().to_string()
}

#[test]
fn agent_writes_are_journaled_across_a_restart_and_named_by_the_next_commit() {
    let env = env();
    let (id, root, page) = env.git_vault();
    agent::set_permission(&env.ctx, &id, AgentPermission::Auto).unwrap();
    let journal_path = journal::journal_path(&env.ctx.cache_dir, &id);

    let daemon = env.start();
    let mut claude = env.agent("claude", &id);
    claude
        .call(Call::PageEdit { vault: id.clone(), page: page.clone(), content: "day one\nday two\n".into(), base_version: None })
        .unwrap();
    drop(claude);
    // A person's own write is not journaled.
    let mut person = env.person();
    let visa = person
        .call(Call::PageCreate { vault: id.clone(), title: "Visa".into(), content: Some("apply\n".into()), path: None, temporary: false })
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    drop(person);
    daemon.stop().unwrap();

    let noted = journal::read_journal(&journal_path).unwrap();
    assert_eq!(noted.get(&page).map(|a| a.iter().cloned().collect::<Vec<_>>()), Some(vec!["claude".to_string()]));
    assert!(!noted.contains_key(&visa), "{noted:?}");

    // A new daemon commits with the journal the old one wrote.
    let _daemon = env.start();
    let mut person = env.person();
    let report = person.call(Call::GitCommit { vault: id.clone(), body: Some("Two days now.".into()), exit: false, expected: None, deadline_ms: None }).unwrap();
    assert_eq!(report["committed"], true, "{report}");
    let message = head_message(&root);
    assert_eq!(report["message"].as_str().unwrap(), message);
    assert!(message.contains("\nTwo days now.\n"), "{message}");
    assert!(message.contains("Cerbo-Trigger: user\n"), "{message}");
    assert!(message.contains(&format!("Cerbo-Object: page {page} edited \"Berlin trip\" by claude\n")), "{message}");
    assert!(message.contains(&format!("Cerbo-Object: page {visa} created \"Visa\"\n")), "{message}");
    assert!(message.contains("Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>"), "{message}");
    assert!(!journal_path.exists(), "the committed object is cleared from the journal");

    // Nothing left: no commit.
    let again = person.call(Call::GitCommit { vault: id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();
    assert_eq!(again["committed"], false, "{again}");

    // An agent's commit carries its trigger.
    let mut claude = env.agent("claude", &id);
    claude
        .call(Call::PageEdit { vault: id.clone(), page: visa.clone(), content: "apply\npay\n".into(), base_version: None })
        .unwrap();
    let report = claude.call(Call::GitCommit { vault: id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap();
    assert_eq!(report["committed"], true, "{report}");
    let message = head_message(&root);
    assert!(message.contains("Cerbo-Trigger: agent\n"), "{message}");
    assert!(message.contains(&format!("Cerbo-Object: page {visa} edited \"Visa\" by claude\n")), "{message}");
}

#[test]
fn agent_writes_in_a_vault_without_git_are_not_journaled() {
    let env = env();
    let path = env.tmp.path().join("vaults").join("plain.cerbo");
    let (vault, _) = cerbo_core::vault::vault_create(&env.ctx, &path, "plain".to_string(), false).unwrap();
    agent::set_permission(&env.ctx, &vault.id, AgentPermission::Auto).unwrap();
    let _daemon = env.start();
    let mut claude = env.agent("claude", &vault.id);
    claude.call(Call::PageCreate { vault: vault.id.clone(), title: "Note".into(), content: None, path: None, temporary: false }).unwrap();
    assert!(!journal::journal_path(&env.ctx.cache_dir, &vault.id).exists());

    // Commit says why it cannot run.
    let mut person = env.person();
    let err = person.call(Call::GitCommit { vault: vault.id.clone(), body: None, exit: false, expected: None, deadline_ms: None }).unwrap_err();
    assert!(err.message.contains("not a git repository"), "{}", err.message);
}

/// The approval queue as a person sees it, once it holds `count` requests.
fn wait_queue(person: &mut Client, count: usize) -> Vec<cerbo_core::rpc::ApprovalInfo> {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        let list: Vec<cerbo_core::rpc::ApprovalInfo> =
            serde_json::from_value(person.call(Call::ApprovalList { vault: None }).unwrap()).unwrap();
        if list.len() == count {
            return list;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("the approval queue never held {count} requests");
}

#[test]
fn an_approved_agent_commit_is_refused_when_the_vault_changed_while_it_waited() {
    let env = env();
    let (id, root, page) = env.git_vault();
    agent::set_permission(&env.ctx, &id, AgentPermission::Approve).unwrap();
    let _daemon = env.start();
    let mut person = env.person();
    person
        .call(Call::PageEdit { vault: id.clone(), page: page.clone(), content: "day one\nday two\n".into(), base_version: None })
        .unwrap();
    let head_before = head_message(&root);

    // The agent asks; the person sees a draft naming only the Berlin page.
    let mut claude = env.agent("claude", &id);
    let vault = id.clone();
    let asked = std::thread::spawn(move || claude.call(Call::GitCommit { vault, body: None, exit: false, expected: None, deadline_ms: None }));
    let queue = wait_queue(&mut person, 1);
    let draft = queue[0].diff.clone().expect("a commit shows its message");
    assert!(draft.contains(&format!("Cerbo-Object: page {page} edited")), "{draft}");

    // A person writes another page while the card waits, then approves.
    let visa = person
        .call(Call::PageCreate { vault: id.clone(), title: "Visa".into(), content: Some("apply\n".into()), path: None, temporary: false })
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!draft.contains(&visa));
    person.call(Call::ApprovalAnswer { approval: queue[0].id, approve: true }).unwrap();
    let err = asked.join().unwrap().unwrap_err();
    assert_eq!(err.code, cerbo_core::rpc::CODE_CONFLICT, "{}", err.message);
    assert!(err.message.contains("ask for the commit again"), "{}", err.message);
    assert_eq!(head_message(&root), head_before, "nothing was committed");

    // Asked again with nothing changed in between, the approved commit lands.
    let mut claude = env.agent("claude", &id);
    let vault = id.clone();
    let asked = std::thread::spawn(move || claude.call(Call::GitCommit { vault, body: None, exit: false, expected: None, deadline_ms: None }));
    let queue = wait_queue(&mut person, 1);
    let draft = queue[0].diff.clone().expect("a commit shows its message");
    person.call(Call::ApprovalAnswer { approval: queue[0].id, approve: true }).unwrap();
    let report = asked.join().unwrap().unwrap();
    assert_eq!(report["committed"], true, "{report}");
    let message = head_message(&root);
    assert_eq!(message, draft, "the commit is the approved draft");
    assert!(message.contains(&format!("Cerbo-Object: page {visa} created \"Visa\"\n")), "{message}");
}

/// Spec `application-lifecycle` "Quit with uncommitted vault changes": the
/// desktop's commit at exit carries `Cerbo-Trigger: exit`, uses the template
/// message (no body) and pushes nothing; an agent cannot pass the flag.
#[test]
fn the_exit_commit_carries_its_trigger_and_pushes_nothing() {
    let env = env();
    let (id, root, page) = env.git_vault();
    agent::set_permission(&env.ctx, &id, AgentPermission::Auto).unwrap();
    // A remote that must stay untouched.
    let bare = env.tmp.path().join("srv.git");
    git::git2::Repository::init_bare(&bare).unwrap();
    git::git2::Repository::open(&root).unwrap().remote("origin", bare.to_str().unwrap()).unwrap();

    let _daemon = env.start();
    let mut person = env.person();
    person
        .call(Call::PageEdit { vault: id.clone(), page: page.clone(), content: "day one\nday two\n".into(), base_version: None })
        .unwrap();

    // An agent's call never takes `exit`.
    let mut claude = env.agent("claude", &id);
    let err = claude.call(Call::GitCommit { vault: id.clone(), body: None, exit: true, expected: None, deadline_ms: None }).unwrap_err();
    assert!(err.message.contains("invalid argument") && err.message.contains("exit"), "{}", err.message);

    let report = person.call(Call::GitCommit { vault: id.clone(), body: None, exit: true, expected: None, deadline_ms: None }).unwrap();
    assert_eq!(report["committed"], true, "{report}");
    let message = head_message(&root);
    assert!(message.contains("Cerbo-Trigger: exit\n"), "{message}");
    assert!(message.starts_with("Edit Berlin trip\n\nCerbo-Format: 1\n"), "template message, no body: {message}");
    let remote = git::git2::Repository::open_bare(&bare).unwrap();
    assert_eq!(remote.references().unwrap().count(), 0, "nothing was pushed");

    // A clean vault: nothing to commit at exit.
    let again = person.call(Call::GitCommit { vault: id.clone(), body: None, exit: true, expected: None, deadline_ms: None }).unwrap();
    assert_eq!(again["committed"], false, "{again}");
}

/// The Commit dialog sends back the `fingerprint` of the draft request it
/// showed: a change made while it was open is not committed under it.
#[test]
fn a_person_commit_with_a_stale_draft_is_refused() {
    let env = env();
    let (id, root, page) = env.git_vault();
    let _daemon = env.start();
    let mut person = env.person();
    person
        .call(Call::PageEdit { vault: id.clone(), page: page.clone(), content: "day one\nday two\n".into(), base_version: None })
        .unwrap();
    let before = head_message(&root);

    let shown = person.call(Call::GitDraftRequest { vault: id.clone() }).unwrap();
    let print = shown["fingerprint"].as_str().expect("a fingerprint").to_string();
    assert_eq!(print.len(), 16, "{shown}");

    // The same page changes again while the dialog is open.
    person
        .call(Call::PageEdit { vault: id.clone(), page: page.clone(), content: "day one\nday two\nday 137\n".into(), base_version: None })
        .unwrap();
    let commit = |expected: Option<String>| Call::GitCommit {
        vault: id.clone(),
        body: Some("Two days.".into()),
        exit: false,
        expected,
        deadline_ms: None,
    };
    let err = person.call(commit(Some(print.clone()))).unwrap_err();
    assert_eq!(err.code, cerbo_core::rpc::CODE_CONFLICT, "{}", err.message);
    assert_eq!(head_message(&root), before, "nothing was committed");

    // Shown again, it commits.
    let shown = person.call(Call::GitDraftRequest { vault: id.clone() }).unwrap();
    let report = person.call(commit(shown["fingerprint"].as_str().map(str::to_string))).unwrap();
    assert_eq!(report["committed"], true, "{report}");
    assert!(head_message(&root).contains("Cerbo-Trigger: user\n"));

    let err = person.call(commit(Some("not a fingerprint".into()))).unwrap_err();
    assert_eq!(err.code, cerbo_core::rpc::CODE_BAD_REQUEST, "{}", err.message);
}

/// The commit at exit carries its deadline: once it passed, the daemon
/// commits nothing, so "not committed" is true when the desktop says it.
#[test]
fn an_exit_commit_past_its_deadline_commits_nothing() {
    let env = env();
    let (id, root, page) = env.git_vault();
    let _daemon = env.start();
    let mut person = env.person();
    person
        .call(Call::PageEdit { vault: id.clone(), page, content: "day one\nday two\n".into(), base_version: None })
        .unwrap();
    let before = head_message(&root);
    let past = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 - 137;
    let err = person
        .call(Call::GitCommit { vault: id.clone(), body: None, exit: true, expected: None, deadline_ms: Some(past) })
        .unwrap_err();
    assert_eq!(err.code, cerbo_core::rpc::CODE_TIMED_OUT, "{}", err.message);
    assert_eq!(head_message(&root), before, "nothing was committed");

    let future = past + 137_000;
    let report = person
        .call(Call::GitCommit { vault: id, body: None, exit: true, expected: None, deadline_ms: Some(future) })
        .unwrap();
    assert_eq!(report["committed"], true, "{report}");
}
