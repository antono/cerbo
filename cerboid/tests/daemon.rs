//! Integration tests: a real daemon on a real socket in a temporary runtime
//! directory, driven through the blocking client, over temporary vaults.

use cerbo_core::app_lock::AppLock;
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::{Client, ConnectError};
use cerbo_core::rpc::{
    Call, ChangeKind, ClientKind, Event, Origin, StatusInfo, CODE_PROTOCOL_MISMATCH, CODE_UNKNOWN_VAULT, PROTOCOL_VERSION,
};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::CerboContext;
use cerboid::{Config, Running};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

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
    fn config(&self) -> Config {
        let mut config = Config::new(self.ctx.clone(), self.paths.clone());
        config.registry_poll = Duration::from_millis(50);
        config.event_quiet = Duration::from_millis(30);
        config.embedder = Arc::new(|_| {
            let dim = cerbo_core::semantic::Embedder::dim(&MockEmbedder::default());
            LazyEmbedder::new(dim, || Ok(Box::new(MockEmbedder::default())))
        });
        config
    }

    fn start(&self) -> Running {
        cerboid::spawn(self.config()).unwrap().expect("no other daemon runs")
    }

    fn connect(&self, kind: ClientKind) -> Client {
        Client::connect(&self.paths.socket, kind, Some("test")).unwrap()
    }

    /// A registered, initialised vault. Returns its id and root.
    fn add_vault(&self, name: &str) -> (String, PathBuf) {
        let path = self._tmp.path().join("vaults").join(cerbo_core::vault_folder::folder_name(name).unwrap());
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, name.to_string(), false).unwrap();
        (vault.id, vault.path)
    }

    /// The context page functions use for the vault at `root`.
    fn page_ctx(&self, root: &std::path::Path) -> CerboContext {
        CerboContext { config_dir: root.to_path_buf(), cache_dir: self.ctx.cache_dir.clone() }
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_else(|| panic!("no string {key} in {value}"))
}

fn create(client: &mut Client, vault: &str, title: &str) -> String {
    let made = client
        .call(Call::PageCreate { vault: vault.into(), title: title.into(), content: None, path: None, temporary: false })
        .unwrap();
    text(&made, "uuid").to_string()
}

fn read(client: &mut Client, vault: &str, page: &str) -> Value {
    client.call(Call::PageRead { vault: vault.into(), page: page.into() }).unwrap()
}

fn edit(client: &mut Client, vault: &str, page: &str, content: &str) {
    client
        .call(Call::PageEdit { vault: vault.into(), page: page.into(), content: content.into(), base_version: None })
        .unwrap();
}

/// The first event matching `want`, within a few seconds.
fn wait_event(client: &mut Client, want: impl Fn(&Event) -> bool) -> Event {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Some(event) = client.next_event(Duration::from_millis(200)).unwrap()
            && want(&event)
        {
            return event;
        }
    }
    panic!("no matching event arrived");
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

// ── Handshake and version ────────────────────────────────────────────────────

#[test]
fn connect_handshake_and_status() {
    let env = env();
    let (id, _) = env.add_vault("main");
    let _daemon = env.start();

    let mut client = env.connect(ClientKind::Cli);
    assert_eq!(client.welcome().protocol, PROTOCOL_VERSION);
    assert_eq!(client.welcome().pid, std::process::id());
    assert_eq!(client.call(Call::Ping).unwrap(), json!("pong"));

    let status: StatusInfo = serde_json::from_value(client.call(Call::Status).unwrap()).unwrap();
    assert_eq!(status.protocol, PROTOCOL_VERSION);
    assert_eq!(status.vaults.len(), 1);
    assert_eq!(status.vaults[0].id, id);
    assert_eq!(status.vaults[0].name, "main");
}

#[test]
fn a_protocol_mismatch_is_refused_and_nothing_else_is_served() {
    let env = env();
    let _daemon = env.start();

    let err = Client::connect_with_protocol(&env.paths.socket, ClientKind::App, None, PROTOCOL_VERSION + 1)
        .err()
        .expect("a newer client must be refused");
    match err {
        ConnectError::VersionMismatch(e) => {
            assert_eq!(e.code, CODE_PROTOCOL_MISMATCH);
            assert!(e.message.contains("restart the daemon"), "{}", e.message);
        }
        other => panic!("expected a version mismatch, got {other:?}"),
    }

    // Even a client that ignores the refusal gets no answers: the daemon
    // closed the connection after the error line.
    let mut raw = UnixStream::connect(&env.paths.socket).unwrap();
    raw.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    writeln!(raw, r#"{{"hello":{{"protocol":{},"client":"app"}}}}"#, PROTOCOL_VERSION + 1).unwrap();
    let mut lines = BufReader::new(raw.try_clone().unwrap());
    let mut first = String::new();
    lines.read_line(&mut first).unwrap();
    assert!(first.contains(CODE_PROTOCOL_MISMATCH), "{first}");
    let _ = writeln!(raw, r#"{{"id":1,"method":"ping"}}"#);
    let mut second = String::new();
    assert_eq!(lines.read_line(&mut second).unwrap_or(0), 0, "no answer after a refused hello: {second}");

    // The daemon is fine afterwards.
    assert_eq!(env.connect(ClientKind::Cli).call(Call::Ping).unwrap(), json!("pong"));
}

#[test]
fn an_admin_line_is_answered_without_a_handshake_and_stop_stops() {
    let env = env();
    let daemon = env.start();
    assert_eq!(env.paths.lock_pid(), Some(std::process::id()), "the daemon writes its pid into its lock file");

    // No hello, no protocol version: what a client of another version sends.
    let info = cerbo_core::rpc::client::admin(&env.paths.socket, cerbo_core::rpc::AdminAction::Status).unwrap();
    assert_eq!(info.protocol, PROTOCOL_VERSION);
    assert_eq!(info.pid, std::process::id());
    assert!(env.paths.daemon_alive(), "a status line does not stop it");
    env.connect(ClientKind::Cli).call(Call::Ping).unwrap();

    cerbo_core::rpc::client::admin(&env.paths.socket, cerbo_core::rpc::AdminAction::Stop).unwrap();
    daemon.join().unwrap();
    assert!(!env.paths.daemon_alive());
}

#[test]
fn a_connection_without_a_hello_is_closed() {
    let env = env();
    let _daemon = env.start();

    let mut raw = UnixStream::connect(&env.paths.socket).unwrap();
    raw.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    writeln!(raw, r#"{{"id":1,"method":"ping"}}"#).unwrap();
    let mut lines = BufReader::new(raw);
    let mut first = String::new();
    lines.read_line(&mut first).unwrap();
    assert!(first.contains("bad_request"), "{first}");
    let mut second = String::new();
    assert_eq!(lines.read_line(&mut second).unwrap_or(0), 0);
}

#[test]
fn a_bad_request_is_answered_and_the_connection_stays_usable() {
    let env = env();
    let _daemon = env.start();

    let mut raw = UnixStream::connect(&env.paths.socket).unwrap();
    raw.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut lines = BufReader::new(raw.try_clone().unwrap());
    let mut line = String::new();
    writeln!(raw, r#"{{"hello":{{"protocol":{PROTOCOL_VERSION},"client":"cli"}}}}"#).unwrap();
    lines.read_line(&mut line).unwrap();
    assert!(line.contains("welcome"), "{line}");

    writeln!(raw, r#"{{"id":7,"method":"no_such_method"}}"#).unwrap();
    line.clear();
    lines.read_line(&mut line).unwrap();
    let answer: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(answer["id"], 7);
    assert_eq!(answer["error"]["code"], "bad_request");

    writeln!(raw, "this is not json").unwrap();
    line.clear();
    lines.read_line(&mut line).unwrap();
    assert!(line.contains("bad_request"), "{line}");

    writeln!(raw, r#"{{"id":8,"method":"ping"}}"#).unwrap();
    line.clear();
    lines.read_line(&mut line).unwrap();
    let answer: Value = serde_json::from_str(&line).unwrap();
    assert_eq!((answer["id"].clone(), answer["result"].clone()), (json!(8), json!("pong")));
}

// ── Single instance and socket ───────────────────────────────────────────────

#[test]
fn a_second_daemon_exits_and_leaves_the_first_untouched() {
    let env = env();
    let first = env.start();

    let second = cerboid::spawn(env.config()).unwrap();
    assert!(second.is_none(), "a second daemon must not start");

    let mut client = env.connect(ClientKind::Cli);
    assert_eq!(client.call(Call::Ping).unwrap(), json!("pong"));
    first.stop().unwrap();
}

#[test]
fn a_stale_socket_after_a_crash_is_replaced() {
    let env = env();
    env.paths.prepare_dir().unwrap();
    // What a killed daemon leaves behind: a socket file nobody listens on.
    drop(std::os::unix::net::UnixListener::bind(&env.paths.socket).unwrap());
    assert!(env.paths.socket.exists());
    assert!(UnixStream::connect(&env.paths.socket).is_err());

    let _daemon = env.start();
    assert_eq!(env.connect(ClientKind::Cli).call(Call::Ping).unwrap(), json!("pong"));
}

#[test]
fn the_socket_is_reachable_by_its_owner_only() {
    let env = env();
    let _daemon = env.start();

    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&env.paths.dir), 0o700);
    assert_eq!(mode(&env.paths.socket), 0o600);
}

#[test]
fn the_socket_goes_away_when_the_daemon_stops() {
    let env = env();
    let daemon = env.start();
    assert!(env.paths.socket.exists());
    daemon.stop().unwrap();
    assert!(!env.paths.socket.exists());
    assert!(matches!(
        Client::connect(&env.paths.socket, ClientKind::Cli, None),
        Err(ConnectError::Unavailable(_))
    ));
}

/// The `cerboid` binary end to end: it starts, a second copy exits with
/// status 0 saying so, and SIGTERM stops the first cleanly.
#[test]
fn the_binary_runs_once_and_stops_on_sigterm() {
    let env = env();
    let run_base = env._tmp.path().join("run");
    let command = || {
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_cerboid"));
        c.env("XDG_RUNTIME_DIR", &run_base)
            .env("XDG_CONFIG_HOME", env._tmp.path().join("xdg-config"))
            .env("XDG_CACHE_HOME", env._tmp.path().join("xdg-cache"));
        c
    };

    let mut first = command().stderr(std::process::Stdio::piped()).spawn().unwrap();
    wait_until("the daemon's socket", || env.paths.socket.exists());
    assert_eq!(env.connect(ClientKind::Cli).call(Call::Ping).unwrap(), json!("pong"));

    let second = command().output().unwrap();
    assert!(second.status.success(), "a second instance must exit with status 0");
    assert!(
        String::from_utf8_lossy(&second.stderr).contains("already running"),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert!(env.connect(ClientKind::Cli).call(Call::Ping).is_ok(), "the first daemon is untouched");

    let killed = std::process::Command::new("kill").arg("-TERM").arg(first.id().to_string()).status().unwrap();
    assert!(killed.success());
    let status = first.wait().unwrap();
    assert!(status.success(), "SIGTERM is a clean stop: {status:?}");
    assert!(!env.paths.socket.exists());
}

// ── Vault registry ───────────────────────────────────────────────────────────

#[test]
fn a_vault_added_or_removed_while_running_is_picked_up() {
    let env = env();
    let daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    client.call(Call::Subscribe { vault: None, remote_changes: false }).unwrap();

    let none = client.call(Call::Vaults).unwrap();
    assert_eq!(none, json!([]));
    let err = client.call(Call::PageList { vault: "late".into() }).unwrap_err();
    assert_eq!(err.code, CODE_UNKNOWN_VAULT);

    let (id, _) = env.add_vault("late");
    // No restart: the new vault is served, by name and by id.
    assert_eq!(client.call(Call::PageList { vault: "late".into() }).unwrap(), json!([]));
    assert_eq!(client.call(Call::PageList { vault: id.clone() }).unwrap(), json!([]));
    wait_event(&mut client, |e| *e == Event::VaultsChanged);

    cerbo_core::vault::vault_remove(&env.ctx, id).unwrap();
    wait_until("the removed vault to go", || {
        client.call(Call::Vaults).unwrap() == json!([])
    });
    let err = client.call(Call::PageList { vault: "late".into() }).unwrap_err();
    assert_eq!(err.code, CODE_UNKNOWN_VAULT);
    daemon.stop().unwrap();
}

/// Spec `vault-folder-name`: a registered vault whose folder does not end in
/// `.cerbo` is not served; once its folder has the suffix (and the registry
/// points there) it is.
#[test]
#[allow(clippy::disallowed_methods)] // the fixture rewrites the registry directly
fn a_vault_folder_without_the_cerbo_suffix_is_not_served() {
    let env = env();
    let (served_id, _) = env.add_vault("served");
    let (id, root) = env.add_vault("plain");
    let bare = root.with_file_name("plain");
    std::fs::rename(&root, &bare).unwrap();
    let registry = env.ctx.config_dir.join("vaults.toml");
    let text = std::fs::read_to_string(&registry).unwrap();
    let root_text = root.display().to_string();
    let bare_text = bare.display().to_string();
    assert!(text.contains(&root_text), "{text}");
    std::fs::write(&registry, text.replace(&root_text, &bare_text)).unwrap();

    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    assert_eq!(client.call(Call::PageList { vault: served_id }).unwrap(), json!([]));
    let err = client.call(Call::PageList { vault: id.clone() }).unwrap_err();
    assert_eq!(err.code, CODE_UNKNOWN_VAULT, "{}", err.message);

    // Renamed to `<slug>.cerbo`: served at the next registry check.
    std::fs::rename(&bare, &root).unwrap();
    std::fs::write(&registry, text).unwrap();
    wait_until("the renamed vault to be served", || client.call(Call::PageList { vault: id.clone() }).is_ok());
}

/// Spec `vault-tree-view`, "No tree.toml": a flat vault from an earlier
/// build keeps its sidebar layout in `<root>/tree.toml`; serving it moves the
/// file into the default view object.
#[test]
#[allow(clippy::disallowed_methods)] // the fixture writes the old file directly
fn serving_a_vault_moves_a_leftover_tree_toml() {
    let env = env();
    let (id, root) = env.add_vault("old-build");
    let file = root.join("tree.toml");
    std::fs::write(&file, "pinned = [\"inbox\"]\n").unwrap();
    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    client.call(Call::PageList { vault: id }).unwrap();
    wait_until("the leftover tree.toml to move", || !file.exists());
    let layout = cerbo_core::tree::tree_layout(&env.page_ctx(&root)).unwrap();
    assert_eq!(layout.pinned, vec!["inbox".to_string()]);
}

#[test]
fn every_vault_in_the_list_is_served() {
    let env = env();
    let (a, _) = env.add_vault("a");
    let (b, _) = env.add_vault("b");
    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);

    let page_a = create(&mut client, &a, "In A");
    let page_b = create(&mut client, &b, "In B");
    assert_eq!(text(&read(&mut client, &a, &page_a), "title"), "In A");
    assert_eq!(text(&read(&mut client, &b, &page_b), "title"), "In B");
    // A page lives in its own vault only.
    assert!(client.call(Call::PageRead { vault: a.clone(), page: page_b }).is_err());
}

// ── Read endpoints ───────────────────────────────────────────────────────────

#[test]
fn read_endpoints_answer_from_the_vault() {
    let env = env();
    let (id, root) = env.add_vault("reads");
    let ctx = env.page_ctx(&root);
    let berlin = cerbo_core::page::page_create(&ctx, "Berlin".into()).unwrap();
    let germany = cerbo_core::page::page_create(&ctx, "Germany".into()).unwrap();
    cerbo_core::page::page_write(
        &ctx,
        berlin.clone(),
        format!("# Berlin\n\nThe capital of [Germany](cerbo:///{germany}), famous for bears.\n"),
    )
    .unwrap();
    let attachment_src = env._tmp.path().join("note.txt");
    std::fs::write(&attachment_src, "attached").unwrap();
    let attachment = cerbo_core::object::attachment_add(&ctx, &berlin, &attachment_src).unwrap();
    cerbo_core::page::page_write(
        &ctx,
        berlin.clone(),
        format!("# Berlin\n\n[Germany](cerbo:///{germany}) [file](cerbo:///{attachment})\n bears\n"),
    )
    .unwrap();

    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);

    let pages = client.call(Call::PageList { vault: id.clone() }).unwrap();
    let titles: Vec<&str> = pages.as_array().unwrap().iter().map(|p| text(p, "title")).collect();
    assert!(titles.contains(&"Berlin") && titles.contains(&"Germany"), "{titles:?}");

    let page = read(&mut client, &id, &berlin);
    assert_eq!(text(&page, "title"), "Berlin");
    assert!(text(&page, "content").contains(&format!("cerbo:///{germany}")));

    let err = client.call(Call::PageRead { vault: id.clone(), page: "../../etc/passwd".into() }).unwrap_err();
    assert!(err.message.contains("not a page id"), "{}", err.message);
    let err = client.call(Call::PageRead { vault: id.clone(), page: uuid_not_in_vault() }).unwrap_err();
    assert!(err.message.contains("not found"), "{}", err.message);

    // Attachments: of the page and of the vault.
    let of_page = client.call(Call::AttachmentList { vault: id.clone(), page: Some(berlin.clone()) }).unwrap();
    assert_eq!(of_page[0]["uuid"], json!(attachment));
    let of_vault = client.call(Call::AttachmentList { vault: id.clone(), page: None }).unwrap();
    assert_eq!(of_vault.as_array().unwrap().len(), 1);
    let info = client.call(Call::AttachmentInfo { vault: id.clone(), attachment: attachment.clone() }).unwrap();
    assert_eq!(std::fs::read_to_string(text(&info, "path")).unwrap(), "attached");
    assert!(client.call(Call::AttachmentInfo { vault: id.clone(), attachment: berlin.clone() }).is_err());

    // Links, outgoing links and backlinks.
    let links = client.call(Call::Links { vault: id.clone() }).unwrap();
    assert!(links.as_array().unwrap().contains(&json!({"from": berlin, "to": germany})));
    let outgoing = client.call(Call::OutgoingLinks { vault: id.clone(), page: berlin.clone() }).unwrap();
    assert_eq!(outgoing.as_array().unwrap().len(), 2);
    assert!(outgoing.as_array().unwrap().iter().any(|l| l["uuid"] == json!(germany) && l["title"] == "Germany"));
    let backlinks = client.call(Call::Backlinks { vault: id.clone(), page: germany.clone() }).unwrap();
    assert_eq!(backlinks, json!([{"uuid": berlin, "title": "Berlin", "objectType": "Note"}]));

    // Text search: title matches first, with a snippet from the body.
    let hits = client.call(Call::SearchText { vault: id.clone(), query: "BEARS".into(), limit: 10, types: vec![], annotated: vec![] }).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 1);
    assert_eq!(hits[0]["uuid"], json!(berlin));
    assert!(text(&hits[0], "snippet").contains("bears"));
    assert!(client.call(Call::SearchText { vault: id.clone(), query: "  ".into(), limit: 10, types: vec![], annotated: vec![] }).is_err());

    // SPARQL over the index the daemon builds on demand.
    let result = client
        .call(Call::Sparql { vault: id.clone(), query: "SELECT ?s WHERE { ?s ?p ?o } LIMIT 3".into() })
        .unwrap();
    assert!(result["results"]["bindings"].is_array(), "{result}");
    let ask = client.call(Call::Sparql { vault: id.clone(), query: "ASK { ?s ?p ?o }".into() }).unwrap();
    assert_eq!(ask["boolean"], json!(true));
    let err = client.call(Call::Sparql { vault: id.clone(), query: "DELETE WHERE { ?s ?p ?o }".into() }).unwrap_err();
    assert!(err.message.to_lowercase().contains("sparql"), "{}", err.message);
}

fn uuid_not_in_vault() -> String {
    "1e5d7dc7-a34c-4a2a-aa49-8bfe2b9805b6".to_string()
}

#[test]
fn semantic_search_and_similar_use_the_embeddings_of_the_vault() {
    let env = env();
    let (id, root) = env.add_vault("semantic");
    let ctx = env.page_ctx(&root);
    let a = cerbo_core::page::page_create(&ctx, "Cats".into()).unwrap();
    let b = cerbo_core::page::page_create(&ctx, "Dogs".into()).unwrap();
    cerbo_core::page::page_write(&ctx, a.clone(), "# Cats\n\nCats purr.\n".into()).unwrap();
    cerbo_core::page::page_write(&ctx, b.clone(), "# Dogs\n\nDogs bark.\n".into()).unwrap();
    let vault_ctx = cerbo_core::VaultContext { vault_path: root.clone(), global: env.ctx.clone() };
    let mut mock = MockEmbedder::default();
    cerbo_core::semantic::refresh_embeddings(&vault_ctx, &mut mock, Default::default()).unwrap();

    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);

    let hits = client
        .call(Call::SearchSemantic {
            vault: id.clone(),
            query: "Cats purr".into(),
            limit: 5,
            types: vec![],
            annotated: vec![],
        })
        .unwrap();
    assert_eq!(hits[0]["uuid"], json!(a), "{hits}");
    let similar = client
        .call(Call::Similar { vault: id.clone(), page: a.clone(), limit: 5, types: vec![], annotated: vec![] })
        .unwrap();
    assert!(similar.as_array().unwrap().iter().all(|h| h["uuid"] != json!(a)), "the page itself is left out");
}

/// Change `improve-search`, task 4.1: a memory that matches best never takes
/// one of the result slots, in search or in similar.
#[test]
fn a_matching_memory_never_takes_a_result_slot() {
    let env = env();
    let (id, root) = env.add_vault("memories");
    let ctx = env.page_ctx(&root);
    let mut pages = Vec::new();
    for i in 0..6 {
        let page = cerbo_core::page::page_create(&ctx, format!("Bread {i}")).unwrap();
        cerbo_core::page::page_write(&ctx, page.clone(), format!("sourdough loaf number {i} with rye\n")).unwrap();
        pages.push(page);
    }
    let memory = cerbo_core::memory::memory_write(
        &ctx,
        &cerbo_core::memory::MemoryInput {
            title: "Sourdough".into(),
            description: "sourdough".into(),
            kind: "project".into(),
            body: "sourdough sourdough sourdough\n".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let vault_ctx = cerbo_core::VaultContext { vault_path: root.clone(), global: env.ctx.clone() };
    let mut mock = MockEmbedder::default();
    cerbo_core::semantic::refresh_embeddings(&vault_ctx, &mut mock, Default::default()).unwrap();
    // The memory is embedded and would come first without the filter.
    let all = cerbo_core::semantic::SearchOptions { limit: 5, exclude_memories: false, ..Default::default() };
    let unfiltered = cerbo_core::semantic::search(&vault_ctx, "sourdough", &all, &mut mock, Default::default()).unwrap();
    assert_eq!(unfiltered[0].uuid, memory, "{unfiltered:?}");

    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    let hits = client
        .call(Call::SearchSemantic { vault: id.clone(), query: "sourdough".into(), limit: 5, types: vec![], annotated: vec![] })
        .unwrap();
    let hits = hits.as_array().unwrap();
    assert_eq!(hits.len(), 5, "{hits:?}");
    assert!(hits.iter().all(|h| h["uuid"] != json!(memory) && pages.contains(&text(h, "uuid").to_string())), "{hits:?}");

    let similar = client
        .call(Call::Similar { vault: id.clone(), page: pages[0].clone(), limit: 5, types: vec![], annotated: vec![] })
        .unwrap();
    let similar = similar.as_array().unwrap();
    assert_eq!(similar.len(), 5, "{similar:?}");
    assert!(similar.iter().all(|h| h["uuid"] != json!(memory)), "{similar:?}");
}

/// Change `improve-search`, task 4.2: `index_status` counts pages and
/// memories apart, and a page saved after the last embedding makes it stale.
#[test]
fn index_status_counts_pages_and_memories_apart() {
    let env = env();
    let (id, root) = env.add_vault("status");
    let ctx = env.page_ctx(&root);
    for title in ["Cats", "Dogs", "Birds"] {
        let page = cerbo_core::page::page_create(&ctx, title.into()).unwrap();
        cerbo_core::page::page_write(&ctx, page, format!("# {title}\n\nabout {title}\n")).unwrap();
    }
    for title in ["Rule one", "Rule two"] {
        let input = cerbo_core::memory::MemoryInput {
            title: title.into(),
            description: title.into(),
            kind: "feedback".into(),
            body: format!("{title} body\n"),
            ..Default::default()
        };
        cerbo_core::memory::memory_write(&ctx, &input).unwrap();
    }

    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    let status = client.call(Call::IndexStatus { vault: id.clone() }).unwrap();
    assert_eq!(status["pages"], json!(3), "{status}");

    let vault_ctx = cerbo_core::VaultContext { vault_path: root.clone(), global: env.ctx.clone() };
    cerbo_core::semantic::refresh_embeddings(&vault_ctx, &mut MockEmbedder::default(), Default::default()).unwrap();
    let status = client.call(Call::IndexStatus { vault: id.clone() }).unwrap();
    assert_eq!(status["built"], json!(true), "{status}");
    assert_eq!(status["usable"], json!(true), "{status}");
    assert_eq!(status["pages"], json!(3), "{status}");
    assert_eq!(status["embeddedPages"], json!(3), "{status}");
    assert_eq!(status["embeddedMemories"], json!(2), "{status}");
    assert_eq!(status["stalePages"], json!(0), "{status}");
    assert_eq!(status["stale"], json!(false), "{status}");
    assert_eq!(status["graphStale"], json!(false), "{status}");

    let fresh = client
        .call(Call::PageCreate { vault: id.clone(), title: "Fish".into(), content: Some("# Fish\n\nswim\n".into()), path: None, temporary: false })
        .unwrap();
    assert!(fresh["uuid"].is_string(), "{fresh}");
    let status = client.call(Call::IndexStatus { vault: id.clone() }).unwrap();
    assert_eq!(status["pages"], json!(4), "{status}");
    assert_eq!(status["embeddedPages"], json!(3), "{status}");
    assert_eq!(status["stalePages"], json!(1), "{status}");
    assert_eq!(status["stale"], json!(true), "{status}");
    assert_eq!(status["graphStale"], json!(false), "{status}");
    assert_eq!(status["wordIndex"], json!("current"), "{status}");
}

/// Change `improve-search`, task 6.3 (spec `full-text-search`): `search_text`
/// ranks by the word index, with `score` and `snippet`, title above text, and
/// a quoted query matching literal text only.
#[test]
fn search_text_ranks_pages_by_their_words() {
    let env = env();
    let (id, root) = env.add_vault("words");
    let ctx = env.page_ctx(&root);
    let page = |title: &str, body: &str| {
        let uuid = cerbo_core::page::page_create(&ctx, title.into()).unwrap();
        cerbo_core::page::page_write(&ctx, uuid.clone(), format!("# {title}\n\n{body}\n")).unwrap();
        uuid
    };
    let sourdough = page("Sourdough", "Flour, water and time.");
    let weekend = page("Weekend", "Baked rye bread and fed the sourdough.");
    let bench = page("Bench", "An analyzer for logic signals sits here.");
    let shopping = page("Shopping", "A new logic board.");
    let links = page("Links", &format!("See [the bench](cerbo:///{bench}) today."));
    let diary = page("Дневник", "Купил логического анализатора.");

    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    let search = |client: &mut Client, query: &str| {
        client.call(Call::SearchText { vault: id.clone(), query: query.into(), limit: 10, types: vec![], annotated: vec![] }).unwrap()
    };
    let uuids = |hits: &Value| -> Vec<String> {
        hits.as_array().unwrap().iter().map(|h| text(h, "uuid").to_string()).collect()
    };

    // Title beats text; every hit has a score and a snippet.
    let hits = search(&mut client, "sourdough");
    assert_eq!(uuids(&hits), [sourdough.clone(), weekend.clone()], "{hits}");
    assert!(hits[0]["score"].as_f64().unwrap() > hits[1]["score"].as_f64().unwrap(), "{hits}");
    assert!(text(&hits[1], "snippet").contains("fed the sourdough"), "{hits}");

    // Words in any order, any word matching; more words rank higher.
    let hits = search(&mut client, "logic analyzer");
    assert_eq!(uuids(&hits), [bench.clone(), shopping.clone()], "{hits}");
    let scores: Vec<f64> = hits.as_array().unwrap().iter().map(|h| h["score"].as_f64().unwrap()).collect();
    assert!(scores.windows(2).all(|w| w[0] >= w[1]), "{hits}");

    // Russian word forms.
    assert_eq!(uuids(&search(&mut client, "логический анализатор")), std::slice::from_ref(&diary));

    // A quoted literal: only the page holding it, a link target included.
    let hits = search(&mut client, &format!("\"cerbo:///{}\"", &bench[..8]));
    assert_eq!(uuids(&hits), std::slice::from_ref(&links), "{hits}");
    assert!(text(&hits[0], "snippet").contains(&format!("cerbo:///{bench}")), "{hits}");
    assert!(client.call(Call::SearchText { vault: id.clone(), query: "\"\"".into(), limit: 10, types: vec![], annotated: vec![] }).is_err());

    // A page created a moment ago is found.
    let fresh = client
        .call(Call::PageCreate { vault: id.clone(), title: "Oscilloscope".into(), content: Some("# Oscilloscope\n\nprobes\n".into()), path: None, temporary: false })
        .unwrap();
    assert_eq!(uuids(&search(&mut client, "oscilloscope probe")), [text(&fresh, "uuid").to_string()]);
}

#[test]
fn semantic_search_without_embeddings_says_so() {
    let env = env();
    let (id, _) = env.add_vault("plain");
    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    let err = client
        .call(Call::SearchSemantic { vault: id, query: "x".into(), limit: 5, types: vec![], annotated: vec![] })
        .unwrap_err();
    assert!(err.message.contains("embeddings"), "{}", err.message);
}

/// Change `improve-search`, task 7.2: hybrid search fuses both rankings, and
/// every search call applies `types`, `annotated` and the memory filter
/// before the limit.
#[test]
fn search_hybrid_fuses_both_rankings_and_filters_before_the_limit() {
    let env = env();
    let (id, root) = env.add_vault("hybrid");
    let ctx = env.page_ctx(&root);
    let page = |title: &str, body: &str| {
        let uuid = cerbo_core::page::page_create(&ctx, title.into()).unwrap();
        cerbo_core::page::page_write(&ctx, uuid.clone(), format!("{body}\n")).unwrap();
        uuid
    };
    let widget = page("Widget 137", "A small blue part.");
    for i in 0..12 {
        page(&format!("City {i}"), "city city city");
    }
    let places: Vec<String> = (0..3)
        .map(|i| page(&format!("Town {i}"), "A [city]{schema:Place} far away, named once among many other words."))
        .collect();
    cerbo_core::memory::memory_write(
        &ctx,
        &cerbo_core::memory::MemoryInput {
            title: "City".into(),
            description: "city".into(),
            kind: "project".into(),
            body: "[city]{schema:Place} city city city\n".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let vault_ctx = cerbo_core::VaultContext { vault_path: root.clone(), global: env.ctx.clone() };
    cerbo_core::semantic::refresh_embeddings(&vault_ctx, &mut MockEmbedder::default(), Default::default()).unwrap();

    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    let hybrid = |client: &mut Client, query: &str, limit: usize, annotated: &[&str]| {
        client
            .call(Call::SearchHybrid {
                vault: id.clone(),
                query: query.into(),
                limit,
                types: vec![],
                annotated: annotated.iter().map(|a| a.to_string()).collect(),
            })
            .unwrap()
    };

    // An exact name comes first, found by both rankings, with every field.
    let results = hybrid(&mut client, "Widget 137", 5, &[]);
    assert!(results.get("note").is_none(), "{results}");
    let first = &results["hits"][0];
    assert_eq!(first["uuid"], json!(widget), "{results}");
    assert_eq!(first["title"], json!("Widget 137"));
    assert_eq!(first["matched"], json!(["words", "meaning"]), "{results}");
    assert!((0.0..=1.0).contains(&first["score"].as_f64().unwrap()), "{results}");

    // Filters before the limit: the place pages rank below every city page,
    // and the matching memory is left out.
    let results = hybrid(&mut client, "city", 2, &["schema:Place"]);
    let hits = results["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 2, "{results}");
    assert!(hits.iter().all(|h| places.contains(&text(h, "uuid").to_string())), "{results}");

    let words = client
        .call(Call::SearchText {
            vault: id.clone(),
            query: "city".into(),
            limit: 2,
            types: vec![],
            annotated: vec!["schema:Place".into()],
        })
        .unwrap();
    let words = words.as_array().unwrap();
    assert_eq!(words.len(), 2, "{words:?}");
    assert!(words.iter().all(|h| places.contains(&text(h, "uuid").to_string())), "{words:?}");

    let meaning = client
        .call(Call::SearchSemantic {
            vault: id.clone(),
            query: "city".into(),
            limit: 2,
            types: vec![],
            annotated: vec!["schema:Place".into()],
        })
        .unwrap();
    let meaning = meaning.as_array().unwrap();
    assert_eq!(meaning.len(), 2, "{meaning:?}");
    assert!(meaning.iter().all(|h| places.contains(&text(h, "uuid").to_string())), "{meaning:?}");

    // A type filter: no page is a Person.
    let none = client
        .call(Call::SearchHybrid {
            vault: id.clone(),
            query: "city".into(),
            limit: 5,
            types: vec!["schema:Person".into()],
            annotated: vec![],
        })
        .unwrap();
    assert_eq!(none["hits"], json!([]), "{none}");

    assert!(client
        .call(Call::SearchHybrid { vault: id.clone(), query: " ".into(), limit: 5, types: vec![], annotated: vec![] })
        .is_err());
}

/// Spec `hybrid-search`, "Vault without embeddings": word hits and a note.
#[test]
fn search_hybrid_without_embeddings_falls_back_to_words() {
    let env = env();
    let (id, root) = env.add_vault("hybrid-plain");
    let ctx = env.page_ctx(&root);
    let bread = cerbo_core::page::page_create(&ctx, "Sourdough".into()).unwrap();
    cerbo_core::page::page_write(&ctx, bread.clone(), "Bread from flour and water.\n".into()).unwrap();

    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    let results = client
        .call(Call::SearchHybrid { vault: id, query: "bread".into(), limit: 5, types: vec![], annotated: vec![] })
        .unwrap();
    assert_eq!(results["hits"].as_array().unwrap().len(), 1, "{results}");
    assert_eq!(results["hits"][0]["uuid"], json!(bread));
    assert_eq!(results["hits"][0]["matched"], json!(["words"]));
    assert!(text(&results, "note").contains("cerbo index --embeddings"), "{results}");
}

// ── Write endpoints ──────────────────────────────────────────────────────────

#[test]
fn write_endpoints_change_the_vault() {
    let env = env();
    let (id, root) = env.add_vault("writes");
    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);

    // Create, with content and a folder.
    let made = client
        .call(Call::PageCreate {
            vault: id.clone(),
            title: "Plan".into(),
            content: Some("# Plan\n\nstep one\n".into()),
            path: Some("work/plans".into()),
            temporary: false,
        })
        .unwrap();
    let plan = text(&made, "uuid").to_string();
    let page = read(&mut client, &id, &plan);
    assert_eq!(text(&page, "content"), "# Plan\n\nstep one\n");
    assert_eq!(page["virtualPath"], json!("work/plans"));
    assert!(cerbo_core::layout::objects_dir(&root).join(&plan).join("page.md").is_file());

    // Edit.
    edit(&mut client, &id, &plan, "# Plan\n\nstep two\n");
    assert_eq!(text(&read(&mut client, &id, &plan), "content"), "# Plan\n\nstep two\n");

    // Rename: title in the metadata and in the first heading.
    client.call(Call::PageRename { vault: id.clone(), page: plan.clone(), title: "Roadmap".into() }).unwrap();
    let page = read(&mut client, &id, &plan);
    assert_eq!(text(&page, "title"), "Roadmap");
    assert!(text(&page, "content").starts_with("# Roadmap"), "{}", text(&page, "content"));

    // Move, and back to the root.
    client
        .call(Call::PageMove { vault: id.clone(), page: plan.clone(), path: Some("archive".into()) })
        .unwrap();
    assert_eq!(read(&mut client, &id, &plan)["virtualPath"], json!("archive"));
    client.call(Call::PageMove { vault: id.clone(), page: plan.clone(), path: None }).unwrap();
    assert_eq!(read(&mut client, &id, &plan)["virtualPath"], Value::Null);
    let err = client
        .call(Call::PageMove { vault: id.clone(), page: plan.clone(), path: Some("../escape".into()) })
        .unwrap_err();
    assert!(err.message.contains("invalid"), "{}", err.message);

    // Link: appended once, and not again.
    let other = create(&mut client, &id, "Other");
    let added = client.call(Call::LinkAdd { vault: id.clone(), from: plan.clone(), to: other.clone() }).unwrap();
    assert_eq!(added["added"], json!(true));
    assert!(text(&read(&mut client, &id, &plan), "content").contains(&format!("(cerbo:///{other})")));
    let again = client.call(Call::LinkAdd { vault: id.clone(), from: plan.clone(), to: other.clone() }).unwrap();
    assert_eq!(again["added"], json!(false));
    let backlinks = client.call(Call::Backlinks { vault: id.clone(), page: other.clone() }).unwrap();
    assert_eq!(backlinks[0]["uuid"], json!(plan));

    // Trash: the page leaves the list but stays in the vault trash.
    client.call(Call::PageTrash { vault: id.clone(), page: other.clone() }).unwrap();
    assert!(client.call(Call::PageRead { vault: id.clone(), page: other.clone() }).is_err());
    assert!(!cerbo_core::layout::objects_dir(&root).join(&other).exists());
    let trashed: Vec<_> = std::fs::read_dir(cerbo_core::layout::trash_dir(&root)).unwrap().collect();
    assert_eq!(trashed.len(), 1);

    // Refusals.
    assert!(client
        .call(Call::PageCreate { vault: id.clone(), title: "  ".into(), content: None, path: None, temporary: false })
        .is_err());
    assert!(client
        .call(Call::PageEdit { vault: id.clone(), page: other, content: "x".into(), base_version: None })
        .is_err());
}

#[test]
fn two_writers_at_once_lose_nothing() {
    let env = env();
    let (id, _) = env.add_vault("race");
    // The agent writer must be allowed to write.
    cerbo_core::agent::set_permission(&env.ctx, &id, cerbo_core::agent::AgentPermission::Auto).unwrap();
    let daemon = env.start();

    const EACH: usize = 20;
    let writers: Vec<_> = ["app", "agent"]
        .into_iter()
        .map(|who| {
            let paths = env.paths.clone();
            let id = id.clone();
            let kind = if who == "app" { ClientKind::App } else { ClientKind::Agent };
            std::thread::spawn(move || {
                let mut client = Client::connect_bound(&paths.socket, kind, Some(who), &id).unwrap();
                let mut made = Vec::new();
                for n in 0..EACH {
                    let page = create(&mut client, &id, &format!("{who} {n}"));
                    edit(&mut client, &id, &page, &format!("# {who} {n}\n\nbody of {who} {n}\n"));
                    made.push((page, format!("# {who} {n}\n\nbody of {who} {n}\n")));
                }
                made
            })
        })
        .collect();
    let made: Vec<(String, String)> = writers.into_iter().flat_map(|w| w.join().unwrap()).collect();

    let mut client = env.connect(ClientKind::Cli);
    let pages = client.call(Call::PageList { vault: id.clone() }).unwrap();
    assert_eq!(pages.as_array().unwrap().len(), 2 * EACH);
    for (page, content) in made {
        assert_eq!(text(&read(&mut client, &id, &page), "content"), content);
    }
    daemon.stop().unwrap();
}

#[test]
fn pipelined_writes_on_one_page_apply_in_the_order_sent() {
    let env = env();
    let (id, _) = env.add_vault("order");
    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    let page = create(&mut client, &id, "Counter");

    let ids: Vec<u64> = (0..40)
        .map(|n| {
            client
                .send(Call::PageEdit { vault: id.clone(), page: page.clone(), content: format!("# Counter\n\n{n}\n"), base_version: None })
                .unwrap()
        })
        .collect();
    for request in ids {
        client.wait(request).unwrap();
    }
    assert_eq!(text(&read(&mut client, &id, &page), "content"), "# Counter\n\n39\n");
}

// ── App lock ─────────────────────────────────────────────────────────────────

#[test]
fn a_running_daemon_keeps_automatic_rewrites_out() {
    let env = env();
    let daemon = env.start();

    // The lock a bulk vault rewrite needs is taken: it skips.
    assert!(AppLock::try_exclusive(&env.ctx.cache_dir).unwrap().is_none());

    daemon.stop().unwrap();
    assert!(AppLock::try_exclusive(&env.ctx.cache_dir).unwrap().is_some(), "released when the daemon exits");
}

// ── Events ───────────────────────────────────────────────────────────────────

#[test]
fn a_client_write_reaches_subscribers_with_its_origin() {
    let env = env();
    let (id, _) = env.add_vault("events");
    cerbo_core::agent::set_permission(&env.ctx, &id, cerbo_core::agent::AgentPermission::Auto).unwrap();
    let _daemon = env.start();
    let mut app = env.connect(ClientKind::App);
    let mut agent = Client::connect_bound(&env.paths.socket, ClientKind::Agent, Some("test"), &id).unwrap();
    let page = create(&mut agent, &id, "Shared");
    app.call(Call::Subscribe { vault: Some(id.clone()), remote_changes: false }).unwrap();

    edit(&mut agent, &id, &page, "# Shared\n\nedited by an agent\n");
    let event = wait_event(&mut app, |e| matches!(e, Event::PageChanged { page: p, .. } if *p == page));
    assert_eq!(
        event,
        Event::PageChanged { vault: id.clone(), page: page.clone(), change: ChangeKind::Changed, origin: Origin::Agent }
    );

    // Trashing is a removal.
    agent.call(Call::PageTrash { vault: id.clone(), page: page.clone() }).unwrap();
    let event = wait_event(&mut app, |e| matches!(e, Event::PageChanged { change: ChangeKind::Removed, .. }));
    assert!(matches!(event, Event::PageChanged { origin: Origin::Agent, .. }), "{event:?}");
}

#[test]
fn an_edit_outside_the_daemon_is_announced_as_external() {
    let env = env();
    let (id, root) = env.add_vault("outside");
    let ctx = env.page_ctx(&root);
    let page = cerbo_core::page::page_create(&ctx, "Hand edited".into()).unwrap();
    let _daemon = env.start();
    let mut client = env.connect(ClientKind::App);
    client.call(Call::Subscribe { vault: None, remote_changes: false }).unwrap();

    // Another editor saves the page file directly.
    let file = cerbo_core::layout::objects_dir(&root).join(&page).join("page.md");
    cerbo_core::fsio::write_atomic_str(&file, "# Hand edited\n\nchanged in an editor\n").unwrap();

    let event = wait_event(&mut client, |e| matches!(e, Event::PageChanged { page: p, .. } if *p == page));
    assert_eq!(
        event,
        Event::PageChanged { vault: id, page, change: ChangeKind::Changed, origin: Origin::External }
    );
}

#[test]
fn subscribers_only_hear_about_their_vault() {
    let env = env();
    let (a, _) = env.add_vault("a");
    let (b, _) = env.add_vault("b");
    let _daemon = env.start();
    let mut writer = env.connect(ClientKind::Cli);
    let mut listener = env.connect(ClientKind::App);
    listener.call(Call::Subscribe { vault: Some(a.clone()), remote_changes: false }).unwrap();

    let in_b = create(&mut writer, &b, "Elsewhere");
    let in_a = create(&mut writer, &a, "Here");
    let event = wait_event(&mut listener, |e| matches!(e, Event::PageChanged { .. }));
    assert_eq!(event.vault(), Some(a.as_str()), "{event:?}");
    assert!(matches!(&event, Event::PageChanged { page, .. } if *page == in_a));
    assert_ne!(in_a, in_b);
}

// ── Graceful stop ────────────────────────────────────────────────────────────

#[test]
fn stop_finishes_queued_writes_before_the_daemon_exits() {
    let env = env();
    let (id, root) = env.add_vault("stopping");
    let daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    let page = create(&mut client, &id, "Log");

    // Queue many writes without waiting, then ask the daemon to stop.
    let writes: Vec<u64> = (0..60)
        .map(|n| {
            client
                .send(Call::PageEdit { vault: id.clone(), page: page.clone(), content: format!("# Log\n\nentry {n}\n"), base_version: None })
                .unwrap()
        })
        .collect();
    let stop = client.send(Call::Stop).unwrap();

    for request in writes {
        client.wait(request).expect("a write accepted before the stop must finish");
    }
    client.wait(stop).unwrap();
    daemon.join().unwrap();

    let content = std::fs::read_to_string(cerbo_core::layout::objects_dir(&root).join(&page).join("page.md")).unwrap();
    assert_eq!(content, "# Log\n\nentry 59\n");
    assert!(!env.paths.socket.exists());
}

#[test]
fn a_stopping_daemon_takes_no_new_writes() {
    let env = env();
    let (id, _) = env.add_vault("closed");
    let daemon = env.start();
    let mut first = env.connect(ClientKind::Cli);
    let mut second = env.connect(ClientKind::Cli);
    assert_eq!(second.call(Call::Ping).unwrap(), json!("pong"));

    first.call(Call::Stop).unwrap();
    // The stop is under way: a write on another connection is refused or
    // the connection is already gone, but never half applied.
    let result = second.call(Call::PageCreate { vault: id, title: "Late".into(), content: None, path: None, temporary: false });
    if let Err(e) = result {
        let gone = ["closed", "reset", "Broken pipe", "end of file"].iter().any(|m| e.message.contains(m));
        assert!(e.code == "shutting_down" || gone, "{e:?}");
    }
    daemon.join().unwrap();
}

#[test]
fn a_vault_that_was_missing_at_the_start_is_served_once_it_is_back() {
    // An unmounted disk: the vault is registered but its directory is gone
    // while the daemon starts, and returns later without any change to the
    // vault list. The daemon must look again, not skip it for good.
    let env = env();
    // Another vault is served, so "nothing is served yet" cannot hide the bug.
    let (home_id, _) = env.add_vault("home");
    let (id, root) = env.add_vault("usb");
    let away = root.with_file_name("usb-unmounted");
    std::fs::rename(&root, &away).unwrap();
    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);
    let served = client.call(Call::Vaults).unwrap();
    assert_eq!(served.as_array().unwrap().len(), 1);
    assert_eq!(served[0]["id"], home_id.as_str());
    assert_eq!(client.call(Call::PageList { vault: id.clone() }).unwrap_err().code, CODE_UNKNOWN_VAULT);

    std::fs::rename(&away, &root).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let vaults = client.call(Call::Vaults).unwrap();
        if vaults.as_array().unwrap().len() == 2 {
            break;
        }
        assert!(Instant::now() < deadline, "the vault that came back was never served");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(client.call(Call::PageList { vault: id }).is_ok());
}

// ── Agent sessions (contract only) ───────────────────────────────────────────

fn session_calls(vault: &str) -> Vec<Call> {
    use cerbo_core::rpc::AgentKind;
    vec![
        Call::SessionCreate { vault: vault.into(), agent: AgentKind::Claude, resume_from: None, ephemeral: false, text_only: false },
        Call::SessionSend { session: "s".into(), text: "hi".into(), context: vec![], open: None, attachments: Vec::new() },
        Call::SessionCancel { session: "s".into() },
        Call::SessionEnd { session: "s".into() },
        Call::SessionList { vault: None },
        Call::SessionDelete { session: "s".into() },
        Call::SessionEvents { session: "s".into(), after_seq: None, limit: 10 },
    ]
}

#[test]
fn session_calls_work_without_any_agent_installed_and_name_what_is_missing() {
    let env = env();
    let (id, _) = env.add_vault("main");
    // An environment of its own: no agent on the PATH, nothing of the real home.
    let mut config = env.config();
    config.agents.host = cerboid::agents::HostEnv {
        path: Some(env._tmp.path().join("no-bin").into_os_string()),
        home: Some(env._tmp.path().join("home")),
        xdg_data_home: Some(env._tmp.path().join("data")),
        claude_config_dir: None,
        ..Default::default()
    };
    let _daemon = cerboid::spawn(config).unwrap().expect("no other daemon runs");
    let mut app = env.connect(ClientKind::App);

    let list = app.call(Call::AgentList {}).unwrap();
    assert!(list.as_array().unwrap().iter().all(|a| a["available"] == false), "{list}");
    for call in session_calls(&id) {
        if matches!(call, Call::SessionList { .. }) {
            assert_eq!(app.call(call).unwrap(), json!([]));
            continue;
        }
        // Nothing exists to start, send to or end: each says so, none crashes.
        let err = app.call(call.clone()).unwrap_err();
        assert_eq!(err.code, cerbo_core::rpc::CODE_FAILED, "{call:?}");
    }
    assert!(app.call(Call::Ping).is_ok());
}

#[test]
fn an_agent_connection_is_refused_every_session_call() {
    let env = env();
    let (id, _) = env.add_vault("main");
    let _daemon = env.start();
    let mut agent = Client::connect_bound(&env.paths.socket, ClientKind::Agent, Some("opencode"), &id).unwrap();

    let mut calls = session_calls(&id);
    calls.push(Call::AgentList {});
    for call in calls {
        let err = agent.call(call.clone()).unwrap_err();
        assert_eq!(err.code, cerbo_core::rpc::CODE_FORBIDDEN, "{call:?}");
    }
    assert!(agent.call(Call::Ping).is_ok());
}

#[test]
fn a_write_reports_a_guide_file_it_could_not_update() {
    let env = env();
    let (id, root) = env.add_vault("guides");
    let _daemon = env.start();
    let mut client = env.connect(ClientKind::Cli);

    let made = client
        .call(Call::PageCreate { vault: id.clone(), title: "Fine".into(), content: None, path: None, temporary: false })
        .unwrap();
    assert!(made.get("warnings").is_none(), "{made}");

    let broken = "mine\n<!-- cerbo:begin -->\nno end\n";
    std::fs::write(root.join("README.md"), broken).unwrap();
    let made = client
        .call(Call::PageCreate { vault: id.clone(), title: "Shopping".into(), content: None, path: None, temporary: false })
        .unwrap();
    let warnings = made["warnings"].as_array().unwrap_or_else(|| panic!("no warnings in {made}"));
    assert_eq!(warnings.len(), 1, "{made}");
    assert!(warnings[0].as_str().unwrap().contains("README.md"), "{made}");
    assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), broken);
}
