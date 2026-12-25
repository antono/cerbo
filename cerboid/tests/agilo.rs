//! Agilo, the built-in agent, in a real daemon (in this process) against a
//! mock OpenAI-compatible server on 127.0.0.1. Its MCP server is the fake
//! agent's `mcp-echo` standing in for `cerbo mcp`: a shell script given to
//! the daemon as `CERBO_BIN`. No sandbox here (`sandbox = "none"`).

#![cfg(unix)]

use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{AgentInfo, AgentKind, Call, ClientKind, Event, SessionEventBody, SessionInfo, SessionState};
use cerbo_core::semantic::{LazyEmbedder, MockEmbedder};
use cerbo_core::CerboContext;
use cerboid::agents::HostEnv;
use cerboid::sessions::Settings;
use cerboid::{Config, Running};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const AGILO: &str = env!("CARGO_BIN_EXE_cerbo-agilo");
const FAKE: &str = env!("CARGO_BIN_EXE_fake-acp-agent");

/// What the mock API received: the headers (lower-cased) and the JSON body.
#[derive(Debug, Clone)]
struct Received {
    headers: String,
    body: Value,
}

/// The models every mock API lists (`GET /models`, not logged).
const MODELS: &str = r#"{"data":[{"id":"m137","name":"M 137"},{"id":"think-137","name":"Think 137","reasoning":{"supported_efforts":["none","low","high"]},"architecture":{"input_modalities":["text"]}}]}"#;

/// A mock Chat Completions API: the i-th request gets `answers[i]` (the last
/// one repeats), `(status, content type, body)`. `GET /models` answers
/// [`MODELS`] and is neither counted nor logged.
fn mock_api(answers: Vec<(u16, &'static str, String)>) -> (String, Arc<Mutex<Vec<Received>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        let mut n = 0;
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap_or(0);
            if request_line.starts_with("GET ") && request_line.contains("/models") {
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", MODELS.len());
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(MODELS.as_bytes());
                continue;
            }
            let mut headers = String::new();
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                let lower = line.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap_or(0);
                }
                headers.push_str(&lower);
            }
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body).unwrap();
            log.lock().unwrap().push(Received { headers, body: serde_json::from_slice(&body).unwrap_or(Value::Null) });
            let (status, kind, text) = answers[n.min(answers.len() - 1)].clone();
            n += 1;
            let head = format!("HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", text.len());
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(text.as_bytes());
        }
    });
    (url, seen)
}

fn sse(pieces: &[&str]) -> String {
    pieces.iter().map(|p| format!("data: {p}\n\n")).collect::<String>() + "data: [DONE]\n\n"
}

struct Env {
    tmp: tempfile::TempDir,
    ctx: CerboContext,
    paths: DaemonPaths,
}

impl Env {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        let paths = DaemonPaths::in_dir(tmp.path().join("run").join("cerbo"));
        std::fs::create_dir_all(&ctx.config_dir).unwrap();
        std::fs::write(ctx.config_dir.join("agents.toml"), format!("[agent]\nsandbox = \"none\"\nagilo = \"{AGILO}\"\n")).unwrap();
        Env { tmp, ctx, paths }
    }

    /// A `cerbo` that is the echo MCP server, whatever its arguments.
    fn echo_cerbo(&self) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = self.tmp.path().join("echo-cerbo");
        std::fs::write(&path, format!("#!/bin/sh\nexec '{FAKE}' mcp-echo\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn start(&self) -> Running {
        self.start_with(false)
    }

    /// The daemon as on Android: Agilo the only agent, in this process.
    fn start_in_process(&self) -> Running {
        self.start_with(true)
    }

    fn start_with(&self, agilo_in_process: bool) -> Running {
        let mut config = Config::new(self.ctx.clone(), self.paths.clone());
        config.registry_poll = Duration::from_millis(50);
        config.event_quiet = Duration::from_millis(30);
        config.approval_timeout = Some(Duration::from_secs(30));
        config.embedder = Arc::new(|_| {
            let dim = cerbo_core::semantic::Embedder::dim(&MockEmbedder::default());
            LazyEmbedder::new(dim, || Ok(Box::new(MockEmbedder::default())))
        });
        config.agents = Settings {
            host: HostEnv { path: Some("/nonexistent".into()), home: Some(self.tmp.path().join("home")), xdg_data_home: Some(self.tmp.path().join("data")), ..Default::default() },
            bwrap_env: None,
            cerbo_bin_env: Some(self.echo_cerbo().into()),
            current_exe: None,
            sockets_dir: self.paths.dir.join("sessions"),
            feed_cap: cerboid::sessions::store::FEED_CAP_BYTES,
            agilo_in_process,
        };
        cerboid::spawn(config).unwrap().expect("no other daemon runs")
    }

    fn client(&self) -> Client {
        Client::connect(&self.paths.socket, ClientKind::Cli, Some("test")).unwrap()
    }

    fn add_vault(&self) -> (String, PathBuf) {
        let path = self.tmp.path().join("vaults").join("notes.cerbo");
        let (vault, _) = cerbo_core::vault::vault_create(&self.ctx, &path, "notes".to_string(), false).unwrap();
        (vault.id, vault.path)
    }

    fn set_up(&self, url: &str) {
        cerbo_core::agilo::save(&self.ctx.config_dir, url, "m137", Some("sk-137"), false).unwrap();
    }
}

fn agents(client: &mut Client) -> Vec<AgentInfo> {
    serde_json::from_value(client.call(Call::AgentList {}).unwrap()).unwrap()
}

/// Start an Agilo session and wait until it is idle.
fn session(client: &mut Client, vault: &str) -> SessionInfo {
    let value = client.call(Call::SessionCreate { vault: vault.into(), agent: AgentKind::Agilo, resume_from: None, ephemeral: true, text_only: false }).unwrap();
    let id = serde_json::from_value::<SessionInfo>(value).unwrap().id;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let list: Vec<SessionInfo> = serde_json::from_value(client.call(Call::SessionList { vault: None }).unwrap()).unwrap();
        let info = list.into_iter().find(|s| s.id == id).unwrap();
        if info.state != SessionState::Starting {
            return info;
        }
        assert!(Instant::now() < deadline, "the session never left starting");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Send `text` and collect the session's events until the turn ends.
fn turn(viewer: &mut Client, person: &mut Client, session: &str, text: &str) -> Vec<SessionEventBody> {
    turn_with(viewer, person, session, text, Vec::new())
}

/// Send `text` with `files` and collect the session's events until the turn ends.
fn turn_with(viewer: &mut Client, person: &mut Client, session: &str, text: &str, files: Vec<cerbo_core::rpc::MessageFile>) -> Vec<SessionEventBody> {
    person.call(Call::SessionSend { session: session.into(), text: text.into(), context: vec![], open: None, attachments: files }).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        if let Some(Event::Session { session: s, event, .. }) = viewer.next_event(Duration::from_millis(200)).unwrap()
            && s == session
        {
            let done = matches!(event.body, SessionEventBody::TurnEnded { .. });
            seen.push(event.body);
            if done {
                return seen;
            }
        }
    }
    panic!("the turn did not end: {seen:?}");
}

fn texts(events: &[SessionEventBody]) -> String {
    events.iter().filter_map(|e| if let SessionEventBody::AgentText { text } = e { Some(text.as_str()) } else { None }).collect()
}

fn viewer(env: &Env) -> Client {
    let mut client = env.client();
    client.call(Call::Subscribe { vault: None, remote_changes: false }).unwrap();
    client
}

#[test]
fn agilo_is_listed_and_logs_in_with_its_settings() {
    let env = Env::new();
    let _daemon = env.start();
    let mut client = env.client();
    let agilo = agents(&mut client).into_iter().find(|a| a.agent == AgentKind::Agilo).unwrap();
    assert!(agilo.available, "{agilo:?}");
    assert_eq!(agilo.logged_in, Some(false));
    env.set_up("http://127.0.0.1:9/v1");
    let agilo = agents(&mut client).into_iter().find(|a| a.agent == AgentKind::Agilo).unwrap();
    assert_eq!(agilo.logged_in, Some(true));
}

#[test]
fn agilo_answers_and_runs_the_tools_of_the_session() {
    let env = Env::new();
    let (vault, root) = env.add_vault();
    std::fs::write(root.join("AGENTS.md"), "Always answer in 137 words.\n").unwrap();
    let call = r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"cerbo__echo","arguments":"{\"page\":"}}]}}]}"#;
    let more = r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"a\"}"}}]},"finish_reason":"tool_calls"}]}"#;
    let (url, seen) = mock_api(vec![
        (200, "text/event-stream", sse(&[call, more])),
        (200, "text/event-stream", sse(&[r#"{"choices":[{"delta":{"content":"The vault "}}]}"#, r#"{"choices":[{"delta":{"content":"has pages."},"finish_reason":"stop"}]}"#])),
    ]);
    env.set_up(&url);
    let _daemon = env.start();
    let mut person = env.client();
    let mut viewer = viewer(&env);
    let info = session(&mut person, &vault);
    assert_eq!(info.state, SessionState::Idle, "{info:?}");
    assert_eq!(info.agent, AgentKind::Agilo);

    let events = turn(&mut viewer, &mut person, &info.id, "Which pages are there?");
    assert_eq!(texts(&events), "The vault has pages.", "{events:?}");
    assert!(events.iter().any(|e| matches!(e, SessionEventBody::ToolCall { title, .. } if title == "mcp__cerbo__echo")), "{events:?}");
    assert!(events.iter().any(|e| matches!(e, SessionEventBody::TurnEnded { stop_reason } if stop_reason == "end_turn")));

    let log = seen.lock().unwrap().clone();
    assert_eq!(log.len(), 2, "{log:?}");
    let first = &log[0];
    assert!(first.headers.contains("authorization: bearer sk-137"), "{}", first.headers);
    assert_eq!(first.body["model"], "m137");
    assert_eq!(first.body["stream"], true);
    let system = first.body["messages"][0]["content"].as_str().unwrap();
    assert!(system.starts_with("You are Agilo") && system.contains("Always answer in 137 words."), "{system}");
    assert_eq!(first.body["messages"][1], json!({"role": "user", "content": "Which pages are there?"}));
    let tools: Vec<&str> = first.body["tools"].as_array().unwrap().iter().filter_map(|t| t["function"]["name"].as_str()).collect();
    assert_eq!(tools, ["cerbo__echo", "cerbo__fail"]);
    let messages = log[1].body["messages"].as_array().unwrap();
    assert_eq!(messages[2]["tool_calls"][0]["function"]["arguments"], r#"{"page":"a"}"#);
    assert_eq!(messages[3], json!({"role": "tool", "tool_call_id": "call_1", "content": r#"echo[]:{"page":"a"}"#}));

    // The next prompt continues the conversation.
    turn(&mut viewer, &mut person, &info.id, "Thanks");
    let log = seen.lock().unwrap().clone();
    let messages = log[2].body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 6, "system, user, call, result, answer, user: {messages:?}");
    assert_eq!(messages[5]["content"], "Thanks");
}

#[test]
fn an_api_error_is_shown_and_the_session_stays_usable() {
    let env = Env::new();
    let (vault, _) = env.add_vault();
    let (url, seen) = mock_api(vec![
        (401, "application/json", r#"{"error":{"message":"Incorrect API key provided"}}"#.to_string()),
        (200, "application/json", r#"{"choices":[{"message":{"role":"assistant","content":"Hello 137"},"finish_reason":"stop"}]}"#.to_string()),
    ]);
    env.set_up(&url);
    let _daemon = env.start();
    let mut person = env.client();
    let mut viewer = viewer(&env);
    let info = session(&mut person, &vault);
    let events = turn(&mut viewer, &mut person, &info.id, "hello");
    let text = texts(&events);
    assert!(text.contains("HTTP 401") && text.contains("Incorrect API key provided"), "{text}");
    // A server that does not stream is understood too.
    let events = turn(&mut viewer, &mut person, &info.id, "again");
    assert_eq!(texts(&events), "Hello 137");
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[test]
fn a_cancel_ends_a_turn_that_waits_for_the_api() {
    let env = Env::new();
    let (vault, _) = env.add_vault();
    // A server that accepts and never answers.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            held.push(stream);
        }
    });
    env.set_up(&url);
    let _daemon = env.start();
    let mut person = env.client();
    let mut viewer = viewer(&env);
    let info = session(&mut person, &vault);
    person.call(Call::SessionSend { session: info.id.clone(), text: "slow".into(), context: vec![], open: None, attachments: Vec::new() }).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    person.call(Call::SessionCancel { session: info.id.clone() }).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "the turn did not end");
        if let Some(Event::Session { session, event, .. }) = viewer.next_event(Duration::from_millis(200)).unwrap()
            && session == info.id
            && let SessionEventBody::TurnEnded { stop_reason } = event.body
        {
            assert_eq!(stop_reason, "cancelled");
            break;
        }
    }
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn agilo_without_settings_cannot_start_a_session() {
    let env = Env::new();
    let (vault, _) = env.add_vault();
    let _daemon = env.start();
    let mut person = env.client();
    let err = person
        .call(Call::SessionCreate { vault, agent: AgentKind::Agilo, resume_from: None, ephemeral: true, text_only: false })
        .unwrap_err();
    assert!(err.message.contains("Agilo"), "{}", err.message);
}

// ── In-process, as on Android (change `add-agilo-android`) ─────────────────────

#[test]
fn in_process_agilo_is_the_only_agent() {
    let env = Env::new();
    let _daemon = env.start_in_process();
    let mut client = env.client();
    let list = agents(&mut client);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].agent, AgentKind::Agilo);
    assert!(list[0].available, "{list:?}");
    assert_eq!(list[0].logged_in, Some(false));
    env.set_up("http://127.0.0.1:9/v1");
    assert_eq!(agents(&mut client)[0].logged_in, Some(true));
}

#[test]
fn in_process_agilo_runs_the_real_vault_tools() {
    let env = Env::new();
    let (vault, _) = env.add_vault();
    let call = r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"cerbo__page_list","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}"#;
    let (url, seen) = mock_api(vec![
        (200, "text/event-stream", sse(&[call])),
        (200, "text/event-stream", sse(&[r#"{"choices":[{"delta":{"content":"One page."},"finish_reason":"stop"}]}"#])),
    ]);
    env.set_up(&url);
    let _daemon = env.start_in_process();
    let mut person = env.client();
    person.call(Call::PageCreate { vault: vault.clone(), title: "Garden 137".into(), content: None, path: None, temporary: false }).unwrap();
    let mut viewer = viewer(&env);
    let info = session(&mut person, &vault);
    assert_eq!(info.state, SessionState::Idle, "{info:?}");

    let events = turn(&mut viewer, &mut person, &info.id, "Which pages are there?");
    assert_eq!(texts(&events), "One page.", "{events:?}");
    assert!(events.iter().any(|e| matches!(e, SessionEventBody::ToolCall { title, .. } if title == "mcp__cerbo__page_list")), "{events:?}");

    let log = seen.lock().unwrap().clone();
    let tools: Vec<&str> = log[0].body["tools"].as_array().unwrap().iter().filter_map(|t| t["function"]["name"].as_str()).collect();
    assert!(tools.contains(&"cerbo__page_read") && tools.contains(&"cerbo__guide"), "{tools:?}");
    let result = log[1].body["messages"][3]["content"].as_str().unwrap();
    assert!(result.contains("Garden 137"), "{result}");

    // Ending the session stops Agilo; the daemon (this process) goes on.
    person.call(Call::SessionEnd { session: info.id.clone() }).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let list: Vec<SessionInfo> = serde_json::from_value(person.call(Call::SessionList { vault: None }).unwrap()).unwrap();
        if list.iter().find(|s| s.id == info.id).is_none_or(|s| s.state == SessionState::Ended) {
            break;
        }
        assert!(Instant::now() < deadline, "the session did not end");
        std::thread::sleep(Duration::from_millis(50));
    }
    let again = session(&mut person, &vault);
    assert_eq!(again.state, SessionState::Idle, "a new session starts after the end: {again:?}");
}

#[test]
fn agilo_offers_its_models_and_sends_the_chosen_effort() {
    use cerbo_core::rpc::{AgentChoice, AgentChoiceKind, AgentOptionsInfo};
    let env = Env::new();
    let (vault, _) = env.add_vault();
    let answer = (200, "application/json", r#"{"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}"#.to_string());
    let (url, seen) = mock_api(vec![answer]);
    env.set_up(&url);
    let _daemon = env.start();
    let mut person = env.client();
    let mut viewer = viewer(&env);

    // The settings list the API's models before any session.
    let options: AgentOptionsInfo = serde_json::from_value(person.call(Call::AgentOptions { agent: AgentKind::Agilo }).unwrap()).unwrap();
    assert!(options.known);
    let ids: Vec<&str> = options.choices[0].values.iter().map(|v| v.value.as_str()).collect();
    assert_eq!(ids, ["m137", "think-137"]);

    let info = session(&mut person, &vault);
    let model = info.choices.iter().find(|c| c.kind == AgentChoiceKind::Model).expect("a model choice");
    assert_eq!(model.current.as_deref(), Some("m137"));
    let set = |person: &mut Client, option: &str, value: &str| -> Vec<AgentChoice> {
        serde_json::from_value(person.call(Call::SessionOptionSet { session: info.id.clone(), option: option.into(), value: value.into() }).unwrap()).unwrap()
    };
    // The effort levels follow the model: think-137 has its own.
    let choices = set(&mut person, "model", "think-137");
    let effort = choices.iter().find(|c| c.kind == AgentChoiceKind::Effort).unwrap();
    assert_eq!(effort.values.iter().map(|v| v.value.as_str()).collect::<Vec<_>>(), ["default", "low", "high"]);
    set(&mut person, "effort", "high");
    turn(&mut viewer, &mut person, &info.id, "think hard");
    let log = seen.lock().unwrap().clone();
    let body = &log.last().unwrap().body;
    assert_eq!(body["model"], "think-137");
    assert_eq!(body["reasoning_effort"], "high", "not OpenRouter: the OpenAI field");

    // Back to the default effort: none is sent.
    set(&mut person, "effort", "default");
    turn(&mut viewer, &mut person, &info.id, "again");
    let log = seen.lock().unwrap().clone();
    assert!(log.last().unwrap().body.get("reasoning_effort").is_none());
}

/// The system message and the user messages of a logged request.
fn request_parts(body: &Value) -> (String, Vec<String>) {
    let messages = body["messages"].as_array().unwrap();
    let system = messages[0]["content"].as_str().unwrap().to_string();
    let users = messages.iter().filter(|m| m["role"] == "user").filter_map(|m| m["content"].as_str().map(str::to_string)).collect();
    (system, users)
}

#[test]
fn agilo_knows_its_soul_its_session_and_a_model_switch() {
    // Change `agilo-identity`.
    let env = Env::new();
    let (vault, _) = env.add_vault();
    let answer = (200, "application/json", r#"{"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1370,"completion_tokens":2}}"#.to_string());
    let (url, seen) = mock_api(vec![answer]);
    env.set_up(&url);
    let _daemon = env.start();
    let mut person = env.client();
    let mut viewer = viewer(&env);
    let info = session(&mut person, &vault);

    let events = turn(&mut viewer, &mut person, &info.id, "who are you?");
    let (system, users) = request_parts(&seen.lock().unwrap()[0].body);
    assert!(system.starts_with("You are Agilo"), "{system}");
    assert!(system.contains("Scientific method and humanism"), "the default soul: {system}");
    assert!(system.contains("Instructions of the MCP server `cerbo`") && system.contains("memory 137"), "the memory index: {system}");
    let facts = &system[system.find("## This session").expect("facts")..];
    assert!(facts.contains("Model: m137") && facts.contains("127.0.0.1") && facts.contains("so far: 0") && facts.contains("Host: "), "{facts}");
    assert_eq!(users, ["who are you?"]);
    // The usage of the answer is reported, with Agilo's estimated parts.
    let usage = events.iter().find_map(|e| if let SessionEventBody::Usage(u) = e { Some(u.clone()) } else { None }).expect("a usage report");
    assert_eq!((usage.used, usage.size, usage.spent, usage.estimated), (1372, None, Some(1372), true));
    assert_eq!(usage.parts.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), ["System prompt", "Tools", "Conversation"]);

    // A switch (and a switch back and forth) is told with the next prompt only.
    let set = |person: &mut Client, value: &str| {
        person.call(Call::SessionOptionSet { session: info.id.clone(), option: "model".into(), value: value.into() }).unwrap();
    };
    set(&mut person, "think-137");
    set(&mut person, "m137");
    set(&mut person, "think-137");
    turn(&mut viewer, &mut person, &info.id, "and now?");
    let (system, users) = request_parts(&seen.lock().unwrap()[1].body);
    assert!(users[1].starts_with("[Cerbo: the person switched this session's model from m137 to think-137"), "{users:?}");
    assert!(users[1].ends_with("and now?"));
    assert!(system.contains("Model: think-137") && system.contains("so far: 1372"), "{system}");
    turn(&mut viewer, &mut person, &info.id, "again");
    let (_, users) = request_parts(&seen.lock().unwrap()[2].body);
    assert_eq!(users[2], "again", "told once");
}

/// Change `agent-sees-host-paths`: Agilo, like every agent, is told the
/// shared host paths and told again when they change.
#[test]
fn agilo_is_told_the_shared_host_paths_when_they_change() {
    let env = Env::new();
    let (vault, _) = env.add_vault();
    let answer = (200, "application/json", r#"{"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}"#.to_string());
    let (url, seen) = mock_api(vec![answer]);
    env.set_up(&url);
    let _daemon = env.start();
    let mut person = env.client();
    let mut viewer = viewer(&env);
    let info = session(&mut person, &vault);

    turn(&mut viewer, &mut person, &info.id, "first");
    let (_, users) = request_parts(&seen.lock().unwrap()[0].body);
    assert_eq!(users, ["first"]);

    cerbo_core::agent::set_host_enabled(&env.ctx, &vault, true).unwrap();
    cerbo_core::agent::add_host_path(&env.ctx, &vault, "/data/in".into(), false).unwrap();
    cerbo_core::agent::add_host_path(&env.ctx, &vault, "/data/out".into(), true).unwrap();
    turn(&mut viewer, &mut person, &info.id, "paths?");
    let (_, users) = request_parts(&seen.lock().unwrap()[1].body);
    let note = users.last().unwrap();
    assert!(note.starts_with("(Cerbo: host access is on"), "{note}");
    assert!(note.contains("/data/in (read only)") && note.contains("/data/out (read and write)"), "{note}");
    assert!(note.ends_with("paths?"), "{note}");

    // Nothing changed: no note on the next prompt.
    turn(&mut viewer, &mut person, &info.id, "again");
    let (_, users) = request_parts(&seen.lock().unwrap()[2].body);
    assert_eq!(users.last().unwrap(), "again");

    // A changed path and turning host access off are told too.
    cerbo_core::agent::add_host_path(&env.ctx, &vault, "/data/reports".into(), false).unwrap();
    turn(&mut viewer, &mut person, &info.id, "more");
    let (_, users) = request_parts(&seen.lock().unwrap()[3].body);
    assert!(users.last().unwrap().contains("/data/reports (read only)"), "{users:?}");
    cerbo_core::agent::set_host_enabled(&env.ctx, &vault, false).unwrap();
    turn(&mut viewer, &mut person, &info.id, "off?");
    let (_, users) = request_parts(&seen.lock().unwrap()[4].body);
    let note = users.last().unwrap();
    assert!(note.contains("host access is now off") && note.ends_with("off?"), "{note}");
}

#[test]
fn a_vaults_soul_replaces_agilos_own() {
    let env = Env::new();
    let (vault, root) = env.add_vault();
    std::fs::write(root.join("SOUL.md"), "You are a terse librarian.\n").unwrap();
    let answer = (200, "application/json", r#"{"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}"#.to_string());
    let (url, seen) = mock_api(vec![answer]);
    env.set_up(&url);
    let _daemon = env.start();
    let mut person = env.client();
    let mut viewer = viewer(&env);
    let info = session(&mut person, &vault);
    turn(&mut viewer, &mut person, &info.id, "hi");
    let (system, _) = request_parts(&seen.lock().unwrap()[0].body);
    assert!(system.contains("You are a terse librarian.") && !system.contains("humanism"), "{system}");
}

#[test]
fn agilo_compacts_the_conversation_near_a_full_window() {
    let env = Env::new();
    let (vault, _) = env.add_vault();
    let full = r#"{"choices":[{"message":{"role":"assistant","content":"first answer"},"finish_reason":"stop"}],"usage":{"prompt_tokens":110000,"completion_tokens":137}}"#;
    let summary = r#"{"choices":[{"message":{"role":"assistant","content":"SUMMARY-137: the person asked about Berlin."},"finish_reason":"stop"}],"usage":{"prompt_tokens":500,"completion_tokens":20}}"#;
    let after = r#"{"choices":[{"message":{"role":"assistant","content":"second answer"},"finish_reason":"stop"}]}"#;
    let (url, seen) = mock_api(vec![
        (200, "application/json", full.to_string()),
        (200, "application/json", summary.to_string()),
        (200, "application/json", after.to_string()),
    ]);
    env.set_up(&url);
    let _daemon = env.start();
    let mut person = env.client();
    let mut viewer = viewer(&env);
    let info = session(&mut person, &vault);
    turn(&mut viewer, &mut person, &info.id, "tell me about Berlin");
    // 110137 of the assumed 128000 is past 80%: the next prompt compacts first.
    let events = turn(&mut viewer, &mut person, &info.id, "and Paris?");
    let said = texts(&events);
    assert!(said.contains("Agilo summarized the earlier conversation") && said.ends_with("second answer"), "{said}");

    let log = seen.lock().unwrap().clone();
    assert_eq!(log.len(), 3, "{log:?}");
    let ask = &log[1].body;
    assert!(ask.get("tools").is_none(), "the summary is asked without tools");
    let (system, users) = request_parts(ask);
    assert!(system.contains("Your context window is nearly full"), "{system}");
    assert!(users[0].contains("Person: tell me about Berlin") && users[0].contains("Agilo: first answer"), "{users:?}");
    let messages = log[2].body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 2, "the summary stands for the earlier messages: {messages:?}");
    let system = messages[0]["content"].as_str().unwrap();
    assert!(system.contains("## Summary of the earlier conversation") && system.contains("SUMMARY-137"), "{system}");
    assert_eq!(messages[1]["content"], "and Paris?");
}

#[test]
fn a_failed_summary_is_told_and_the_conversation_kept() {
    let env = Env::new();
    let (vault, _) = env.add_vault();
    let full = r#"{"choices":[{"message":{"role":"assistant","content":"first"},"finish_reason":"stop"}],"usage":{"prompt_tokens":120000,"completion_tokens":1}}"#;
    let after = r#"{"choices":[{"message":{"role":"assistant","content":"second"},"finish_reason":"stop"}]}"#;
    let (url, seen) = mock_api(vec![
        (200, "application/json", full.to_string()),
        (500, "application/json", r#"{"error":{"message":"overloaded"}}"#.to_string()),
        (200, "application/json", after.to_string()),
    ]);
    env.set_up(&url);
    let _daemon = env.start();
    let mut person = env.client();
    let mut viewer = viewer(&env);
    let info = session(&mut person, &vault);
    turn(&mut viewer, &mut person, &info.id, "one");
    let said = texts(&turn(&mut viewer, &mut person, &info.id, "two"));
    assert!(said.contains("could not summarize") && said.contains("overloaded") && said.ends_with("second"), "{said}");
    let messages = seen.lock().unwrap()[2].body["messages"].as_array().unwrap().clone();
    assert_eq!(messages.len(), 4, "system, one, first, two: {messages:?}");
}

// ── Pictures (change `agent-attachments`) ────────────────────────────────────

fn shot() -> Vec<cerbo_core::rpc::MessageFile> {
    vec![cerbo_core::rpc::MessageFile::from_bytes("shot.png", "image/png", &[137, 80, 78, 71])]
}

/// The parts of the last user message of a logged request: its text and how
/// many pictures it holds.
fn last_user(body: &Value) -> (String, usize) {
    let message = body["messages"].as_array().unwrap().iter().rfind(|m| m["role"] == "user").unwrap();
    match &message["content"] {
        Value::String(text) => (text.clone(), 0),
        Value::Array(parts) => (
            parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
            parts.iter().filter(|p| p["type"] == "image_url" && p["image_url"]["url"] == "data:image/png;base64,iVBORw==").count(),
        ),
        other => panic!("no content: {other}"),
    }
}

#[test]
fn agilo_shows_a_picture_to_the_model_and_falls_back_to_its_link() {
    use cerbo_core::rpc::AgentChoice;
    let env = Env::new();
    let (vault, _) = env.add_vault();
    let ok = (200, "application/json", r#"{"choices":[{"message":{"role":"assistant","content":"a cat"},"finish_reason":"stop"}]}"#.to_string());
    let refused = (400, "application/json", r#"{"error":{"message":"image input is not supported"}}"#.to_string());
    // The list says nothing about m137: the picture goes as an image, the API
    // refuses it, and Agilo asks again with the link.
    let (url, seen) = mock_api(vec![ok.clone(), refused, ok]);
    env.set_up(&url);
    let _daemon = env.start();
    let mut person = env.client();
    let mut viewer = viewer(&env);
    let info = session(&mut person, &vault);

    let events = turn_with(&mut viewer, &mut person, &info.id, "what is this?", shot());
    let log = seen.lock().unwrap().clone();
    assert_eq!(log.len(), 1);
    let (text, pictures) = last_user(&log[0].body);
    assert_eq!(pictures, 1, "{text}");
    assert!(text.starts_with("what is this?\n\nFiles sent with this message, stored outside the vault"), "{text}");
    assert!(text.contains("\n- shot.png (image/png, 4 bytes): "), "the note names the stored file: {text}");
    assert!(text.contains("Attached picture: file://") && text.ends_with("1-shot.png"), "{text}");
    assert_eq!(texts(&events), "a cat");

    let events = turn_with(&mut viewer, &mut person, &info.id, "and this?", shot());
    let log = seen.lock().unwrap().clone();
    assert_eq!(log.len(), 3, "one refused request and one more");
    assert_eq!(last_user(&log[1].body).1, 1);
    let (text, pictures) = last_user(&log[2].body);
    assert_eq!(pictures, 0);
    assert!(text.contains("Attached picture (you cannot see it, only its file): file://") && text.ends_with("2-shot.png"), "{text}");
    assert!(!log[2].body.to_string().contains("image_url"), "the earlier picture went too");
    let said = texts(&events);
    assert!(said.contains("did not take the picture") && said.ends_with("a cat"), "{said}");

    // think-137 lists text only: no picture is tried.
    let _: Vec<AgentChoice> =
        serde_json::from_value(person.call(Call::SessionOptionSet { session: info.id.clone(), option: "model".into(), value: "think-137".into() }).unwrap()).unwrap();
    turn_with(&mut viewer, &mut person, &info.id, "once more", shot());
    let log = seen.lock().unwrap().clone();
    assert_eq!(log.len(), 4);
    let (text, pictures) = last_user(&log[3].body);
    assert_eq!(pictures, 0);
    assert!(text.contains("you cannot see it") && text.ends_with("3-shot.png"), "{text}");
}
