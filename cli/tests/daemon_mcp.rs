//! `cerbo mcp`, `cerbo daemon`, `cerbo vault agent`, `cerbo approvals` and the
//! daemon-first path of the page commands, against a daemon running inside
//! the test process and temporary vaults.
//!
//! The MCP tests drive the server with a scripted client: JSON-RPC lines on
//! the child's stdin and stdout, the way an agent CLI does.

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{Call, ChangeKind, ClientKind, Event, Origin};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::CerboContext;
use cerboid::{Config, Running};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::TempDir;

struct Env {
    xdg: TempDir,
    ctx: CerboContext,
    paths: DaemonPaths,
}

impl Env {
    fn new() -> Self {
        let xdg = TempDir::new().unwrap();
        let ctx = CerboContext {
            config_dir: xdg.path().join("config").join("cerbo"),
            cache_dir: xdg.path().join("cache").join("cerbo"),
        };
        let paths = DaemonPaths::in_dir(xdg.path().join("run").join("cerbo"));
        // The first run writes the default config files.
        let env = Env { xdg, ctx, paths };
        assert!(env.cerbo(&["vault", "list"]).status.success());
        env
    }

    fn cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerbo"));
        cmd.env("XDG_CONFIG_HOME", self.xdg.path().join("config"))
            .env("XDG_CACHE_HOME", self.xdg.path().join("cache"))
            .env("XDG_RUNTIME_DIR", self.xdg.path().join("run"))
            .env(cerbo_core::semantic::MOCK_EMBEDDER_ENV, "1")
            .stdin(Stdio::null());
        cmd
    }

    fn cerbo(&self, args: &[&str]) -> std::process::Output {
        self.cmd().args(args).output().unwrap()
    }

    fn cerbo_ok(&self, args: &[&str]) -> String {
        let out = self.cerbo(args);
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    }

    fn start_daemon(&self) -> Running {
        let mut config = Config::new(self.ctx.clone(), self.paths.clone());
        config.registry_poll = Duration::from_millis(50);
        config.event_quiet = Duration::from_millis(30);
        config.embedder = Arc::new(|_| {
            let dim = cerbo_core::semantic::Embedder::dim(&MockEmbedder::default());
            LazyEmbedder::new(dim, || Ok(Box::new(MockEmbedder::default())))
        });
        // The session store under the temp dir, not the test user's.
        config.agents = cerboid::sessions::Settings {
            host: cerboid::agents::HostEnv {
                path: Some(self.xdg.path().join("bin").into_os_string()),
                home: Some(self.xdg.path().join("home")),
                xdg_data_home: Some(self.xdg.path().join("data")),
                claude_config_dir: None,
                ..Default::default()
            },
            bwrap_env: None,
            cerbo_bin_env: None,
            current_exe: None,
            sockets_dir: self.paths.dir.join("sessions"),
            feed_cap: cerboid::sessions::store::FEED_CAP_BYTES,
            agilo_in_process: false,
        };
        cerboid::spawn(config).unwrap().expect("no other daemon runs")
    }

    fn sessions_store(&self) -> cerboid::sessions::store::Store {
        cerboid::sessions::store::Store::new(self.xdg.path().join("data/cerbo/sessions"))
    }

    fn add_vault(&self, name: &str) -> (String, PathBuf) {
        let path = self.xdg.path().join("vaults").join(cerbo_core::vault_folder::folder_name(name).unwrap());
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, name.to_string(), false).unwrap();
        (vault.id, vault.path)
    }

    fn connect(&self, kind: ClientKind) -> Client {
        Client::connect(&self.paths.socket, kind, Some("test")).unwrap()
    }

    fn mcp(&self, vault: &str, name: Option<&str>) -> Mcp {
        let mut cmd = self.cmd();
        cmd.args(["mcp", "--vault", vault]);
        if let Some(name) = name {
            cmd.args(["--name", name]);
        }
        Mcp::start(cmd)
    }
}

// ── A scripted MCP client ────────────────────────────────────────────────────

struct Mcp {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<Value>,
    next_id: u64,
    /// The server's `instructions` from the `initialize` answer.
    instructions: String,
}

impl Mcp {
    fn start(mut cmd: Command) -> Self {
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(value) = serde_json::from_str::<Value>(&line) {
                    let _ = tx.send(value);
                }
            }
        });
        let mut mcp = Mcp { child, stdin, lines, next_id: 0, instructions: String::new() };
        let init = mcp.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "testagent", "version": "1.0" }
            }),
        );
        let answer = mcp.wait(init);
        assert!(answer["result"]["serverInfo"].is_object(), "initialize failed: {answer}");
        mcp.instructions = answer["result"]["instructions"].as_str().unwrap_or_default().to_string();
        mcp.notify("notifications/initialized");
        mcp
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.stdin, "{message}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn notify(&mut self, method: &str) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method }));
    }

    fn request(&mut self, method: &str, params: Value) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        id
    }

    /// The answer to request `id`; server notifications on the way are skipped.
    fn wait_for(&mut self, id: u64, within: Duration) -> Option<Value> {
        let deadline = Instant::now() + within;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let message = self.lines.recv_timeout(left).ok()?;
            if message["id"] == json!(id) {
                return Some(message);
            }
        }
    }

    fn wait(&mut self, id: u64) -> Value {
        self.wait_for(id, Duration::from_secs(30)).expect("no answer from the MCP server")
    }

    fn tools(&mut self) -> Vec<String> {
        let id = self.request("tools/list", json!({}));
        let answer = self.wait(id);
        let mut names: Vec<String> = answer["result"]["tools"]
            .as_array()
            .unwrap_or_else(|| panic!("no tool list in {answer}"))
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        names.sort();
        names
    }

    /// The input schema of `tool`, from the tool list.
    fn input_schema(&mut self, tool: &str) -> Value {
        let id = self.request("tools/list", json!({}));
        let answer = self.wait(id);
        let tools = answer["result"]["tools"].as_array().unwrap_or_else(|| panic!("no tool list in {answer}"));
        let found = tools.iter().find(|t| t["name"] == tool).unwrap_or_else(|| panic!("no tool {tool}"));
        found["inputSchema"].clone()
    }

    fn start_call(&mut self, tool: &str, arguments: Value) -> u64 {
        self.request("tools/call", json!({ "name": tool, "arguments": arguments }))
    }

    /// A finished tool call: whether it is an error result, and its text.
    fn finish(&mut self, id: u64) -> (bool, String) {
        let answer = self.wait(id);
        let result = &answer["result"];
        assert!(result.is_object(), "protocol error instead of a tool result: {answer}");
        let text = result["content"][0]["text"].as_str().unwrap_or_default().to_string();
        (result["isError"].as_bool().unwrap_or(false), text)
    }

    fn call(&mut self, tool: &str, arguments: Value) -> (bool, String) {
        let id = self.start_call(tool, arguments);
        self.finish(id)
    }

    fn call_ok(&mut self, tool: &str, arguments: Value) -> Value {
        let (is_error, text) = self.call(tool, arguments);
        assert!(!is_error, "{tool} failed: {text}");
        serde_json::from_str(&text).unwrap_or(Value::String(text))
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const READ_TOOLS: [&str; 25] = [
    "attachment_list",
    "attachment_read",
    "canvas_list",
    "canvas_read",
    "database_list",
    "database_read",
    "guide",
    "index_status",
    "memory_list",
    "memory_read",
    "ontology_list",
    "ontology_read",
    "page_backlinks",
    "page_links",
    "page_list",
    "page_read",
    "search_hybrid",
    "search_semantic",
    "search_text",
    "session_list",
    "session_read",
    "sparql_query",
    "trash_list",
    "view_list",
    "view_read",
];
const WRITE_TOOLS: [&str; 25] = [
    "attachment_create",
    "attachment_delete",
    "attachment_move",
    "attachment_rename",
    "canvas_create",
    "canvas_edit",
    "database_create",
    "database_edit",
    "index_rebuild",
    "memory_create",
    "memory_delete",
    "memory_update",
    "ontology_add_type",
    "ontology_create",
    "ontology_import",
    "page_add_link",
    "page_create",
    "page_delete",
    "page_move",
    "page_rename",
    "page_restore",
    "page_update",
    "view_create",
    "view_delete",
    "view_update",
];
const HOST_TOOLS: [&str; 3] = ["host_list", "host_read", "host_write"];

fn sorted(names: impl IntoIterator<Item = &'static str>) -> Vec<String> {
    let mut v: Vec<String> = names.into_iter().map(str::to_string).collect();
    v.sort();
    v
}

// ── MCP ──────────────────────────────────────────────────────────────────────

#[test]
fn a_read_only_vault_lists_no_write_tool_and_refuses_a_write_call() {
    let env = Env::new();
    let (id, _) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    let mut mcp = env.mcp("notes", None);

    assert_eq!(mcp.tools(), sorted(READ_TOOLS), "only read tools at the default level");

    // Calling a write tool anyway is refused by the daemon with a clear message.
    let (is_error, text) = mcp.call("page_create", json!({ "title": "Sneaky" }));
    assert!(is_error);
    assert!(text.contains("read-only"), "{text}");
    let pages = mcp.call_ok("page_list", json!({}));
    assert_eq!(pages.as_array().unwrap().len(), 0, "no page was created");
    drop(id);
}

/// Change `agent-session-history-tools`: the MCP server lets an agent list
/// and read the stored histories of its vault's sessions, including other
/// agents', and none from another vault.
#[test]
fn session_tools_list_and_read_histories_of_the_vault_only() {
    use cerbo_core::rpc::{AgentKind, SessionEventBody, SessionState};
    let env = Env::new();
    let (id, _) = env.add_vault("notes");
    let (other_id, _) = env.add_vault("other");
    let store = env.sessions_store();
    let session = "00000000-0000-4000-8000-000000000137";
    let foreign = "00000000-0000-4000-8000-000000000138";
    let meta = |sid: &str, vault: &str, title: &str| cerboid::sessions::store::Meta {
        id: sid.into(),
        vault: vault.into(),
        agent: AgentKind::Claude,
        title: title.into(),
        state: SessionState::Ended,
        created_at: "2026-01-01T00:00:00.000Z".into(),
        updated_at: "2026-01-01T00:00:01.000Z".into(),
        resumable: true,
        sandboxed: true,
        warning: None,
        acp_session_id: None,
    };
    store.write_meta(&meta(session, &id, "Plan the trip")).unwrap();
    let mut log = store.open_log(&id, session).unwrap();
    log.append(SessionEventBody::UserMessage { text: "Plan the trip".into(), context: vec![], attachments: vec![] }).unwrap();
    log.append(SessionEventBody::AgentText { text: "Sure, here is the plan.".into() }).unwrap();
    store.write_meta(&meta(foreign, &other_id, "Elsewhere")).unwrap();
    let mut log = store.open_log(&other_id, foreign).unwrap();
    log.append(SessionEventBody::AgentText { text: "secret elsewhere".into() }).unwrap();

    let _daemon = env.start_daemon();
    let mut mcp = env.mcp("notes", None);
    assert_eq!(mcp.tools(), sorted(READ_TOOLS), "the session tools are read-only and always offered");

    let listed = mcp.call_ok("session_list", json!({}));
    let sessions = listed.as_array().unwrap();
    assert_eq!(sessions.len(), 1, "{listed}");
    assert_eq!(sessions[0]["id"], session);
    assert_eq!(sessions[0]["agent"], "claude");
    assert_eq!(sessions[0]["title"], "Plan the trip");
    assert_eq!(sessions[0]["state"], "ended");

    let first = mcp.call_ok("session_read", json!({ "session": session, "limit": 1 }));
    assert_eq!(first.as_array().unwrap().len(), 1, "{first}");
    assert_eq!(first[0]["seq"], 1);
    assert_eq!(first[0]["body"]["type"], "user_message");
    assert_eq!(first[0]["body"]["text"], "Plan the trip");
    let rest = mcp.call_ok("session_read", json!({ "session": session, "after_seq": 1 }));
    let rest = rest.as_array().unwrap();
    assert_eq!(rest.len(), 1, "{rest:?}");
    assert_eq!(rest[0]["seq"], 2);
    assert_eq!(rest[0]["body"]["type"], "agent_text");
    assert_eq!(rest[0]["body"]["text"], "Sure, here is the plan.");

    // Another vault's session and an unknown one are refused.
    let (is_error, text) = mcp.call("session_read", json!({ "session": foreign }));
    assert!(is_error, "{text}");
    assert!(text.contains("bound to"), "{text}");
    let (is_error, text) = mcp.call("session_read", json!({ "session": "00000000-0000-4000-8000-000000000139" }));
    assert!(is_error, "{text}");
}

#[test]
fn tools_are_named_object_first_and_old_names_are_gone() {
    // Spec `mcp-tool-naming`: `<object>_<verb>`, no alias for an old name.
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut mcp = env.mcp("notes", None);

    let tools = mcp.tools();
    assert_eq!(tools, sorted(READ_TOOLS.into_iter().chain(WRITE_TOOLS)));
    let verbs = [
        "list", "read", "create", "update", "edit", "delete", "restore", "rename", "move", "add", "backlinks", "links",
        "text", "semantic", "hybrid", "query", "status", "rebuild", "import",
    ];
    for name in &tools {
        let verb = name.split('_').nth(1);
        assert!(name == "guide" || verb.is_some_and(|v| verbs.contains(&v)), "{name} is not <object>_<verb>");
    }
    for old in [
        "list_pages", "read_page", "create_page", "edit_page", "rename_page", "move_page", "delete_page",
        "restore_page", "link_pages", "backlinks", "outgoing_links", "list_attachments", "list_trash", "view_get",
        "ontology_types", "memory_write",
    ] {
        assert!(!tools.iter().any(|t| t == old), "{old} is still listed");
    }

    // Calling an old name changes nothing.
    let page = mcp.call_ok("page_create", json!({ "title": "Kept", "content": "# Kept\n\nkept 137\n" }));
    let page = page["uuid"].as_str().unwrap().to_string();
    let id = mcp.start_call("edit_page", json!({ "page": page, "content": "# Kept\n\ngone\n" }));
    let answer = mcp.wait(id);
    assert!(answer["error"].is_object() || answer["result"]["isError"] == json!(true), "{answer}");
    assert!(mcp.call_ok("page_read", json!({ "page": page }))["content"].as_str().unwrap().contains("kept 137"));
    drop(root);
}

#[test]
fn memory_update_needs_the_version_it_was_read_at() {
    let env = Env::new();
    let (_id, _root) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut mcp = env.mcp("notes", Some("claude"));

    let created = mcp.call_ok(
        "memory_create",
        json!({ "title": "Hardware", "description": "where tech pages go", "kind": "feedback", "body": "Hardware/." }),
    );
    let memory = created["uuid"].as_str().unwrap().to_string();
    let read = mcp.call_ok("memory_read", json!({ "memory": memory }));
    let v1 = read["version"].as_str().expect("memory_read returns a version").to_string();

    // From a fresh read: applied, and the version moves on.
    let update = |body: &str, base: &str| {
        json!({ "memory": memory, "title": "Hardware", "description": "where tech pages go", "kind": "feedback",
                "body": body, "base_version": base })
    };
    mcp.call_ok("memory_update", update("Hardware/ and Gadgets/.", &v1));
    let read = mcp.call_ok("memory_read", json!({ "memory": memory }));
    assert_eq!(read["body"], "Hardware/ and Gadgets/.");
    assert_ne!(read["version"].as_str().unwrap(), v1);

    // From the old read: refused, the memory stays as it is.
    let (is_error, text) = mcp.call("memory_update", update("stale 137", &v1));
    assert!(is_error && text.contains("changed after you read it"), "{text}");
    assert_eq!(mcp.call_ok("memory_read", json!({ "memory": memory }))["body"], "Hardware/ and Gadgets/.");

    // A page is not a memory.
    let page = mcp.call_ok("page_create", json!({ "title": "Trip", "content": "# Trip\n" }))["uuid"].as_str().unwrap().to_string();
    let (is_error, text) = mcp.call(
        "memory_update",
        json!({ "memory": page, "title": "T", "description": "d", "kind": "user", "body": "x" }),
    );
    assert!(is_error && text.contains("not a memory"), "{text}");
    assert_eq!(mcp.call_ok("page_read", json!({ "page": page }))["content"], "# Trip\n");
}

#[test]
fn host_tools_are_listed_only_while_host_access_is_on() {
    let env = Env::new();
    let (_id, _) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    let mut mcp = env.mcp("notes", None);
    assert_eq!(mcp.tools(), sorted(READ_TOOLS));

    env.cerbo_ok(&["vault", "agent", "notes", "host", "on"]);
    let mut with_host: Vec<&'static str> = READ_TOOLS.to_vec();
    with_host.extend(HOST_TOOLS);
    assert_eq!(mcp.tools(), sorted(with_host), "host on adds the host tools and no write tool");

    env.cerbo_ok(&["vault", "agent", "notes", "host", "off"]);
    assert_eq!(mcp.tools(), sorted(READ_TOOLS));
}

const GIT_READ_TOOLS: [&str; 3] = ["git_log", "git_show", "git_status"];

/// Spec `agent-vault-git` "Not git-backed", "Read permission" and "Agent asks
/// to push elsewhere", through the MCP server an agent CLI talks to.
#[test]
fn git_tools_are_listed_only_in_a_git_backed_vault_and_take_no_extra_argument() {
    use cerbo_core::git;
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    let mut mcp = env.mcp("notes", None);
    assert_eq!(mcp.tools(), sorted(READ_TOOLS), "no git tool in a vault without git");

    let author = git::git2::Signature::now("Test User", "test@example.com").unwrap();
    git::init(&root, None, &author).unwrap();
    let repo = git::git2::Repository::open(&root).unwrap();
    let mut config = repo.config().unwrap().open_level(git::git2::ConfigLevel::Local).unwrap();
    config.set_str("user.name", "Repo User").unwrap();
    config.set_str("user.email", "repo@example.com").unwrap();
    let mut with_git: Vec<&'static str> = READ_TOOLS.to_vec();
    with_git.extend(GIT_READ_TOOLS);
    assert_eq!(mcp.tools(), sorted(with_git.clone()), "read tools at `read`, no git_commit");

    let (is_error, text) = mcp.call("git_commit", json!({ "body": "Sneaky." }));
    assert!(is_error && text.contains("read-only"), "{text}");

    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut all = with_git;
    all.extend(WRITE_TOOLS);
    all.extend(["git_commit", "git_sync", "git_resolve"]);
    assert_eq!(mcp.tools(), sorted(all));

    let page = mcp.call_ok("page_create", json!({ "title": "Berlin trip", "content": "day one\n" }));
    let page = page["uuid"].as_str().unwrap().to_string();
    let status = mcp.call_ok("git_status", json!({}));
    assert_eq!(status["objects"][0]["uuid"], page.as_str(), "{status}");
    let head = || git::git2::Repository::open(&root).unwrap().head().unwrap().target().unwrap();
    let before = head();

    // An argument a git tool does not take is an invalid argument, refused
    // before anything reaches the daemon.
    for (tool, arguments) in [
        ("git_commit", json!({ "body": "x", "branch": "other" })),
        ("git_commit", json!({ "body": "x", "force": true })),
        ("git_status", json!({ "remote": "https://evil.example/x.git" })),
        ("git_log", json!({ "refspec": "+refs/heads/main:refs/heads/main" })),
        ("git_show", json!({ "url": "https://evil.example/x.git" })),
        ("git_sync", json!({ "remote": "https://evil.example/x.git" })),
        ("git_sync", json!({ "force": true })),
        ("git_sync", json!({ "merge_only": true })),
        ("git_resolve", json!({ "object": "x", "resolution": "ours", "branch": "main" })),
    ] {
        let id = mcp.start_call(tool, arguments.clone());
        let answer = mcp.wait(id);
        let invalid = answer["error"]["code"] == -32602 || answer["result"]["isError"] == true;
        assert!(invalid, "{tool} {arguments}: {answer}");
        assert!(answer.to_string().contains("unknown field"), "{answer}");
    }
    assert_eq!(head(), before, "nothing was committed");

    let report = mcp.call_ok("git_commit", json!({ "body": "Started the trip page." }));
    assert_eq!(report["committed"], true, "{report}");
    assert_eq!(report["commit"], head().to_string().as_str());
    assert_eq!(report["subject"], "Create Berlin trip");
    let log = mcp.call_ok("git_log", json!({ "object": page }));
    assert_eq!(log[0]["body"], "Started the trip page.");
    assert_eq!(log[0]["changes"], json!(["created"]));
    let shown = mcp.call_ok("git_show", json!({}));
    assert_eq!(shown["pages"][0]["title"], "Berlin trip");
}

/// Spec `vault-git-lfs` "Missing attachment content" through the MCP server:
/// an attachment whose file still holds its LFS pointer is listed as not
/// downloaded, and its pointer is never given as its content.
#[test]
fn list_attachments_names_an_attachment_that_was_not_downloaded() {
    use cerbo_core::git;
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let page_ctx = CerboContext { config_dir: root.clone(), cache_dir: env.ctx.cache_dir.clone() };
    let page = cerbo_core::page::page_create(&page_ctx, "Scans".to_string()).unwrap();
    let scan = cerbo_core::object::attachment_add_bytes(&page_ctx, "scan.pdf", b"%PDF bytes").unwrap();
    cerbo_core::page::page_write(&page_ctx, page.clone(), format!("[scan](cerbo:///{scan})\n")).unwrap();
    let author = git::git2::Signature::now("Test User", "test@example.com").unwrap();
    git::init(&root, None, &author).unwrap();
    let file = cerbo_core::object::attachment_file_path(&page_ctx, &scan).unwrap();
    std::fs::write(&file, git::lfs::Pointer { oid: "b".repeat(64), size: 137 }.text()).unwrap();
    let _daemon = env.start_daemon();
    let mut mcp = env.mcp("notes", None);

    let listed = mcp.call_ok("attachment_list", json!({ "page": page }));
    assert_eq!(listed[0]["uuid"], scan.as_str(), "{listed}");
    assert_eq!(listed[0]["state"], "not downloaded", "{listed}");
    assert!(!listed.to_string().contains("sha256"), "{listed}");
    let (_, usage) = mcp.call("guide", json!({ "topic": "usage" }));
    assert!(usage.contains("not downloaded"), "{usage}");
}

#[test]
fn the_guide_describes_only_what_the_session_may_do() {
    let env = Env::new();
    let (_id, _) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    let mut mcp = env.mcp("notes", None);

    // No topic: the usage guide.
    let (is_error, usage) = mcp.call("guide", json!({}));
    assert!(!is_error);
    assert!(usage.contains("search_semantic") && usage.contains("page_backlinks"), "{usage}");

    let (_, read_only) = mcp.call("guide", json!({ "topic": "ontology" }));
    assert!(read_only.contains("ontology_read") && read_only.contains("you cannot add types or vocabularies"), "{read_only}");
    assert!(!read_only.contains("ontology_add_type"), "{read_only}");
    let (_, management) = mcp.call("guide", json!({ "topic": "management" }));
    assert!(management.contains("read-only for you") && !management.contains("page_update"), "{management}");

    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let (_, writable) = mcp.call("guide", json!({ "topic": "ontology" }));
    assert!(writable.contains("ontology_add_type") && !writable.contains("you cannot add types or vocabularies"), "{writable}");
    let (_, management) = mcp.call("guide", json!({ "topic": "management" }));
    assert!(management.contains("page_update") && management.contains("base_version"), "{management}");
    assert!(!management.contains("host_read"), "{management}");

    // An unknown topic names the real ones.
    let (is_error, text) = mcp.call("guide", json!({ "topic": "cooking" }));
    assert!(is_error);
    assert!(text.contains("usage, management, ontology"), "{text}");
}

#[test]
fn the_guides_are_also_resources_rendered_for_the_session() {
    let env = Env::new();
    let (_id, _) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    let mut mcp = env.mcp("notes", None);

    let id = mcp.request("resources/list", json!({}));
    let listed = mcp.wait(id);
    let mut uris: Vec<String> = listed["result"]["resources"]
        .as_array()
        .unwrap_or_else(|| panic!("no resource list in {listed}"))
        .iter()
        .map(|r| r["uri"].as_str().unwrap().to_string())
        .collect();
    uris.sort();
    assert_eq!(
        uris,
        ["cerbo://system/guide/management", "cerbo://system/guide/memory", "cerbo://system/guide/ontology", "cerbo://system/guide/usage"]
    );
    assert_eq!(listed["result"]["resources"][0]["mimeType"], "text/markdown");

    let id = mcp.request("resources/read", json!({ "uri": "cerbo://system/guide/management" }));
    let read = mcp.wait(id);
    let text = read["result"]["contents"][0]["text"].as_str().unwrap_or_else(|| panic!("no text in {read}"));
    assert!(text.contains("read-only for you"), "{text}");

    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let id = mcp.request("resources/read", json!({ "uri": "cerbo://system/guide/management" }));
    let read = mcp.wait(id);
    assert!(read["result"]["contents"][0]["text"].as_str().unwrap().contains("page_update"), "{read}");

    let id = mcp.request("resources/read", json!({ "uri": "cerbo://system/guide/nope" }));
    let missing = mcp.wait(id);
    assert!(missing["error"].is_object(), "an unknown guide is a protocol error: {missing}");
}

#[test]
fn an_agent_can_create_a_vocabulary_add_a_type_and_see_it() {
    let env = Env::new();
    let (_id, _) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut mcp = env.mcp("notes", None);

    let made = mcp.call_ok("ontology_create", json!({ "prefix": "ex", "title": "Kitchen" }));
    assert_eq!(made["prefix"], "ex");
    let added = mcp.call_ok(
        "ontology_add_type",
        json!({ "prefix": "ex", "name": "Recipe", "comment": "A way to cook something" }),
    );
    assert_eq!(added["existing"], false);
    let again = mcp.call_ok("ontology_add_type", json!({ "prefix": "ex", "name": "Recipe" }));
    assert_eq!(again["existing"], true);

    let types = mcp.call_ok("ontology_read", json!({ "prefix": "ex" }));
    assert_eq!(types["vaultOwned"], true);
    assert_eq!(types["types"][0]["name"], "Recipe");

    // A bundled vocabulary is refused, with the way out.
    let (is_error, text) = mcp.call("ontology_add_type", json!({ "prefix": "schema", "name": "Mine" }));
    assert!(is_error);
    assert!(text.contains("ontology_create"), "{text}");

    // The change is recorded in the agent change log.
    let log = env.cerbo_ok(&["approvals", "log", "notes"]);
    assert!(log.contains("add_type") && log.contains("ontology"), "{log}");
}

#[test]
fn raising_the_permission_adds_the_write_tools_and_lowering_it_takes_them_away() {
    let env = Env::new();
    let (id, _) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    let mut mcp = env.mcp("notes", None);
    assert_eq!(mcp.tools(), sorted(READ_TOOLS));

    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut all: Vec<&'static str> = READ_TOOLS.to_vec();
    all.extend(WRITE_TOOLS);
    assert_eq!(mcp.tools(), sorted(all));

    env.cerbo_ok(&["vault", "agent", &id, "read"]);
    assert_eq!(mcp.tools(), sorted(READ_TOOLS));
}

#[test]
fn an_agent_can_make_a_view_and_the_cli_sees_it() {
    let env = Env::new();
    let (id, root) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut mcp = env.mcp(root.to_str().unwrap(), Some("opencode"));

    let berlin = mcp.call_ok("page_create", json!({ "title": "Berlin" }))["uuid"].as_str().unwrap().to_string();
    let rome = mcp.call_ok("page_create", json!({ "title": "Rome" }))["uuid"].as_str().unwrap().to_string();

    // A page that does not exist refuses the whole view.
    let ghost = "00000000-0000-4000-8000-000000000137";
    let (is_error, text) = mcp.call(
        "view_create",
        json!({ "title": "Bad", "nodes": [{ "kind": "page", "uuid": ghost }] }),
    );
    assert!(is_error && text.contains(ghost), "{text}");
    // Only the default view, first, with its real uuid (spec `vault-tree-view`).
    let listed = mcp.call_ok("view_list", json!({}));
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!((listed[0]["title"].as_str(), listed[0]["default"].as_bool()), (Some("All notes"), Some(true)));
    let all_notes = listed[0]["uuid"].as_str().unwrap().to_string();
    // It reads as every page, and cannot be changed or deleted.
    let all = mcp.call_ok("view_read", json!({ "view": all_notes }));
    assert_eq!(all["nodes"].as_array().unwrap().len(), 2, "{all}");
    let (is_error, text) = mcp.call("view_update", json!({ "view": all_notes, "nodes": [] }));
    assert!(is_error && text.contains("the default view has no nodes"), "{text}");
    let (is_error, text) = mcp.call("view_delete", json!({ "view": all_notes }));
    assert!(is_error && text.contains("the default view cannot be deleted"), "{text}");

    let made = mcp.call_ok(
        "view_create",
        json!({ "title": "Trip", "nodes": [
            { "kind": "folder", "name": "Cities", "children": [
                { "kind": "page", "uuid": berlin }, { "kind": "page", "uuid": rome } ] },
            { "kind": "page", "uuid": berlin }
        ] }),
    );
    let view = made["uuid"].as_str().unwrap().to_string();
    assert_eq!(mcp.call_ok("view_list", json!({}))[1]["title"], "Trip");

    let tree = mcp.call_ok("view_read", json!({ "view": view }));
    assert_eq!(tree["nodes"][0]["children"][1]["title"], "Rome", "{tree}");
    // The view is not a page, and the same page stands in two places.
    assert_eq!(mcp.call_ok("page_list", json!({})).as_array().unwrap().len(), 2);
    assert_eq!(tree["nodes"][1]["uuid"], berlin.as_str());

    // The CLI reads the same view from the files.
    let shown = env.cerbo_ok(&["view", "show", &view, "--vault", &id]);
    assert!(shown.contains("Trip") && shown.contains("Cities/") && shown.contains(&rome), "{shown}");

    // Update replaces the tree; delete trashes the view and spares the pages.
    mcp.call_ok("view_update", json!({ "view": view, "title": "Trip 2", "nodes": [{ "kind": "page", "uuid": rome }] }));
    assert_eq!(mcp.call_ok("view_read", json!({ "view": view }))["title"], "Trip 2");
    mcp.call_ok("view_delete", json!({ "view": view }));
    assert_eq!(mcp.call_ok("view_list", json!({})).as_array().unwrap().len(), 1);
    assert_eq!(mcp.call_ok("page_list", json!({})).as_array().unwrap().len(), 2);
}

#[test]
fn the_tools_read_and_change_a_temporary_vault() {
    let env = Env::new();
    let (id, root) = env.add_vault("notes");
    let (_other_id, other_root) = env.add_vault("elsewhere");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut mcp = env.mcp(root.to_str().unwrap(), Some("opencode"));

    // Create, read, edit.
    let created = mcp.call_ok("page_create", json!({ "title": "Berlin", "content": "# Berlin\n\nA city.\n" }));
    let berlin = created["uuid"].as_str().unwrap().to_string();
    let other = mcp.call_ok("page_create", json!({ "title": "Germany" }));
    let germany = other["uuid"].as_str().unwrap().to_string();

    let page = mcp.call_ok("page_read", json!({ "page": berlin }));
    assert_eq!(page["title"], "Berlin");
    assert!(page["content"].as_str().unwrap().contains("A city."), "{page}");

    mcp.call_ok("page_update", json!({ "page": berlin, "content": "# Berlin\n\nThe capital.\n" }));
    let page = mcp.call_ok("page_read", json!({ "page": berlin }));
    assert!(page["content"].as_str().unwrap().contains("The capital."), "{page}");

    // Rename, move, link and the links around it.
    mcp.call_ok("page_rename", json!({ "page": berlin, "title": "Berlin, Germany" }));
    mcp.call_ok("page_move", json!({ "page": berlin, "path": "cities" }));
    mcp.call_ok("page_add_link", json!({ "from": berlin, "to": germany }));
    let outgoing = mcp.call_ok("page_links", json!({ "page": berlin }));
    assert_eq!(outgoing[0]["uuid"], germany.as_str());
    let back = mcp.call_ok("page_backlinks", json!({ "page": germany }));
    assert_eq!(back[0]["uuid"], berlin.as_str(), "{back}");

    let pages = mcp.call_ok("page_list", json!({}));
    let listed = pages.as_array().unwrap();
    assert_eq!(listed.len(), 2);
    let berlin_entry = listed.iter().find(|p| p["uuid"] == berlin.as_str()).unwrap();
    assert_eq!(berlin_entry["title"], "Berlin, Germany");
    assert_eq!(berlin_entry["virtualPath"], "cities");

    // Search.
    let hits = mcp.call_ok("search_text", json!({ "query": "capital" }));
    assert_eq!(hits[0]["uuid"], berlin.as_str());
    // The guide files follow the renamed, moved page, but are never pages:
    // a word only they hold finds nothing.
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    assert!(readme.contains(&format!("## cities\n\n- [Berlin, Germany](vault/{berlin}/page.md)")), "{readme}");
    assert!(std::fs::read_to_string(root.join("AGENTS.md")).unwrap().contains("<!-- cerbo:begin -->"));
    std::fs::write(root.join("README.md"), format!("Zanzibarlighthouse\n\n{readme}")).unwrap();
    let hits = mcp.call_ok("search_text", json!({ "query": "zanzibarlighthouse" }));
    assert_eq!(hits, json!([]), "{hits}");
    let hits = mcp.call_ok("search_text", json!({ "query": "cerbo:begin" }));
    assert_eq!(hits, json!([]), "{hits}");
    // Without embeddings the tool says what to do, as a result and not a crash.
    let (is_error, text) = mcp.call("search_semantic", json!({ "query": "capital", "limit": 3 }));
    assert!(is_error && text.contains("index --embeddings"), "{text}");
    // Hybrid search answers with word matches and a note (spec `hybrid-search`).
    let hybrid = mcp.call_ok("search_hybrid", json!({ "query": "capital" }));
    assert_eq!(hybrid["hits"][0]["uuid"], berlin.as_str(), "{hybrid}");
    assert_eq!(hybrid["hits"][0]["matched"], json!(["words"]), "{hybrid}");
    assert!(hybrid["note"].as_str().is_some_and(|n| n.contains("index --embeddings")), "{hybrid}");
    // `cerbo search` asks the running daemon: the hits on stdout, the note on stderr.
    let vault_arg = root.to_str().unwrap();
    let out = env.cerbo(&["search", "capital", "--json", "--vault", vault_arg]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let hits: serde_json::Value = serde_json::from_slice(&out.stdout).expect("stdout is only the JSON array");
    assert_eq!(hits[0]["uuid"], berlin.as_str(), "{hits}");
    assert_eq!(hits[0]["matched"], json!(["words"]), "{hits}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("Note: "), "{}", String::from_utf8_lossy(&out.stderr));
    let out = env.cerbo(&["search", "capital", "--mode", "meaning", "--vault", vault_arg]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("index --embeddings"));
    env.cerbo_ok(&["index", "--embeddings", "--vault", root.to_str().unwrap()]);
    for mode in ["hybrid", "meaning", "words"] {
        let out = env.cerbo(&["search", "capital", "--json", "--mode", mode, "--vault", vault_arg]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && !stderr.contains("Note"), "{mode}: {stderr}");
        let hits: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(hits[0]["uuid"], berlin.as_str(), "{mode}: {hits}");
        assert_eq!(hits[0].get("matched").is_some(), mode == "hybrid", "{mode}: {hits}");
    }
    let out = env.cerbo_ok(&["search", "capital", "--vault", vault_arg]);
    assert!(out.lines().next().unwrap().ends_with(&format!("  {berlin}: Berlin, Germany")), "{out}");
    let hits = mcp.call_ok("search_semantic", json!({ "query": "capital", "limit": 3 }));
    assert!(hits.is_array() && !hits.as_array().unwrap().is_empty(), "{hits}");
    let hybrid = mcp.call_ok("search_hybrid", json!({ "query": "capital", "limit": 3 }));
    assert!(hybrid.get("note").is_none(), "{hybrid}");
    let first = &hybrid["hits"][0];
    assert_eq!(first["uuid"], berlin.as_str(), "{hybrid}");
    assert_eq!(first["matched"], json!(["words", "meaning"]), "{hybrid}");
    for field in ["uuid", "title", "score", "matched"] {
        assert!(first.get(field).is_some(), "a hit lacks {field}: {hybrid}");
    }
    // The filters, on every search tool, before the limit.
    for tool in ["search_hybrid", "search_text", "search_semantic"] {
        let schema = mcp.input_schema(tool);
        assert!(schema["properties"]["type"].is_object() && schema["properties"]["annotated"].is_object(), "{tool}: {schema}");
    }
    let none = mcp.call_ok("search_hybrid", json!({ "query": "capital", "type": "schema:Person" }));
    assert_eq!(none["hits"], json!([]), "{none}");
    let none = mcp.call_ok("search_text", json!({ "query": "capital", "annotated": "schema:Person" }));
    assert_eq!(none, json!([]), "{none}");
    let sparql = mcp.call_ok("sparql_query", json!({ "query": "ASK { ?s ?p ?o }" }));
    assert_eq!(sparql["boolean"], true, "{sparql}");
    assert!(mcp.call_ok("attachment_list", json!({})).as_array().unwrap().is_empty());

    // Delete goes to the trash and can be recovered.
    mcp.call_ok("page_delete", json!({ "page": germany }));
    let trash = std::fs::read_dir(cerbo_core::layout::trash_dir(&root)).unwrap().flatten().collect::<Vec<_>>();
    assert!(trash.iter().any(|e| e.file_name().to_string_lossy().contains(&germany)));
    assert_eq!(mcp.call_ok("page_list", json!({})).as_array().unwrap().len(), 1);

    // The change log names the agent.
    let log = agent::read_changes(&env.ctx, &id, 50).unwrap();
    assert!(log.len() >= 7, "{log:?}");
    assert!(log.iter().all(|e| e.agent == "opencode"), "{log:?}");
    assert!(log.iter().any(|e| e.action == "trash" && e.page == germany));
    let shown = env.cerbo_ok(&["approvals", "log", "notes"]);
    assert!(shown.contains("opencode") && shown.contains("trash"), "{shown}");

    // Errors are results, not crashes: an unknown page names its UUID, and a
    // page of another vault does not resolve.
    let missing = "0b0e2f3a-1d2c-4b5a-8c9d-0e1f2a3b4c5d";
    let (is_error, text) = mcp.call("page_read", json!({ "page": missing }));
    assert!(is_error && text.contains(missing), "{text}");
    let foreign = cerbo_core::page::page_create(
        &CerboContext { config_dir: other_root.to_path_buf(), cache_dir: env.ctx.cache_dir.clone() },
        "Foreign".to_string(),
    )
    .unwrap();
    for tool in ["page_read", "page_backlinks", "page_links"] {
        let (is_error, text) = mcp.call(tool, json!({ "page": foreign }));
        assert!(is_error, "{tool} resolved a page of another vault: {text}");
    }
    let (is_error, _) = mcp.call("page_update", json!({ "page": foreign, "content": "x" }));
    assert!(is_error, "an edit must not reach another vault");
    let (is_error, _) = mcp.call("page_add_link", json!({ "from": berlin, "to": foreign }));
    assert!(is_error, "a link must not point into another vault");

    // The server still answers after the errors.
    assert_eq!(mcp.call_ok("page_list", json!({})).as_array().unwrap().len(), 1);
}

#[test]
fn an_unregistered_vault_fails_at_once_with_a_message() {
    let env = Env::new();
    let _daemon = env.start_daemon();
    let out = env.cerbo(&["mcp", "--vault", "no-such-vault"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("no-such-vault") && stderr.contains("not registered"), "{stderr}");
}

#[test]
fn approve_mode_holds_the_agents_change_until_the_cli_approves_it() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "approve"]);
    let page = cerbo_core::page::page_create(
        &CerboContext { config_dir: root.to_path_buf(), cache_dir: env.ctx.cache_dir.clone() },
        "Draft".to_string(),
    )
    .unwrap();
    let mut mcp = env.mcp("notes", Some("opencode"));

    let call = mcp.start_call("page_update", json!({ "page": page, "content": "approved text\n" }));

    // The request shows up for the person, with the difference.
    let deadline = Instant::now() + Duration::from_secs(10);
    let pending = loop {
        let list: Value = serde_json::from_str(&env.cerbo_ok(&["approvals", "list", "--json"])).unwrap();
        if let Some(first) = list.as_array().and_then(|l| l.first()) {
            break first.clone();
        }
        assert!(Instant::now() < deadline, "the request never showed up");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(pending["agent"], "opencode");
    assert!(pending["diff"].as_str().unwrap().contains("+approved text"), "{pending}");
    let text = env.cerbo_ok(&["approvals", "list"]);
    assert!(text.contains("opencode") && text.contains("+approved text"), "{text}");

    let unchanged = cerbo_core::page::page_read(
        &CerboContext { config_dir: root.to_path_buf(), cache_dir: env.ctx.cache_dir.clone() },
        page.clone(),
    )
    .unwrap();
    assert!(!unchanged.contains("approved text"));

    env.cerbo_ok(&["approvals", "approve", &pending["id"].to_string()]);
    let (is_error, text) = mcp.finish(call);
    assert!(!is_error, "{text}");
    let content = cerbo_core::page::page_read(
        &CerboContext { config_dir: root.to_path_buf(), cache_dir: env.ctx.cache_dir.clone() },
        page.clone(),
    )
    .unwrap();
    assert!(content.contains("approved text"), "{content}");

    // A second change, rejected: the agent is told and nothing changes.
    let call = mcp.start_call("page_rename", json!({ "page": page, "title": "Renamed" }));
    let deadline = Instant::now() + Duration::from_secs(10);
    let id = loop {
        let list: Value = serde_json::from_str(&env.cerbo_ok(&["approvals", "list", "--json"])).unwrap();
        if let Some(first) = list.as_array().and_then(|l| l.first()) {
            break first["id"].to_string();
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(50));
    };
    env.cerbo_ok(&["approvals", "reject", &id]);
    let (is_error, text) = mcp.finish(call);
    assert!(is_error && text.contains("rejected"), "{text}");
}

#[test]
fn an_agent_can_restore_a_deleted_page_and_see_the_index() {
    let env = Env::new();
    let (_id, _) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut mcp = env.mcp("notes", None);

    let created = mcp.call_ok("page_create", json!({ "title": "Fleeting", "content": "# Fleeting\n\nkeep me\n" }));
    let page = created["uuid"].as_str().unwrap().to_string();
    mcp.call_ok("page_delete", json!({ "page": page }));
    let trash = mcp.call_ok("trash_list", json!({}));
    assert_eq!(trash[0]["uuid"], page.as_str());
    assert_eq!(trash[0]["title"], "Fleeting");

    mcp.call_ok("page_restore", json!({ "page": page }));
    let back = mcp.call_ok("page_read", json!({ "page": page }));
    assert!(back["content"].as_str().unwrap().contains("keep me"), "{back}");
    assert!(mcp.call_ok("trash_list", json!({})).as_array().unwrap().is_empty());
    let (is_error, text) = mcp.call("page_restore", json!({ "page": page }));
    assert!(is_error && text.contains("already exists"), "{text}");

    let rebuilt = mcp.call_ok("index_rebuild", json!({}));
    assert!(rebuilt["pagesProcessed"].as_u64().unwrap() >= 1, "{rebuilt}");
    let status = mcp.call_ok("index_status", json!({}));
    assert_eq!(status["built"], true);
    assert_eq!(status["usable"], true);
    assert_eq!(status["stale"], false);
    assert_eq!(status["pages"], 1);
}

/// One http response with `body`, served once on a local port; returns its address.
fn serve_once(body: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: text/turtle\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
        }
    });
    format!("http://{addr}/vocab.ttl")
}

/// Change `auto-mode-skips-approvals`: an import asks under `approve` and
/// applies at once under `auto`, like any other change.
#[test]
fn importing_an_ontology_asks_under_approve_and_applies_at_once_under_auto() {
    let env = Env::new();
    let (_id, _) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "approve"]);
    let mut mcp = env.mcp("notes", Some("opencode"));

    let call = mcp.start_call(
        "ontology_import",
        json!({ "url": "https://example.org/vocab.ttl", "prefix": "ex", "namespace": "https://example.org/vocab#" }),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let pending = loop {
        let list: Value = serde_json::from_str(&env.cerbo_ok(&["approvals", "list", "--json"])).unwrap();
        if let Some(first) = list.as_array().and_then(|l| l.first()) {
            break first.clone();
        }
        assert!(Instant::now() < deadline, "no approval was asked for, in an approve vault");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(pending["summary"].as_str().unwrap().contains("https://example.org/vocab.ttl"), "{pending}");
    env.cerbo_ok(&["approvals", "reject", &pending["id"].to_string()]);
    let (is_error, text) = mcp.finish(call);
    assert!(is_error && text.contains("rejected"), "{text}");

    // Nothing was fetched or registered.
    let list = mcp.call_ok("ontology_list", json!({}));
    assert!(list.as_array().unwrap().iter().all(|r| r["prefix"] != "ex"), "{list}");

    // A local file is not an ontology address, so it is refused before anyone is asked.
    let (is_error, text) = mcp.call("ontology_import", json!({ "url": "file:///etc/passwd" }));
    assert!(is_error, "{text}");

    // Under auto: no approval, the ontology is stored and its prefix registered.
    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let url = serve_once(
        "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\n<https://example.org/vocab137#Thing> a owl:Class ; rdfs:label \"Thing\" .\n",
    );
    let (is_error, text) =
        mcp.call("ontology_import", json!({ "url": url, "prefix": "ex", "namespace": "https://example.org/vocab137#" }));
    assert!(!is_error, "{text}");
    let list: Value = serde_json::from_str(&env.cerbo_ok(&["approvals", "list", "--json"])).unwrap();
    assert!(list.as_array().unwrap().is_empty(), "{list}");
    let list = mcp.call_ok("ontology_list", json!({}));
    assert!(list.as_array().unwrap().iter().any(|r| r["prefix"] == "ex"), "{list}");
}

/// The first approval request, once one is asked for.
fn first_approval(env: &Env) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let list: Value = serde_json::from_str(&env.cerbo_ok(&["approvals", "list", "--json"])).unwrap();
        if let Some(first) = list.as_array().and_then(|l| l.first()) {
            return first.clone();
        }
        assert!(Instant::now() < deadline, "no approval was asked for");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Change `agent-attachment-tools`: an agent adds a file to the vault and
/// then reads, renames, moves, deletes and restores the attachment.
#[test]
fn an_agent_adds_reads_renames_moves_and_deletes_an_attachment() {
    let env = Env::new();
    let (_id, _) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut mcp = env.mcp("notes", Some("opencode"));
    let outside = TempDir::new().unwrap();
    let outside_dir = outside.path().canonicalize().unwrap();
    let file = outside_dir.join("shot 137.png");
    std::fs::write(&file, [137u8, 80, 78, 71]).unwrap();
    let file = file.to_string_lossy().into_owned();

    // Exactly one source, and a file that exists.
    let (is_error, text) = mcp.call("attachment_create", json!({}));
    assert!(is_error && text.contains("exactly one source"), "{text}");
    let (is_error, text) = mcp.call("attachment_create", json!({ "file": file, "url": "https://example.org/a.png" }));
    assert!(is_error && text.contains("exactly one source"), "{text}");
    let gone = outside_dir.join("gone.png").to_string_lossy().into_owned();
    let (is_error, text) = mcp.call("attachment_create", json!({ "file": gone }));
    assert!(is_error && text.contains(&gone) && text.contains("nothing was added"), "{text}");
    let (is_error, text) = mcp.call("attachment_create", json!({ "url": "file:///etc/passwd" }));
    assert!(is_error && text.contains("only http and https"), "{text}");

    // Host access off: a file outside the vault is out of reach.
    let (is_error, text) = mcp.call("attachment_create", json!({ "file": file }));
    assert!(is_error && text.contains("host access is off"), "{text}");

    // On, but the folder is not allowed: asked about even under `auto`.
    env.cerbo_ok(&["vault", "agent", "notes", "host", "on"]);
    let call = mcp.start_call("attachment_create", json!({ "file": file }));
    let pending = first_approval(&env);
    assert!(pending["summary"].as_str().unwrap().contains(&file), "{pending}");
    env.cerbo_ok(&["approvals", "reject", &pending["id"].to_string()]);
    let (is_error, text) = mcp.finish(call);
    assert!(is_error && text.contains("rejected"), "{text}");
    assert!(mcp.call_ok("attachment_list", json!({})).as_array().unwrap().is_empty());

    // An allowed folder: added at once, with a title and a folder; a file:// address works too.
    env.cerbo_ok(&["vault", "agent", "notes", "host-path", "add", &outside_dir.to_string_lossy()]);
    let made = mcp.call_ok(
        "attachment_create",
        json!({ "file": format!("file://{}", file.replace(' ', "%20")), "title": "Berlin map.png", "path": "trips/berlin" }),
    );
    let uuid = made["uuid"].as_str().unwrap().to_string();
    assert_eq!(made["reference"], format!("![Berlin map.png](cerbo:///{uuid})"));
    let read = mcp.call_ok("attachment_read", json!({ "attachment": uuid }));
    assert_eq!(read["title"], "Berlin map.png");
    assert_eq!(read["mime_type"], "image/png");
    assert_eq!(read["size"], 4);
    assert_eq!(read["virtualPath"], "trips/berlin");
    let stored = read["path"].as_str().unwrap().to_string();
    assert_eq!(std::fs::read(&stored).unwrap(), [137u8, 80, 78, 71]);
    assert!(std::path::Path::new(&file).exists(), "the source is kept");

    mcp.call_ok("attachment_rename", json!({ "attachment": uuid, "title": "Map.png" }));
    mcp.call_ok("attachment_move", json!({ "attachment": uuid }));
    let read = mcp.call_ok("attachment_read", json!({ "attachment": uuid }));
    assert_eq!((read["title"].as_str(), read["virtualPath"].as_str()), (Some("Map.png"), Some("")));
    assert_eq!(read["path"], stored.as_str(), "the stored file keeps its name");

    // A page is not an attachment.
    let page = mcp.call_ok("page_create", json!({ "title": "Trip" }))["uuid"].as_str().unwrap().to_string();
    for tool in ["attachment_read", "attachment_delete"] {
        let (is_error, text) = mcp.call(tool, json!({ "attachment": page }));
        assert!(is_error && text.contains("Not an attachment"), "{tool}: {text}");
    }
    let (is_error, text) = mcp.call("attachment_rename", json!({ "attachment": page, "title": "x" }));
    assert!(is_error && text.contains("Not an attachment"), "{text}");
    assert_eq!(mcp.call_ok("page_read", json!({ "page": page }))["title"], "Trip");

    mcp.call_ok("attachment_delete", json!({ "attachment": uuid }));
    assert!(mcp.call_ok("attachment_list", json!({})).as_array().unwrap().is_empty());
    assert_eq!(mcp.call_ok("trash_list", json!({}))[0]["uuid"], uuid.as_str());
    mcp.call_ok("page_restore", json!({ "page": uuid }));
    assert_eq!(mcp.call_ok("attachment_list", json!({}))[0]["uuid"], uuid.as_str());

    // From an address: named after it.
    let url = serve_once("net 137 days");
    let fetched = mcp.call_ok("attachment_create", json!({ "url": url }));
    assert_eq!(fetched["title"], "vocab.ttl");
    let read = mcp.call_ok("attachment_read", json!({ "attachment": fetched["uuid"] }));
    assert_eq!(std::fs::read_to_string(read["path"].as_str().unwrap()).unwrap(), "net 137 days");

    // Read-only: the write tools are gone and a call is refused.
    env.cerbo_ok(&["vault", "agent", "notes", "read"]);
    let (is_error, text) = mcp.call("attachment_delete", json!({ "attachment": uuid }));
    assert!(is_error, "{text}");
    assert_eq!(mcp.call_ok("attachment_list", json!({})).as_array().unwrap().len(), 2);
}

// ── CLI ──────────────────────────────────────────────────────────────────────

#[test]
fn vault_agent_prints_and_sets_the_level() {
    let env = Env::new();
    let (id, _) = env.add_vault("notes");

    assert_eq!(env.cerbo_ok(&["vault", "agent", "notes"]).trim(), "read", "the default");
    env.cerbo_ok(&["vault", "agent", "notes", "approve"]);
    assert_eq!(env.cerbo_ok(&["vault", "agent", "notes"]).trim(), "approve");
    assert_eq!(agent::get_permission(&env.ctx, &id), AgentPermission::Approve);
    let json: Value = serde_json::from_str(&env.cerbo_ok(&["vault", "agent", &id, "auto", "--json"])).unwrap();
    assert_eq!(json["agent"], "auto");
    assert_eq!(json["name"], "notes");

    let out = env.cerbo(&["vault", "agent", "notes", "write"]);
    assert!(!out.status.success(), "an unknown level is refused");
    let out = env.cerbo(&["vault", "agent", "nope", "read"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("vault not found"));
    assert_eq!(out.status.code(), Some(2), "an unregistered vault has its own exit status");
}

#[test]
fn vault_agent_works_while_the_daemon_socket_does_not_answer() {
    // The service's ExecStartPre runs it while the socket exists but nobody
    // serves it yet: it must not wait for the daemon.
    let env = Env::new();
    env.add_vault("notes");
    std::fs::create_dir_all(&env.paths.dir).unwrap();
    let _silent = std::os::unix::net::UnixListener::bind(&env.paths.socket).unwrap();

    let out = env.cerbo(&["vault", "agent", "notes", "auto"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(env.cerbo_ok(&["vault", "agent", "notes"]).trim(), "auto");
}

#[test]
fn page_commands_go_through_the_daemon_when_it_runs() {
    let env = Env::new();
    let (id, root) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    let mut watcher = env.connect(ClientKind::App);
    watcher.call(Call::Subscribe { vault: Some(id.clone()), remote_changes: false }).unwrap();

    let run = |args: &[&str]| {
        let out = env.cmd().args(args).current_dir(&root).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    let created = run(&["page", "create", "Via daemon"]);
    let uuid = created.trim().rsplit(": ").next().unwrap().to_string();
    run(&["page", "write", &uuid, "written through the daemon"]);
    assert_eq!(run(&["page", "read", &uuid]).trim(), "written through the daemon");
    assert!(run(&["page", "list"]).contains("Via daemon"));
    let listed: Value = serde_json::from_str(&run(&["page", "list", "--json"])).unwrap();
    assert_eq!(listed[0]["uuid"], uuid.as_str());

    // The daemon did the write: its events carry the CLI as the origin, where
    // a direct write would be seen as an outside edit.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = false;
    while Instant::now() < deadline && !seen {
        if let Some(Event::PageChanged { page, change: ChangeKind::Changed, origin, .. }) =
            watcher.next_event(Duration::from_millis(200)).unwrap()
        {
            seen = page == uuid && origin == Origin::Cli;
        }
    }
    assert!(seen, "no event with the CLI as origin: the write did not go through the daemon");

    // A broken link is reported on the CLI's stderr, though the daemon wrote.
    let missing = "00000000-0000-4000-8000-000000000137";
    let out = env
        .cmd()
        .args(["page", "write", &uuid, &format!("[gone](cerbo:///{missing})")])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("broken link") && stderr.contains(missing), "{stderr}");

    run(&["page", "move", &uuid, "inbox"]);
    run(&["page", "delete", &uuid]);
    assert!(!run(&["page", "list"]).contains("Via daemon"));
}

#[test]
fn a_guide_file_the_daemon_could_not_update_is_reported_by_the_cli() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let broken = "mine\n<!-- cerbo:begin -->\nno end\n";
    std::fs::write(root.join("README.md"), broken).unwrap();
    let _daemon = env.start_daemon();
    let out = env.cmd().args(["page", "create", "Shopping"]).current_dir(&root).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Warning: README.md was not updated"), "{stderr}");
    assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), broken);
}

#[test]
fn page_commands_fall_back_to_the_files_without_a_daemon() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let out = env.cmd().args(["page", "create", "Direct"]).current_dir(&root).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = env.cmd().args(["page", "list"]).current_dir(&root).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("Direct"));
}

#[test]
fn daemon_status_when_nothing_runs_exits_with_one() {
    let env = Env::new();
    let out = env.cerbo(&["daemon", "status"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("not running"));
    let json: Value = serde_json::from_slice(&env.cerbo(&["daemon", "status", "--json"]).stdout).unwrap();
    assert_eq!(json["running"], false);
    let out = env.cerbo(&["daemon", "stop"]);
    assert!(out.status.success(), "stopping a daemon that does not run is not an error");
}

#[test]
fn daemon_status_describes_a_running_daemon() {
    let env = Env::new();
    let (id, _) = env.add_vault("notes");
    env.cerbo_ok(&["vault", "agent", "notes", "approve"]);
    let _daemon = env.start_daemon();

    let text = env.cerbo_ok(&["daemon", "status"]);
    assert!(text.contains("running") && text.contains("notes") && text.contains("[agent: approve]"), "{text}");
    let json: Value = serde_json::from_str(&env.cerbo_ok(&["daemon", "status", "--json"])).unwrap();
    assert_eq!(json["running"], true);
    assert_eq!(json["vaults"][0]["id"], id.as_str());
    assert_eq!(json["vaults"][0]["agent"], "approve");
    assert!(json["pid"].as_u64().unwrap() > 0);
    assert!(json["uptime_secs"].is_u64());

    let started = env.cerbo_ok(&["daemon", "start", "--json"]);
    let started: Value = serde_json::from_str(&started).unwrap();
    assert_eq!(started["started"], false, "a running daemon is not started twice");
}

/// The `cerboid` binary beside the test build, when it has been built.
fn cerboid_binary() -> Option<PathBuf> {
    let cerbo = PathBuf::from(env!("CARGO_BIN_EXE_cerbo"));
    let path = cerbo.parent()?.join("cerboid");
    path.is_file().then_some(path)
}

#[test]
fn daemon_start_and_stop_and_mcp_starting_the_daemon() {
    let Some(bin) = cerboid_binary() else {
        eprintln!("skipped: no cerboid binary next to {} (build it with `cargo build -p cerboid`)", env!("CARGO_BIN_EXE_cerbo"));
        return;
    };
    let env = Env::new();
    env.add_vault("notes");
    let with_bin = |args: &[&str]| {
        let out = env.cmd().env(cerbo_core::rpc::launch::DAEMON_BIN_ENV, &bin).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };

    assert!(with_bin(&["daemon", "start"]).contains("Started"));
    assert!(with_bin(&["daemon", "start"]).contains("already running"));
    assert!(with_bin(&["daemon", "status"]).contains("running"));
    assert!(with_bin(&["daemon", "stop"]).contains("Stopped"));
    assert!(!env.paths.socket.exists() || Client::connect(&env.paths.socket, ClientKind::Cli, None).is_err());

    // `cerbo mcp` starts the daemon when it is down.
    let mut cmd = env.cmd();
    cmd.env(cerbo_core::rpc::launch::DAEMON_BIN_ENV, &bin).args(["mcp", "--vault", "notes"]);
    let mut mcp = Mcp::start(cmd);
    assert_eq!(mcp.tools(), sorted(READ_TOOLS));
    drop(mcp);
    assert!(with_bin(&["daemon", "status"]).contains("running"), "the shim started the daemon");
    with_bin(&["daemon", "stop"]);
}

#[test]
fn the_cli_paths_use_a_runtime_dir_of_their_own() {
    // Guards the isolation the other tests rely on.
    let env = Env::new();
    let socket: &Path = &env.paths.socket;
    assert!(socket.starts_with(env.xdg.path()));
}

// ── The daemon-first path never goes around a daemon that runs ───────────────

/// A stand-in for a daemon on the socket that answers every handshake with
/// `reply`, such as one of another protocol version.
fn fake_daemon(env: &Env, reply: cerbo_core::rpc::ServerMessage) {
    env.paths.prepare_dir().unwrap();
    let listener = std::os::unix::net::UnixListener::bind(&env.paths.socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            let _ = BufReader::new(&stream).read_line(&mut line);
            let mut out = stream;
            let _ = writeln!(out, "{}", serde_json::to_string(&reply).unwrap());
        }
    });
}

fn pages_on_disk(env: &Env, root: &Path) -> String {
    let out = env.cmd().env("CERBO_NO_DAEMON", "1").args(["page", "list"]).current_dir(root).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn a_daemon_of_another_protocol_version_is_refused_not_bypassed() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    fake_daemon(
        &env,
        cerbo_core::rpc::ServerMessage::Error {
            error: cerbo_core::rpc::check_protocol(cerbo_core::rpc::PROTOCOL_VERSION + 1).unwrap_err(),
        },
    );

    for args in [["page", "create", "Sneaky"], ["page", "list", ""]] {
        let args: Vec<&str> = args.into_iter().filter(|a| !a.is_empty()).collect();
        let out = env.cmd().args(&args).current_dir(&root).output().unwrap();
        assert!(!out.status.success(), "{args:?} must not fall back to the files");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("cannot use the running daemon"), "{args:?}: {stderr}");
    }
    assert!(!pages_on_disk(&env, &root).contains("Sneaky"), "nothing was written behind the daemon");
}

#[test]
fn a_daemon_that_runs_but_does_not_answer_is_an_error_not_a_fallback() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    // Alive, as far as the lock says, but nothing listens on the socket.
    env.paths.prepare_dir().unwrap();
    let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&env.paths.lock).unwrap();
    lock.try_lock().unwrap();

    let out = env.cmd().args(["page", "create", "Sneaky"]).current_dir(&root).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("running but does not answer"), "{stderr}");
    assert!(!pages_on_disk(&env, &root).contains("Sneaky"));

    // The daemon goes away: now the command works on the files.
    drop(lock);
    let out = env.cmd().args(["page", "create", "Direct"]).current_dir(&root).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(pages_on_disk(&env, &root).contains("Direct"));
}

#[test]
fn a_stale_socket_without_a_daemon_still_falls_back_to_the_files() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    env.paths.prepare_dir().unwrap();
    // A crashed daemon leaves its socket file behind, and no lock is held.
    drop(std::os::unix::net::UnixListener::bind(&env.paths.socket).unwrap());
    assert!(env.paths.socket.exists());
    let out = env.cmd().args(["page", "create", "Direct"]).current_dir(&root).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(pages_on_disk(&env, &root).contains("Direct"));
}

// ── `daemon stop` and `daemon status` work across protocol versions ──────────

/// A daemon of protocol 1: it holds the instance lock, writes the pid of a
/// stand-in process into it, and refuses every handshake as a mismatch. With
/// `knows_admin` it also answers the version-independent administration line,
/// as a newer daemon of another protocol would. The stand-in process is the
/// "daemon" the CLI must end: when it dies, the lock and the socket go away.
struct OldDaemon {
    child_pid: u32,
    asked_to_stop: Arc<std::sync::atomic::AtomicBool>,
    gone: Arc<std::sync::atomic::AtomicBool>,
}

impl OldDaemon {
    fn start(env: &Env, knows_admin: bool) -> Self {
        use std::sync::atomic::{AtomicBool, Ordering};
        env.paths.prepare_dir().unwrap();
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&env.paths.lock)
            .unwrap();
        lock.try_lock().unwrap();
        let mut child = Command::new("sleep").arg("300").spawn().unwrap();
        let child_pid = child.id();
        (&lock).write_all(child_pid.to_string().as_bytes()).unwrap();

        let listener = std::os::unix::net::UnixListener::bind(&env.paths.socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let socket = env.paths.socket.clone();
        let gone = Arc::new(AtomicBool::new(false));
        let asked_to_stop = Arc::new(AtomicBool::new(false));
        let (gone_flag, asked_flag) = (Arc::clone(&gone), Arc::clone(&asked_to_stop));
        std::thread::spawn(move || {
            while !gone_flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        stream.set_nonblocking(false).unwrap();
                        let mut line = String::new();
                        let _ = BufReader::new(&stream).read_line(&mut line);
                        let mut out = stream;
                        if knows_admin && line.trim() == r#"{"admin":"status"}"# {
                            let _ = writeln!(
                                out,
                                r#"{{"admin":{{"protocol":1,"version":"0.0.1","pid":{child_pid},"uptime_secs":5}}}}"#
                            );
                        } else if knows_admin && line.trim() == r#"{"admin":"stop"}"# {
                            let _ = writeln!(
                                out,
                                r#"{{"admin":{{"protocol":1,"version":"0.0.1","pid":{child_pid},"uptime_secs":5}}}}"#
                            );
                            asked_flag.store(true, Ordering::SeqCst);
                            let _ = child.kill();
                        } else {
                            let mismatch = cerbo_core::rpc::ServerMessage::Error {
                                error: cerbo_core::rpc::RpcError::new(
                                    cerbo_core::rpc::CODE_PROTOCOL_MISMATCH,
                                    "this program speaks protocol 1 but the other side speaks 3",
                                ),
                            };
                            let _ = writeln!(out, "{}", serde_json::to_string(&mismatch).unwrap());
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
                // The process ended (SIGTERM from the CLI, or the kill above):
                // the daemon is gone, its lock and socket with it.
                if child.try_wait().ok().flatten().is_some() {
                    gone_flag.store(true, Ordering::SeqCst);
                }
            }
            let _ = std::fs::remove_file(&socket);
            // Reap the stand-in process (it is gone, or about to be).
            let _ = child.kill();
            let _ = child.wait();
            drop(lock);
        });
        OldDaemon { child_pid, asked_to_stop, gone }
    }

    fn is_gone(&self) -> bool {
        self.gone.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Drop for OldDaemon {
    fn drop(&mut self) {
        if !self.is_gone() {
            // A failed test must not leave the stand-in behind.
            // SAFETY: plain kill(2) of the process this test started.
            unsafe { libc::kill(self.child_pid as libc::pid_t, libc::SIGKILL) };
        }
    }
}

#[test]
fn status_and_stop_end_a_daemon_that_speaks_protocol_1_by_its_pid() {
    let env = Env::new();
    let old = OldDaemon::start(&env, false);
    assert!(env.paths.daemon_alive());

    let status: Value = serde_json::from_str(&env.cerbo_ok(&["daemon", "status", "--json"])).unwrap();
    assert_eq!(status["running"], true);
    assert_eq!(status["protocol_mismatch"], true);
    assert_eq!(status["pid"], old.child_pid);
    let text = env.cerbo_ok(&["daemon", "status"]);
    assert!(text.contains("older protocol version"), "{text}");
    assert!(text.contains("replaces it with a new one"), "{text}");

    // The daemon cannot be spoken to, yet `stop` ends it: by the pid in its lock file.
    let stopped = env.cerbo_ok(&["daemon", "stop", "--json"]);
    let stopped: Value = serde_json::from_str(&stopped).unwrap();
    assert_eq!(stopped["stopped"], true);
    assert_eq!(stopped["signalled"], true);
    assert_eq!(stopped["pid"], old.child_pid);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !old.is_gone() {
        assert!(Instant::now() < deadline, "the old daemon is still there");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(env.cerbo_ok(&["daemon", "stop"]).contains("not running"), "after it, there is nothing to stop");
}

#[test]
fn a_daemon_of_another_protocol_that_knows_admin_lines_is_asked_not_signalled() {
    let env = Env::new();
    let old = OldDaemon::start(&env, true);

    let status: Value = serde_json::from_str(&env.cerbo_ok(&["daemon", "status", "--json"])).unwrap();
    assert_eq!(status["protocol"], 1);
    assert_eq!(status["version"], "0.0.1");
    assert!(env.cerbo_ok(&["daemon", "status"]).contains("protocol 1"));

    let stopped: Value = serde_json::from_str(&env.cerbo_ok(&["daemon", "stop", "--json"])).unwrap();
    assert_eq!(stopped["signalled"], false, "the daemon was asked to stop, not killed");
    assert!(old.asked_to_stop.load(std::sync::atomic::Ordering::SeqCst));
}

// ── An older daemon is replaced (change `restart-stale-daemon`) ──────────────

#[test]
fn daemon_start_replaces_a_daemon_of_an_older_protocol() {
    let Some(bin) = cerboid_binary() else {
        eprintln!("skipped: no cerboid binary next to {} (build it with `cargo build -p cerboid`)", env!("CARGO_BIN_EXE_cerbo"));
        return;
    };
    let env = Env::new();
    // Knows `status` and `stop` but not the newer `shutdown` line.
    let old = OldDaemon::start(&env, true);

    let out = env.cmd().env(cerbo_core::rpc::launch::DAEMON_BIN_ENV, &bin).args(["daemon", "start"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(
        stdout.contains(&format!("Replaced the old cerboid (pid {}) of protocol 1", old.child_pid)),
        "{stdout}"
    );
    assert!(old.asked_to_stop.load(std::sync::atomic::Ordering::SeqCst), "asked, not signalled");
    assert!(old.is_gone());
    let status: Value = serde_json::from_str(&env.cerbo_ok(&["daemon", "status", "--json"])).unwrap();
    assert_eq!(status["protocol"], cerbo_core::rpc::PROTOCOL_VERSION);
    assert!(env.cerbo_ok(&["daemon", "stop"]).contains("Stopped"));
}

#[test]
fn a_command_never_signals_a_process_that_does_not_own_the_daemon_socket() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    // Too old for administration lines; its pid file names a `sleep` that
    // does not own the socket.
    let old = OldDaemon::start(&env, false);

    let out = env.cmd().args(["page", "create", "Sneaky"]).current_dir(&root).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(&format!("process {}", old.child_pid)), "{stderr}");
    assert!(stderr.contains("nothing was signalled"), "{stderr}");
    std::thread::sleep(Duration::from_millis(100));
    assert!(!old.is_gone(), "the process in the pid file still runs");
    assert!(!pages_on_disk(&env, &root).contains("Sneaky"));
}

// ── An agent that goes away takes its pending change with it ─────────────────

#[test]
fn a_killed_mcp_shim_cancels_the_change_it_left_waiting() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    env.cerbo_ok(&["vault", "agent", "notes", "approve"]);
    let _daemon = env.start_daemon();
    let mut mcp = env.mcp("notes", Some("opencode"));
    let _pending = mcp.start_call("page_create", json!({ "title": "Never" }));

    let queue_len = || {
        let list: Value = serde_json::from_str(&env.cerbo_ok(&["approvals", "list", "--json"])).unwrap();
        list.as_array().unwrap().len()
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while queue_len() == 0 {
        assert!(Instant::now() < deadline, "the request never queued");
        std::thread::sleep(Duration::from_millis(50));
    }

    drop(mcp); // kills the shim, its connection closes
    let deadline = Instant::now() + Duration::from_secs(10);
    while queue_len() != 0 {
        assert!(Instant::now() < deadline, "the abandoned request is still waiting");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!pages_on_disk(&env, &root).contains("Never"), "an abandoned request is never applied");
}

// ── Memory (change `add-agent-memory-object`, tasks 3.1–3.2) ─────────────────

#[test]
fn the_memory_index_is_in_the_instructions_and_the_tools_change_memories() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "approve"]);

    // No memory yet.
    let mut mcp = env.mcp("notes", Some("claude"));
    assert!(mcp.instructions.contains("You remember nothing about this vault yet."), "{}", mcp.instructions);

    let hardware = mcp.call_ok("memory_list", json!({}));
    assert_eq!(hardware, json!([]));
    let (is_error, text) =
        mcp.call("memory_create", json!({ "title": "Rule", "description": "d", "kind": "note", "body": "x" }));
    assert!(is_error && text.contains("user, feedback, project, reference"), "{text}");
    let mut ids = Vec::new();
    for (title, kind) in [("Hardware tree", "feedback"), ("Role", "user"), ("Trip plan", "project")] {
        let written = mcp.call_ok(
            "memory_create",
            json!({ "title": title, "description": format!("about {title}"), "kind": kind, "body": "text" }),
        );
        ids.push(written["uuid"].as_str().unwrap().to_string());
    }
    let read = mcp.call_ok("memory_read", json!({ "memory": ids[0] }));
    assert_eq!(read["body"], "text");
    drop(mcp);

    // The next session gets the three in its instructions, grouped by kind.
    let mcp = env.mcp(root.to_str().unwrap(), Some("opencode"));
    let text = &mcp.instructions;
    for (title, id) in ["Hardware tree", "Role", "Trip plan"].iter().zip(&ids) {
        assert!(text.contains(&format!("- {title} — about {title} ({id})")), "{text}");
    }
    let (user, feedback, project) =
        (text.find("user:").unwrap(), text.find("feedback:").unwrap(), text.find("project:").unwrap());
    assert!(user < feedback && feedback < project, "{text}");
}

// ── Databases (spec `agent-database-tools`) ──────────────────────────────────

#[test]
fn an_agent_creates_reads_and_edits_a_database() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut mcp = env.mcp(root.to_str().unwrap(), Some("opencode"));
    let page = mcp.call_ok("page_create", json!({ "title": "Trip" }))["uuid"].as_str().unwrap().to_string();

    let db = mcp.call_ok("database_create", json!({ "title": "Library", "path": "home" }))["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    let listed = mcp.call_ok("database_list", json!({}));
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["uuid"], db.as_str());
    assert_eq!((listed[0]["title"].as_str(), listed[0]["virtualPath"].as_str()), (Some("Library"), Some("home")));
    assert_eq!(listed[0]["tables"], json!(["Table"]));
    // A database is not a page.
    assert_eq!(mcp.call_ok("page_list", json!({})).as_array().unwrap().len(), 1);

    let edit = |mcp: &mut Mcp, edit: Value| mcp.call_ok("database_edit", json!({ "database": db, "edit": edit }));
    edit(&mut mcp, json!({ "kind": "renameTable", "table": "Table", "name": "Books" }));
    edit(&mut mcp, json!({ "kind": "addColumn", "table": "Books", "name": "Year", "type": "number" }));
    let added = edit(&mut mcp, json!({ "kind": "addRow", "table": "Books", "cells": { "Name": "Dune", "Year": "1965" } }));
    let dune = added["rowId"].as_str().unwrap().to_string();
    edit(&mut mcp, json!({ "kind": "addRow", "table": "Books", "cells": { "Name": "Solaris" } }));
    let changed = edit(&mut mcp, json!({ "kind": "updateRow", "table": "Books", "id": dune, "cells": { "Year": "137" } }));
    let books = &changed["database"]["tables"][0];
    assert_eq!(books["name"], "Books");
    assert_eq!(books["columns"][1], json!({ "name": "Year", "type": "number" }));

    let read = mcp.call_ok("database_read", json!({ "database": db }));
    let table = &read["tables"][0];
    let row = table["ids"].as_array().unwrap().iter().position(|id| id == dune.as_str()).unwrap();
    assert_eq!(table["rows"][row], json!(["Dune", "137"]), "{read}");
    assert_eq!(table["rows"].as_array().unwrap().len(), 2);

    // A value that does not fit, an unknown kind and a page are refused, and nothing changes.
    let (is_error, text) = mcp.call(
        "database_edit",
        json!({ "database": db, "edit": { "kind": "addRow", "table": "Books", "cells": { "Year": "soon" } } }),
    );
    assert!(is_error && text.contains("a number"), "{text}");
    let (is_error, text) = mcp.call("database_edit", json!({ "database": db, "edit": { "kind": "addSheet" } }));
    assert!(is_error && text.contains("not a database edit") && text.contains("addRow"), "{text}");
    let (is_error, text) = mcp.call("database_read", json!({ "database": page }));
    assert!(is_error && text.contains("not a database"), "{text}");
    let read = mcp.call_ok("database_read", json!({ "database": db }));
    assert_eq!(read["tables"][0]["rows"].as_array().unwrap().len(), 2);

    // page_delete trashes it and page_restore brings it back with its rows.
    mcp.call_ok("page_delete", json!({ "page": db }));
    assert_eq!(mcp.call_ok("database_list", json!({})).as_array().unwrap().len(), 0);
    mcp.call_ok("page_restore", json!({ "page": db }));
    let read = mcp.call_ok("database_read", json!({ "database": db }));
    assert_eq!(read["tables"][0]["rows"].as_array().unwrap().len(), 2, "{read}");
}

// ── Canvases (spec `agent-canvas-tools`) ────────────────────────────────────

#[test]
fn an_agent_creates_reads_and_edits_a_canvas() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "auto"]);
    let mut mcp = env.mcp(root.to_str().unwrap(), Some("opencode"));
    let ann = mcp.call_ok("page_create", json!({ "title": "Ann" }))["uuid"].as_str().unwrap().to_string();
    let book = mcp.call_ok("page_create", json!({ "title": "Book" }))["uuid"].as_str().unwrap().to_string();

    let map = mcp.call_ok("canvas_create", json!({ "title": "Map", "path": "projects" }))["uuid"]
        .as_str()
        .unwrap()
        .to_string();
    let listed = mcp.call_ok("canvas_list", json!({}));
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["uuid"], map.as_str());
    assert_eq!((listed[0]["title"].as_str(), listed[0]["virtualPath"].as_str()), (Some("Map"), Some("projects")));
    assert_eq!((listed[0]["nodes"].as_u64(), listed[0]["edges"].as_u64()), (Some(0), Some(0)));
    // A canvas is not a page.
    assert_eq!(mcp.call_ok("page_list", json!({})).as_array().unwrap().len(), 2);

    // A small map in one call: two cards and a labelled edge without an id.
    let card = |id: &str, uuid: &str, x: i64| {
        json!({ "id": id, "type": "file", "file": format!("cerbo:///{uuid}"), "x": x, "y": 0, "width": 137, "height": 60 })
    };
    let empty = mcp.call_ok("canvas_read", json!({ "canvas": map }));
    let version = empty["version"].as_str().unwrap().to_string();
    let edited = mcp.call_ok(
        "canvas_edit",
        json!({ "canvas": map, "base_version": version, "operations": [
            { "kind": "addNode", "node": card("ann", &ann, 0) },
            { "kind": "addNode", "node": card("book", &book, 300) },
            { "kind": "addEdge", "edge": { "fromNode": "book", "toNode": "ann", "label": "schema:author" } },
        ] }),
    );
    let added = edited["added"].as_array().unwrap();
    assert_eq!(added.len(), 3, "{edited}");
    assert_eq!((added[0].as_str(), added[1].as_str()), (Some("ann"), Some("book")));
    let edge = added[2].as_str().unwrap().to_string();
    assert_eq!(edge.len(), 16, "a generated id: {edge}");
    assert_eq!((edited["nodes"].as_u64(), edited["edges"].as_u64()), (Some(2), Some(1)), "{edited}");

    // Read back: each file card with its object's title.
    let read = mcp.call_ok("canvas_read", json!({ "canvas": map }));
    assert_eq!(read["title"], "Map");
    let nodes = read["nodes"].as_array().unwrap();
    let ann_card = nodes.iter().find(|n| n["id"] == "ann").unwrap();
    assert_eq!(ann_card["file"], format!("cerbo:///{ann}").as_str());
    assert_eq!(ann_card["objectTitle"], "Ann", "{read}");
    assert_eq!(read["edges"][0]["id"], edge.as_str());
    assert_eq!(read["edges"][0]["label"], "schema:author");
    let version = read["version"].as_str().unwrap().to_string();

    // The cards are links of the canvas and the labelled edge is a triple.
    let back = mcp.call_ok("page_backlinks", json!({ "page": ann }));
    assert!(back.as_array().unwrap().iter().any(|b| b["uuid"] == map.as_str()), "{back}");
    let found = mcp.call_ok("sparql_query", json!({ "query": "SELECT ?b ?a WHERE { ?b schema:author ?a }" }));
    let found = found.to_string();
    assert!(found.contains(&book) && found.contains(&ann), "{found}");

    // A stale base_version is refused.
    let (is_error, text) = mcp.call(
        "canvas_edit",
        json!({ "canvas": map, "base_version": empty["version"], "operations": [{ "kind": "removeEdge", "id": edge }] }),
    );
    assert!(is_error && text.contains("changed since it was read"), "{text}");

    // One bad operation of three: the error names it and nothing changes.
    let (is_error, text) = mcp.call(
        "canvas_edit",
        json!({ "canvas": map, "operations": [
            { "kind": "updateNode", "id": "ann", "fields": { "x": 137 } },
            { "kind": "removeNode", "id": "ghost" },
            { "kind": "addNode", "node": { "type": "text", "text": "Note", "x": 0, "y": 137, "width": 137, "height": 60 } },
        ] }),
    );
    assert!(is_error && text.contains("operations[1] (removeNode)"), "{text}");
    let (is_error, text) =
        mcp.call("canvas_edit", json!({ "canvas": map, "operations": [{ "kind": "addCard", "id": "x" }] }));
    assert!(is_error && text.contains("operations[0] is not a canvas operation"), "{text}");
    let unchanged = mcp.call_ok("canvas_read", json!({ "canvas": map }));
    assert_eq!(unchanged["version"], version.as_str(), "{unchanged}");

    // A note is not a canvas.
    let (is_error, text) = mcp.call("canvas_read", json!({ "canvas": ann }));
    assert!(is_error && text.contains("is a note, not a canvas"), "{text}");

    // page_delete trashes it and page_restore brings it back with its cards.
    mcp.call_ok("page_delete", json!({ "page": map }));
    assert_eq!(mcp.call_ok("canvas_list", json!({})).as_array().unwrap().len(), 0);
    mcp.call_ok("page_restore", json!({ "page": map }));
    let read = mcp.call_ok("canvas_read", json!({ "canvas": map }));
    assert_eq!((read["nodes"].as_array().unwrap().len(), read["edges"].as_array().unwrap().len()), (2, 1), "{read}");
}

#[test]
fn approve_mode_shows_a_canvas_edit_in_counts_and_applies_it_after_approval() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let ctx = CerboContext { config_dir: root.to_path_buf(), cache_dir: env.ctx.cache_dir.clone() };
    let map = cerbo_core::canvas::canvas_create(&ctx, "Map", None).unwrap();
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "approve"]);
    let mut mcp = env.mcp("notes", Some("opencode"));

    let text = |id: &str| json!({ "id": id, "type": "text", "text": id, "x": 0, "y": 0, "width": 137, "height": 60 });
    let call = mcp.start_call(
        "canvas_edit",
        json!({ "canvas": map, "operations": [
            { "kind": "addNode", "node": text("a") },
            { "kind": "addNode", "node": text("b") },
            { "kind": "addEdge", "edge": { "fromNode": "a", "toNode": "b" } },
        ] }),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let pending = loop {
        let list: Value = serde_json::from_str(&env.cerbo_ok(&["approvals", "list", "--json"])).unwrap();
        if let Some(first) = list.as_array().and_then(|l| l.first()) {
            break first.clone();
        }
        assert!(Instant::now() < deadline, "the request never showed up");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(pending["summary"], "Change the canvas \"Map\": add 2 nodes and 1 edge", "{pending}");
    assert_eq!(pending["action"], "canvas_edit", "{pending}");
    let before = cerbo_core::canvas::canvas_read(&ctx, &map).unwrap();
    assert!(before.canvas.nodes.is_empty(), "nothing is written before approval");

    env.cerbo_ok(&["approvals", "approve", &pending["id"].to_string()]);
    let (is_error, text) = mcp.finish(call);
    assert!(!is_error, "{text}");
    let after = cerbo_core::canvas::canvas_read(&ctx, &map).unwrap();
    assert_eq!((after.canvas.nodes.len(), after.canvas.edges.len()), (2, 1));
}

#[test]
fn approve_mode_shows_a_database_edit_in_words_and_applies_it_after_approval() {
    let env = Env::new();
    let (_id, root) = env.add_vault("notes");
    let ctx = CerboContext { config_dir: root.to_path_buf(), cache_dir: env.ctx.cache_dir.clone() };
    let db = cerbo_core::database_edit::database_create(&ctx, "Library", None).unwrap();
    let _daemon = env.start_daemon();
    env.cerbo_ok(&["vault", "agent", "notes", "approve"]);
    let mut mcp = env.mcp("notes", Some("opencode"));

    let call = mcp.start_call(
        "database_edit",
        json!({ "database": db, "edit": { "kind": "addRow", "table": "Table", "cells": { "Name": "Dune" } } }),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let pending = loop {
        let list: Value = serde_json::from_str(&env.cerbo_ok(&["approvals", "list", "--json"])).unwrap();
        if let Some(first) = list.as_array().and_then(|l| l.first()) {
            break first.clone();
        }
        assert!(Instant::now() < deadline, "the request never showed up");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(pending["summary"], "Add a row to \"Table\" in \"Library\": Name = Dune", "{pending}");
    let before = cerbo_core::database::database_read(&ctx, &db).unwrap();
    assert!(before.tables[0].rows.is_empty(), "nothing is written before approval");

    env.cerbo_ok(&["approvals", "approve", &pending["id"].to_string()]);
    let (is_error, text) = mcp.finish(call);
    assert!(!is_error, "{text}");
    let after = cerbo_core::database::database_read(&ctx, &db).unwrap();
    assert_eq!(after.tables[0].rows, vec![vec!["Dune".to_string()]]);
}
