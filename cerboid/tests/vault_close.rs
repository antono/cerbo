//! Closing a vault for a move (spec `vault-storage`, "Move a vault"; design
//! D4 of `add-vault-storage`): a real daemon on a real socket, and
//! `cerbo_core::vault_move` asking it to close the vault before the folder
//! moves.

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{Call, ClientKind, VaultInfo, CODE_FORBIDDEN, CODE_IN_USE, CODE_UNKNOWN_VAULT};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::CerboContext;
use cerboid::{Config, Running};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Env {
    tmp: tempfile::TempDir,
    ctx: CerboContext,
    paths: DaemonPaths,
}

fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
    let paths = DaemonPaths::in_dir(tmp.path().join("run").join("cerbo"));
    // The vault storage of these tests, never the real data folder.
    std::fs::create_dir_all(&ctx.config_dir).unwrap();
    cerbo_core::fsio::write_atomic_str(
        &cerbo_core::storage::settings_path(&ctx.config_dir),
        &format!("vaults_dir = {:?}\n", tmp.path().join("storage").display().to_string()),
    )
    .unwrap();
    Env { tmp, ctx, paths }
}

/// Holds every queued write until opened.
struct Gate(Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>);

impl Gate {
    fn closed() -> Self {
        Gate(Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new())))
    }

    fn open(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }

    fn pass(&self) {
        let open = self.0.0.lock().unwrap();
        let _open = self.0.1.wait_while(open, |open| !*open).unwrap();
    }
}

impl Env {
    fn config(&self) -> Config {
        let mut config = Config::new(self.ctx.clone(), self.paths.clone());
        config.registry_poll = Duration::from_millis(50);
        config.event_quiet = Duration::from_millis(30);
        config.approval_timeout = Some(Duration::from_secs(30));
        config.embedder = Arc::new(|_| {
            let dim = cerbo_core::semantic::Embedder::dim(&MockEmbedder::default());
            LazyEmbedder::new(dim, || Ok(Box::new(MockEmbedder::default())))
        });
        config
    }

    fn start(&self) -> Running {
        cerboid::spawn(self.config()).unwrap().expect("no other daemon runs")
    }

    fn start_gated(&self, gate: &Gate) -> Running {
        let mut config = self.config();
        let inner = Arc::clone(&gate.0);
        config.before_write = Some(Arc::new(move || Gate(Arc::clone(&inner)).pass()));
        cerboid::spawn(config).unwrap().expect("no other daemon runs")
    }

    fn person(&self) -> Client {
        Client::connect(&self.paths.socket, ClientKind::Cli, Some("test")).unwrap()
    }

    fn agent(&self, vault: &str) -> Client {
        Client::connect_bound(&self.paths.socket, ClientKind::Agent, Some("opencode"), vault).unwrap()
    }

    fn add_vault(&self, name: &str) -> (String, PathBuf) {
        let path = self.tmp.path().join("Sync").join(cerbo_core::vault_folder::folder_name(name).unwrap());
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, name.to_string(), false).unwrap();
        (vault.id, vault.path)
    }
}

fn served(client: &mut Client) -> Vec<VaultInfo> {
    serde_json::from_value(client.call(Call::Vaults).unwrap()).unwrap()
}

fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if cond() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("timed out waiting for {what}");
}

#[test]
fn a_closed_vault_is_not_served_until_its_connection_ends() {
    let env = env();
    let (id, root) = env.add_vault("Notes");
    let (other, _) = env.add_vault("Other");
    let _daemon = env.start();
    let mut person = env.person();
    assert_eq!(served(&mut person).len(), 2);

    let mut mover = env.person();
    let answer = mover.call(Call::VaultClose { vault: id.clone() }).unwrap();
    assert_eq!(answer["vault"], id.as_str());
    assert_eq!(answer["path"], root.to_string_lossy().as_ref());

    let list = served(&mut person);
    assert_eq!(list.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), [other.as_str()], "only the other vault is served");
    let err = person.call(Call::PageList { vault: id.clone() }).unwrap_err();
    assert_eq!(err.code, CODE_UNKNOWN_VAULT);
    // The registry check does not bring it back while it is closed.
    std::thread::sleep(Duration::from_millis(200));
    assert!(!served(&mut person).iter().any(|v| v.id == id));
    // One move at a time.
    let err = env.person().call(Call::VaultClose { vault: id.clone() }).unwrap_err();
    assert_eq!(err.code, CODE_IN_USE);
    assert!(err.message.contains("being moved"), "{}", err.message);

    drop(mover);
    wait_until("the vault to be served again", || served(&mut person).iter().any(|v| v.id == id));
    person.call(Call::PageList { vault: id.clone() }).unwrap();
}

#[test]
fn queued_writes_finish_before_the_close_answers() {
    let env = env();
    let (id, root) = env.add_vault("Notes");
    let gate = Gate::closed();
    let _daemon = env.start_gated(&gate);

    let mut writer = env.person();
    let write = writer
        .send(Call::PageCreate { vault: id.clone(), title: "Held".into(), content: Some("137".into()), path: None, temporary: false })
        .unwrap();
    let mut mover = env.person();
    let vault = id.clone();
    let closing = std::thread::spawn(move || mover.call(Call::VaultClose { vault }).map(|_| mover));
    std::thread::sleep(Duration::from_millis(200));
    assert!(!closing.is_finished(), "the close waits for the queued write");
    gate.open();
    let made = writer.wait(write).unwrap();
    let _mover = closing.join().unwrap().unwrap();
    let uuid = made["uuid"].as_str().unwrap();
    assert!(cerbo_core::layout::object_dir(&root, uuid).join(cerbo_core::layout::PAGE_FILE).exists());
}

#[test]
fn a_pending_approval_or_a_connected_agent_keeps_the_vault_open() {
    let env = env();
    let (id, _) = env.add_vault("Notes");
    agent::set_permission(&env.ctx, &id, AgentPermission::Approve).unwrap();
    let _daemon = env.start();
    let mut person = env.person();

    // An agent connected to the vault.
    let mut agent = env.agent(&id);
    let err = person.call(Call::VaultClose { vault: id.clone() }).unwrap_err();
    assert_eq!(err.code, CODE_IN_USE);
    assert!(err.message.contains("agent(s) are connected"), "{}", err.message);
    // An agent may not close a vault.
    let err = agent.call(Call::VaultClose { vault: id.clone() }).unwrap_err();
    assert_eq!(err.code, CODE_FORBIDDEN);

    // Its write waits for a person.
    let (vault, page) = (id.clone(), "Draft".to_string());
    let waiting = std::thread::spawn(move || {
        agent.call(Call::PageCreate { vault, title: page, content: None, path: None, temporary: false }).map(|_| agent)
    });
    wait_until("the approval request", || {
        !person.call(Call::ApprovalList { vault: None }).unwrap().as_array().unwrap().is_empty()
    });
    let err = person.call(Call::VaultClose { vault: id.clone() }).unwrap_err();
    assert_eq!(err.code, CODE_IN_USE);
    assert!(err.message.contains("approval"), "{}", err.message);
    // Refused: the vault is served as before, and the approval still waits.
    assert!(served(&mut person).iter().any(|v| v.id == id));
    let approvals = person.call(Call::ApprovalList { vault: None }).unwrap();
    let approval = approvals[0]["id"].as_u64().unwrap();
    person.call(Call::ApprovalAnswer { approval, approve: true }).unwrap();
    let agent = waiting.join().unwrap().expect("the approved write is applied");
    drop(agent);

    // With the agent gone, the vault closes.
    wait_until("the vault to close", || person.call(Call::VaultClose { vault: id.clone() }).is_ok());
}

#[test]
fn move_with_a_running_daemon_closes_the_vault_and_serves_the_new_folder() {
    // Scenario "Move into storage", with cerboid running.
    let env = env();
    let (id, root) = env.add_vault("Braindump");
    let _daemon = env.start();
    let mut person = env.person();
    let uuid = person
        .call(Call::PageCreate { vault: id.clone(), title: "Hello".into(), content: Some("137\n".into()), path: None, temporary: false })
        .unwrap()["uuid"]
        .as_str()
        .unwrap()
        .to_string();

    let report = cerbo_core::vault_move::move_vault(&env.ctx, &id, None, |id, _| {
        let lease = cerbo_core::vault_move::close_in_daemon(&env.paths, id)?;
        assert!(lease.is_some(), "the running daemon was asked");
        Ok(lease)
    })
    .unwrap();
    let to = cerbo_core::storage::storage_dir(&env.ctx).unwrap().canonicalize().unwrap().join("braindump.cerbo");
    assert_eq!(report.to, to);
    assert!(!root.exists());

    // The daemon serves the vault from its new folder.
    wait_until("the vault to be served from storage", || {
        served(&mut person).iter().any(|v| v.id == id && std::path::Path::new(&v.path) == to)
    });
    let page = person.call(Call::PageRead { vault: id.clone(), page: uuid.clone() }).unwrap();
    assert!(page["content"].as_str().unwrap().contains("137"));
}

#[test]
fn move_is_refused_while_an_agent_uses_the_vault() {
    let env = env();
    let (id, root) = env.add_vault("Braindump");
    let _daemon = env.start();
    let _agent = env.agent(&id);
    let err = cerbo_core::vault_move::move_vault(&env.ctx, &id, None, |id, _| {
        cerbo_core::vault_move::close_in_daemon(&env.paths, id)
    })
    .unwrap_err();
    assert!(err.contains("in use") && err.contains("agent"), "{err}");
    assert!(cerbo_core::layout::is_vault(&root), "nothing moved");
    assert_eq!(cerbo_core::vault::get_vault_path(&env.ctx, &id).unwrap(), root);
    assert!(cerbo_core::vault_move::pending(&env.ctx).unwrap().is_none());
    let mut person = env.person();
    assert!(served(&mut person).iter().any(|v| v.id == id), "still served");
}

#[test]
fn without_a_daemon_nothing_is_asked() {
    let env = env();
    let (id, _) = env.add_vault("Braindump");
    let lease = cerbo_core::vault_move::close_in_daemon(&env.paths, &id).unwrap();
    assert!(lease.is_none());
}
