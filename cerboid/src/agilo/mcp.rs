//! The MCP servers of an Agilo session (design D4): started from the stdio
//! entries of `session/new`, their tools offered to the model as functions
//! named `<server>__<tool>`.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long the MCP handshake and `tools/list` may take.
const START_TIMEOUT: Duration = Duration::from_secs(30);
/// How long one tool call may take: a change in `approve` mode waits for a
/// person, up to the daemon's approval timeout (10 minutes by default).
pub const CALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// OpenAI's limit on a function name.
const NAME_MAX: usize = 64;

/// One tool as the model sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    /// The function name offered to the model.
    pub function: String,
    pub server: String,
    pub tool: String,
    pub description: String,
    pub schema: Value,
}

impl Tool {
    /// The entry of the request's `tools`.
    pub fn definition(&self) -> Value {
        let mut schema = self.schema.clone();
        if !schema.is_object() {
            schema = json!({"type": "object", "properties": {}});
        }
        json!({"type": "function", "function": {"name": self.function, "description": self.description, "parameters": schema}})
    }
}

/// A function name for `server`/`tool`: `[A-Za-z0-9_-]` only, at most 64
/// characters, unique among `taken`.
pub fn function_name(server: &str, tool: &str, taken: &[String]) -> String {
    let clean = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect::<String>();
    let base: String = format!("{}__{}", clean(server), clean(tool)).chars().take(NAME_MAX).collect();
    if !taken.contains(&base) {
        return base;
    }
    (2..)
        .map(|n| {
            let suffix = format!("_{n}");
            let head: String = base.chars().take(NAME_MAX - suffix.len()).collect();
            head + &suffix
        })
        .find(|name| !taken.contains(name))
        .expect("an unused name")
}

/// The command of an MCP entry that is served in this process (Agilo on
/// Android): the vault's own server, `cerboid::mcp`.
pub const IN_PROCESS_CERBO: &str = "cerbo:in-process";

/// A started MCP server: lines to write, lines read, and what keeps it alive.
pub struct Pipe {
    pub writer: Box<dyn Write + Send>,
    pub lines: Receiver<String>,
    /// Dropped with the connection: a child to kill, a task to end.
    pub guard: Box<dyn Send>,
}

/// How an MCP entry is started.
pub trait Connector: Send + Sync {
    fn connect(&self, entry: &Value) -> Result<Pipe, String>;
}

/// The usual way: run the entry's command as a child on stdio.
pub struct Spawn;

struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Connector for Spawn {
    fn connect(&self, entry: &Value) -> Result<Pipe, String> {
        let command = entry.get("command").and_then(Value::as_str).ok_or("the entry has no command")?;
        let args: Vec<String> = entry.get("args").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let mut cmd = Command::new(command);
        cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
        for e in entry.get("env").and_then(Value::as_array).into_iter().flatten() {
            if let (Some(k), Some(v)) = (e.get("name").and_then(Value::as_str), e.get("value").and_then(Value::as_str)) {
                cmd.env(k, v);
            }
        }
        let mut child = cmd.spawn().map_err(|e| format!("cannot start {command}: {e}"))?;
        let stdin = child.stdin.take().ok_or("no stdin pipe")?;
        let stdout = child.stdout.take().ok_or("no stdout pipe")?;
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Pipe { writer: Box::new(stdin), lines, guard: Box::new(KillOnDrop(child)) })
    }
}

struct Conn {
    stdin: Box<dyn Write + Send>,
    lines: Receiver<String>,
    next_id: u64,
    _guard: Box<dyn Send>,
    /// What the server said about itself at `initialize` (`instructions`).
    instructions: Option<String>,
}

impl Conn {
    fn start(entry: &Value, connector: &dyn Connector) -> Result<Self, String> {
        let pipe = connector.connect(entry)?;
        let mut conn = Conn { stdin: pipe.writer, lines: pipe.lines, next_id: 0, _guard: pipe.guard, instructions: None };
        let init = conn.request(
            "initialize",
            json!({"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "cerbo-agilo", "version": env!("CARGO_PKG_VERSION")}}),
            START_TIMEOUT,
        )?;
        conn.instructions = init.get("instructions").and_then(Value::as_str).filter(|t| !t.trim().is_empty()).map(str::to_string);
        conn.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(conn)
    }

    fn send(&mut self, msg: &Value) -> Result<(), String> {
        writeln!(self.stdin, "{msg}").and_then(|_| self.stdin.flush()).map_err(|e| format!("writing to the MCP server: {e}"))
    }

    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let line = self.lines.recv_timeout(left).map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => format!("the MCP server did not answer {method} in time"),
                mpsc::RecvTimeoutError::Disconnected => "the MCP server stopped".to_string(),
            })?;
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            // A request of the server's own (ping, roots): answered empty.
            if let (Some(_), Some(req_id)) = (v.get("method"), v.get("id")) {
                let _ = self.send(&json!({"jsonrpc": "2.0", "id": req_id, "result": {}}));
                continue;
            }
            if v.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(e) = v.get("error") {
                let message = e.get("message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| e.to_string());
                return Err(format!("MCP error: {message}"));
            }
            return Ok(v.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

/// The result of a tool call, for the model and for the panel.
#[derive(Debug, Clone, PartialEq)]
pub struct CallResult {
    pub text: String,
    pub failed: bool,
    pub raw: Value,
}

/// The servers of one session.
#[derive(Default)]
pub struct McpHost {
    servers: HashMap<String, Arc<Mutex<Conn>>>,
    pub tools: Vec<Tool>,
    /// Servers that could not be started, with why.
    pub problems: Vec<String>,
    /// Each server's `instructions`, by server name, in start order.
    pub instructions: Vec<(String, String)>,
}

impl McpHost {
    /// Start every stdio entry of `mcpServers` as a child and list its tools.
    pub fn start(entries: &[Value]) -> Self {
        Self::start_with(entries, &Spawn)
    }

    /// [`Self::start`], with entries started by `connector`.
    pub fn start_with(entries: &[Value], connector: &dyn Connector) -> Self {
        let mut host = McpHost::default();
        for entry in entries {
            let name = entry.get("name").and_then(Value::as_str).unwrap_or("mcp").to_string();
            if entry.get("command").is_none() {
                host.problems.push(format!("{name}: only stdio MCP servers are supported"));
                continue;
            }
            let started = Conn::start(entry, connector).and_then(|mut conn| {
                let list = conn.request("tools/list", json!({}), START_TIMEOUT)?;
                Ok((conn, list))
            });
            match started {
                Ok((conn, list)) => {
                    for t in list.get("tools").and_then(Value::as_array).into_iter().flatten() {
                        let Some(tool) = t.get("name").and_then(Value::as_str) else { continue };
                        let taken: Vec<String> = host.tools.iter().map(|t| t.function.clone()).collect();
                        host.tools.push(Tool {
                            function: function_name(&name, tool, &taken),
                            server: name.clone(),
                            tool: tool.to_string(),
                            description: t.get("description").and_then(Value::as_str).unwrap_or_default().to_string(),
                            schema: t.get("inputSchema").cloned().unwrap_or(Value::Null),
                        });
                    }
                    if let Some(text) = conn.instructions.clone() {
                        host.instructions.push((name.clone(), text));
                    }
                    host.servers.insert(name, Arc::new(Mutex::new(conn)));
                }
                Err(e) => host.problems.push(format!("{name}: {e}")),
            }
        }
        host
    }

    /// The `tools` of a request.
    pub fn definitions(&self) -> Vec<Value> {
        self.tools.iter().map(Tool::definition).collect()
    }

    pub fn find(&self, function: &str) -> Option<&Tool> {
        self.tools.iter().find(|t| t.function == function)
    }

    /// A handle to run `tool` on another thread.
    pub fn caller(&self, tool: &Tool) -> Option<Caller> {
        self.servers.get(&tool.server).map(|conn| Caller { conn: Arc::clone(conn), tool: tool.tool.clone() })
    }
}

/// One tool, callable from a worker thread.
pub struct Caller {
    conn: Arc<Mutex<Conn>>,
    tool: String,
}

impl Caller {
    pub fn call(&self, arguments: Value) -> CallResult {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        match conn.request("tools/call", json!({"name": self.tool, "arguments": arguments}), CALL_TIMEOUT) {
            Ok(result) => {
                let text = result_text(&result);
                let failed = result.get("isError").and_then(Value::as_bool).unwrap_or(false);
                CallResult { text, failed, raw: result }
            }
            Err(e) => CallResult { text: e.clone(), failed: true, raw: json!({"error": e}) },
        }
    }
}

/// The text of a `tools/call` result: its text blocks, else its
/// structured content as JSON.
pub fn result_text(result: &Value) -> String {
    let texts: Vec<&str> = result
        .get("content")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|c| c.get("text").and_then(Value::as_str)).collect())
        .unwrap_or_default();
    if !texts.is_empty() {
        return texts.join("\n");
    }
    result.get("structuredContent").map(Value::to_string).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn function_names_are_clean_short_and_unique() {
        assert_eq!(function_name("cerbo", "search_text", &[]), "cerbo__search_text");
        assert_eq!(function_name("my server", "a.b", &[]), "my_server__a_b");
        let long = function_name("s", &"x".repeat(100), &[]);
        assert_eq!(long.len(), 64);
        let again = function_name("s", &"x".repeat(100), std::slice::from_ref(&long));
        assert_eq!(again.len(), 64);
        assert!(again.ends_with("_2"));
    }

    #[test]
    fn result_text_takes_the_text_blocks() {
        let r = json!({"content": [{"type": "text", "text": "a"}, {"type": "image"}, {"type": "text", "text": "b"}]});
        assert_eq!(result_text(&r), "a\nb");
        assert_eq!(result_text(&json!({"structuredContent": {"n": 137}})), r#"{"n":137}"#);
    }

    #[test]
    fn a_definition_always_has_an_object_schema() {
        let t = Tool { function: "f".into(), server: "s".into(), tool: "t".into(), description: "d".into(), schema: Value::Null };
        assert_eq!(t.definition()["function"]["parameters"]["type"], "object");
    }

    #[test]
    fn a_server_that_cannot_start_is_a_problem_not_a_failure() {
        let host = McpHost::start(&[json!({"name": "gone", "command": "/nonexistent/cerbo-137", "args": []}), json!({"name": "web", "url": "http://x"})]);
        assert!(host.tools.is_empty());
        assert_eq!(host.problems.len(), 2);
        assert!(host.problems[0].starts_with("gone: cannot start"));
    }
}
