//! Agilo's ACP side: `initialize`, `session/new`, `session/prompt` and
//! `session/cancel` over JSON-RPC lines (design D1, D2, D6).
//!
//! Everything that waits (the API, a tool call) runs on a worker thread and
//! reports into the same channel as the client's lines, so a
//! `session/cancel` is seen at once; a worker whose turn was cancelled is
//! left to finish and its reports are dropped by their turn number.

use std::sync::Arc;
use super::mcp::{CallResult, Connector, McpHost, Spawn};
use super::openai::{Client, ModelInfo, Reply};
use super::choices;
use super::prompt;
use cerbo_core::agilo::AgiloSettings;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};

/// The most model requests one prompt may make.
pub const MAX_ROUNDS: usize = 25;

/// What reaches the agent's loop.
pub enum Input {
    /// A line from the client.
    Line(String),
    /// The client closed stdin.
    Closed,
    /// A piece of the model's text, of turn `turn`.
    Text { turn: u64, text: String },
    /// The model's whole answer.
    Reply { turn: u64, result: Result<Reply, String> },
    /// A tool call's result.
    Tool { turn: u64, result: CallResult },
}

struct Session {
    cwd: PathBuf,
    mcp_entries: Vec<Value>,
    mcp: Option<McpHost>,
    messages: Vec<Value>,
    /// The model of this session (the settings' unless changed).
    model: String,
    /// The effort asked for; `None`: the model's default.
    effort: Option<String>,
}

/// How a wait during a turn ended.
enum Wait<T> {
    Got(T),
    Cancelled,
    /// The client closed its side: stop at once.
    Closed,
}

pub struct Agent<W: FnMut(&Value)> {
    settings: Result<AgiloSettings, String>,
    rx: Receiver<Input>,
    tx: Sender<Input>,
    out: W,
    sessions: HashMap<String, Session>,
    created: u64,
    turn: u64,
    /// The client closed its side during a turn.
    closed: bool,
    /// How the session's MCP servers are started.
    connector: Arc<dyn Connector>,
    /// The API's models, asked once, with the first session.
    models: Option<Vec<ModelInfo>>,
}

fn ok(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn err(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

impl<W: FnMut(&Value)> Agent<W> {
    /// `settings` is what was read from `agilo.toml`, or why it could not be.
    pub fn new(settings: Result<AgiloSettings, String>, rx: Receiver<Input>, tx: Sender<Input>, out: W) -> Self {
        Self { settings, rx, tx, out, sessions: HashMap::new(), created: 0, turn: 0, closed: false, connector: Arc::new(Spawn), models: None }
    }

    /// Start the MCP servers with `connector` instead of as children.
    pub fn with_connector(mut self, connector: Arc<dyn Connector>) -> Self {
        self.connector = connector;
        self
    }

    /// Serve until the client closes its side. Returns then, also in the
    /// middle of a turn: in-process (Android) there is no process to end.
    pub fn run(&mut self) {
        while let Ok(input) = self.rx.recv() {
            match input {
                Input::Line(line) => {
                    if let Some(msg) = self.parse(&line) {
                        self.handle(msg);
                    }
                    if self.closed {
                        return;
                    }
                }
                Input::Closed => return,
                // Reports of a cancelled turn.
                Input::Text { .. } | Input::Reply { .. } | Input::Tool { .. } => {}
            }
        }
    }

    fn parse(&mut self, line: &str) -> Option<Value> {
        match serde_json::from_str::<Value>(line) {
            Ok(v) => Some(v),
            Err(e) => {
                eprintln!("cerbo-agilo: not JSON from the client: {e}");
                None
            }
        }
    }

    fn send(&mut self, v: &Value) {
        (self.out)(v);
    }

    fn update(&mut self, sid: &str, update: Value) {
        let msg = json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": update}});
        self.send(&msg);
    }

    fn say(&mut self, sid: &str, text: &str) {
        self.update(sid, json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}));
    }

    fn handle(&mut self, msg: Value) {
        let Some(method) = msg.get("method").and_then(Value::as_str).map(str::to_string) else { return };
        // Notifications: only a cancel matters, and only during a turn.
        let Some(id) = msg.get("id").cloned() else { return };
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match method.as_str() {
            "initialize" => {
                let result = json!({
                    "protocolVersion": 1,
                    "agentCapabilities": {
                        "loadSession": false,
                        "promptCapabilities": {"image": false, "audio": false, "embeddedContext": true},
                        "mcpCapabilities": {"http": false, "sse": false},
                    },
                    "agentInfo": {"name": "cerbo-agilo", "title": "Agilo", "version": env!("CARGO_PKG_VERSION")},
                    "authMethods": [],
                });
                self.send(&ok(&id, result));
            }
            "session/new" => {
                if let Err(e) = &self.settings {
                    let e = e.clone();
                    self.send(&err(&id, -32603, &e));
                    return;
                }
                self.created += 1;
                let sid = format!("agilo-{}-{}", std::process::id(), self.created);
                let cwd = PathBuf::from(params.get("cwd").and_then(Value::as_str).unwrap_or("."));
                let mcp_entries = params.get("mcpServers").and_then(Value::as_array).cloned().unwrap_or_default();
                let settings = self.settings.clone().expect("checked");
                let models = self.models.get_or_insert_with(|| choices::fetch_models(&settings.base_url, settings.api_key.as_deref()));
                let options = choices::config_options(models, &settings.model, None);
                self.sessions.insert(
                    sid.clone(),
                    Session { cwd, mcp_entries, mcp: None, messages: Vec::new(), model: settings.model.clone(), effort: None },
                );
                self.send(&ok(&id, json!({"sessionId": sid, "configOptions": options})));
            }
            "session/set_config_option" => self.set_config_option(id, params),
            "session/prompt" => self.prompt(id, params),
            _ => self.send(&err(&id, -32601, "Method not found")),
        }
    }

    /// `session/set_config_option`: the model or effort of one session.
    fn set_config_option(&mut self, id: Value, params: Value) {
        let sid = params.get("sessionId").and_then(Value::as_str).unwrap_or_default();
        let config = params.get("configId").and_then(Value::as_str).unwrap_or_default();
        let Some(value) = params.get("value").and_then(Value::as_str).map(str::to_string) else {
            self.send(&err(&id, -32602, "value must be a string"));
            return;
        };
        let models = self.models.clone().unwrap_or_default();
        let Some(session) = self.sessions.get_mut(sid) else {
            self.send(&err(&id, -32602, &format!("unknown session {sid}")));
            return;
        };
        match config {
            choices::MODEL_ID if !value.trim().is_empty() => {
                session.model = value;
                // The effort levels follow the model: one it lacks goes back to the default.
                if session.effort.as_ref().is_some_and(|e| !choices::effort_levels(&models, &session.model).contains(e)) {
                    session.effort = None;
                }
            }
            choices::EFFORT_ID if value == choices::DEFAULT_EFFORT => session.effort = None,
            choices::EFFORT_ID if choices::effort_levels(&models, &session.model).contains(&value) => session.effort = Some(value),
            _ => {
                self.send(&err(&id, -32602, &format!("Agilo has no value {value} for {config}")));
                return;
            }
        }
        let options = choices::config_options(&models, &session.model, session.effort.as_deref());
        self.send(&ok(&id, json!({"configOptions": options})));
    }

    /// Wait for the report of `turn` that `pick` accepts; answer what else
    /// comes meanwhile.
    fn wait<T>(&mut self, sid: &str, turn: u64, mut pick: impl FnMut(Input) -> Result<T, Option<String>>) -> Wait<T> {
        loop {
            let Ok(input) = self.rx.recv() else { return Wait::Closed };
            let input = match input {
                Input::Line(line) => {
                    let Some(msg) = self.parse(&line) else { continue };
                    let method = msg.get("method").and_then(Value::as_str).unwrap_or_default();
                    if method == "session/cancel" {
                        if msg.pointer("/params/sessionId").and_then(Value::as_str).is_none_or(|s| s == sid) {
                            return Wait::Cancelled;
                        }
                        continue;
                    }
                    if let (Some(id), false) = (msg.get("id"), method.is_empty()) {
                        let reply = err(id, -32603, "busy: a turn is running");
                        self.send(&reply);
                    }
                    continue;
                }
                Input::Closed => return Wait::Closed,
                Input::Text { turn: t, .. } | Input::Reply { turn: t, .. } | Input::Tool { turn: t, .. } if t != turn => continue,
                other => other,
            };
            match pick(input) {
                Ok(value) => return Wait::Got(value),
                Err(Some(text)) => self.say(sid, &text),
                Err(None) => {}
            }
        }
    }

    fn prompt(&mut self, id: Value, params: Value) {
        let sid = params.get("sessionId").and_then(Value::as_str).unwrap_or_default().to_string();
        if !self.sessions.contains_key(&sid) {
            self.send(&err(&id, -32602, &format!("unknown session {sid}")));
            return;
        }
        let settings = match &self.settings {
            Ok(s) => s.clone(),
            Err(e) => {
                let e = e.clone();
                self.send(&err(&id, -32603, &e));
                return;
            }
        };
        let blocks = params.get("prompt").and_then(Value::as_array).cloned().unwrap_or_default();
        let text = prompt::prompt_text(&blocks);
        let reason = self.turn_loop(&sid, &settings, text);
        self.send(&ok(&id, json!({"stopReason": reason})));
    }

    /// One prompt: ask, run the tools, ask again. Returns the stop reason.
    fn turn_loop(&mut self, sid: &str, settings: &AgiloSettings, text: String) -> &'static str {
        self.turn += 1;
        let turn = self.turn;
        // The MCP servers start with the first prompt of the session.
        let session = self.sessions.get_mut(sid).expect("checked");
        if session.mcp.is_none() {
            let host = McpHost::start_with(&session.mcp_entries, self.connector.as_ref());
            let problems = host.problems.clone();
            session.mcp = Some(host);
            for p in problems {
                self.say(sid, &format!("(Agilo could not start the MCP server {p})\n\n"));
            }
        }
        let session = self.sessions.get_mut(sid).expect("checked");
        let system = json!({"role": "system", "content": prompt::system_prompt(&session.cwd)});
        session.messages.push(json!({"role": "user", "content": text}));
        let tools = session.mcp.as_ref().map(McpHost::definitions).unwrap_or_default();
        let client = Client::new(&settings.base_url, &session.model, settings.api_key.as_deref()).with_effort(session.effort.as_deref());

        for _round in 0..MAX_ROUNDS {
            let mut messages = vec![system.clone()];
            messages.extend(self.sessions[sid].messages.iter().cloned());
            let tx = self.tx.clone();
            let (worker_client, worker_tools) = (client.clone(), tools.clone());
            std::thread::spawn(move || {
                let text_tx = tx.clone();
                let result = worker_client.complete(&messages, &worker_tools, &mut |t| {
                    let _ = text_tx.send(Input::Text { turn, text: t.to_string() });
                });
                let _ = tx.send(Input::Reply { turn, result });
            });
            let reply = match self.wait(sid, turn, |input| match input {
                Input::Text { text, .. } => Err(Some(text)),
                Input::Reply { result, .. } => Ok(result),
                _ => Err(None),
            }) {
                Wait::Cancelled => return "cancelled",
                Wait::Closed => {
                    self.closed = true;
                    return "cancelled";
                }
                Wait::Got(Err(e)) => {
                    self.say(sid, &format!("Agilo could not get an answer: {e}"));
                    return "end_turn";
                }
                Wait::Got(Ok(reply)) => reply,
            };
            self.sessions.get_mut(sid).expect("checked").messages.push(reply.message());
            if reply.tool_calls.is_empty() {
                return if reply.finish_reason.as_deref() == Some("length") { "max_tokens" } else { "end_turn" };
            }
            let mut cancelled = false;
            for call in &reply.tool_calls {
                let result = if cancelled {
                    CallResult { text: "Cancelled by the person.".into(), failed: true, raw: Value::Null }
                } else {
                    match self.run_tool(sid, turn, call) {
                        Some(result) => result,
                        None if self.closed => return "cancelled",
                        None => {
                            cancelled = true;
                            CallResult { text: "Cancelled by the person.".into(), failed: true, raw: Value::Null }
                        }
                    }
                };
                // Every tool call of the answer needs its result, or the next
                // request is refused.
                self.sessions.get_mut(sid).expect("checked").messages.push(json!({"role": "tool", "tool_call_id": call.id, "content": result.text}));
            }
            if cancelled {
                return "cancelled";
            }
        }
        self.say(sid, &format!("\n\nAgilo stopped: the model still wanted tools after {MAX_ROUNDS} rounds."));
        "max_turn_requests"
    }

    /// Run one tool call; `None` when the turn was cancelled meanwhile.
    fn run_tool(&mut self, sid: &str, turn: u64, call: &super::openai::ToolCall) -> Option<CallResult> {
        let arguments: Value = if call.arguments.trim().is_empty() {
            json!({})
        } else {
            match serde_json::from_str(&call.arguments) {
                Ok(v) => v,
                Err(e) => {
                    return Some(CallResult { text: format!("The arguments are not valid JSON: {e}"), failed: true, raw: Value::Null });
                }
            }
        };
        let host = self.sessions[sid].mcp.as_ref();
        let found = host.and_then(|h| h.find(&call.name).map(|t| (t.clone(), h.caller(t))));
        let Some((tool, Some(caller))) = found else {
            return Some(CallResult { text: format!("There is no tool named {}.", call.name), failed: true, raw: Value::Null });
        };
        let title = format!("mcp__{}__{}", tool.server, tool.tool);
        self.update(
            sid,
            json!({"sessionUpdate": "tool_call", "toolCallId": call.id, "title": title, "kind": "other", "status": "in_progress", "rawInput": arguments}),
        );
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = caller.call(arguments);
            let _ = tx.send(Input::Tool { turn, result });
        });
        let result = match self.wait(sid, turn, |input| match input {
            Input::Tool { result, .. } => Ok(result),
            _ => Err(None),
        }) {
            Wait::Cancelled => {
                self.update(sid, json!({"sessionUpdate": "tool_call_update", "toolCallId": call.id, "status": "failed"}));
                return None;
            }
            Wait::Closed => {
                self.closed = true;
                return None;
            }
            Wait::Got(result) => result,
        };
        self.update(
            sid,
            json!({"sessionUpdate": "tool_call_update", "toolCallId": call.id, "status": if result.failed { "failed" } else { "completed" },
                   "content": [{"type": "content", "content": {"type": "text", "text": result.text}}], "rawOutput": result.raw}),
        );
        Some(result)
    }
}
