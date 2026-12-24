//! Agent memory end to end (change `add-agent-memory-object`, tasks 2.1–2.2;
//! spec `agent-memory`): a real daemon, an agent connection and a person's
//! connection over temporary vaults.

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::git;
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{ApprovalInfo, Call, ClientKind, CODE_READ_ONLY};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::CerboContext;
use cerboid::{Config, Running};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

struct Env {
    tmp: tempfile::TempDir,
    ctx: CerboContext,
    paths: DaemonPaths,
}

struct Vault {
    id: String,
    root: PathBuf,
    page: String,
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

    fn agent(&self, vault: &str) -> Client {
        Client::connect_bound(&self.paths.socket, ClientKind::Agent, Some("claude"), vault).unwrap()
    }

    fn person(&self) -> Client {
        Client::connect(&self.paths.socket, ClientKind::Cli, Some("cli")).unwrap()
    }

    /// A vault holding the page `Hardware`, git-backed when `git` is set.
    fn vault(&self, name: &str, git: bool, level: AgentPermission) -> Vault {
        let path = self.tmp.path().join("vaults").join(cerbo_core::vault_folder::folder_name(name).unwrap());
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, name.to_string(), false).unwrap();
        let ctx = CerboContext { config_dir: vault.path.clone(), cache_dir: self.ctx.cache_dir.clone() };
        let page = cerbo_core::page::page_create(&ctx, "Hardware".to_string()).unwrap();
        cerbo_core::page::page_write(&ctx, page.clone(), "tech\n".to_string()).unwrap();
        if git {
            let author = git::git2::Signature::now("Test User", "test@example.com").unwrap();
            git::init(&vault.path, None, &author).unwrap();
            let repo = git::git2::Repository::open(&vault.path).unwrap();
            let mut config = repo.config().unwrap().open_level(git::git2::ConfigLevel::Local).unwrap();
            config.set_str("user.name", "Repo User").unwrap();
            config.set_str("user.email", "repo@example.com").unwrap();
        }
        agent::set_permission(&self.ctx, &vault.id, level).unwrap();
        Vault { id: vault.id, root: vault.path, page }
    }
}

fn write_call(vault: &str, memory: Option<&str>, title: &str, body: &str) -> Call {
    Call::MemoryWrite {
        vault: vault.into(),
        memory: memory.map(str::to_string),
        title: title.into(),
        description: format!("about {title}"),
        kind: "feedback".into(),
        body: body.into(),
        base_version: None,
    }
}

fn approvals(person: &mut Client) -> Vec<ApprovalInfo> {
    serde_json::from_value(person.call(Call::ApprovalList { vault: None }).unwrap()).unwrap()
}

fn head_message(root: &Path) -> String {
    let repo = git::git2::Repository::open(root).unwrap();
    let commit = repo.head().unwrap().peel_to_commit().unwrap();
    commit.message().unwrap().to_string()
}

fn commit_count(root: &Path) -> usize {
    let repo = git::git2::Repository::open(root).unwrap();
    let mut walk = repo.revwalk().unwrap();
    walk.push_head().unwrap();
    walk.count()
}

#[test]
fn under_approve_a_memory_is_written_at_once_without_a_card() {
    let env = env();
    let v = env.vault("notes", false, AgentPermission::Approve);
    let _daemon = env.start();
    let mut agent = env.agent(&v.id);
    let mut person = env.person();

    let answer = agent.call(write_call(&v.id, None, "Hardware tree", "Tech pages go to Hardware.")).unwrap();
    let id = answer["uuid"].as_str().unwrap().to_string();
    assert!(approvals(&mut person).is_empty(), "a memory write never waits for a person");

    let list = agent.call(Call::MemoryList { vault: v.id.clone() }).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["title"], "Hardware tree");
    assert_eq!(list[0]["kind"], "feedback");
    let read = agent.call(Call::MemoryRead { vault: v.id.clone(), memory: id.clone() }).unwrap();
    assert_eq!(read["body"], "Tech pages go to Hardware.");

    // Updating keeps the uuid.
    let again = agent.call(write_call(&v.id, Some(&id), "Hardware tree", "changed")).unwrap();
    assert_eq!(again["uuid"], Value::from(id.clone()));
    agent.call(Call::MemoryDelete { vault: v.id.clone(), memory: id }).unwrap();
    assert_eq!(agent.call(Call::MemoryList { vault: v.id.clone() }).unwrap(), Value::Array(vec![]));
}

#[test]
fn under_read_a_memory_write_is_refused_but_memories_can_be_read() {
    let env = env();
    let v = env.vault("notes", false, AgentPermission::Read);
    let _daemon = env.start();
    let mut agent = env.agent(&v.id);

    let err = agent.call(write_call(&v.id, None, "Rule", "x")).unwrap_err();
    assert_eq!(err.code, CODE_READ_ONLY, "{err:?}");
    assert_eq!(agent.call(Call::MemoryList { vault: v.id.clone() }).unwrap(), Value::Array(vec![]));
}

#[test]
fn memory_tools_change_only_memories_and_page_tools_skip_memories() {
    let env = env();
    let v = env.vault("notes", false, AgentPermission::Auto);
    let _daemon = env.start();
    let mut agent = env.agent(&v.id);
    let mut person = env.person();

    // A page is not a memory.
    let err = agent.call(write_call(&v.id, Some(&v.page), "Rule", "x")).unwrap_err();
    assert!(err.message.contains("not a memory"), "{err:?}");
    let err = agent.call(Call::MemoryDelete { vault: v.id.clone(), memory: v.page.clone() }).unwrap_err();
    assert!(err.message.contains("not a memory"), "{err:?}");

    let id = agent.call(write_call(&v.id, None, "Rule", "x")).unwrap()["uuid"].as_str().unwrap().to_string();
    let pages = agent.call(Call::PageList { vault: v.id.clone() }).unwrap();
    assert_eq!(pages.as_array().unwrap().len(), 1, "{pages}");
    let err = agent.call(Call::PageRead { vault: v.id.clone(), page: id.clone() }).unwrap_err();
    assert!(err.message.contains("is a memory"), "{err:?}");
    let edit = Call::PageEdit { vault: v.id.clone(), page: id.clone(), content: "y".into(), base_version: None };
    assert!(agent.call(edit).unwrap_err().message.contains("is a memory"));
    let hits = agent.call(Call::SearchText { vault: v.id.clone(), query: "x".into(), limit: 10, types: vec![], annotated: vec![] }).unwrap();
    assert!(!hits.to_string().contains(&id), "{hits}");
    // A person's client still reads it as a page.
    assert!(person.call(Call::PageRead { vault: v.id.clone(), page: id }).is_ok());
}

#[test]
fn in_a_git_vault_each_memory_change_is_its_own_commit() {
    let env = env();
    let v = env.vault("notes", true, AgentPermission::Approve);
    let _daemon = env.start();
    let mut agent = env.agent(&v.id);
    let mut person = env.person();
    // An uncommitted page edit by the person stays uncommitted.
    person
        .call(Call::PageEdit { vault: v.id.clone(), page: v.page.clone(), content: "edited\n".into(), base_version: None })
        .unwrap();
    let before = commit_count(&v.root);

    let answer = agent.call(write_call(&v.id, None, "Rule", &format!("See [Hardware](cerbo:///{}).", v.page))).unwrap();
    let id = answer["uuid"].as_str().unwrap().to_string();
    assert!(answer["commit"].is_string(), "{answer}");
    assert_eq!(commit_count(&v.root), before + 1);
    let message = head_message(&v.root);
    assert!(message.contains("Cerbo-Trigger: memory"), "{message}");
    assert!(message.contains(&format!("Cerbo-Object: memory {id} created")), "{message}");
    assert!(message.contains("by claude"), "{message}");

    let status = person.call(Call::GitStatus { vault: v.id.clone() }).unwrap().to_string();
    assert!(status.contains(&v.page), "the page edit is still uncommitted: {status}");
    assert!(!status.contains(&id), "{status}");

    agent.call(Call::MemoryDelete { vault: v.id.clone(), memory: id.clone() }).unwrap();
    assert_eq!(commit_count(&v.root), before + 2);
    assert!(head_message(&v.root).contains("trashed"));
}

// ── Recall (change `add-agent-memory-recall`, task 1.1) ──────────────────────

#[test]
fn reading_a_page_brings_the_memories_that_link_to_it() {
    let env = env();
    let v = env.vault("notes", false, AgentPermission::Auto);
    let _daemon = env.start();
    let mut agent = env.agent(&v.id);

    let read = agent.call(Call::PageRead { vault: v.id.clone(), page: v.page.clone() }).unwrap();
    assert_eq!(read["memories"], Value::Array(vec![]), "{read}");

    let linked = agent
        .call(write_call(&v.id, None, "Hardware tree", &format!("Tech pages go to [Hardware](cerbo:///{}).", v.page)))
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    agent.call(write_call(&v.id, None, "Unrelated", "nothing")).unwrap();
    let second = agent
        .call(write_call(&v.id, None, "Attic boxes", &format!("Old [Hardware](cerbo:///{}) lives in the attic.", v.page)))
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    // Read right after the writes, before any index catches up.
    let read = agent.call(Call::PageRead { vault: v.id.clone(), page: v.page.clone() }).unwrap();
    let memories = read["memories"].as_array().unwrap();
    let titles: Vec<&str> = memories.iter().map(|m| m["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Attic boxes", "Hardware tree"], "ordered by title: {read}");
    // The memory also shows in the page's backlinks.
    let back = agent.call(Call::Backlinks { vault: v.id.clone(), page: v.page.clone() }).unwrap();
    assert!(back.to_string().contains(&linked), "{back}");
    agent.call(Call::MemoryDelete { vault: v.id.clone(), memory: second }).unwrap();
    let read = agent.call(Call::PageRead { vault: v.id.clone(), page: v.page.clone() }).unwrap();
    let memories = read["memories"].as_array().unwrap();
    assert_eq!(memories.len(), 1, "{read}");
    assert_eq!(memories[0]["uuid"], Value::from(linked.clone()));
    assert_eq!(memories[0]["title"], "Hardware tree");
    assert_eq!(memories[0]["description"], "about Hardware tree");
    assert_eq!(memories[0]["kind"], "feedback");
    assert!(memories[0].get("body").is_none(), "only the summary: {read}");

    agent.call(Call::MemoryDelete { vault: v.id.clone(), memory: linked }).unwrap();
    let read = agent.call(Call::PageRead { vault: v.id.clone(), page: v.page.clone() }).unwrap();
    assert_eq!(read["memories"], Value::Array(vec![]), "a trashed memory is not recalled: {read}");
}

#[test]
fn reading_a_database_view_or_ontology_brings_the_memories_that_link_to_it() {
    let env = env();
    let v = env.vault("notes", false, AgentPermission::Auto);
    let _daemon = env.start();
    let mut agent = env.agent(&v.id);
    let uuid = |answer: Value| answer["uuid"].as_str().unwrap().to_string();

    let db = uuid(agent.call(Call::DatabaseCreate { vault: v.id.clone(), title: "Expenses".into(), path: None, temporary: false }).unwrap());
    let view = uuid(agent.call(Call::ViewCreate { vault: v.id.clone(), title: "Trips".into(), nodes: vec![] }).unwrap());
    let onto = uuid(
        agent.call(Call::OntologyCreate { vault: v.id.clone(), prefix: "ex".into(), title: Some("Example".into()) }).unwrap(),
    );
    let db_read = || Call::DatabaseRead { vault: v.id.clone(), database: db.clone() };
    let view_get = || Call::ViewGet { vault: v.id.clone(), view: view.clone() };
    let types = |prefix: &str| Call::OntologyTypes { vault: v.id.clone(), prefix: prefix.into() };

    for call in [db_read(), view_get(), types("ex"), types("schema")] {
        let read = agent.call(call).unwrap();
        assert_eq!(read["memories"], Value::Array(vec![]), "nothing links yet: {read}");
    }

    let body = format!(
        "Amounts in [Expenses](cerbo:///{db}) are in euro; [Trips](cerbo:///{view}) and [ex](cerbo:///{onto}) are mine."
    );
    let memory = uuid(agent.call(write_call(&v.id, None, "Euro amounts", &body)).unwrap());
    for call in [db_read(), view_get(), types("ex")] {
        let read = agent.call(call).unwrap();
        let memories = read["memories"].as_array().unwrap();
        assert_eq!(memories.len(), 1, "{read}");
        assert_eq!(memories[0]["uuid"], Value::from(memory.clone()));
        assert_eq!(memories[0]["kind"], "feedback");
        assert!(memories[0].get("body").is_none(), "only the summary: {read}");
    }
    // A built-in vocabulary has no ontology object to link to.
    let read = agent.call(types("schema")).unwrap();
    assert_eq!(read["memories"], Value::Array(vec![]), "{read}");

    agent.call(Call::MemoryDelete { vault: v.id.clone(), memory }).unwrap();
    let read = agent.call(db_read()).unwrap();
    assert_eq!(read["memories"], Value::Array(vec![]), "a trashed memory is not recalled: {read}");
}
