//! Temporary objects end to end (spec `temporary-objects`): a real daemon, an
//! agent connection and a window's (app) connection over a temporary vault.

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{Call, ClientKind, Event, TemporaryChange, CODE_FORBIDDEN};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::CerboContext;
use cerboid::{Config, Running};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

struct Env {
    _tmp: tempfile::TempDir,
    ctx: CerboContext,
    paths: DaemonPaths,
}

fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
    let paths = DaemonPaths::in_dir(tmp.path().join("run").join("cerbo"));
    Env { _tmp: tmp, ctx, paths }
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

    fn add_vault(&self, name: &str) -> (String, PathBuf) {
        let path = self._tmp.path().join("vaults").join(cerbo_core::vault_folder::folder_name(name).unwrap());
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, name.to_string(), false).unwrap();
        (vault.id, vault.path)
    }

    /// A window: an app connection that listens to events.
    fn window(&self) -> Client {
        let mut window = Client::connect(&self.paths.socket, ClientKind::App, Some("app")).unwrap();
        window.call(Call::Subscribe { vault: None, remote_changes: false }).unwrap();
        window
    }

    fn agent(&self, vault: &str) -> Client {
        Client::connect_bound(&self.paths.socket, ClientKind::Agent, Some("claude"), vault).unwrap()
    }
}

/// Every file under `root`, relative to it.
fn files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push(path.strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }
    found.sort();
    found
}

fn temporary_page(agent: &mut Client, vault: &str, title: &str) -> String {
    let made = agent
        .call(Call::PageCreate {
            vault: vault.into(),
            title: title.into(),
            content: Some("# Report\n\nlong\n".into()),
            path: None,
            temporary: true,
        })
        .unwrap();
    assert_eq!(made["temporary"], true);
    made["uuid"].as_str().unwrap().to_string()
}

fn next_temporary(window: &mut Client) -> (String, TemporaryChange) {
    loop {
        match window.next_event(Duration::from_secs(10)).unwrap().expect("no temporary event") {
            Event::TemporaryChanged { object, change, .. } => return (object, change),
            _ => continue,
        }
    }
}

#[test]
fn an_agent_makes_reads_and_changes_temporary_objects_outside_the_vault() {
    let env = env();
    let (id, root) = env.add_vault("main");
    // `approve` would ask about a vault write: a temporary object never asks.
    agent::set_permission(&env.ctx, &id, AgentPermission::Approve).unwrap();
    let _daemon = env.start();
    let mut window = env.window();
    let mut agent = env.agent(&id);
    let before = files(&root);

    let page = temporary_page(&mut agent, &id, "Q4 report");
    assert_eq!(next_temporary(&mut window), (page.clone(), TemporaryChange::Created));

    let read = agent.call(Call::PageRead { vault: id.clone(), page: page.clone() }).unwrap();
    assert_eq!((read["title"].as_str(), read["temporary"].as_bool()), (Some("Q4 report"), Some(true)));
    assert_eq!(read["content"], "# Report\n\nlong\n");

    let version = read["version"].as_str().unwrap().to_string();
    let edited = agent
        .call(Call::PageEdit { vault: id.clone(), page: page.clone(), content: "more\n".into(), base_version: Some(version) })
        .unwrap();
    assert_eq!(edited["temporary"], true);
    assert_eq!(next_temporary(&mut window), (page.clone(), TemporaryChange::Changed));
    assert_eq!(agent.call(Call::PageRead { vault: id.clone(), page: page.clone() }).unwrap()["content"], "more\n");

    let db = agent
        .call(Call::DatabaseCreate { vault: id.clone(), title: "Costs".into(), path: None, temporary: true })
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(next_temporary(&mut window), (db.clone(), TemporaryChange::Created));
    let read = agent.call(Call::DatabaseRead { vault: id.clone(), database: db.clone() }).unwrap();
    assert_eq!(read["temporary"], true);
    let table = read["tables"][0]["name"].as_str().unwrap().to_string();
    let edit: cerbo_core::database_edit::DatabaseEdit =
        serde_json::from_value(serde_json::json!({ "kind": "addRow", "table": table, "values": {} })).unwrap();
    agent.call(Call::DatabaseEdit { vault: id.clone(), database: db.clone(), edit }).unwrap();

    let canvas = agent
        .call(Call::CanvasCreate { vault: id.clone(), title: "Flow".into(), path: None, temporary: true })
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(agent.call(Call::CanvasRead { vault: id.clone(), canvas }).unwrap()["temporary"], true);

    // The vault did not change, lists nothing new and waits for no approval.
    assert_eq!(files(&root), before, "the vault gained no file");
    assert_eq!(agent.call(Call::PageList { vault: id.clone() }).unwrap().as_array().unwrap().len(), 0);
    assert_eq!(agent.call(Call::DatabaseList { vault: id.clone() }).unwrap().as_array().unwrap().len(), 0);
    assert!(window.call(Call::ApprovalList { vault: None }).unwrap().as_array().unwrap().is_empty());
    let found = agent
        .call(Call::SearchText { vault: id.clone(), query: "more".into(), limit: 5, types: vec![], annotated: vec![] })
        .unwrap();
    assert!(!found.to_string().contains(&page), "search must not find a temporary object: {found}");

    let listed = window.call(Call::TemporaryList { vault: id.clone() }).unwrap();
    let titles: Vec<&str> = listed.as_array().unwrap().iter().map(|o| o["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Q4 report", "Costs", "Flow"]);
}

#[test]
fn without_a_window_no_temporary_object_is_made() {
    let env = env();
    let (id, _) = env.add_vault("main");
    let _daemon = env.start();
    let mut agent = env.agent(&id);
    let err = agent
        .call(Call::PageCreate { vault: id.clone(), title: "Q4".into(), content: None, path: None, temporary: true })
        .unwrap_err();
    assert!(err.message.contains("no Cerbo window"), "{}", err.message);
    // A CLI connection that listens is not a window.
    let mut cli = Client::connect(&env.paths.socket, ClientKind::Cli, Some("cli")).unwrap();
    cli.call(Call::Subscribe { vault: None, remote_changes: false }).unwrap();
    assert!(agent
        .call(Call::PageCreate { vault: id.clone(), title: "Q4".into(), content: None, path: None, temporary: true })
        .is_err());
    assert!(cli.call(Call::TemporaryList { vault: id.clone() }).unwrap().as_array().unwrap().is_empty());
    // With a window it works, and again not once the window is gone.
    let window = env.window();
    temporary_page(&mut agent, &id, "Q4");
    drop(window);
    let gone = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        agent
            .call(Call::PageCreate { vault: id.clone(), title: "Q5".into(), content: None, path: None, temporary: true })
            .is_err()
    });
    assert!(gone, "a closed window still counted");
}

#[test]
fn save_makes_it_a_vault_object_with_the_same_uuid() {
    let env = env();
    let (id, root) = env.add_vault("main");
    let _daemon = env.start();
    let mut window = env.window();
    let mut agent = env.agent(&id);
    let page = temporary_page(&mut agent, &id, "Q4 report");
    assert_eq!(next_temporary(&mut window).1, TemporaryChange::Created);

    let saved = window.call(Call::TemporarySave { vault: id.clone(), object: page.clone() }).unwrap();
    assert_eq!(saved["uuid"], page.as_str());
    assert_eq!(next_temporary(&mut window), (page.clone(), TemporaryChange::Saved));
    assert!(root.join("vault").join(&page).join("page.md").is_file());
    assert!(window.call(Call::TemporaryList { vault: id.clone() }).unwrap().as_array().unwrap().is_empty());

    let read = window.call(Call::PageRead { vault: id.clone(), page: page.clone() }).unwrap();
    assert_eq!(read["content"], "# Report\n\nlong\n");
    assert!(read.get("temporary").is_none(), "a saved object is an ordinary one: {read}");
    let pages = window.call(Call::PageList { vault: id.clone() }).unwrap();
    assert_eq!(pages.as_array().unwrap().len(), 1);
    // Saving it again finds nothing temporary.
    assert!(window.call(Call::TemporarySave { vault: id.clone(), object: page }).is_err());
}

#[test]
fn discard_and_clear_delete_and_agents_cannot_manage() {
    let env = env();
    let (id, root) = env.add_vault("main");
    let _daemon = env.start();
    let mut window = env.window();
    let mut agent = env.agent(&id);
    let first = temporary_page(&mut agent, &id, "A");
    let second = temporary_page(&mut agent, &id, "B");

    for call in [
        Call::TemporaryList { vault: id.clone() },
        Call::TemporarySave { vault: id.clone(), object: first.clone() },
        Call::TemporaryDiscard { vault: id.clone(), object: first.clone() },
        Call::TemporaryClear {},
    ] {
        assert_eq!(agent.call(call.clone()).unwrap_err().code, CODE_FORBIDDEN, "{call:?}");
    }

    window.call(Call::TemporaryDiscard { vault: id.clone(), object: first.clone() }).unwrap();
    let removed = loop {
        let (object, change) = next_temporary(&mut window);
        if change == TemporaryChange::Removed {
            break object;
        }
    };
    assert_eq!(removed, first);
    assert!(agent.call(Call::PageRead { vault: id.clone(), page: first }).is_err());
    assert!(!root.join("trash").exists() || std::fs::read_dir(root.join("trash")).unwrap().count() == 0);

    window.call(Call::TemporaryClear {}).unwrap();
    assert!(window.call(Call::TemporaryList { vault: id.clone() }).unwrap().as_array().unwrap().is_empty());
    assert!(agent.call(Call::PageRead { vault: id.clone(), page: second }).is_err());
    // The store is made again when it is next needed.
    temporary_page(&mut agent, &id, "C");
    assert_eq!(window.call(Call::TemporaryList { vault: id }).unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn a_temporary_object_is_no_uncommitted_change() {
    let env = env();
    let (id, root) = env.add_vault("main");
    let _daemon = env.start();
    let _window = env.window();
    let mut person = Client::connect(&env.paths.socket, ClientKind::Cli, Some("cli")).unwrap();
    // Made here, with its own author: the machine that runs the test may
    // have no git identity.
    let author = cerbo_core::git::git2::Signature::now("Test User", "test@example.com").unwrap();
    cerbo_core::git::init(&root, None, &author).unwrap();
    assert!(root.join(".git").exists());
    let clean = person.call(Call::GitStatus { vault: id.clone() }).unwrap();

    let mut agent = env.agent(&id);
    temporary_page(&mut agent, &id, "Q4 report");
    assert_eq!(person.call(Call::GitStatus { vault: id }).unwrap(), clean, "git must not see a temporary object");
}
