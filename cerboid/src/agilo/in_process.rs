//! Agilo inside the daemon's process (change `add-agilo-android`, design D1 and
//! D4): on Android there is no binary to start, so a session's Agilo runs on a
//! thread and speaks ACP over in-memory pipes, and its `cerbo` MCP server is
//! `crate::mcp` served on the daemon's runtime.

use super::agent::{Agent, Input};
use super::mcp::{Connector, Pipe, Spawn, IN_PROCESS_CERBO};
use crate::acp::{AcpClient, AcpEvents, ClientOptions};
use cerbo_core::CerboContext;
use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::runtime::Handle;
use tokio::sync::{mpsc as tmpsc, oneshot};

/// How much a pipe holds before the writer waits.
const PIPE_BYTES: usize = 64 * 1024;

/// Bytes written on a std thread, carried to an async writer.
struct ChannelWriter(tmpsc::UnboundedSender<Vec<u8>>);

impl Write for ChannelWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.send(buf.to_vec()).map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "the reader is gone"))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Starts `cerbo:in-process` entries on `handle`; any other entry as a child.
pub struct InProcessConnector {
    pub ctx: CerboContext,
    pub handle: Handle,
}

/// The `--vault` of an entry's args and the `CERBO_SOCKET` of its env.
fn vault_and_socket(entry: &Value) -> Result<(String, Option<PathBuf>), String> {
    let args: Vec<&str> = entry.get("args").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let vault = args
        .iter()
        .position(|a| *a == "--vault")
        .and_then(|i| args.get(i + 1))
        .ok_or("the in-process cerbo entry has no --vault")?
        .to_string();
    let socket = entry
        .get("env")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|e| e.get("name").and_then(Value::as_str) == Some("CERBO_SOCKET"))
        .and_then(|e| e.get("value").and_then(Value::as_str))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    Ok((vault, socket))
}

impl Connector for InProcessConnector {
    fn connect(&self, entry: &Value) -> Result<Pipe, String> {
        if entry.get("command").and_then(Value::as_str) != Some(IN_PROCESS_CERBO) {
            return Spawn.connect(entry);
        }
        let (vault, socket) = vault_and_socket(entry)?;
        // Client → server and server → client.
        let (to_server, server_in) = tokio::io::duplex(PIPE_BYTES);
        let (server_out, from_server) = tokio::io::duplex(PIPE_BYTES);
        let ctx = self.ctx.clone();
        let server = self.handle.spawn(async move {
            if let Err(e) = crate::mcp::serve_on(&ctx, vault, Some("agilo".to_string()), socket, server_in, server_out).await {
                eprintln!("cerboid: the in-process cerbo MCP server stopped: {e}");
            }
        });
        let (bytes_tx, mut bytes_rx) = tmpsc::unbounded_channel::<Vec<u8>>();
        self.handle.spawn(async move {
            let mut to_server = to_server;
            while let Some(bytes) = bytes_rx.recv().await {
                if to_server.write_all(&bytes).await.is_err() {
                    break;
                }
            }
            // Dropping `to_server` ends the server's input: it stops.
        });
        let (lines_tx, lines) = mpsc::channel();
        self.handle.spawn(async move {
            let mut reader = BufReader::new(from_server).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if lines_tx.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Pipe { writer: Box::new(ChannelWriter(bytes_tx)), lines, guard: Box::new(AbortOnDrop(server)) })
    }
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Start Agilo on its own thread and an ACP client connected to it. Must be
/// called on the daemon's runtime. Agilo reads its settings from
/// `agilo.toml` in `ctx.config_dir` when the session starts.
pub fn start(ctx: &CerboContext) -> (AcpClient, AcpEvents) {
    let handle = Handle::current();
    // Client → agent and agent → client.
    let (client_out, agent_in) = tokio::io::duplex(PIPE_BYTES);
    let (agent_out, client_in) = tokio::io::duplex(PIPE_BYTES);
    let (done_tx, done) = oneshot::channel();

    let (tx, rx) = mpsc::channel::<Input>();
    let lines_tx = tx.clone();
    handle.spawn(async move {
        let mut reader = BufReader::new(agent_in).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if lines_tx.send(Input::Line(line)).is_err() {
                return;
            }
        }
        let _ = lines_tx.send(Input::Closed);
    });
    let (out_tx, mut out_rx) = tmpsc::unbounded_channel::<String>();
    handle.spawn(async move {
        let mut agent_out = agent_out;
        while let Some(line) = out_rx.recv().await {
            if agent_out.write_all(line.as_bytes()).await.is_err() || agent_out.write_all(b"\n").await.is_err() {
                break;
            }
        }
    });

    let settings = cerbo_core::agilo::load(&ctx.config_dir);
    let connector = Arc::new(InProcessConnector { ctx: ctx.clone(), handle: handle.clone() });
    let spawned = std::thread::Builder::new().name("agilo".to_string()).spawn(move || {
        let out = move |v: &Value| {
            let _ = out_tx.send(v.to_string());
        };
        let settings = settings.and_then(|s| {
            s.ok_or_else(|| "Agilo is not set up: give it a base URL, a model and an API key in the agent panel".to_string())
        });
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Agent::new(settings, rx, tx, out).with_connector(connector).run();
        }));
        let _ = done_tx.send(result.err().map(|_| "Agilo crashed".to_string()));
    });
    if let Err(e) = spawned {
        eprintln!("cerboid: cannot start Agilo's thread: {e}");
    }
    AcpClient::in_process(client_in, client_out, done, ClientOptions::default())
}
