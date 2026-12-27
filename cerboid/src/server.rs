//! The socket server: accept connections, run the handshake, dispatch calls,
//! stream events, and stop gracefully.

use crate::approvals::{self, Approvals};
use crate::embed::{EmbedWorker, EmbedderFactory};
use crate::instance::{self, Acquired};
use crate::ops::{self, OpResult, Written};
use crate::registry::{Registry, VaultHandle, WatchSettings};
use crate::sessions::{self, Manager, SocketGuard, VaultRef};
use crate::watch::WriteTracker;
use cerbo_core::app_lock::AppLock;
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::agent::{self, AgentPermission, ChangeEntry};
use cerbo_core::git::fetch;
use cerbo_core::host_access::{self, Action as HostAction, Decision as HostDecision};
use cerbo_core::rpc::{
    self, AdminAction, AdminInfo, AdminReply, AdminRequest, ApprovalOutcome, Call, ClientHello, ClientKind, Event, Hello, Origin, Request, RpcError, ServerMessage,
    StatusInfo, VaultInfo, MAX_PENDING_PER_AGENT, PROTOCOL_VERSION,
};
use cerbo_core::CerboContext;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::unix::OwnedWriteHalf;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{broadcast, watch, Mutex, Notify};

/// The longest line a client may send. A page is sent whole, so this is
/// generous; it only bounds what one bad client can make the daemon buffer.
const MAX_LINE: usize = 32 * 1024 * 1024;
/// How long a stop waits for in-flight requests after the queues drained.
const DRAIN_LIMIT: Duration = Duration::from_secs(30);

/// How the daemon is set up.
#[derive(Clone)]
pub struct Config {
    /// Global config (`vaults.toml`) and cache (indexes, app lock) locations.
    pub ctx: CerboContext,
    pub paths: DaemonPaths,
    /// How often the vault list is checked for changes.
    pub registry_poll: Duration,
    /// How long a vault must be quiet before its change events are sent.
    pub event_quiet: Duration,
    pub embedder: EmbedderFactory,
    /// How long an approval request waits for an answer. `None` reads
    /// `approval_timeout_secs` of `agents.toml` at each request (default 10
    /// minutes).
    pub approval_timeout: Option<Duration>,
    /// How many approval requests one agent connection may have waiting;
    /// more are refused at once. Default [`MAX_PENDING_PER_AGENT`].
    pub max_pending_per_agent: usize,
    /// Called on the queue's thread at the start of every write job, before
    /// anything is checked or changed. For tests, to hold the queue still.
    pub before_write: Option<Arc<dyn Fn() + Send + Sync>>,
    /// What the agent session manager looks at: the user's environment, the
    /// bubblewrap and the `cerbo` binary. Tests give their own.
    pub agents: sessions::Settings,
    /// How often git-backed vaults are fetched in the background: by default
    /// each vault's own setting (`[git] fetch_interval_minutes` in its
    /// `cerbo.toml`, default 15 minutes).
    pub git_fetch: crate::fetch::Interval,
}

impl Config {
    pub fn new(ctx: CerboContext, paths: DaemonPaths) -> Self {
        let agents = sessions::Settings::from_process(&paths);
        Self {
            ctx,
            paths,
            registry_poll: Duration::from_millis(500),
            event_quiet: Duration::from_millis(100),
            embedder: crate::embed::default_factory(),
            approval_timeout: None,
            max_pending_per_agent: MAX_PENDING_PER_AGENT,
            before_write: None,
            agents,
            git_fetch: crate::fetch::Interval::from_env(),
        }
    }
}

/// What a start found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Started {
    /// This process is the daemon now and accepts connections.
    Running,
    /// Another daemon runs; this one has nothing to do.
    AlreadyRunning,
}

/// Asks a running daemon to stop; cloneable and usable from any thread.
#[derive(Clone)]
pub struct ShutdownCtl {
    tx: Arc<watch::Sender<bool>>,
    /// Why the daemon exits, when it was told one ([`Self::trigger_for`]):
    /// the text agents and sessions are given.
    reason: Arc<std::sync::Mutex<Option<String>>>,
}

impl ShutdownCtl {
    pub fn new() -> Self {
        Self { tx: Arc::new(watch::channel(false).0), reason: Arc::default() }
    }

    pub fn trigger(&self) {
        self.tx.send_replace(true);
    }

    /// Stop, ending agent sessions and rejecting pending approvals with
    /// `reason` (change `restart-stale-daemon` D2: "Cerbo was updated"). The
    /// first reason given wins.
    pub fn trigger_for(&self, reason: &str) {
        self.reason.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| reason.to_string());
        self.trigger();
    }

    pub fn is_triggered(&self) -> bool {
        *self.tx.borrow()
    }

    /// The reason given to [`Self::trigger_for`], if any.
    pub fn reason(&self) -> Option<String> {
        self.reason.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    async fn triggered(&self) {
        let mut rx = self.tx.subscribe();
        let _ = rx.wait_for(|stopped| *stopped).await;
    }
}

impl Default for ShutdownCtl {
    fn default() -> Self {
        Self::new()
    }
}

/// Counts requests that have not been answered yet.
struct Inflight {
    count: AtomicUsize,
    idle: Notify,
}

struct InflightGuard(Arc<Inflight>);

impl Inflight {
    fn enter(self: &Arc<Self>) -> InflightGuard {
        self.count.fetch_add(1, Ordering::SeqCst);
        InflightGuard(Arc::clone(self))
    }

    async fn wait_idle(&self) {
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.count.load(Ordering::SeqCst) == 0 {
                return;
            }
            notified.await;
        }
    }
}

impl Drop for InflightGuard {
    fn drop(&mut self) {
        if self.0.count.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.0.idle.notify_waiters();
        }
    }
}

type Fut = Pin<Box<dyn Future<Output = OpResult> + Send>>;
/// A queued job's result, once it ran.
type JobFut<T> = Pin<Box<dyn Future<Output = Result<T, RpcError>> + Send>>;

fn ready(result: OpResult) -> Fut {
    Box::pin(async move { result })
}

struct Shared {
    ctx: CerboContext,
    /// The daemon's own runtime directory (socket and lock): never reachable
    /// through host access.
    daemon_dir: std::path::PathBuf,
    approvals: Arc<Approvals>,
    sessions: Arc<Manager>,
    approval_timeout: Option<Duration>,
    max_pending_per_agent: usize,
    /// Approval requests of agents that wait for a person, counted per session
    /// (agents on a session socket) or per vault (agents on the main socket).
    pending: Arc<PendingCounts>,
    /// Open agent connections, counted per vault id they are bound to: a
    /// vault an agent works in is not closed for a move.
    agent_conns: Arc<PendingCounts>,
    /// Subscribed connections of the app: a window that can show a temporary
    /// object (spec `temporary-objects`, "A window is needed").
    windows: Arc<AtomicUsize>,
    before_write: Option<Arc<dyn Fn() + Send + Sync>>,
    registry: Registry,
    events: broadcast::Sender<Event>,
    tracker: Arc<WriteTracker>,
    embed: Arc<EmbedWorker>,
    started: Instant,
    shutdown: ShutdownCtl,
    inflight: Arc<Inflight>,
    close_connections: watch::Sender<bool>,
}

/// Run the daemon until it is told to stop. `started` hears whether this
/// process became the daemon, as soon as that is known.
pub async fn run(
    config: Config,
    ctl: ShutdownCtl,
    started: Option<std::sync::mpsc::Sender<Result<Started, String>>>,
) -> Result<(), String> {
    let tell = |outcome: Result<Started, String>| {
        if let Some(tx) = &started {
            let _ = tx.send(outcome);
        }
    };
    match serve(config, ctl, &tell).await {
        Ok(()) => Ok(()),
        Err(e) => {
            tell(Err(e.clone()));
            Err(e)
        }
    }
}

async fn serve(
    config: Config,
    ctl: ShutdownCtl,
    tell: &dyn Fn(Result<Started, String>),
) -> Result<(), String> {
    let mut instance = match instance::acquire(&config.paths)? {
        Acquired::Instance(instance) => instance,
        Acquired::AlreadyRunning => {
            // Started by systemd for its socket, yet another daemon holds the
            // lock: exiting 0 would leave a socket nobody serves (and the
            // service not restarted), so this is a failure.
            if instance::socket_activated() {
                return Err(format!(
                    "another cerboid holds {} although systemd started this one for the socket; \
                     nobody would serve it",
                    config.paths.lock.display()
                ));
            }
            tell(Ok(Started::AlreadyRunning));
            return Ok(());
        }
    };

    // A running daemon keeps automatic vault rewrites away, as a running app
    // does (spec "Keeps automatic rewrites away"). Held until this function ends.
    let cache_dir = config.ctx.cache_dir.clone();
    let _app_lock = tokio::task::spawn_blocking(move || AppLock::shared(&cache_dir))
        .await
        .map_err(|e| e.to_string())??;

    // Vault folders an earlier build named by their id in the vault storage
    // become `<slug>.cerbo` before any is served (spec `vault-storage`,
    // "Vault folder in storage"); nothing serves them yet, so none is closed.
    {
        let ctx = config.ctx.clone();
        let (renamed, warnings) = tokio::task::spawn_blocking(move || {
            cerbo_core::vault_move::rename_id_folders(&ctx, |_: &str, _: &std::path::Path| Ok::<(), String>(()))
        })
        .await
        .map_err(|e| e.to_string())?;
        for line in renamed {
            eprintln!("cerboid: renamed the vault folder {line}");
        }
        for warning in warnings {
            eprintln!("cerboid: {warning}");
        }
    }

    let (events, _) = broadcast::channel(1024);
    let tracker = Arc::new(WriteTracker::default());
    let registry = Registry::new(
        config.ctx.clone(),
        WatchSettings {
            events: events.clone(),
            tracker: Arc::clone(&tracker),
            quiet: config.event_quiet,
            fetch: config.git_fetch,
        },
    )?;
    // Under systemd socket activation the socket already exists and belongs
    // to systemd: use it as it is, never unlink and rebind it.
    let std_listener = match instance::inherited_listener()? {
        Some(listener) => {
            instance.leave_socket_to_systemd();
            listener
        }
        None => instance.bind()?,
    };
    let listener = UnixListener::from_std(std_listener).map_err(|e| e.to_string())?;

    let approvals = Arc::new(Approvals::new(events.clone()));
    let sessions = Manager::new(config.agents.clone(), config.ctx.clone(), Arc::clone(&approvals), events.clone(), config.approval_timeout);
    let shared = Arc::new(Shared {
        ctx: config.ctx.clone(),
        daemon_dir: config.paths.dir.clone(),
        approvals,
        sessions,
        approval_timeout: config.approval_timeout,
        max_pending_per_agent: config.max_pending_per_agent,
        pending: Arc::new(PendingCounts::default()),
        agent_conns: Arc::new(PendingCounts::default()),
        windows: Arc::new(AtomicUsize::new(0)),
        before_write: config.before_write.clone(),
        registry,
        events,
        tracker,
        embed: Arc::new(EmbedWorker::new(Arc::clone(&config.embedder), config.ctx.cache_dir.clone())),
        started: Instant::now(),
        shutdown: ctl.clone(),
        inflight: Arc::new(Inflight { count: AtomicUsize::new(0), idle: Notify::new() }),
        close_connections: watch::channel(false).0,
    });
    tell(Ok(Started::Running));

    let poller = tokio::spawn(poll_registry(Arc::clone(&shared), config.registry_poll));

    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => { tokio::spawn(connection(Arc::clone(&shared), stream, None)); }
                Err(e) => eprintln!("cerboid: accept failed: {e}"),
            },
            () = ctl.triggered() => break,
        }
    }

    // Stop: no new connections; queued writes finish; answers are delivered;
    // then connections close and the socket goes away (spec "Stop finishes
    // writes").
    drop(listener);
    poller.abort();
    match ctl.reason() {
        // An exit for a reason (an update): sessions end and waiting requests
        // are rejected, both naming it.
        Some(reason) => {
            shared.sessions.shutdown_for(&reason).await;
            shared.approvals.reject_all();
        }
        None => {
            // Agents end with the daemon; their waiting requests are cancelled.
            shared.sessions.shutdown().await;
            // Requests nobody answered end now; their agents are told the daemon stopped.
            shared.approvals.cancel_all();
        }
    }
    shared.registry.close_all().await;
    if tokio::time::timeout(DRAIN_LIMIT, shared.inflight.wait_idle()).await.is_err() {
        eprintln!("cerboid: stopping with requests still unanswered");
    }
    shared.close_connections.send_replace(true);
    // Let connection tasks drop their sockets before the socket file goes.
    tokio::time::sleep(Duration::from_millis(20)).await;
    drop(instance);
    Ok(())
}

/// Clears a vault's "being fetched" mark ([`Registry::begin_fetch`]) when
/// the fetch is over, also when it panicked.
struct FetchGuard {
    shared: Arc<Shared>,
    root: PathBuf,
}

impl Drop for FetchGuard {
    fn drop(&mut self) {
        self.shared.registry.end_fetch(&self.root);
    }
}

/// Holds a vault closed for a move ([`Call::VaultClose`]) until dropped:
/// with the connection that closed it, or at once when the close is refused.
struct CloseGuard {
    shared: Arc<Shared>,
    id: String,
}

impl Drop for CloseGuard {
    fn drop(&mut self) {
        self.shared.registry.reopen(&self.id);
    }
}

async fn poll_registry(shared: Arc<Shared>, every: Duration) {
    loop {
        tokio::time::sleep(every).await;
        let this = Arc::clone(&shared);
        let refreshed = tokio::task::spawn_blocking(move || this.registry.refresh()).await;
        // The registry announces a change itself.
        if let Err(e) = refreshed.unwrap_or_else(|_| Err("the vault list check crashed".to_string())) {
            eprintln!("cerboid: cannot read the vault list: {e}");
        }
    }
}

// ── Connections ──────────────────────────────────────────────────────────────

enum Line {
    Eof,
    TooLong,
    Text(String),
}

async fn read_line<R: AsyncBufRead + Unpin>(reader: &mut R, buf: &mut Vec<u8>) -> std::io::Result<Line> {
    buf.clear();
    let n = (&mut *reader).take(MAX_LINE as u64 + 1).read_until(b'\n', buf).await?;
    if n == 0 {
        return Ok(Line::Eof);
    }
    if buf.len() > MAX_LINE {
        return Ok(Line::TooLong);
    }
    Ok(Line::Text(String::from_utf8_lossy(buf).trim_end().to_string()))
}

/// The action of a first line that is an administration line, if it is one.
fn admin_line(text: &str) -> Option<AdminAction> {
    serde_json::from_str::<AdminRequest>(text).ok().map(|request| request.admin)
}

/// Resolves when the daemon closes its connections. A function of its own so
/// the watch guard is gone before the `select!` result crosses an await.
async fn wait_closing(rx: &mut watch::Receiver<bool>) {
    let _ = rx.wait_for(|closing| *closing).await;
}

#[derive(Clone)]
struct Writer(Arc<Mutex<OwnedWriteHalf>>);

impl Writer {
    /// Write `message`; whether it was written. A client that went away is
    /// not an error worth reporting.
    async fn send(&self, message: &ServerMessage) -> bool {
        let Ok(mut line) = serde_json::to_vec(message) else { return false };
        line.push(b'\n');
        let mut half = self.0.lock().await;
        half.write_all(&line).await.is_ok()
    }
}

/// What a connection is: who it says it is, the vault an agent is bound to,
/// and the means to notice that it went away.
struct Conn {
    hello: Hello,
    /// The session an agent connection belongs to, when it came in on a
    /// session socket.
    session: Option<String>,
    /// Id of the one vault an agent connection may touch; none for the app
    /// and the CLI.
    bound: Option<String>,
    /// Becomes true when the connection ends.
    closed: watch::Receiver<bool>,
    /// Sessions this connection made with `ephemeral`: they end with it.
    owned: Arc<std::sync::Mutex<Vec<String>>>,
    /// Vaults this connection closed for a move: reopened when it ends.
    closes: Arc<std::sync::Mutex<Vec<CloseGuard>>>,
}

/// How many approval requests wait for a person, by key. An agent can open
/// any number of connections, so the count is not a connection's: it is the
/// session's (agents on a session socket) or the vault's (agents on the main
/// socket).
#[derive(Default)]
struct PendingCounts(std::sync::Mutex<HashMap<String, usize>>);

/// One waiting approval request; released when dropped.
struct PendingSlot {
    counts: Arc<PendingCounts>,
    key: String,
}

impl PendingCounts {
    fn count(&self, key: &str) -> usize {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(key).copied().unwrap_or(0)
    }
}

impl PendingSlot {
    fn take(counts: &Arc<PendingCounts>, key: String, max: usize) -> Option<Self> {
        let mut map = counts.0.lock().unwrap_or_else(|e| e.into_inner());
        let n = map.entry(key.clone()).or_insert(0);
        if *n >= max {
            return None;
        }
        *n += 1;
        Some(Self { counts: Arc::clone(counts), key })
    }
}

impl Drop for PendingSlot {
    fn drop(&mut self) {
        let mut map = self.counts.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = map.get_mut(&self.key) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                map.remove(&self.key);
            }
        }
    }
}

fn forbidden(message: impl Into<String>) -> RpcError {
    RpcError::new(rpc::CODE_FORBIDDEN, message)
}

/// What a session's socket forces on every connection that comes in on it
/// (design D9).
#[derive(Clone)]
struct SessionBinding {
    session: String,
    /// Id of the session's vault.
    vault: String,
    /// Becomes true when the session ends.
    ended: watch::Receiver<bool>,
}

/// Resolves when the connection's session ends; never for a connection on the
/// daemon's main socket.
async fn wait_session_end(binding: &mut Option<SessionBinding>) {
    match binding {
        Some(binding) => wait_closing(&mut binding.ended).await,
        None => std::future::pending::<()>().await,
    }
}

async fn connection(shared: Arc<Shared>, stream: UnixStream, mut forced: Option<SessionBinding>) {
    let (read_half, write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let writer = Writer(Arc::new(Mutex::new(write_half)));
    let mut buf = Vec::new();

    // Handshake: the first line must be a hello with our protocol version.
    let client = match read_line(&mut reader, &mut buf).await {
        Ok(Line::Text(text)) => match serde_json::from_str::<ClientHello>(&text) {
            Err(_) if forced.is_some() && admin_line(&text).is_some() => {
                // Nothing on a session's socket may stop or probe the daemon.
                let error = forbidden("administration is not available on an agent session socket");
                writer.send(&ServerMessage::Error { error }).await;
                return;
            }
            Err(_) if admin_line(&text).is_some() => {
                // Version-independent administration: answered whatever the
                // client's protocol version, so a stale daemon can be stopped.
                let action = admin_line(&text).expect("just checked");
                let info = AdminInfo {
                    protocol: PROTOCOL_VERSION,
                    version: env!("CARGO_PKG_VERSION").to_string(),
                    pid: std::process::id(),
                    uptime_secs: shared.started.elapsed().as_secs(),
                };
                // Answer first: a stop closes connections once it ran.
                let mut line = serde_json::to_vec(&AdminReply { admin: info }).unwrap_or_default();
                line.push(b'\n');
                let _ = writer.0.lock().await.write_all(&line).await;
                match action {
                    AdminAction::Status => {}
                    AdminAction::Stop => shared.shutdown.trigger(),
                    // Only a newer client may make this daemon exit for
                    // it (design D1); anyone else just learns who answers.
                    AdminAction::Shutdown { reason, from_protocol } if from_protocol > PROTOCOL_VERSION => {
                        shared.shutdown.trigger_for(&rpc::shutdown_reason_text(&reason));
                    }
                    AdminAction::Shutdown { .. } => {}
                }
                return;
            }
            Ok(hello) => match rpc::check_protocol(hello.hello.protocol) {
                Ok(()) => {
                    let mut hello = hello.hello;
                    // On a session socket every connection is an agent of the
                    // session's vault, whatever its hello says.
                    if let Some(binding) = &forced {
                        hello.client = ClientKind::Agent;
                        hello.vault = Some(binding.vault.clone());
                    }
                    hello
                }
                Err(error) => {
                    writer.send(&ServerMessage::Error { error }).await;
                    return;
                }
            },
            Err(e) => {
                let error = RpcError::new(rpc::CODE_BAD_REQUEST, format!("expected a hello message: {e}"));
                writer.send(&ServerMessage::Error { error }).await;
                return;
            }
        },
        _ => return,
    };
    // An agent is bound to exactly one vault, named in its hello.
    let bound = if client.client == ClientKind::Agent {
        match shared.bind_agent(&client) {
            Ok(id) => Some(id),
            Err(error) => {
                writer.send(&ServerMessage::Error { error }).await;
                return;
            }
        }
    } else {
        None
    };
    writer
        .send(&ServerMessage::Welcome {
            protocol: PROTOCOL_VERSION,
            daemon_version: env!("CARGO_PKG_VERSION").to_string(),
            pid: std::process::id(),
        })
        .await;

    let (closed_tx, closed_rx) = watch::channel(false);
    let session = forced.as_ref().map(|b| b.session.clone());
    // Counted while the connection is open: a vault an agent works in is not
    // closed for a move.
    let _agent_slot = bound.as_ref().and_then(|id| PendingSlot::take(&shared.agent_conns, id.clone(), usize::MAX));
    let conn = Conn {
        hello: client,
        session,
        bound,
        closed: closed_rx,
        owned: Arc::new(std::sync::Mutex::new(Vec::new())),
        closes: Arc::new(std::sync::Mutex::new(Vec::new())),
    };
    let mut close = shared.close_connections.subscribe();
    let mut subscription: Option<tokio::task::JoinHandle<()>> = None;

    loop {
        let text = tokio::select! {
            line = read_line(&mut reader, &mut buf) => match line {
                Ok(Line::Text(text)) => text,
                Ok(Line::TooLong) => {
                    let error = RpcError::new(rpc::CODE_BAD_REQUEST, "message too long");
                    writer.send(&ServerMessage::Error { error }).await;
                    break;
                }
                Ok(Line::Eof) | Err(_) => break,
            },
            () = wait_closing(&mut close) => break,
            () = wait_session_end(&mut forced) => break,
        };
        if text.is_empty() {
            continue;
        }
        // An agent's git call with an argument it does not take (a remote
        // URL, a refspec, a branch, a force flag) is refused before it is
        // read, since reading would silently drop the argument.
        let agent_check = if conn.hello.client == ClientKind::Agent {
            serde_json::from_str::<Value>(&text).ok().and_then(|v| {
                rpc::check_agent_git_arguments(&v).err().map(|e| (v["id"].as_u64(), e))
            })
        } else {
            None
        };
        if let Some((id, error)) = agent_check {
            let message = match id {
                Some(id) => ServerMessage::err(id, error),
                None => ServerMessage::Error { error },
            };
            writer.send(&message).await;
            continue;
        }
        let request = match serde_json::from_str::<Request>(&text) {
            Ok(request) => request,
            Err(e) => {
                let error = RpcError::new(rpc::CODE_BAD_REQUEST, format!("unreadable request: {e}"));
                // Answer under the request's id when it has one.
                let id = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["id"].as_u64());
                let message = match id {
                    Some(id) => ServerMessage::err(id, error),
                    None => ServerMessage::Error { error },
                };
                writer.send(&message).await;
                continue;
            }
        };
        let Request { id, call } = request;
        let guard = shared.inflight.enter();

        let refusal = shared.agent_refusal(&conn, &call);
        let outcome: Result<Fut, RpcError> = match call {
            // An agent never stops the daemon or sees or answers approvals,
            // and only touches the vault it is bound to: the person decides
            // what the agent may do.
            _ if refusal.is_some() => Err(refusal.expect("just checked")),
            Call::Subscribe { vault, remote_changes } => {
                let window = conn.hello.client == ClientKind::App;
                subscribe(&shared, &writer, vault, remote_changes, conn.bound.as_deref(), window, &mut subscription)
            }
            Call::Stop => {
                // The guard is held until the answer is written, and the stop
                // waits for every guard, so the answer is delivered first.
                shared.shutdown.trigger();
                Ok(ready(Ok(Value::Null)))
            }
            other => shared.begin(other, &conn),
        };
        let writer = writer.clone();
        tokio::spawn(async move {
            let message = match outcome {
                Ok(fut) => match fut.await {
                    Ok(result) => ServerMessage::ok(id, result),
                    Err(error) => ServerMessage::err(id, error),
                },
                Err(error) => ServerMessage::err(id, error),
            };
            writer.send(&message).await;
            drop(guard);
        });
    }
    // Whatever this connection still has waiting for a person is dropped: its
    // agent can no longer be told the answer, so it must never be applied.
    closed_tx.send_replace(true);
    if let Some(task) = subscription {
        task.abort();
    }
    // Vaults it closed for a move are served again, from wherever the
    // registry now puts them.
    conn.closes.lock().unwrap_or_else(|e| e.into_inner()).clear();
    // Sessions made for this connection alone end with it.
    let owned: Vec<String> = std::mem::take(&mut *conn.owned.lock().unwrap_or_else(|e| e.into_inner()));
    for id in owned {
        let sessions = Arc::clone(&shared.sessions);
        tokio::spawn(async move {
            let _ = sessions.end(&id).await;
        });
    }
}

/// Start (or retarget) this connection's event stream. The receiver exists
/// before the answer goes out, so no event after the answer is missed.
///
/// [`Event::RemoteAhead`] goes only to a connection that asked for it with
/// `remote_changes` (never an agent's), and its remote head is noted as
/// announced once it was written to one (spec `vault-git`, "Notify about
/// remote changes"): a connection that would drop it does not use it up.
fn subscribe(
    shared: &Arc<Shared>,
    writer: &Writer,
    vault: Option<String>,
    remote_changes: bool,
    agent_vault: Option<&str>,
    window: bool,
    subscription: &mut Option<tokio::task::JoinHandle<()>>,
) -> Result<Fut, RpcError> {
    // An agent hears the page events of its own vault and nothing else.
    let page_events_only = agent_vault.is_some();
    let remote_changes = remote_changes && !page_events_only;
    let vault = agent_vault.map(str::to_string).or(vault);
    let wanted = match vault {
        Some(selector) => Some(
            shared
                .registry
                .resolve(&selector)
                .ok_or_else(|| RpcError::new(rpc::CODE_UNKNOWN_VAULT, format!("unknown vault: {selector}")))?
                .info
                .id
                .clone(),
        ),
        None => None,
    };
    if let Some(old) = subscription.take() {
        old.abort();
    }
    let mut events = shared.events.subscribe();
    if remote_changes {
        // A head fetched before this client listened (the fetch on open) is
        // announced now: the receiver above already exists, so it hears it.
        let vaults: Vec<(String, std::path::PathBuf)> = shared
            .registry
            .list()
            .iter()
            .filter(|v| wanted.as_ref().is_none_or(|w| *w == v.info.id))
            .map(|v| (v.info.id.clone(), v.root.clone()))
            .collect();
        let ctx = shared.ctx.clone();
        let sender = shared.events.clone();
        tokio::task::spawn_blocking(move || {
            for (id, root) in vaults {
                crate::fetch::announce_pending(&ctx, &id, &root, &sender);
            }
        });
    }
    let writer = writer.clone();
    let ctx = shared.ctx.clone();
    let mut close = shared.close_connections.subscribe();
    // Counted while this subscription lives, also when it is aborted.
    let listening = window.then(|| WindowGuard::new(&shared.windows));
    *subscription = Some(tokio::spawn(async move {
        let _listening = listening;
        // The remote head last written to this client per vault. A fetch and
        // the announcement on subscribe can both send the same head before
        // either is noted as announced; this client is told once.
        let mut shown: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Ok(event) => {
                        let repeated = match &event {
                            Event::RemoteAhead { vault, head, .. } => shown.get(vault) == Some(head),
                            _ => false,
                        };
                        let wanted_here = !repeated && match (&wanted, event.vault()) {
                            (Some(wanted), Some(vault)) => wanted == vault,
                            _ => true,
                        } && (!page_events_only || matches!(event, Event::PageChanged { .. }))
                            && (remote_changes || !matches!(event, Event::RemoteAhead { .. }));
                        if wanted_here {
                            let announced = match &event {
                                Event::RemoteAhead { vault, head, .. } => Some((vault.clone(), head.clone())),
                                _ => None,
                            };
                            let written = writer.send(&ServerMessage::Event { event }).await;
                            if written && let Some((vault, head)) = announced {
                                shown.insert(vault.clone(), head.clone());
                                let ctx = ctx.clone();
                                tokio::task::spawn_blocking(move || {
                                    if let Err(e) = fetch::record_announced(&ctx, &vault, &head) {
                                        eprintln!("cerboid: cannot note the announced remote head of vault {vault}: {e}");
                                    }
                                });
                            }
                        }
                    }
                    // Events were dropped for this connection: it cannot know
                    // what it missed, so it is told to read the state again.
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        if !page_events_only {
                            writer.send(&ServerMessage::Event { event: Event::Resync }).await;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                },
                () = wait_closing(&mut close) => break,
            }
        }
    }));
    Ok(ready(Ok(Value::Null)))
}

// ── Dispatch ─────────────────────────────────────────────────────────────────

impl Shared {
    /// The answer to an agent whose request `what` was rejected: by the
    /// person, or by the daemon exiting for a reason (an update), which it
    /// names (change `restart-stale-daemon` D2).
    fn rejection(&self, what: &str, tail: &str) -> RpcError {
        let message = match self.shutdown.reason() {
            Some(reason) => format!("{what} was rejected: {reason}; {tail}"),
            None => format!("{what} was rejected by the user; {tail}"),
        };
        RpcError::new(rpc::CODE_REJECTED, message)
    }

    /// Start `call`. Writes are put on their vault's queue before this
    /// returns, so requests from one connection are applied in the order they
    /// arrived.
    fn begin(self: &Arc<Self>, call: Call, conn: &Conn) -> Result<Fut, RpcError> {
        match call {
            Call::Ping => Ok(ready(Ok(json!("pong")))),
            Call::Status => Ok(ready(self.status())),
            Call::Vaults => {
                let mut vaults = self.vault_infos();
                if let Some(bound) = &conn.bound {
                    vaults.retain(|v| &v.id == bound);
                }
                Ok(ready(serde_json::to_value(vaults).map_err(|e| RpcError::failed(e.to_string()))))
            }
            Call::Stop | Call::Subscribe { .. } => unreachable!("handled by the connection"),
            Call::AgentList {} => {
                let sessions = Arc::clone(&self.sessions);
                Ok(Box::pin(async move { sessions.agent_list().await }))
            }
            Call::SessionCreate { vault, agent, resume_from, ephemeral, text_only } => {
                let handle = self.resolve(&vault)?;
                let vault = VaultRef { id: handle.info.id.clone(), name: handle.info.name.clone(), root: handle.root.clone() };
                let this = Arc::clone(self);
                let owned = Arc::clone(&conn.owned);
                let closed = conn.closed.clone();
                Ok(Box::pin(async move {
                    let opener: sessions::SocketOpener = {
                        let this = Arc::clone(&this);
                        Arc::new(move |session: &str, vault: &str, dir: &Path| this.open_session_socket(session, vault, dir))
                    };
                    let info = this.sessions.create(vault, agent, resume_from, text_only, opener).await?;
                    if ephemeral {
                        // The session belongs to this connection: it ends with
                        // it. A connection that closed meanwhile ends it now.
                        owned.lock().unwrap_or_else(|e| e.into_inner()).push(info.id.clone());
                        if *closed.borrow() {
                            let _ = this.sessions.end(&info.id).await;
                        }
                    }
                    serde_json::to_value(info).map_err(|e| RpcError::failed(e.to_string()))
                }))
            }
            Call::SessionSend { session, text, context, open, attachments } => {
                let vault = self.sessions.vault_of(&session).and_then(|id| self.registry.resolve(&id));
                let read_page = move |page: &str| -> Option<String> {
                    let vault = vault.as_ref()?;
                    let page = ops::page_read(vault, page).ok()?;
                    page["content"].as_str().map(str::to_string)
                };
                Ok(ready(self.sessions.send(&session, text, context, open, attachments, &read_page).map(|()| Value::Null)))
            }
            Call::SessionCancel { session } => Ok(ready(self.sessions.cancel(&session).map(|()| Value::Null))),
            Call::SessionOptionSet { session, option, value } => {
                let sessions = Arc::clone(&self.sessions);
                Ok(Box::pin(async move {
                    let choices = sessions.set_option(&session, &option, &value).await?;
                    serde_json::to_value(choices).map_err(|e| RpcError::failed(e.to_string()))
                }))
            }
            Call::AgentOptions { agent } => {
                let sessions = Arc::clone(&self.sessions);
                Ok(Box::pin(async move {
                    let info = sessions.agent_options(agent).await?;
                    serde_json::to_value(info).map_err(|e| RpcError::failed(e.to_string()))
                }))
            }
            Call::AgentDefaultsSet { agent, model, effort } => {
                let sessions = Arc::clone(&self.sessions);
                Ok(Box::pin(async move {
                    let info = sessions.set_agent_defaults(agent, cerbo_core::rpc::AgentDefaults { model, effort }).await?;
                    serde_json::to_value(info).map_err(|e| RpcError::failed(e.to_string()))
                }))
            }
            Call::SessionEnd { session } => {
                let sessions = Arc::clone(&self.sessions);
                Ok(Box::pin(async move { sessions.end(&session).await.map(|()| Value::Null) }))
            }
            Call::SessionList { vault } => {
                let id = match vault {
                    Some(selector) => Some(self.resolve(&selector)?.info.id.clone()),
                    None => None,
                };
                let list = self.sessions.list(id.as_deref());
                Ok(ready(serde_json::to_value(list).map_err(|e| RpcError::failed(e.to_string()))))
            }
            Call::SessionDelete { session } => Ok(ready(self.sessions.delete(&session).map(|()| Value::Null))),
            Call::SessionEvents { session, after_seq, limit } => {
                let events = self.sessions.events(&session, after_seq, limit)?;
                Ok(ready(serde_json::to_value(events).map_err(|e| RpcError::failed(e.to_string()))))
            }
            Call::ApprovalList { vault } => {
                let id = match vault {
                    Some(selector) => Some(self.resolve(&selector)?.info.id.clone()),
                    None => None,
                };
                let list = self.approvals.list(id.as_deref());
                Ok(ready(serde_json::to_value(list).map_err(|e| RpcError::failed(e.to_string()))))
            }
            Call::ApprovalAnswer { approval, approve } => {
                Ok(ready(self.approvals.answer(approval, approve).map(|()| Value::Null)))
            }
            Call::VaultFetch { vault, auth, ssh } => self.begin_vault_fetch(vault, auth, ssh),
            Call::VaultClose { vault } => self.begin_vault_close(vault, conn),
            Call::TemporaryClear {} => {
                let cache = self.ctx.cache_dir.clone();
                let task = tokio::task::spawn_blocking(move || {
                    cerbo_core::temporary::clear(&cache).map(|()| Value::Null).map_err(RpcError::failed)
                });
                Ok(Box::pin(async move { task.await.unwrap_or_else(|_| Err(RpcError::failed("the clear crashed"))) }))
            }
            call => {
                let selector = call.vault().expect("every other call names a vault").to_string();
                let vault = self.resolve(&selector)?;
                match &call {
                    Call::Permission { .. } => {
                        let level = agent::get_permission(&self.ctx, &vault.info.id);
                        let host = agent::get_host(&self.ctx, &vault.info.id).enabled;
                        let wait = self.approval_timeout.unwrap_or_else(|| agent::approval_timeout(&self.ctx));
                        return Ok(ready(Ok(json!({
                            // The vault's id, for the absolute links agents
                            // write in replies (`cerbo://<id>/<uuid>`).
                            "vault": vault.info.id,
                            "permission": level.as_str(),
                            "approval_timeout_secs": wait.as_secs(),
                            "host": host,
                            // Git tools are offered only in a git-backed vault.
                            "git": cerbo_core::git::is_git_backed(&vault.root),
                        }))));
                    }
                    c if c.is_host() => return self.begin_host(vault, call, conn),
                    Call::AgentChanges { limit, .. } => {
                        let changes = agent::read_changes(&self.ctx, &vault.info.id, *limit).map_err(RpcError::failed)?;
                        return Ok(ready(serde_json::to_value(changes).map_err(|e| RpcError::failed(e.to_string()))));
                    }
                    _ => {}
                }
                if conn.hello.client == ClientKind::Agent
                    && let Some(id) = page_tool_target(&call)
                    && ops::is_memory(&vault, id)
                {
                    return Err(RpcError::failed(format!(
                        "{id} is a memory, not a page: read it with memory_read and change it with memory_update or memory_delete"
                    )));
                }
                let call = match self.begin_temporary(&vault, call, conn) {
                    Ok(answer) => return answer,
                    Err(call) => call,
                };
                if call.is_write() { self.begin_write(vault, call, conn) } else { Ok(self.begin_read(vault, call)) }
            }
        }
    }

    /// Listen on a session's own socket (design D9): the directory is private,
    /// the socket owner-only, and every connection on it is an agent of the
    /// session's vault. The listener stops and the directory goes when the
    /// returned guard is dropped.
    fn open_session_socket(self: &Arc<Self>, session: &str, vault: &str, dir: &Path) -> Result<SocketGuard, String> {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        if let Some(parent) = dir.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(parent).map_err(|e| err(parent, e))?;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700)).map_err(|e| err(parent, e))?;
        }
        // A directory left by a session that did not end cleanly is replaced.
        let _ = std::fs::remove_dir_all(dir);
        std::fs::DirBuilder::new().mode(0o700).create(dir).map_err(|e| err(dir, e))?;
        let path = dir.join(crate::sandbox::SESSION_SOCKET_NAME);
        let listener = std::os::unix::net::UnixListener::bind(&path).map_err(|e| err(&path, e))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| err(&path, e))?;
        listener.set_nonblocking(true).map_err(|e| err(&path, e))?;
        let listener = UnixListener::from_std(listener).map_err(|e| err(&path, e))?;
        let (ended_tx, ended_rx) = watch::channel(false);
        let binding = SessionBinding { session: session.to_string(), vault: vault.to_string(), ended: ended_rx };
        let shared = Arc::clone(self);
        let task = tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        tokio::spawn(connection(Arc::clone(&shared), stream, Some(binding.clone())));
                    }
                    Err(e) => {
                        eprintln!("cerboid: a session socket cannot accept: {e}");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                }
            }
        });
        Ok(SocketGuard::new(dir.to_path_buf(), task, ended_tx))
    }

    /// The vault an agent's hello binds it to: its id.
    fn bind_agent(&self, hello: &Hello) -> Result<String, RpcError> {
        let selector = hello.vault.as_deref().filter(|v| !v.is_empty()).ok_or_else(|| {
            RpcError::new(rpc::CODE_BAD_REQUEST, "an agent connection must name the vault it works in, in its hello")
        })?;
        Ok(self.resolve(selector)?.info.id.clone())
    }

    /// Why an agent connection may not make `call`, if it may not.
    fn agent_refusal(&self, conn: &Conn, call: &Call) -> Option<RpcError> {
        let bound = conn.bound.as_deref()?;
        // Reading session histories is allowed within the bound vault only
        // (change `agent-session-history-tools`); every other session call
        // stays for a person's connection.
        match call {
            Call::SessionList { vault: Some(_) } => {}
            Call::SessionList { vault: None } => {
                return Some(forbidden("agent connections cannot list every vault's sessions"));
            }
            Call::SessionEvents { session, .. } => {
                return match self.sessions.vault_of(session).as_deref() {
                    Some(vault) if vault == bound => None,
                    _ => Some(forbidden("agent connections can only read sessions of the vault they are bound to")),
                };
            }
            call if call.is_session_call() => {
                return Some(forbidden("agent connections cannot use agent sessions"));
            }
            _ => {}
        }
        if matches!(
            call,
            Call::Stop
                | Call::Status
                | Call::ApprovalList { .. }
                | Call::ApprovalAnswer { .. }
                | Call::AgentChanges { .. }
                | Call::VaultFetch { .. }
                | Call::VaultClose { .. }
                | Call::TemporaryList { .. }
                | Call::TemporarySave { .. }
                | Call::TemporaryDiscard { .. }
                | Call::TemporaryClear {}
        ) {
            return Some(forbidden("agent connections cannot make this call"));
        }
        let named = match call {
            Call::Subscribe { vault, .. } => vault.as_deref(),
            other => other.vault(),
        };
        let named = named?;
        match self.registry.resolve(named) {
            Some(vault) if vault.info.id == bound => None,
            _ => Some(forbidden("this agent connection is bound to another vault and cannot use this one")),
        }
    }

    /// The served vault `selector` names. A registered vault that is not
    /// served because its data is not fetched (an uninitialised submodule)
    /// is refused with [`rpc::CODE_NOT_FETCHED`], saying so and how to fetch
    /// it (spec `vault-git`, "Uninitialised submodule").
    fn resolve(&self, selector: &str) -> Result<Arc<VaultHandle>, RpcError> {
        if let Some(found) = self.registry.resolve(selector) {
            return Ok(found);
        }
        if let Some((_, root)) = self.registry.registered_entry(selector)
            && let Some(why) = cerbo_core::layout::not_fetched_message(&root)
        {
            return Err(RpcError::new(rpc::CODE_NOT_FETCHED, why));
        }
        Err(RpcError::new(rpc::CODE_UNKNOWN_VAULT, format!("unknown vault: {selector}")))
    }

    /// What uses the vault `id` so that it may not be closed for a move: a
    /// running agent session, an open agent connection or a pending
    /// approval. `None` when nothing does.
    fn vault_in_use(&self, id: &str) -> Option<String> {
        let running = self
            .sessions
            .list(Some(id))
            .into_iter()
            .filter(|s| matches!(s.state, rpc::SessionState::Starting | rpc::SessionState::Idle | rpc::SessionState::Working))
            .count();
        if running > 0 {
            return Some(format!("{running} agent session(s) run in it; end them first"));
        }
        let pending = self.approvals.list(Some(id)).len();
        if pending > 0 {
            return Some(format!("{pending} agent change(s) wait for approval; answer them first"));
        }
        let agents = self.agent_conns.count(id);
        if agents > 0 {
            return Some(format!("{agents} agent(s) are connected to it; stop them first"));
        }
        None
    }

    /// [`Call::VaultClose`]: stop serving a registered vault for a move, for
    /// as long as `conn` stays open. The vault is hidden first, so no new
    /// request or session reaches it while it is looked at; when something
    /// uses it, it is shown again unchanged and the close is refused.
    fn begin_vault_close(self: &Arc<Self>, selector: String, conn: &Conn) -> Result<Fut, RpcError> {
        if self.shutdown.is_triggered() {
            return Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the daemon is stopping"));
        }
        let (id, root) = match self.registry.registered_entry(&selector) {
            Some(entry) => entry,
            None => {
                let handle = self.registry.resolve(&selector).ok_or_else(|| {
                    RpcError::new(rpc::CODE_UNKNOWN_VAULT, format!("unknown vault: {selector}"))
                })?;
                (handle.info.id.clone(), handle.root.clone())
            }
        };
        self.registry.mark_closed(&id).map_err(|why| RpcError::new(rpc::CODE_IN_USE, why))?;
        let guard = CloseGuard { shared: Arc::clone(self), id: id.clone() };
        if let Some(why) = self.vault_in_use(&id) {
            drop(guard);
            return Err(RpcError::new(rpc::CODE_IN_USE, format!("the vault {} is in use: {why}", root.display())));
        }
        let handle = self.registry.take_closed(&id);
        let closes = Arc::clone(&conn.closes);
        let closed = conn.closed.clone();
        Ok(Box::pin(async move {
            // Writes already queued, and a background fetch already
            // running, finish before the folder moves.
            if let Some(handle) = handle {
                handle.queue.close_and_drain().await;
                handle.stop_fetch().await;
            }
            closes.lock().unwrap_or_else(|e| e.into_inner()).push(guard);
            // The connection ended meanwhile: nobody holds the vault closed.
            if *closed.borrow() {
                closes.lock().unwrap_or_else(|e| e.into_inner()).clear();
            }
            Ok(json!({ "vault": id, "path": root.to_string_lossy() }))
        }))
    }

    /// [`Call::VaultFetch`]: fetch a registered vault that is an
    /// uninitialised submodule, with the stored credentials, or `auth` (what
    /// the person typed after a [`rpc::CODE_AUTH_REQUIRED`] answer, stored
    /// once the fetch worked), then serve it. The vault is not served
    /// before, so no write queue holds it: the fetch runs on its own blocking
    /// task.
    fn begin_vault_fetch(
        self: &Arc<Self>,
        selector: String,
        auth: Option<rpc::GitAuth>,
        ssh: Option<rpc::SshAnswer>,
    ) -> Result<Fut, RpcError> {
        if self.shutdown.is_triggered() {
            return Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the daemon is stopping"));
        }
        if let Some(served) = self.registry.resolve(&selector) {
            return Err(RpcError::failed(format!(
                "the vault data at {} is already fetched; nothing changed",
                served.root.display()
            )));
        }
        let (_, root) = self
            .registry
            .registered_entry(&selector)
            .ok_or_else(|| RpcError::new(rpc::CODE_UNKNOWN_VAULT, format!("unknown vault: {selector}")))?;
        // Not served while it is fetched, and one fetch of it at a time.
        self.registry.begin_fetch(&root).map_err(RpcError::failed)?;
        let guard = FetchGuard { shared: Arc::clone(self), root: root.clone() };
        let this = Arc::clone(self);
        let task = tokio::task::spawn_blocking(move || -> OpResult {
            use cerbo_core::git;
            let given = auth.map(|a| git::BasicAuth { username: a.username, password: a.token });
            let fetched = (|| {
                let url = git::submodule_url(&root)?;
                let mut creds = ops::person_credentials(url.as_deref(), given, ssh);
                creds.hold();
                let fetched = git::fetch_submodule(&root, &mut creds);
                match &fetched {
                    Ok(_) => creds.store_held(),
                    Err(_) => creds.drop_held(),
                }
                fetched
            })();
            drop(guard);
            let fetched = fetched.map_err(|e| ops::git_error(e, true))?;
            // Serve it now; the registry takes the id from its `cerbo.toml`.
            this.registry.refresh().map_err(RpcError::failed)?;
            let id = cerbo_core::vault_identity::read(&root).ok().flatten();
            Ok(json!({
                "vault": id,
                "path": root.to_string_lossy(),
                "not_downloaded": fetched.lfs.not_downloaded,
            }))
        });
        Ok(Box::pin(async move { task.await.unwrap_or_else(|_| Err(RpcError::failed("the fetch crashed"))) }))
    }

    fn vault_infos(&self) -> Vec<VaultInfo> {
        self.registry.list().iter().map(|v| v.info.clone()).collect()
    }

    fn status(&self) -> OpResult {
        let info = StatusInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            protocol: PROTOCOL_VERSION,
            pid: std::process::id(),
            uptime_secs: self.started.elapsed().as_secs(),
            memory_kb: resident_memory_kb(),
            vaults: self.vault_infos(),
        };
        serde_json::to_value(info).map_err(|e| RpcError::failed(e.to_string()))
    }

    /// The places host access never reaches on this machine, for this vault.
    fn host_guard(&self, vault: &VaultHandle) -> cerbo_core::host_access::Guard {
        let env = crate::agents::HostEnv::from_process();
        let mut protected = vec![self.ctx.config_dir.clone(), self.ctx.cache_dir.clone(), self.daemon_dir.clone()];
        protected.extend(private_agent_login_paths(&env));
        // Every registered vault, not just the served ones: one that still
        // needs `cerbo migrate` is not served, yet its data is guarded too.
        let others = self
            .registry
            .registered()
            .into_iter()
            .filter(|(id, root)| *id != vault.info.id && *root != vault.root)
            .map(|(_, root)| root)
            .collect();
        agent::host_guard(vault.root.clone(), others, protected)
    }

    /// A host call (design D2): judged by the vault's host access setting,
    /// read afresh on every call so a change applies to the next one. Covered
    /// by the list: done at once. Not covered: a person approves this one
    /// action. Never reachable or off: refused.
    fn begin_host(self: &Arc<Self>, vault: Arc<VaultHandle>, call: Call, conn: &Conn) -> Result<Fut, RpcError> {
        if conn.bound.is_none() {
            return Err(forbidden("host calls are for agent connections"));
        }
        if self.shutdown.is_triggered() {
            return Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the daemon is stopping"));
        }
        let (path, action) = match &call {
            Call::HostList { path, .. } => (path.clone(), HostAction::List),
            Call::HostRead { path, .. } => (path.clone(), HostAction::Read),
            Call::HostWrite { path, .. } => (path.clone(), HostAction::Write),
            _ => unreachable!("begin_host takes host calls"),
        };
        let agent_name = conn.hello.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "agent".to_string());
        let real = host_access::resolve(&path, action).map_err(|e| RpcError::new(rpc::CODE_BAD_REQUEST, e))?;
        let settings = agent::get_host(&self.ctx, &vault.info.id);
        let guard = self.host_guard(&vault);
        let log = {
            let ctx = self.ctx.clone();
            let vault_id = vault.info.id.clone();
            let agent_name = agent_name.clone();
            let real = real.clone();
            move |approved: bool, outcome: &str| log_host(&ctx, &vault_id, &agent_name, action, &real, approved, outcome)
        };
        match host_access::decide(&settings, &guard, &real, action) {
            HostDecision::Refuse(why) => {
                log(false, "refused");
                Err(RpcError::new(rpc::CODE_FORBIDDEN, why))
            }
            HostDecision::Allow => {
                let task = tokio::task::spawn_blocking(move || run_host(&real, &call));
                Ok(Box::pin(async move {
                    let result = task.await.unwrap_or_else(|_| Err(RpcError::failed("the host call crashed")));
                    log(false, if result.is_ok() { "done" } else { "failed" });
                    result
                }))
            }
            HostDecision::Ask => {
                let (key, whose) = match &conn.session {
                    Some(session) => (format!("session:{session}"), "this session"),
                    None => (format!("vault:{}", vault.info.id), "this vault"),
                };
                let slot = PendingSlot::take(&self.pending, key, self.max_pending_per_agent).ok_or_else(|| {
                    RpcError::new(
                        rpc::CODE_TOO_MANY_PENDING,
                        format!(
                            "{whose} already has {} requests waiting for approval, the most it may have; \
                             wait until some are answered",
                            self.max_pending_per_agent
                        ),
                    )
                })?;
                let summary = match &call {
                    Call::HostWrite { content, .. } => match host_access::existing_size(&real) {
                        Some(old) => format!("Replace the file {} ({old} bytes) with {} bytes", real.display(), content.len()),
                        None => format!("Create the file {} ({} bytes)", real.display(), content.len()),
                    },
                    Call::HostRead { .. } => format!("Read the file {}", real.display()),
                    _ => format!("List the folder {}", real.display()),
                };
                let timeout = self.approval_timeout.unwrap_or_else(|| agent::approval_timeout(&self.ctx));
                let (id, rx) = self.approvals.request(
                    approvals::Request {
                        vault: vault.info.id.clone(),
                        vault_name: vault.info.name.clone(),
                        agent: agent_name,
                        action: format!("host {}", action.as_str()),
                        page: None,
                        summary,
                        diff: None,
                        session: conn.session.clone(),
                        tool_title: None,
                        tool_kind: None,
                    },
                    timeout,
                );
                let this = Arc::clone(self);
                let mut closed = conn.closed.clone();
                let path_given = path;
                Ok(Box::pin(async move {
                    let _slot = slot;
                    let outcome = tokio::select! {
                        outcome = this.approvals.wait(id, rx, timeout) => outcome,
                        () = wait_closing(&mut closed) => {
                            this.approvals.cancel(id);
                            ApprovalOutcome::Cancelled
                        }
                    };
                    match outcome {
                        ApprovalOutcome::Approved => {
                            if *closed.borrow() {
                                log(true, "cancelled");
                                return Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the agent went away before the action was done"));
                            }
                            // The user may have tightened host access while this
                            // waited, and the path may lead somewhere else now.
                            let settings = agent::get_host(&this.ctx, &vault.info.id);
                            let same = host_access::resolve(&path_given, action).ok().as_deref() == Some(real.as_path());
                            let verdict = if same {
                                host_access::decide(&settings, &this.host_guard(&vault), &real, action)
                            } else {
                                HostDecision::Refuse("the path changed while the request waited".into())
                            };
                            if let HostDecision::Refuse(why) = verdict {
                                log(true, "refused");
                                return Err(RpcError::new(rpc::CODE_FORBIDDEN, why));
                            }
                            let task = tokio::task::spawn_blocking({
                                let real = real.clone();
                                move || run_host(&real, &call)
                            });
                            let result = task.await.unwrap_or_else(|_| Err(RpcError::failed("the host call crashed")));
                            log(true, if result.is_ok() { "done" } else { "failed" });
                            result
                        }
                        ApprovalOutcome::Rejected => {
                            log(false, "rejected");
                            Err(this.rejection("the request", "nothing was touched"))
                        }
                        ApprovalOutcome::TimedOut => {
                            log(false, "timed_out");
                            Err(RpcError::new(
                                rpc::CODE_TIMED_OUT,
                                "nobody answered the approval request in time, so it counts as rejected; nothing was touched",
                            ))
                        }
                        ApprovalOutcome::Cancelled => {
                            log(false, "cancelled");
                            Err(RpcError::new(
                                rpc::CODE_SHUTTING_DOWN,
                                "the request was cancelled before it was approved (the daemon stopped or the agent went away); nothing was touched",
                            ))
                        }
                    }
                }))
            }
        }
    }

    fn begin_read(&self, vault: Arc<VaultHandle>, call: Call) -> Fut {
        let embed = Arc::clone(&self.embed);
        let task = tokio::task::spawn_blocking(move || read(&vault, &embed, call));
        Box::pin(async move { task.await.unwrap_or_else(|_| Err(RpcError::failed("the read crashed"))) })
    }

    /// A call about a temporary object (spec `temporary-objects`): its list,
    /// save and discard, a create with `temporary`, and a read or a change of
    /// an object the vault's temporary store holds. Any other call comes back
    /// as `Err` for the vault's own paths.
    ///
    /// Nothing here asks for approval, is logged as an agent change or goes
    /// into the commit journal: the vault does not change. Only a save writes
    /// into the vault, and only a person's client can ask for it.
    fn begin_temporary(self: &Arc<Self>, vault: &Arc<VaultHandle>, call: Call, conn: &Conn) -> Result<Result<Fut, RpcError>, Call> {
        let target = object_target(&call);
        let manages = matches!(call, Call::TemporaryList { .. } | Call::TemporarySave { .. } | Call::TemporaryDiscard { .. });
        if !manages && !creates_temporary(&call) && target.is_none() {
            return Err(call);
        }
        let temp = match vault.temporary() {
            Ok(temp) => temp,
            // Without a store nothing is temporary: only a call that needs
            // one fails.
            Err(_) if !manages && !creates_temporary(&call) => return Err(call),
            Err(e) => return Ok(Err(RpcError::failed(e))),
        };
        let held = target.as_deref().is_some_and(|id| cerbo_core::temporary::holds(&temp.page_ctx, id));
        if !manages && !creates_temporary(&call) && !held {
            return Err(call);
        }
        if self.shutdown.is_triggered() {
            return Ok(Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the daemon is stopping and takes no more writes")));
        }
        let vault_id = vault.info.id.clone();
        let events = self.events.clone();
        let tell = move |object: &str, change: rpc::TemporaryChange| {
            let _ = events.send(Event::TemporaryChanged { vault: vault_id.clone(), object: object.to_string(), change });
        };
        let crashed = || RpcError::failed("the operation on a temporary object crashed");
        match call {
            Call::TemporaryList { .. } => {
                let task = tokio::task::spawn_blocking(move || {
                    let list = cerbo_core::temporary::list(&temp.page_ctx).map_err(RpcError::failed)?;
                    serde_json::to_value(list).map_err(|e| RpcError::failed(e.to_string()))
                });
                Ok(Ok(Box::pin(async move { task.await.unwrap_or_else(|_| Err(crashed())) })))
            }
            Call::TemporarySave { object, .. } => {
                let id = match ops::page_id(&object) {
                    Ok(id) => id,
                    Err(e) => return Ok(Err(e)),
                };
                let tracker = Arc::clone(&self.tracker);
                // On the vault's queue: it writes into the vault.
                Ok(self.queue_job(Arc::clone(vault), None, move |vault, _| {
                    let _gate = vault.index_guard();
                    tracker.note(&vault.info.id, &id, Origin::App);
                    cerbo_core::temporary::save(&temp.page_ctx, &vault.page_ctx, &id).map_err(RpcError::failed)?;
                    tell(&id, rpc::TemporaryChange::Saved);
                    Ok(json!({ "uuid": id }))
                }))
            }
            Call::TemporaryDiscard { object, .. } | Call::PageTrash { page: object, .. } => {
                let id = match ops::page_id(&object) {
                    Ok(id) => id,
                    Err(e) => return Ok(Err(e)),
                };
                Ok(self.queue_job(Arc::clone(&temp), None, move |temp, _| {
                    cerbo_core::temporary::discard(&temp.page_ctx, &id).map_err(RpcError::failed)?;
                    tell(&id, rpc::TemporaryChange::Removed);
                    Ok(Value::Null)
                }))
            }
            Call::LinkAdd { .. } => Ok(Err(RpcError::failed(
                "a temporary object is not part of the vault's links: write the link in its text",
            ))),
            call if !call.is_write() => {
                let embed = Arc::clone(&self.embed);
                let task = tokio::task::spawn_blocking(move || marked_temporary(read(&temp, &embed, call)));
                Ok(Ok(Box::pin(async move { task.await.unwrap_or_else(|_| Err(crashed())) })))
            }
            call => {
                let making = creates_temporary(&call);
                if making && self.windows.load(Ordering::SeqCst) == 0 {
                    return Ok(Err(RpcError::failed(
                        "no Cerbo window is open to show a temporary object, so none was made: answer in text, or \
                         create a vault object if the person asked to keep it",
                    )));
                }
                let base = match &call {
                    Call::PageEdit { base_version: Some(version), .. } => match ops::parse_version(version) {
                        Some(base) => Some(base),
                        None => {
                            return Ok(Err(RpcError::new(
                                rpc::CODE_BAD_REQUEST,
                                "base_version is not a page version: pass the `version` that page_read returned",
                            )));
                        }
                    },
                    _ => None,
                };
                let origin: Origin = match conn.hello.client {
                    ClientKind::Agent => Origin::Agent,
                    other => other.into(),
                };
                let session = conn.session.clone();
                let sessions = Arc::clone(&self.sessions);
                let closed = (conn.hello.client == ClientKind::Agent).then(|| conn.closed.clone());
                Ok(self.queue_job(Arc::clone(&temp), closed, move |temp, events| {
                    let Written { page, result } = write(temp, call, base, origin, None, events);
                    if let Some(page) = &page {
                        tell(page, if making { rpc::TemporaryChange::Created } else { rpc::TemporaryChange::Changed });
                        // The session's feed links the object, as it does a
                        // vault object its agent changed.
                        if result.is_ok()
                            && let Some(session) = &session
                        {
                            sessions.page_changed(session, page, Vec::new());
                        }
                    }
                    marked_temporary(result)
                }))
            }
        }
    }

    /// A write. App and CLI connections go straight to the vault's queue; an
    /// agent's is judged by the vault's permission (design D6), read afresh so
    /// a change applies to connected agents at once.
    fn begin_write(self: &Arc<Self>, vault: Arc<VaultHandle>, mut call: Call, conn: &Conn) -> Result<Fut, RpcError> {
        let client = &conn.hello;
        if self.shutdown.is_triggered() {
            return Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the daemon is stopping and takes no more writes"));
        }
        // So is a bad attachment source. A `file://` address, as a message's
        // resource link gives it, is taken as its path.
        if let Call::AttachmentCreate { file, url, .. } = &mut call {
            if let Some(path) = file.as_deref().and_then(ops::file_uri_path) {
                *file = Some(path);
            }
            ops::check_attachment_create(file.as_deref(), url.as_deref())?;
        }
        // A bad import is refused before a person is asked about it.
        if let Call::OntologyImport { url, prefix, namespace, .. } = &call {
            ops::check_ontology_import(&vault, url, prefix.as_deref(), namespace.as_deref())?;
        }
        // The text the caller says its edit was written against, if it said.
        let given = match &call {
            Call::PageEdit { base_version: Some(version), .. } => Some(ops::parse_version(version).ok_or_else(|| {
                RpcError::new(
                    rpc::CODE_BAD_REQUEST,
                    "base_version is not a page version: pass the `version` that page_read returned",
                )
            })?),
            Call::MemoryWrite { base_version: Some(version), .. } => Some(ops::parse_version(version).ok_or_else(|| {
                RpcError::new(
                    rpc::CODE_BAD_REQUEST,
                    "base_version is not a memory version: pass the `version` that memory_read returned",
                )
            })?),
            _ => None,
        };
        if client.client != ClientKind::Agent {
            // The changes a person's Commit dialog showed (an agent's
            // `expected` is never taken: its approved base is computed here).
            let given = match &call {
                Call::GitCommit { expected: Some(print), .. } => Some(ops::parse_version(print).ok_or_else(|| {
                    RpcError::new(
                        rpc::CODE_BAD_REQUEST,
                        "expected is not a fingerprint: pass the `fingerprint` that git_draft_request returned",
                    )
                })?),
                _ => given,
            };
            return self.queue_write(vault, call, client.client.into(), None, given, None);
        }
        if call.is_person_only() {
            let message = match &call {
                Call::GitRestore { .. } => "restoring from a commit is not offered to agents: ask the user to restore the object",
                Call::GitDiscard { .. } => "discarding changes is not offered to agents: ask the user to discard them",
                Call::TrashEmpty { .. } => "emptying the trash is not offered to agents: ask the user to empty it",
                Call::GitInit { .. } => "enabling git is not offered to agents: ask the user to enable git for the vault",
                Call::GitRemote { .. } => "setting the remote is not offered to agents: ask the user to set the vault's remote",
                _ => "abort is not offered to agents: ask the user to abort the sync",
            };
            return Err(RpcError::new(rpc::CODE_FORBIDDEN, message));
        }
        // The local step alone and its start are for a person's CLI, which
        // fetches and pushes itself.
        if matches!(&call, Call::GitSync { merge_only, start, .. } if *merge_only || start.is_some()) {
            return Err(RpcError::new(
                rpc::CODE_BAD_REQUEST,
                "invalid argument for git_sync: it takes no arguments; nothing was done",
            ));
        }
        // The file of an attachment_create (change `agent-attachment-tools`):
        // one sent with this session's messages is the agent's to use; any
        // other is judged by host access for reading, and one the person did
        // not allow is asked about even under `auto`.
        let mut ask_about_file = false;
        if let Call::AttachmentCreate { file: Some(given), title, .. } = &mut call {
            let real = host_access::resolve(given, HostAction::Read).map_err(|e| RpcError::new(rpc::CODE_BAD_REQUEST, e))?;
            let own = conn.session.as_ref().is_some_and(|session| {
                let files = self.sessions.files_dir(&vault.info.id, session);
                real.starts_with(std::fs::canonicalize(&files).unwrap_or(files))
            });
            if own && title.as_deref().is_none_or(|t| t.trim().is_empty()) {
                // A message's file is stored as `<n>-<name>`: the attachment
                // gets the name the person's file had.
                let stored = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let name = stored.split_once('-').filter(|(n, _)| n.parse::<u32>().is_ok()).map(|(_, name)| name.to_string());
                *title = name.filter(|n| !n.is_empty());
            }
            if !own {
                let settings = agent::get_host(&self.ctx, &vault.info.id);
                match host_access::decide(&settings, &self.host_guard(&vault), &real, HostAction::Read) {
                    HostDecision::Refuse(why) => {
                        return Err(RpcError::new(rpc::CODE_FORBIDDEN, format!("{why}; nothing was added")));
                    }
                    HostDecision::Ask => ask_about_file = true,
                    HostDecision::Allow => {}
                }
            }
            *given = real.to_string_lossy().into_owned();
        }
        let agent_name = client.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "agent".to_string());
        let level = match agent::get_permission(&self.ctx, &vault.info.id) {
            AgentPermission::Auto if ask_about_file => AgentPermission::Approve,
            level => level,
        };
        // A memory change is the agent's own explicit call: applied without
        // approval, but never under `read` (spec `agent-memory`).
        if call.is_memory_write() {
            return match level {
                AgentPermission::Read => Err(read_only(&vault)),
                AgentPermission::Approve | AgentPermission::Auto => {
                    let closed = Some(conn.closed.clone());
                    let log = AgentLog::new(agent_name, false, conn.session.clone());
                    self.queue_write(vault, call, Origin::Agent, Some(log), given, closed)
                }
            };
        }
        match level {
            AgentPermission::Read => Err(read_only(&vault)),
            // Sync under `approve` merges at once and asks once, before the
            // push, showing the commits to push (spec `agent-vault-git`).
            AgentPermission::Approve if matches!(call, Call::GitSync { .. }) => {
                self.agent_sync_with_approval(vault, conn, agent_name)
            }
            AgentPermission::Auto => {
                let closed = Some(conn.closed.clone());
                let log = AgentLog::new(agent_name, false, conn.session.clone());
                self.queue_write(vault, call, Origin::Agent, Some(log), given, closed)
            }
            AgentPermission::Approve => {
                // The cap is the session's (or, on the main socket, the
                // vault's), not the connection's: an agent can open many.
                let (key, whose) = match &conn.session {
                    Some(session) => (format!("session:{session}"), "this session"),
                    None => (format!("vault:{}", vault.info.id), "this vault"),
                };
                let slot = PendingSlot::take(&self.pending, key, self.max_pending_per_agent).ok_or_else(|| {
                    RpcError::new(
                        rpc::CODE_TOO_MANY_PENDING,
                        format!(
                            "{whose} already has {} changes waiting for approval, the most it may have; \
                             wait until some are answered",
                            self.max_pending_per_agent
                        ),
                    )
                })?;
                // What the page was when the agent read it, if it said; else
                // when it asked: the approved edit replaces the whole page, so
                // it must not land on another text.
                // Likewise an approved commit must hold what the person saw.
                let base = given.or_else(|| match &call {
                    Call::PageEdit { page, .. } => ops::page_fingerprint(&vault, page),
                    Call::GitCommit { .. } => {
                        Some(ops::git_commit_draft_fingerprint(&vault, cerbo_core::git::Trigger::Agent))
                    }
                    // An approved resolution must write what the person saw.
                    Call::GitResolve { object, resolution, content, kind, .. } => Some(ops::git_resolve_fingerprint(
                        &vault,
                        object,
                        resolution.as_deref(),
                        content.as_deref(),
                        *kind,
                    )),
                    _ => None,
                });
                let mut closed = conn.closed.clone();
                let preview = ops::preview(&vault, &call);
                let timeout =
                    self.approval_timeout.unwrap_or_else(|| agent::approval_timeout(&self.ctx));
                let (id, rx) = self.approvals.request(
                    approvals::Request {
                        vault: vault.info.id.clone(),
                        vault_name: vault.info.name.clone(),
                        agent: agent_name.clone(),
                        action: call.action().unwrap_or("change").to_string(),
                        page: preview.page,
                        summary: preview.summary,
                        diff: preview.diff,
                        session: conn.session.clone(),
                        tool_title: None,
                        tool_kind: None,
                    },
                    timeout,
                );
                let this = Arc::clone(self);
                let session = conn.session.clone();
                Ok(Box::pin(async move {
                    let _slot = slot;
                    // The agent hanging up ends the request: nobody can be
                    // told the answer, so it is never applied.
                    let outcome = tokio::select! {
                        outcome = this.approvals.wait(id, rx, timeout) => outcome,
                        () = wait_closing(&mut closed) => {
                            this.approvals.cancel(id);
                            ApprovalOutcome::Cancelled
                        }
                    };
                    match outcome {
                        ApprovalOutcome::Approved => {
                            let gone = *closed.borrow();
                            if gone {
                                return Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the agent went away before the change was applied"));
                            }
                            // The user may have tightened the vault while this waited.
                            if !agent::get_permission(&this.ctx, &vault.info.id).can_write() {
                                return Err(read_only(&vault));
                            }
                            let log = Some(AgentLog::new(agent_name, true, session));
                            match this.queue_write(vault, call, Origin::Agent, log, base, Some(closed)) {
                                Ok(done) => done.await,
                                Err(e) => Err(e),
                            }
                        }
                        ApprovalOutcome::Rejected => {
                            Err(this.rejection("the change", "the vault is unchanged"))
                        }
                        ApprovalOutcome::TimedOut => Err(RpcError::new(
                            rpc::CODE_TIMED_OUT,
                            "nobody answered the approval request in time, so it counts as rejected; the vault is unchanged",
                        )),
                        ApprovalOutcome::Cancelled => Err(RpcError::new(
                            rpc::CODE_SHUTTING_DOWN,
                            "the change was cancelled before it was approved (the daemon stopped or the agent went away); the vault is unchanged",
                        )),
                    }
                }))
            }
        }
    }

    /// Run `job` on the vault's write queue, alone, like a write; refused
    /// there when the requester hung up meanwhile.
    fn queue_job<T: Send + 'static>(
        &self,
        vault: Arc<VaultHandle>,
        closed: Option<watch::Receiver<bool>>,
        job: impl FnOnce(&VaultHandle, &broadcast::Sender<Event>) -> Result<T, RpcError> + Send + 'static,
    ) -> Result<JobFut<T>, RpcError> {
        let before_write = self.before_write.clone();
        let events = self.events.clone();
        let job_vault = Arc::clone(&vault);
        let queued = vault.queue.submit(move || {
            if let Some(hook) = &before_write {
                hook();
            }
            if closed.is_some_and(|closed| *closed.borrow()) {
                return Err(RpcError::new(
                    rpc::CODE_SHUTTING_DOWN,
                    "the agent went away before the change was applied, so it was not applied",
                ));
            }
            job(&job_vault, &events)
        });
        let done = queued
            .map_err(|_| RpcError::new(rpc::CODE_SHUTTING_DOWN, "the daemon is stopping and takes no more writes"))?;
        Ok(Box::pin(async move { done.await.unwrap_or_else(|_| Err(RpcError::failed("the write crashed"))) }))
    }

    /// An agent's `git_sync` under `approve` (spec `agent-vault-git` "Sync
    /// tool"): fetch and merge (or resume a stopped sync) on the write queue,
    /// then, when the branch has commits the remote lacks, ask a person once,
    /// showing them, and push only those after the approval. Conflicts are
    /// answered at once, with their texts; nothing is pushed then.
    fn agent_sync_with_approval(
        self: &Arc<Self>,
        vault: Arc<VaultHandle>,
        conn: &Conn,
        agent_name: String,
    ) -> Result<Fut, RpcError> {
        let (key, whose) = match &conn.session {
            Some(session) => (format!("session:{session}"), "this session"),
            None => (format!("vault:{}", vault.info.id), "this vault"),
        };
        let slot = PendingSlot::take(&self.pending, key, self.max_pending_per_agent).ok_or_else(|| {
            RpcError::new(
                rpc::CODE_TOO_MANY_PENDING,
                format!(
                    "{whose} already has {} changes waiting for approval, the most it may have; \
                     wait until some are answered",
                    self.max_pending_per_agent
                ),
            )
        })?;
        let local = self.queue_job(Arc::clone(&vault), Some(conn.closed.clone()), ops::git_sync_local)?;
        let this = Arc::clone(self);
        let mut closed = conn.closed.clone();
        let session = conn.session.clone();
        Ok(Box::pin(async move {
            let _slot = slot;
            let ops::SyncPlan { mut report, push } = local.await?;
            let Some(plan) = push else { return Ok(report) };
            let count = plan.commits.len();
            let mut summary = format!(
                "Push {count} commit{} to the remote branch {}",
                if count == 1 { "" } else { "s" },
                plan.branch
            );
            if let Some(remote) = &plan.remote {
                summary.push_str(&format!(" of {remote}"));
            }
            let list: String = plan.commits.iter().map(|c| format!("{} {}\n", &c.commit[..c.commit.len().min(10)], c.subject)).collect();
            let timeout = this.approval_timeout.unwrap_or_else(|| agent::approval_timeout(&this.ctx));
            let (id, rx) = this.approvals.request(
                approvals::Request {
                    vault: vault.info.id.clone(),
                    vault_name: vault.info.name.clone(),
                    agent: agent_name,
                    action: "git_sync".to_string(),
                    page: None,
                    summary,
                    diff: Some(list),
                    session,
                    tool_title: None,
                    tool_kind: None,
                },
                timeout,
            );
            let outcome = tokio::select! {
                outcome = this.approvals.wait(id, rx, timeout) => outcome,
                () = wait_closing(&mut closed) => {
                    this.approvals.cancel(id);
                    ApprovalOutcome::Cancelled
                }
            };
            let kept = "the merge stays local and nothing was pushed";
            match outcome {
                ApprovalOutcome::Approved => {
                    if *closed.borrow() {
                        return Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the agent went away before the push"));
                    }
                    if !agent::get_permission(&this.ctx, &vault.info.id).can_write() {
                        return Err(read_only(&vault));
                    }
                    let head = plan.head.clone();
                    let pushed = this
                        .queue_job(vault, Some(closed), move |v, _| ops::git_push_approved(v, &head))?
                        .await?;
                    report["pushed"] = pushed;
                    Ok(report)
                }
                ApprovalOutcome::Rejected => {
                    Err(this.rejection("the push", kept))
                }
                ApprovalOutcome::TimedOut => Err(RpcError::new(
                    rpc::CODE_TIMED_OUT,
                    format!("nobody answered the approval request in time, so it counts as rejected; {kept}"),
                )),
                ApprovalOutcome::Cancelled => Err(RpcError::new(
                    rpc::CODE_SHUTTING_DOWN,
                    format!("the push was cancelled before it was approved (the daemon stopped or the agent went away); {kept}"),
                )),
            }
        }))
    }

    /// Put a write on its vault's queue. With `log`, an applied change is
    /// appended to the agent change log from the queue, right after it ran.
    fn queue_write(
        &self,
        vault: Arc<VaultHandle>,
        call: Call,
        origin: Origin,
        log: Option<AgentLog>,
        base: Option<u64>,
        closed: Option<watch::Receiver<bool>>,
    ) -> Result<Fut, RpcError> {
        let tracker = Arc::clone(&self.tracker);
        let ctx = self.ctx.clone();
        let job_vault = Arc::clone(&vault);
        let before_write = self.before_write.clone();
        let sessions = Arc::clone(&self.sessions);
        let events = self.events.clone();
        let queued = vault.queue.submit(move || {
            if let Some(hook) = &before_write {
                hook();
            }
            // The requester hanging up while this waited in the queue ends
            // the write: nobody can be told how it went, so it is not applied.
            // Checked here, right before writing, not only when it was queued.
            if closed.is_some_and(|closed| *closed.borrow()) {
                return Err(RpcError::new(
                    rpc::CODE_SHUTTING_DOWN,
                    "the agent went away before the change was applied, so it was not applied",
                ));
            }
            let id = job_vault.info.id.clone();
            let action = call.action().unwrap_or("change");
            // A memory write commits itself; the journal must not credit it later.
            let commits_itself = call.is_memory_write();
            // Attribute the file events before the files change.
            let target = target_page(&call);
            if let Some(page) = &target {
                tracker.note(&id, page, origin);
            }
            // An agent's write to a diffable object shows as a diff in its
            // session's feed (spec `object-types`): its files' texts before
            // the write, none for an object the write makes.
            let in_session = log.as_ref().is_some_and(|l| l.session.is_some());
            let before = if !in_session {
                None
            } else {
                match target.clone().or_else(|| written_memory(&call)) {
                    Some(page) => ops::diff_texts(&job_vault, &page),
                    None if creates_text(&call) => Some(Default::default()),
                    None => None,
                }
            };
            let agent = log.as_ref().map(|l| l.agent.clone());
            let (Written { page, result }, warnings) = cerbo_core::guide::collecting_warnings(|| {
                write(&job_vault, call, base, origin, agent.as_deref(), &events)
            });
            let result = with_warnings(result, warnings);
            if let Some(page) = &page {
                tracker.note(&id, page, origin);
                if let Some(log) = &log {
                    // The next commit names the agent (design D9). A page
                    // made by a write that then failed half-way is noted too:
                    // its files changed.
                    if !commits_itself {
                        ops::record_agent_write(&job_vault, page, &log.agent);
                    }
                    let entry = ChangeEntry {
                        time: approvals::now_secs(),
                        vault: id.clone(),
                        page: page.clone(),
                        agent: log.agent.clone(),
                        action: action.to_string(),
                        approved: log.approved,
                        outcome: None,
                    };
                    if let Err(e) = agent::append_change(&ctx, &entry) {
                        eprintln!("cerboid: cannot record an agent change: {e}");
                    }
                    // The page change also goes into the feed of the session whose
                    // agent made it, once it is applied.
                    if result.is_ok()
                        && let Some(session) = &log.session
                    {
                        let after = before.as_ref().and_then(|_| ops::diff_texts(&job_vault, page));
                        let files = match before.zip(after) {
                            Some((before, after)) => ops::changed_files(&job_vault, page, &before, &after),
                            None => Vec::new(),
                        };
                        sessions.page_changed(session, page, files);
                    }
                }
            }
            result
        });
        let done = queued
            .map_err(|_| RpcError::new(rpc::CODE_SHUTTING_DOWN, "the daemon is stopping and takes no more writes"))?;
        Ok(Box::pin(async move { done.await.unwrap_or_else(|_| Err(RpcError::failed("the write crashed"))) }))
    }
}

/// The daemon's resident set size from `/proc` (Linux); none elsewhere.
fn resident_memory_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// One subscribed app connection, counted until dropped.
struct WindowGuard(Arc<AtomicUsize>);

impl WindowGuard {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(Arc::clone(count))
    }
}

impl Drop for WindowGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The object a call reads or changes by its id, when it names one: a
/// temporary object is found by it (spec `temporary-objects`).
fn object_target(call: &Call) -> Option<String> {
    let id = match call {
        Call::PageRead { page, .. } => page,
        Call::DatabaseRead { database, .. } => database,
        Call::CanvasRead { canvas, .. } => canvas,
        _ => return target_page(call),
    };
    ops::page_id(id).ok()
}

/// Whether `call` asks for a temporary object to be made.
fn creates_temporary(call: &Call) -> bool {
    matches!(
        call,
        Call::PageCreate { temporary: true, .. }
            | Call::DatabaseCreate { temporary: true, .. }
            | Call::CanvasCreate { temporary: true, .. }
    )
}

/// `result` with `temporary: true`, so the caller knows what it holds.
fn marked_temporary(result: OpResult) -> OpResult {
    result.map(|mut value| {
        if let Some(fields) = value.as_object_mut() {
            fields.insert("temporary".to_string(), Value::Bool(true));
        }
        value
    })
}

/// Who an applied write is recorded for.
struct AgentLog {
    agent: String,
    approved: bool,
    /// The agent session the change was made in, if any.
    session: Option<String>,
}

impl AgentLog {
    fn new(agent: String, approved: bool, session: Option<String>) -> Self {
        Self { agent, approved, session }
    }
}

/// Do the file operation of a host call on the resolved path.
fn run_host(real: &Path, call: &Call) -> OpResult {
    let done = match call {
        Call::HostList { .. } => host_access::list_dir(real),
        Call::HostRead { offset, limit, .. } => host_access::read_file(real, *offset, *limit),
        Call::HostWrite { content, .. } => host_access::write_file(real, content),
        _ => return Err(RpcError::failed("not a host call")),
    };
    done.map_err(RpcError::failed)
}

/// Record a host action in the agent change log.
fn log_host(
    ctx: &CerboContext,
    vault: &str,
    agent: &str,
    action: HostAction,
    real: &Path,
    approved: bool,
    outcome: &str,
) {
    let entry = ChangeEntry {
        time: approvals::now_secs(),
        vault: vault.to_string(),
        page: real.display().to_string(),
        agent: agent.to_string(),
        action: format!("host_{}", action.as_str()),
        approved,
        outcome: Some(outcome.to_string()),
    };
    if let Err(e) = agent::append_change(ctx, &entry) {
        eprintln!("cerboid: cannot record a host action: {e}");
    }
}

fn read_only(vault: &VaultHandle) -> RpcError {
    RpcError::new(
        rpc::CODE_READ_ONLY,
        format!(
            "the vault \"{}\" is read-only for agents, so this change was refused; only the user can allow agents to change it",
            vault.info.name
        ),
    )
}

/// The object a page tool works on, for the guard that keeps an agent's page
/// tools off memories (spec `agent-memory`, "Page tools skip memories").
/// Backlinks and outgoing links are left out: they may name memories.
fn page_tool_target(call: &Call) -> Option<&str> {
    match call {
        Call::PageRead { page, .. }
        | Call::PageEdit { page, .. }
        | Call::PageRename { page, .. }
        | Call::PageMove { page, .. }
        | Call::PageTrash { page, .. }
        | Call::Similar { page, .. } => Some(page),
        Call::LinkAdd { from, .. } => Some(from),
        _ => None,
    }
}

/// The page a write names up front, when it names one.
fn target_page(call: &Call) -> Option<String> {
    let id = match call {
        Call::PageEdit { page, .. }
        | Call::PageRename { page, .. }
        | Call::PageMove { page, .. }
        | Call::PageTrash { page, .. } => page,
        Call::AttachmentRename { attachment, .. }
        | Call::AttachmentMove { attachment, .. }
        | Call::AttachmentTrash { attachment, .. } => attachment,
        Call::DatabaseEdit { database, .. } => database,
        Call::CanvasEdit { canvas, .. } => canvas,
        Call::LinkAdd { from, .. } => from,
        _ => return None,
    };
    ops::page_id(id).ok()
}

/// The memory a memory write changes, when it names one.
fn written_memory(call: &Call) -> Option<String> {
    match call {
        Call::MemoryWrite { memory: Some(id), .. } => ops::page_id(id).ok(),
        _ => None,
    }
}

/// Whether `call` makes a new diffable object, whose files start empty.
fn creates_text(call: &Call) -> bool {
    matches!(
        call,
        Call::PageCreate { .. }
            | Call::MemoryWrite { memory: None, .. }
            | Call::DatabaseCreate { .. }
            | Call::CanvasCreate { .. }
            | Call::ViewCreate { .. }
            | Call::OntologyCreate { .. }
    )
}

fn read(vault: &VaultHandle, embed: &EmbedWorker, call: Call) -> OpResult {
    match call {
        Call::PageList { .. } => ops::page_list(vault),
        Call::PageRead { page, .. } => ops::page_read(vault, &page),
        Call::AttachmentList { page, .. } => ops::attachment_list(vault, page.as_deref()),
        Call::AttachmentInfo { attachment, .. } => ops::attachment_info(vault, &attachment),
        Call::Links { .. } => ops::links(vault),
        Call::Backlinks { page, .. } => ops::backlinks(vault, &page),
        Call::OutgoingLinks { page, .. } => ops::outgoing_links(vault, &page),
        Call::SearchText { query, limit, types, annotated, .. } => ops::search_text(vault, &query, limit, types, annotated),
        Call::SearchHybrid { query, limit, types, annotated, .. } => {
            ops::search_hybrid(vault, embed, query, limit, types, annotated)
        }
        Call::SearchSemantic { query, limit, types, annotated, .. } => {
            ops::search_semantic(vault, embed, query, limit, types, annotated)
        }
        Call::Similar { page, limit, types, annotated, .. } => {
            ops::similar(vault, embed, &page, limit, types, annotated)
        }
        Call::Sparql { query, .. } => ops::sparql(vault, &query),
        Call::ViewList { .. } => ops::view_list(vault),
        Call::ViewGet { view, .. } => ops::view_get(vault, &view),
        Call::MemoryList { .. } => ops::memory_list(vault),
        Call::MemoryRead { memory, .. } => ops::memory_read(vault, &memory),
        Call::DatabaseList { .. } => ops::database_list(vault),
        Call::DatabaseRead { database, .. } => ops::database_read(vault, &database),
        Call::CanvasList { .. } => ops::canvas_list(vault),
        Call::CanvasRead { canvas, .. } => ops::canvas_read(vault, &canvas),
        Call::PagesOfClass { class, .. } => ops::pages_of_class(vault, &class),
        Call::IndexStatus { .. } => ops::index_status(vault),
        Call::TrashList { .. } => ops::trash_list(vault),
        Call::OntologyList { .. } => ops::ontology_list(vault),
        Call::OntologyTypes { prefix, .. } => ops::ontology_types(vault, &prefix),
        Call::GitStatus { .. } => ops::git_status(vault),
        Call::GitLog { object, limit, .. } => ops::git_log(vault, object.as_deref(), limit),
        Call::GitShow { commit, .. } => ops::git_show(vault, commit.as_deref()),
        Call::GitObjectVersions { object, commit, .. } => ops::git_object_versions(vault, &object, commit.as_deref()),
        Call::GitDraftRequest { .. } => ops::git_draft_request(vault),
        Call::GitConflicts { .. } => ops::git_conflicts(vault),
        other => Err(RpcError::failed(format!("not a read: {other:?}"))),
    }
}

/// A write's result with the guide-file warnings it raised (a `README.md` or
/// `AGENTS.md` whose Cerbo markers are broken, spec `vault-guide-files`) in a
/// `warnings` field, so the agent is told. A result that is not an object, or
/// a failed write, keeps its shape; its warnings go to the daemon's log.
fn with_warnings(result: OpResult, warnings: Vec<String>) -> OpResult {
    if warnings.is_empty() {
        return result;
    }
    match result {
        Ok(serde_json::Value::Object(mut fields)) => {
            fields.insert("warnings".to_string(), serde_json::json!(warnings));
            Ok(serde_json::Value::Object(fields))
        }
        other => {
            for warning in &warnings {
                eprintln!("cerboid: Warning: {warning}");
            }
            other
        }
    }
}

/// Run one write. `agent` names the agent that asked, if one did.
fn write(
    vault: &VaultHandle,
    call: Call,
    base: Option<u64>,
    origin: Origin,
    agent: Option<&str>,
    events: &broadcast::Sender<Event>,
) -> Written {
    match call {
        Call::GitCommit { body, exit, deadline_ms, .. } => {
            // An agent's commit is always `agent`: `exit` is a person's
            // client quitting (agents' arguments never carry it).
            let trigger = match (origin == Origin::Agent, exit) {
                (true, _) => cerbo_core::git::Trigger::Agent,
                (false, true) => cerbo_core::git::Trigger::Exit,
                (false, false) => cerbo_core::git::Trigger::User,
            };
            let deadline = deadline_ms.map(|ms| std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms));
            ops::git_commit(vault, body.as_deref(), trigger, base, deadline)
        }
        Call::GitSync { merge_only, start, auth, ssh, .. } => {
            let given = auth.map(|a| cerbo_core::git::BasicAuth { username: a.username, password: a.token });
            ops::git_sync(vault, merge_only, start.as_deref(), origin == Origin::Agent, given, ssh, events)
        }
        Call::GitResolve { object, resolution, content, kind, .. } => {
            let by = if origin == Origin::Agent { Some(agent.unwrap_or("agent")) } else { None };
            ops::git_resolve(vault, &object, resolution.as_deref(), content, kind, by, base)
        }
        Call::GitAbort { .. } => ops::git_abort(vault),
        Call::GitRestore { object, commit, .. } => ops::git_restore(vault, &object, &commit),
        Call::GitDiscard { object, .. } => ops::git_discard(vault, &object),
        Call::TrashEmpty { .. } => ops::trash_empty(vault),
        Call::GitInit { remote, .. } => ops::git_init(vault, remote.as_deref()),
        Call::GitRemote { url, .. } => ops::git_remote(vault, &url),
        Call::PageCreate { title, content, path, .. } => ops::page_create(vault, title, content, path),
        Call::PageEdit { page, content, .. } => ops::page_edit_if(vault, &page, content, base),
        Call::PageRename { page, title, .. } => ops::page_rename(vault, &page, title),
        Call::PageMove { page, path, .. } => ops::page_move(vault, &page, path),
        Call::PageTrash { page, .. } => ops::page_trash(vault, &page),
        Call::AttachmentCreate { file, url, title, path, .. } => ops::attachment_create(vault, file, url, title, path),
        Call::AttachmentRename { attachment, title, .. } => ops::attachment_rename(vault, &attachment, title),
        Call::AttachmentMove { attachment, path, .. } => ops::attachment_move(vault, &attachment, path),
        Call::AttachmentTrash { attachment, .. } => ops::attachment_trash(vault, &attachment),
        Call::MemoryWrite { memory, title, description, kind, body, .. } => ops::memory_write(
            vault,
            cerbo_core::memory::MemoryInput { uuid: memory, title, description, kind, body },
            base,
            agent,
        ),
        Call::MemoryDelete { memory, .. } => ops::memory_delete(vault, &memory, agent),
        Call::ViewCreate { title, nodes, .. } => ops::view_create(vault, &title, &nodes),
        Call::ViewUpdate { view, title, nodes, .. } => ops::view_update(vault, &view, title.as_deref(), &nodes),
        Call::ViewDelete { view, .. } => ops::view_delete(vault, &view),
        Call::DatabaseCreate { title, path, .. } => ops::database_create(vault, &title, path),
        Call::DatabaseEdit { database, edit, .. } => ops::database_edit(vault, &database, edit),
        Call::CanvasCreate { title, path, .. } => ops::canvas_create(vault, &title, path),
        Call::CanvasEdit { canvas, operations, base_version, .. } => {
            ops::canvas_edit(vault, &canvas, operations, base_version.as_deref())
        }
        Call::LinkAdd { from, to, .. } => ops::link_add(vault, &from, &to),
        Call::IndexRebuild { .. } => ops::index_rebuild(vault),
        Call::PageRestore { page, .. } => ops::page_restore(vault, &page),
        Call::OntologyImport { url, prefix, namespace, .. } => {
            ops::ontology_import(vault, &url, prefix.as_deref(), namespace.as_deref())
        }
        Call::OntologyCreate { prefix, title, .. } => ops::ontology_create(vault, &prefix, title.as_deref()),
        Call::OntologyAddType { prefix, name, label, comment, parent, .. } => {
            ops::ontology_add_type(vault, &prefix, &name, label.as_deref(), comment.as_deref(), parent.as_deref())
        }
        other => Written { page: None, result: Err(RpcError::failed(format!("not a write: {other:?}"))) },
    }
}

/// Agent login stores host file tools never reach: all of OpenCode's data
/// directory (`auth.json` and OpenCode 2's `opencode.db` with its WAL/SHM
/// files), Claude Code's credentials file, Codex's home and Antigravity's
/// data directory.
fn private_agent_login_paths(env: &crate::agents::HostEnv) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(data) = env.data_home() {
        dirs.push(data.join("opencode"));
    }
    let claude = env.claude_config_dir.clone().or_else(|| env.home.as_ref().map(|h| h.join(".claude")));
    if let Some(claude) = claude {
        dirs.push(claude.join(".credentials.json"));
    }
    if let Some(codex) = env.codex_dir() {
        dirs.push(codex);
    }
    if let Some(home) = &env.home {
        dirs.push(home.join(".gemini/antigravity-cli"));
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_tools_never_reach_the_opencode_login_store() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let data = root.join("data");
        std::fs::create_dir_all(data.join("opencode")).unwrap();
        std::fs::create_dir_all(data.join("notes")).unwrap();
        let env = crate::agents::HostEnv { home: Some(root.join("home")), xdg_data_home: Some(data.clone()), ..Default::default() };
        let guard = cerbo_core::host_access::Guard { protected: private_agent_login_paths(&env), ..Default::default() };
        for name in ["opencode.db", "opencode.db-wal", "opencode.db-shm", "auth.json"] {
            let path = data.join("opencode").join(name);
            assert!(cerbo_core::host_access::never_reachable(&path, &guard).is_some(), "{name} must be private");
        }
        assert!(cerbo_core::host_access::never_reachable(&data, &guard).is_some());
        assert!(cerbo_core::host_access::never_reachable(&data.join("notes"), &guard).is_none());
    }

    #[test]
    fn host_tools_never_reach_codex_or_antigravity_login_stores() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let home = root.join("home");
        let codex = root.join("codex-home");
        let env = crate::agents::HostEnv {
            home: Some(home.clone()),
            codex_home: Some(codex.clone()),
            ..Default::default()
        };
        let guard = cerbo_core::host_access::Guard { protected: private_agent_login_paths(&env), ..Default::default() };
        for path in [codex.join("auth.json"), codex, home.join(".gemini/antigravity-cli/antigravity-oauth-token"), home.join(".gemini/antigravity-cli")] {
            assert!(cerbo_core::host_access::never_reachable(&path, &guard).is_some(), "{} must be private", path.display());
        }
        assert!(cerbo_core::host_access::never_reachable(&home.join(".config/other"), &guard).is_none());
    }
}
