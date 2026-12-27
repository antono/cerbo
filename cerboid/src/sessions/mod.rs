//! Agent sessions (design D1-D7, D9): the daemon starts an agent CLI in its
//! sandbox, speaks ACP to it, keeps the feed of what happens in a store outside
//! the vault and tells subscribed clients.
//!
//! A [`Manager`] owns every session of the daemon. A session is a stored feed
//! ([`store`]) plus, while its agent runs, a [`Live`]: the ACP client, the
//! session's own socket and the task that turns what the agent says into
//! feed events. Windows and the CLI are viewers: they call the session API of
//! the daemon and listen to [`Event::Session`].
//!
//! One task per live session ("the driver") is the only writer of the agent's
//! output into the feed, so the feed has the order the agent spoke in, and a
//! turn's end always comes after its last chunk.

pub mod attachments;
pub mod choices;
pub mod permission;
pub mod store;

use crate::acp::{
    AcpClient, AcpError, AcpEvent, AcpEvents, AgentCapabilities, ClientOptions, ContentBlock, McpServer, PermissionRequest,
    ResourceContents, SessionNotification, SessionUpdate, StopReason, ToolCallContent,
};
use crate::agents::{self, AgentRegistry, HostEnv};
use crate::approvals::{self, Approvals};
use crate::sandbox::{self, Confinement, Launch, RealFs, SessionSpec};
use cerbo_core::agent;
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::{
    self, AgentChoice, AgentDefaults, AttachmentInfo, AgentKind, AgentOptionsInfo, ApprovalOutcome, Event, OpenState, PageRef, ResumeHow, RpcError, SessionEvent, SessionEventBody, SessionInfo, SessionState,
};
use cerbo_core::CerboContext;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use store::{AppendError, LogWriter, Meta, Store};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;

/// How long a found agent list is trusted before the next `agent_list` looks
/// again (an agent may have been installed meanwhile).
const REGISTRY_TTL: Duration = Duration::from_secs(30);
/// The title of a session before its first message.
const DEFAULT_TITLE: &str = "New session";
/// The longest title taken from a first message, in characters.
const TITLE_CHARS: usize = 80;
/// How much of an earlier conversation is handed to an agent that cannot load
/// its own session, in characters (the end of it is kept).
const TRANSCRIPT_CHARS: usize = 12_000;
/// The longest tool title and the longest title of an approval card, in
/// characters.
const SUMMARY_CHARS: usize = 400;
/// The longest tool input or output kept in a feed event, in characters: the
/// row shows a line of it and the whole of it when expanded.
const TOOL_TEXT_CHARS: usize = 16 * 1024;
/// The longest text of one `agent_text` or `agent_thought` event, in
/// characters: what the agent sends beyond it is cut. Agents stream small
/// chunks; this only stops one huge chunk from filling the feed.
const CHUNK_CHARS: usize = 64 * 1024;
/// The longest tool call id, kind or status kept in a feed event.
const ID_CHARS: usize = 200;
/// How many tool calls are remembered to count the results of a search.
const TOOL_MEMORY: usize = 256;

/// The parts of the environment the session manager looks at; tests give
/// their own.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The real user's environment: `PATH`, home, data directory.
    pub host: HostEnv,
    /// `CERBO_BWRAP`, the bubblewrap to use.
    pub bwrap_env: Option<OsString>,
    /// `CERBO_BIN`, the `cerbo` an agent runs as its MCP server.
    pub cerbo_bin_env: Option<OsString>,
    /// The daemon's own executable (to find `cerbo` beside it).
    pub current_exe: Option<PathBuf>,
    /// The directory of the per-session socket directories.
    pub sockets_dir: PathBuf,
    /// The most a session's feed file may hold, in bytes.
    pub feed_cap: u64,
    /// Agilo is the only agent and runs in this process (Android; change
    /// `add-agilo-android`): no binaries, no sandbox, the `cerbo` tools
    /// served in-process.
    pub agilo_in_process: bool,
}

impl Settings {
    pub fn from_process(paths: &DaemonPaths) -> Self {
        Self {
            host: HostEnv::from_process(),
            bwrap_env: std::env::var_os("CERBO_BWRAP"),
            cerbo_bin_env: std::env::var_os("CERBO_BIN"),
            current_exe: std::env::current_exe().ok(),
            sockets_dir: paths.dir.join("sessions"),
            feed_cap: store::FEED_CAP_BYTES,
            // `CERBO_AGILO_IN_PROCESS=1`: the Android way on another system (e2e).
            agilo_in_process: cfg!(target_os = "android") || std::env::var_os("CERBO_AGILO_IN_PROCESS").is_some_and(|v| v == "1"),
        }
    }

    fn data_root(&self) -> Result<PathBuf, String> {
        self.host
            .data_home()
            .map(|d| d.join("cerbo"))
            .ok_or_else(|| "neither XDG_DATA_HOME nor HOME is set: no place for the session store".to_string())
    }
}

/// The vault a session works in.
#[derive(Debug, Clone)]
pub struct VaultRef {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
}

/// A session's socket: while it lives the listener runs; dropping it stops
/// the listener, closes its connections and removes the socket directory.
pub struct SocketGuard {
    dir: PathBuf,
    task: JoinHandle<()>,
    close: watch::Sender<bool>,
}

impl SocketGuard {
    pub fn new(dir: PathBuf, task: JoinHandle<()>, close: watch::Sender<bool>) -> Self {
        Self { dir, task, close }
    }

    /// The socket directory of a text-only session: made (mode 0700) like a
    /// real one, since the sandbox binds it, but with no socket in it.
    fn empty(dir: &Path) -> Result<Self, String> {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        if let Some(parent) = dir.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(parent).map_err(|e| err(parent, e))?;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700)).map_err(|e| err(parent, e))?;
        }
        let _ = std::fs::remove_dir_all(dir);
        std::fs::DirBuilder::new().mode(0o700).create(dir).map_err(|e| err(dir, e))?;
        Ok(Self::new(dir.to_path_buf(), tokio::spawn(async {}), watch::channel(false).0))
    }
}

impl Drop for SocketGuard {
    fn drop(&mut self) {
        self.close.send_replace(true);
        self.task.abort();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Opens the socket of a session: `(session id, vault id, socket directory)`.
/// The daemon's server provides it; the directory is created by it. It is
/// shared because the start of an agent goes on after `create` has answered.
pub type SocketOpener = Arc<dyn Fn(&str, &str, &Path) -> Result<SocketGuard, String> + Send + Sync>;

// ── Sessions ─────────────────────────────────────────────────────────────────

struct Inner {
    meta: Meta,
    log: LogWriter,
}

struct Session {
    id: String,
    vault: String,
    vault_name: String,
    agent: AgentKind,
    inner: Mutex<Inner>,
    live: Mutex<Option<Arc<Live>>>,
    /// Set when the session is being ended on purpose, so the agent's exit is
    /// not reported as a failure.
    ending: AtomicBool,
    /// Set once the feed hit its size limit and the session is being failed.
    capped: AtomicBool,
}

impl Session {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn info(&self) -> SessionInfo {
        let mut info = self.lock().meta.info();
        if let Some(live) = self.live() {
            info.choices = live.choices();
        }
        info
    }

    fn live(&self) -> Option<Arc<Live>> {
        self.live.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// What runs while a session's agent does.
struct Live {
    client: Arc<AcpClient>,
    /// The agent's own id of the session.
    acp_session: String,
    caps: AgentCapabilities,
    /// The agent only answers in text (`text_only` of `session_create`): it
    /// has no `cerbo` tools and every tool permission it asks for is refused.
    text_only: bool,
    socket: Mutex<Option<SocketGuard>>,
    /// Tool permission cards of this session that wait for a person.
    tool_approvals: Mutex<HashSet<u64>>,
    /// A transcript of an earlier conversation, sent with the next message
    /// (resume without `session/load`).
    context: Mutex<Option<String>>,
    done: mpsc::UnboundedSender<PromptDone>,
    /// Titles of the running search tool calls of cerbo, by call id, to turn
    /// their result into a count.
    searches: Mutex<HashMap<String, String>>,
    /// The model and effort choices the agent reports.
    choices: Mutex<Vec<AgentChoice>>,
    /// What is open in the window, as the agent was last told; none before
    /// the first message (change `agent-sees-open-object`).
    told_open: Mutex<Option<OpenState>>,
    /// The vault's host access as the agent was last told; none before the
    /// first message (change `agent-sees-host-paths`).
    told_host: Mutex<Option<cerbo_core::host_access::HostSettings>>,
}

impl Live {
    fn choices(&self) -> Vec<AgentChoice> {
        self.choices.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

enum PromptDone {
    Finished(Result<StopReason, AcpError>),
}

/// Why a session did not start, for the feed.
struct StartFailure {
    reason: String,
    stderr_tail: Option<String>,
    /// The session was ended (or the daemon stopped) while it started: nothing
    /// failed, and whoever ended it has said so.
    aborted: bool,
}

impl StartFailure {
    fn of(error: &AcpError, client: Option<&AcpClient>) -> Self {
        let (reason, tail) = match error {
            AcpError::Exited(info) => {
                let text = info.to_string();
                let reason = text.split("; stderr:").next().unwrap_or(&text).to_string();
                (reason, Some(info.stderr_tail.clone()))
            }
            other => (other.to_string(), client.map(AcpClient::stderr_tail)),
        };
        Self { reason, stderr_tail: tail.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()), aborted: false }
    }

    fn plain(reason: impl Into<String>) -> Self {
        Self { reason: reason.into(), stderr_tail: None, aborted: false }
    }

    fn aborted() -> Self {
        Self { reason: "the session ended while the agent started".to_string(), stderr_tail: None, aborted: true }
    }
}

/// A session id held while its agent starts, so no second start of it can
/// begin. Released when dropped.
struct Reservation {
    manager: Arc<Manager>,
    id: String,
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.manager.reserved.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.id);
    }
}

/// The session manager of one daemon.
pub struct Manager {
    settings: Settings,
    ctx: CerboContext,
    approvals: Arc<Approvals>,
    events: broadcast::Sender<Event>,
    approval_timeout: Option<Duration>,
    store: Store,
    registry: Mutex<Option<(Instant, Arc<AgentRegistry>)>>,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    /// Ids of the sessions whose agent is starting.
    reserved: Mutex<HashSet<String>>,
    /// Held while an interrupted session is settled, so it is done once.
    settle_lock: Mutex<()>,
    stopping: AtomicBool,
    me: Weak<Manager>,
}

fn failed(message: impl Into<String>) -> RpcError {
    RpcError::failed(message)
}

fn login_hint(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Opencode => "run `opencode auth login` in a terminal",
        AgentKind::Claude => "run `claude` in a terminal and sign in with /login",
        AgentKind::Agilo => "set up Agilo (base URL, model and API key) in the agent panel",
        AgentKind::Codex => "run `codex login` in a terminal",
        AgentKind::Antigravity => "run `agy` in a terminal and sign in",
    }
}

fn agent_title(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Opencode => "OpenCode",
        AgentKind::Claude => "Claude Agent",
        AgentKind::Agilo => "Agilo",
        AgentKind::Codex => "Codex",
        AgentKind::Antigravity => "Antigravity",
    }
}

/// `text` cut to `max_chars` characters, without a mark.
fn clip(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// The summary of a tool's input; `None` for none or an empty `{}`, which is
/// what Claude Code sends before the input is known.
fn input_summary(raw: Option<&Value>) -> Option<String> {
    raw.filter(|v| !v.as_object().is_some_and(|o| o.is_empty())).map(summarize_value)
}

fn summarize_value(value: &Value) -> String {
    let text = match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    truncate(&text, TOOL_TEXT_CHARS)
}

/// The title of a session from its first message: the first non-empty line.
pub fn title_of(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if line.is_empty() { DEFAULT_TITLE.to_string() } else { truncate(line, TITLE_CHARS) }
}

/// A text summary of a stored feed, to give a new agent session as context:
/// the messages in order, the end of it when long.
pub fn transcript_summary(events: &[SessionEvent]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut agent_open = false;
    for event in events {
        match &event.body {
            SessionEventBody::UserMessage { text, context, attachments } => {
                lines.push(format!("User: {text}"));
                for file in attachments {
                    lines.push(format!("(attached: {})", file.name));
                }
                for entry in context.iter().filter(|e| e.quote.is_some()) {
                    let source = if entry.path.is_empty() { "the agent chat".to_string() } else { format!("\"{}\"", entry.title) };
                    let comment = entry.comment.as_deref().map(|c| format!(" — comment: {c}")).unwrap_or_default();
                    lines.push(format!("(quoted from {source}: {}{comment})", entry.quote.as_deref().unwrap_or_default()));
                }
                agent_open = false;
            }
            SessionEventBody::AgentText { text } => {
                if agent_open {
                    if let Some(last) = lines.last_mut() {
                        last.push_str(text);
                    }
                } else {
                    lines.push(format!("Agent: {text}"));
                    agent_open = true;
                }
            }
            SessionEventBody::PageChanged { path, .. } => {
                lines.push(format!("(the agent changed the page {path})"));
                agent_open = false;
            }
            _ => {}
        }
    }
    let joined = lines.join("\n");
    let count = joined.chars().count();
    let body = if count > TRANSCRIPT_CHARS {
        let tail: String = joined.chars().skip(count - TRANSCRIPT_CHARS).collect();
        format!("…{tail}")
    } else {
        joined
    };
    format!("This is the earlier conversation of this session, kept for context. Continue from it.\n\n{body}\n\n---\n")
}

impl Manager {
    /// The directory of the files sent with a session's messages (change
    /// `agent-attachments`); it may not exist yet.
    pub fn files_dir(&self, vault: &str, session: &str) -> std::path::PathBuf {
        self.store.files_dir(vault, session)
    }

    pub fn new(
        settings: Settings,
        ctx: CerboContext,
        approvals: Arc<Approvals>,
        events: broadcast::Sender<Event>,
        approval_timeout: Option<Duration>,
    ) -> Arc<Self> {
        let store_root = settings.data_root().map(|d| d.join("sessions")).unwrap_or_else(|_| settings.sockets_dir.join("no-store"));
        let manager = Arc::new_cyclic(|me| Self {
            store: Store::with_feed_cap(store_root, settings.feed_cap),
            settings,
            ctx,
            approvals: Arc::clone(&approvals),
            events,
            approval_timeout,
            registry: Mutex::new(None),
            sessions: Mutex::new(HashMap::new()),
            reserved: Mutex::new(HashSet::new()),
            settle_lock: Mutex::new(()),
            stopping: AtomicBool::new(false),
            me: me.clone(),
        });
        // Sessions of an earlier daemon have no agent any more.
        manager.settle_stored(None);
        // Approval cards of a session go into its feed from here, whoever
        // asked: the agent's tools (this module) or its vault writes (server).
        let weak: Weak<Manager> = Arc::downgrade(&manager);
        approvals.set_observer(Box::new(move |event, session| {
            let (Some(manager), Some(session)) = (weak.upgrade(), session) else { return };
            let Some(session) = manager.known(session) else { return };
            match event {
                Event::ApprovalRequested { approval } => {
                    manager.emit(&session, SessionEventBody::ApprovalRequested { approval: Box::new(approval.clone()) });
                }
                Event::ApprovalResolved { approval, outcome, .. } => {
                    manager.emit(&session, SessionEventBody::ApprovalResolved { approval_id: *approval, outcome: *outcome });
                }
                _ => {}
            }
        }));
        manager
    }

    fn known(&self, id: &str) -> Option<Arc<Session>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned()
    }

    fn approval_wait(&self) -> Duration {
        self.approval_timeout.unwrap_or_else(|| agent::approval_timeout(&self.ctx))
    }

    // ── The feed ─────────────────────────────────────────────────────────────

    /// Append an event to a session's feed and tell subscribers; the two happen
    /// under one lock, so subscribers see the feed's order.
    fn emit(&self, session: &Session, body: SessionEventBody) -> Option<SessionEvent> {
        let mut inner = session.lock();
        let persist_meta = matches!(
            body,
            SessionEventBody::UserMessage { .. } | SessionEventBody::TurnEnded { .. } | SessionEventBody::State { .. } | SessionEventBody::Resumed { .. }
        );
        if let SessionEventBody::UserMessage { text, .. } = &body
            && inner.meta.title == DEFAULT_TITLE
        {
            inner.meta.title = title_of(text);
        }
        let event = match inner.log.append(body) {
            Ok(event) => event,
            Err(AppendError::Full) => {
                drop(inner);
                self.feed_full(session);
                return None;
            }
            Err(e) => {
                eprintln!("cerboid: cannot write the feed of session {}: {e}", session.id);
                return None;
            }
        };
        inner.meta.updated_at = event.at.clone();
        if persist_meta && let Err(e) = self.store.write_meta(&inner.meta) {
            eprintln!("cerboid: cannot write the index of session {}: {e}", session.id);
        }
        let _ = self.events.send(Event::Session { vault: session.vault.clone(), session: session.id.clone(), event: event.clone() });
        Some(event)
    }

    /// The feed of a session reached its size limit: the session ends with an
    /// error (once), and its agent stops.
    fn feed_full(&self, session: &Session) {
        if session.capped.swap(true, Ordering::SeqCst) {
            return;
        }
        let (Some(me), Some(session)) = (self.me.upgrade(), self.known(&session.id)) else { return };
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        handle.spawn(async move {
            let reason = format!("the session feed reached its size limit ({} MiB)", me.store.feed_cap() / (1024 * 1024));
            me.fail_session(&session, reason).await;
        });
    }

    /// Stop a session's agent and mark the session failed with `reason`.
    async fn fail_session(&self, session: &Arc<Session>, reason: String) {
        session.ending.store(true, Ordering::SeqCst);
        let live = session.live.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(live) = live {
            self.cancel_approvals_of(session, &live, ApprovalOutcome::Rejected);
            live.client.shutdown().await;
            live.socket.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
        self.emit(session, SessionEventBody::Error { message: reason.clone() });
        self.set_state(session, SessionState::Failed, Some(reason), None);
    }

    fn set_state(&self, session: &Session, state: SessionState, reason: Option<String>, stderr_tail: Option<String>) {
        {
            let mut inner = session.lock();
            if inner.meta.state == state && reason.is_none() {
                return;
            }
            inner.meta.state = state;
        }
        self.emit(session, SessionEventBody::State { state, reason, stderr_tail });
    }

    /// An agent write applied to a page, from the session's own connection,
    /// with the texts of its files around it when it has them (see `PageChanged`).
    pub fn page_changed(&self, session: &str, page: &str, files: Vec<cerbo_core::rpc::FileTexts>) {
        if let Some(session) = self.known(session) {
            self.emit(&session, SessionEventBody::PageChanged { path: page.to_string(), files, before: None, after: None });
        }
    }

    // ── The registry ─────────────────────────────────────────────────────────

    async fn registry(self: &Arc<Self>, fresh: bool) -> Result<Arc<AgentRegistry>, RpcError> {
        if let Some((at, registry)) = self.registry.lock().unwrap_or_else(|e| e.into_inner()).clone()
            && !fresh
            && at.elapsed() < REGISTRY_TTL
        {
            return Ok(registry);
        }
        let this = Arc::clone(self);
        let detected = tokio::task::spawn_blocking(move || {
            if this.settings.agilo_in_process {
                return Ok(Arc::new(AgentRegistry::agilo_in_process(&this.ctx.config_dir)));
            }
            let probe_home = this.settings.data_root()?.join("agents").join("_probe");
            let section = agent::agent_section(&this.ctx);
            let places = agents::Places::new(&this.ctx.config_dir, this.settings.current_exe.as_deref());
            Ok::<_, String>(Arc::new(AgentRegistry::detect(&section, &this.settings.host, &places, &probe_home)))
        })
        .await
        .map_err(|_| failed("looking for the agents crashed"))?
        .map_err(failed)?;
        *self.registry.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), Arc::clone(&detected)));
        Ok(detected)
    }

    /// The answer of `agent_list`.
    pub async fn agent_list(self: &Arc<Self>) -> Result<Value, RpcError> {
        let registry = self.registry(true).await?;
        serde_json::to_value(registry.infos()).map_err(|e| failed(e.to_string()))
    }

    // ── Create, resume ───────────────────────────────────────────────────────

    /// Start a session in `vault`, or, with `resume_from`, continue an earlier
    /// one of the same vault. Answers at once with the session in the
    /// `starting` state: the agent starts in the background and the session
    /// becomes `idle`, or `failed` with its feed saying why (both are state
    /// events). A session that cannot be tried at all (agent missing or not
    /// signed in, no sandbox, a resume of a session that runs) is an error and
    /// leaves nothing behind.
    ///
    /// With `text_only`, the agent gets no `cerbo` MCP server (and the session
    /// no socket), Claude no built-in tools, and every tool permission the
    /// agent asks for is refused without a card: it can only answer in text.
    pub async fn create(
        self: &Arc<Self>,
        vault: VaultRef,
        agent: AgentKind,
        resume_from: Option<String>,
        text_only: bool,
        open_socket: SocketOpener,
    ) -> Result<SessionInfo, RpcError> {
        if self.stopping.load(Ordering::SeqCst) {
            return Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the daemon is stopping"));
        }
        // A session to continue: same vault, not running, not starting. The id
        // is reserved here, before the first await, so two creates of the same
        // session cannot both pass.
        let (old, mut reservation) = match &resume_from {
            Some(id) => {
                let old = self.find_meta(id).ok_or_else(|| failed(format!("no such session: {id}")))?;
                if old.vault != vault.id {
                    return Err(failed("that session belongs to another vault"));
                }
                if old.agent != agent {
                    return Err(failed(format!("that session ran with {}; resume it with the same agent", agent_title(old.agent))));
                }
                let reservation = self.reserve(&old.id)?;
                (Some(old), Some(reservation))
            }
            None => (None, None),
        };

        // What must be true before anything is made.
        let registry = self.registry(false).await?;
        let entry = registry.get(agent).ok_or_else(|| failed("unknown agent"))?.clone();
        let info = entry.info();
        if !info.available {
            return Err(failed(format!(
                "{} is not available: {}",
                agent_title(agent),
                info.reason.unwrap_or_else(|| "unknown reason".to_string())
            )));
        }
        if info.logged_in == Some(false) {
            return Err(failed(format!("{} is not signed in: {}", agent_title(agent), login_hint(agent))));
        }
        let binary = entry.binary.clone().ok_or_else(|| failed("the agent has no binary"))?;
        if self.settings.agilo_in_process {
            return self.create_in_process(vault, agent, old, reservation, resume_from.is_some(), text_only, open_socket).await;
        }
        let section = agent::agent_section(&self.ctx);
        let mode = section.sandbox_mode().map_err(failed)?;
        let bwrap_env = self.settings.bwrap_env.clone();
        let confinement = tokio::task::spawn_blocking(move || sandbox::confinement(mode, bwrap_env))
            .await
            .map_err(|_| failed("checking the sandbox crashed"))?
            .map_err(failed)?;
        let cerbo_bin = sandbox::resolve_cerbo_bin(self.settings.cerbo_bin_env.clone(), self.settings.current_exe.clone()).map_err(failed)?;
        let agents_root = sandbox::agents_root(&self.settings.host).map_err(failed)?;
        let agent_home = sandbox::prepare_home(&agents_root, agent).map_err(failed)?;
        // How OpenCode gets its login (change `support-opencode2-auth`):
        // OpenCode 2 keeps model credentials in `opencode.db`, not `auth.json`,
        // so they are exported from the host and imported into the agent's
        // own home before `opencode acp` starts. Legacy `auth.json` (OpenCode 1)
        // stays a bind (or link). Runs blocking: the CLI calls take < 1 s.
        let login_file = if agent == AgentKind::Opencode {
            let auth_binary = binary.clone();
            let host = self.settings.host.clone();
            let home = agent_home.clone();
            let legacy = entry.login_file.clone();
            let scratch = self
                .settings
                .data_root()
                .map_err(failed)?
                .join("agents")
                .join("_probe")
                .join(crate::agents::name_of(agent));
            let not_signed_in = format!("{} is not signed in: {}", agent_title(agent), login_hint(agent));
            tokio::task::spawn_blocking(move || {
                crate::opencode_auth::prepare_login(
                    &auth_binary,
                    &host,
                    &scratch,
                    &home,
                    legacy,
                    &not_signed_in,
                    crate::opencode_auth::AUTH_TIMEOUT,
                )
            })
            .await
            .map_err(|_| failed("preparing the OpenCode login crashed"))?
            .map_err(failed)?
        } else if agent == AgentKind::Antigravity {
            // Antigravity uses its host token file when present; otherwise
            // the token in the OS credential store is copied into the agent
            // home (the sandbox has no keyring/D-Bus). Runs blocking.
            if let Some(host) = entry.login_file.clone().filter(|f| f.is_file()) {
                Some(host)
            } else {
                let home = agent_home.clone();
                let not_signed_in = format!("{} is not signed in: {}", agent_title(agent), login_hint(agent));
                let seeded = tokio::task::spawn_blocking(move || crate::antigravity_auth::prepare_login(&home))
                    .await
                    .map_err(|_| failed("preparing the Antigravity login crashed"))?
                    .map_err(failed)?;
                if !seeded {
                    return Err(failed(not_signed_in));
                }
                None
            }
        } else {
            entry.login_file.clone().filter(|f| f.is_file())
        };
        // The user's own MCP servers and ssh: each call of them still asks.
        let mut shares = sandbox::host_shares(agent, &self.settings.host, &RealFs);
        if agent == AgentKind::Claude {
            sandbox::share_claude_mcp(&agent_home, &shares.claude_mcp).map_err(failed)?;
        }
        let vault_root = std::fs::canonicalize(&vault.root).map_err(|e| failed(format!("{}: {e}", vault.root.display())))?;
        // Only the servers the vault's `mcp.toml` switches on (change
        // `agent-mcp-switches`): OpenCode's config leaves the others out,
        // Claude's session settings deny them.
        let (mcp_on, mcp_off) = cerbo_core::agent_mcp::split(agent, &self.settings.host.mcp_paths(), &vault_root);
        shares.opencode_mcp.retain(|name, _| mcp_on.iter().any(|s| &s.name == name));
        let mcp_denied: Vec<String> = mcp_off.into_iter().map(|s| s.claude_name).collect();

        let id = old.as_ref().map_or_else(|| uuid::Uuid::new_v4().hyphenated().to_string(), |m| m.id.clone());
        let reservation = match reservation.take() {
            Some(reservation) => reservation,
            None => self.reserve(&id)?,
        };
        let socket_dir = self.settings.sockets_dir.join(&id);
        let spec = SessionSpec {
            kind: agent,
            agent_binary: binary,
            vault: vault_root.clone(),
            socket_dir: socket_dir.clone(),
            agent_home,
            cerbo_bin: cerbo_bin.clone(),
            login_file,
            real_home: self.settings.host.home.clone(),
            host_path: self.settings.host.path.clone(),
            protected: self.protected_dirs(&registry),
            shares,
            files_dir: Some(self.store.ensure_files_dir(&vault.id, &id).map_err(failed)?),
        };
        let mut launch = sandbox::plan(&confinement, &spec, &RealFs).map_err(failed)?;
        launch.mcp_denied = mcp_denied;
        // The daemon may have begun to stop while this waited.
        if self.stopping.load(Ordering::SeqCst) {
            return Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the daemon is stopping"));
        }

        // The record. From here a failure is part of the session.
        let session = self.open_session(&vault, agent, &id, old, &launch)?;
        self.set_state(&session, SessionState::Starting, None, None);
        let info = session.info();
        let resume = resume_from.is_some();
        let manager = Arc::clone(self);
        tokio::spawn(async move {
            let _reservation = reservation;
            let result = manager.start(&session, &launch, &confinement, &vault_root, &cerbo_bin, &socket_dir, &open_socket, resume, text_only).await;
            if let Err(failure) = result
                && !failure.aborted
                && !manager.start_cancelled(&session)
            {
                manager.set_state(&session, SessionState::Failed, Some(failure.reason), failure.stderr_tail);
            }
        });
        Ok(info)
    }

    /// [`Self::create`] for Agilo in this process: no sandbox, no agent home,
    /// the `cerbo` tools served in-process.
    #[allow(clippy::too_many_arguments)]
    async fn create_in_process(
        self: &Arc<Self>,
        vault: VaultRef,
        agent: AgentKind,
        old: Option<Meta>,
        reservation: Option<Reservation>,
        resume: bool,
        text_only: bool,
        open_socket: SocketOpener,
    ) -> Result<SessionInfo, RpcError> {
        if agent != AgentKind::Agilo {
            return Err(failed("only Agilo runs here"));
        }
        let vault_root = std::fs::canonicalize(&vault.root).map_err(|e| failed(format!("{}: {e}", vault.root.display())))?;
        let id = old.as_ref().map_or_else(|| uuid::Uuid::new_v4().hyphenated().to_string(), |m| m.id.clone());
        let reservation = match reservation {
            Some(reservation) => reservation,
            None => self.reserve(&id)?,
        };
        let socket_dir = self.settings.sockets_dir.join(&id);
        // The app's own sandbox is the boundary (design D5): no warning.
        let launch = Launch {
            program: PathBuf::from(crate::agilo::mcp::IN_PROCESS_CERBO),
            args: Vec::new(),
            env: Vec::new(),
            cwd: None,
            sandboxed: false,
            warning: None,
            mcp_denied: Vec::new(),
        };
        if self.stopping.load(Ordering::SeqCst) {
            return Err(RpcError::new(rpc::CODE_SHUTTING_DOWN, "the daemon is stopping"));
        }
        let session = self.open_session(&vault, agent, &id, old, &launch)?;
        self.set_state(&session, SessionState::Starting, None, None);
        let info = session.info();
        let manager = Arc::clone(self);
        let cerbo = PathBuf::from(crate::agilo::mcp::IN_PROCESS_CERBO);
        tokio::spawn(async move {
            let _reservation = reservation;
            let result = manager.start(&session, &launch, &Confinement::None, &vault_root, &cerbo, &socket_dir, &open_socket, resume, text_only).await;
            if let Err(failure) = result
                && !failure.aborted
                && !manager.start_cancelled(&session)
            {
                manager.set_state(&session, SessionState::Failed, Some(failure.reason), failure.stderr_tail);
            }
        });
        Ok(info)
    }

    /// Hold `id` while its agent starts; fails when it runs or already starts.
    fn reserve(self: &Arc<Self>, id: &str) -> Result<Reservation, RpcError> {
        let mut reserved = self.reserved.lock().unwrap_or_else(|e| e.into_inner());
        if reserved.contains(id) || self.known(id).is_some_and(|s| s.live().is_some()) {
            return Err(failed("that session is still running or starting"));
        }
        reserved.insert(id.to_string());
        Ok(Reservation { manager: Arc::clone(self), id: id.to_string() })
    }

    /// Whether the session's agent is starting (so it has no process to show yet).
    fn starting(&self, id: &str) -> bool {
        self.reserved.lock().unwrap_or_else(|e| e.into_inner()).contains(id)
    }

    /// Directories a sandboxed vault may not be, contain or lie inside: the
    /// daemon's own config, its private data (session store, agent homes),
    /// runtime and socket directories, and the directory of every agent's
    /// login file. Not the whole data directory: Cerbo's vault storage
    /// (`<data>/cerbo/vaults/`) is in it.
    fn protected_dirs(&self, registry: &AgentRegistry) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = vec![self.ctx.config_dir.clone()];
        if let Ok(data) = self.settings.data_root() {
            dirs.extend(sandbox::private_data_dirs(&data));
        }
        if let Ok(root) = sandbox::agents_root(&self.settings.host) {
            dirs.push(root);
        }
        dirs.push(self.settings.sockets_dir.clone());
        if let Some(runtime) = self.settings.sockets_dir.parent() {
            dirs.push(runtime.to_path_buf());
        }
        for kind in [AgentKind::Opencode, AgentKind::Claude, AgentKind::Agilo, AgentKind::Codex, AgentKind::Antigravity] {
            if let Some(login) = registry.get(kind).and_then(|e| e.login_file.clone())
                && let Some(parent) = login.parent()
            {
                dirs.push(parent.to_path_buf());
            }
        }
        dirs
    }

    /// Whether the session was ended, or the daemon began to stop, meanwhile.
    fn start_cancelled(&self, session: &Session) -> bool {
        session.ending.load(Ordering::SeqCst) || self.stopping.load(Ordering::SeqCst)
    }

    /// Sessions that no agent of this daemon runs but whose record still says
    /// they do (the daemon that ran them stopped or crashed): each gets a final
    /// `state ended` event, so every client agrees on how it ended.
    fn settle_stored(&self, vault: Option<&str>) {
        for meta in self.store.list(vault) {
            if self.known(&meta.id).is_none() {
                self.settle_stored_one(&meta);
            }
        }
    }

    fn settle_stored_one(&self, listed: &Meta) {
        let _once = self.settle_lock.lock().unwrap_or_else(|e| e.into_inner());
        // Look again under the lock: another caller may have settled it.
        let Some(mut meta) = self.store.find(&listed.id) else { return };
        if !matches!(meta.state, SessionState::Starting | SessionState::Idle | SessionState::Working)
            || self.starting(&meta.id)
            || self.known(&meta.id).is_some()
        {
            return;
        }
        let appended = self.store.open_log(&meta.vault, &meta.id).and_then(|mut log| {
            log.append(SessionEventBody::State { state: SessionState::Ended, reason: Some("daemon restarted".to_string()), stderr_tail: None })
                .map_err(|e| e.to_string())
        });
        match appended {
            Ok(event) => {
                meta.state = SessionState::Ended;
                meta.updated_at = event.at.clone();
                if let Err(e) = self.store.write_meta(&meta) {
                    eprintln!("cerboid: cannot write the index of session {}: {e}", meta.id);
                }
                let _ = self.events.send(Event::Session { vault: meta.vault.clone(), session: meta.id.clone(), event });
            }
            Err(e) => eprintln!("cerboid: cannot end the interrupted session {}: {e}", meta.id),
        }
    }

    /// The id of the vault a session belongs to.
    pub fn vault_of(&self, session: &str) -> Option<String> {
        self.find_meta(session).map(|m| m.vault)
    }

    fn find_meta(&self, id: &str) -> Option<Meta> {
        if let Some(session) = self.known(id) {
            return Some(session.lock().meta.clone());
        }
        self.store.find(id)
    }

    /// The in-memory session for `id` (new, or loaded from the store for a
    /// resume), with its feed open for appending.
    fn open_session(&self, vault: &VaultRef, agent: AgentKind, id: &str, old: Option<Meta>, launch: &Launch) -> Result<Arc<Session>, RpcError> {
        let log = self.store.open_log(&vault.id, id).map_err(failed)?;
        let now = store::now();
        let meta = match old {
            Some(mut meta) => {
                meta.sandboxed = launch.sandboxed;
                meta.warning = launch.warning.clone();
                meta.updated_at = now;
                meta
            }
            None => Meta {
                id: id.to_string(),
                vault: vault.id.clone(),
                agent,
                title: DEFAULT_TITLE.to_string(),
                state: SessionState::Starting,
                created_at: now.clone(),
                updated_at: now,
                resumable: false,
                sandboxed: launch.sandboxed,
                warning: launch.warning.clone(),
                acp_session_id: None,
            },
        };
        self.store.write_meta(&meta).map_err(failed)?;
        let session = Arc::new(Session {
            id: id.to_string(),
            vault: vault.id.clone(),
            vault_name: vault.name.clone(),
            agent,
            inner: Mutex::new(Inner { meta, log }),
            live: Mutex::new(None),
            ending: AtomicBool::new(false),
            capped: AtomicBool::new(false),
        });
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), Arc::clone(&session));
        Ok(session)
    }

    #[allow(clippy::too_many_arguments)]
    async fn start(
        self: &Arc<Self>,
        session: &Arc<Session>,
        launch: &Launch,
        confinement: &Confinement,
        vault_root: &Path,
        cerbo_bin: &Path,
        socket_dir: &Path,
        open_socket: &SocketOpener,
        resume: bool,
        text_only: bool,
    ) -> Result<(), StartFailure> {
        // A text-only session has no tools that reach the vault: its socket
        // directory (which the sandbox binds) holds no socket.
        let guard = if text_only {
            SocketGuard::empty(socket_dir)
        } else {
            open_socket(&session.id, &session.vault, socket_dir)
        }
        .map_err(|e| StartFailure::plain(format!("cannot open the session socket: {e}")))?;
        let (client, mut events) = if self.settings.agilo_in_process {
            crate::agilo::in_process::start(&self.ctx)
        } else {
            let command = tokio::process::Command::from(launch.command());
            AcpClient::spawn(command, ClientOptions::default()).map_err(|e| StartFailure::of(&e, None))?
        };
        let client = Arc::new(client);
        let init = client.initialize().await.map_err(|e| StartFailure::of(&e, Some(&client)))?;
        let caps = init.capabilities;
        if self.start_cancelled(session) {
            client.kill().await;
            return Err(StartFailure::aborted());
        }

        // The MCP server entry: the cerbo binary, bound to the vault, reaching
        // the daemon through the session's socket (as seen from the agent).
        let socket_path = match confinement {
            Confinement::Bwrap(_) => Path::new(sandbox::SANDBOX_SOCKET_DIR).join(sandbox::SESSION_SOCKET_NAME),
            Confinement::None => socket_dir.join(sandbox::SESSION_SOCKET_NAME),
        };
        let mcp = McpServer::stdio(
            "cerbo",
            cerbo_bin.to_string_lossy(),
            vec!["mcp".into(), "--vault".into(), vault_root.to_string_lossy().into_owned()],
            vec![("CERBO_SOCKET".into(), socket_path.to_string_lossy().into_owned())],
        );
        let meta = (session.agent == AgentKind::Claude).then(|| {
            if text_only { sandbox::claude_text_only_session_meta() } else { sandbox::claude_session_meta(&launch.mcp_denied) }
        });
        let mcp_servers: &[McpServer] = if text_only { &[] } else { std::slice::from_ref(&mcp) };

        let stored_acp = session.lock().meta.acp_session_id.clone();
        let mut context = None;
        let mut how = ResumeHow::Transcript;
        let mut acp_session = None;
        let mut modes = None;
        let mut config_options = None;
        if resume && caps.load_session && let Some(old_id) = stored_acp {
            match client.load_session_with_meta(&old_id, vault_root, mcp_servers, meta.as_ref()).await {
                Ok(loaded) => {
                    modes = loaded.modes;
                    config_options = loaded.config_options;
                    // The agent replays its history as updates: it is in the
                    // feed already. An exit among them is the end of the start.
                    if let Some(info) = drain_updates(&mut events) {
                        return Err(StartFailure::of(&AcpError::Exited(info), None));
                    }
                    acp_session = Some(old_id);
                    how = ResumeHow::Load;
                }
                Err(AcpError::Exited(info)) => return Err(StartFailure::of(&AcpError::Exited(info), None)),
                Err(_) => {}
            }
        }
        let acp_session = match acp_session {
            Some(id) => id,
            None => {
                let created = client
                    .new_session_with_meta(vault_root, mcp_servers, meta.as_ref())
                    .await
                    .map_err(|e| StartFailure::of(&e, Some(&client)))?;
                if resume {
                    // Only the end of the feed: a long session costs no more
                    // than a short one, and the transcript keeps its end anyway.
                    let past = self.store.read_tail_events(&session.vault, &session.id, store::TAIL_BYTES);
                    context = Some(transcript_summary(&past));
                }
                modes = created.modes;
                config_options = created.config_options;
                created.session_id
            }
        };
        // OpenCode and Claude Code may pick their start mode from files of the
        // vault (Claude's `.claude/settings.json`): the mode is ours to choose,
        // so it is set. Codex and Antigravity start in their own modes (Codex
        // in `agent`, for example) and have no `default` to pin to.
        if matches!(session.agent, AgentKind::Opencode | AgentKind::Claude)
            && let Err(e) = client.pin_mode(&acp_session, modes.as_ref(), sandbox::START_MODE).await
        {
            return Err(StartFailure::of(&e, Some(&client)));
        }
        let choices = self.apply_defaults(&client, &acp_session, session.agent, config_options.as_ref()).await;

        {
            let mut inner = session.lock();
            inner.meta.resumable = caps.load_session;
            inner.meta.acp_session_id = Some(acp_session.clone());
        }
        let (done_tx, done_rx) = mpsc::unbounded_channel();
        let live = Arc::new(Live {
            client: Arc::clone(&client),
            acp_session,
            caps,
            text_only,
            socket: Mutex::new(Some(guard)),
            tool_approvals: Mutex::new(HashSet::new()),
            context: Mutex::new(context),
            done: done_tx,
            searches: Mutex::new(HashMap::new()),
            choices: Mutex::new(choices.clone()),
            told_open: Mutex::new(None),
            told_host: Mutex::new(None),
        });
        // The live part is installed under the lock that `end_session` takes
        // it with, and only if nobody ended the session since: either this sees
        // the end, or the end sees this.
        {
            let mut slot = session.live.lock().unwrap_or_else(|e| e.into_inner());
            if self.start_cancelled(session) {
                drop(slot);
                client.kill().await;
                return Err(StartFailure::aborted());
            }
            *slot = Some(Arc::clone(&live));
        }
        tokio::spawn(Arc::clone(self).drive(Arc::clone(session), live, events, done_rx));
        if resume {
            self.emit(session, SessionEventBody::Resumed { how });
        }
        self.report_choices(session, choices);
        self.set_state(session, SessionState::Idle, None, None);
        Ok(())
    }

    // ── Model and effort ─────────────────────────────────────────────────────

    /// Set a new session to the agent's stored defaults, model first: each
    /// only when the agent offers it. Answers the choices after that; a
    /// refused default is skipped.
    async fn apply_defaults(&self, client: &AcpClient, acp_session: &str, agent: AgentKind, options: Option<&Value>) -> Vec<AgentChoice> {
        let mut current = options.map(AgentChoice::from_config_options).unwrap_or_default();
        let defaults = choices::defaults(&self.ctx.config_dir, agent);
        let mut done = Vec::new();
        while let Some((id, value)) = choices::next_default(&current, &defaults, &done) {
            if let Some(kind) = choices::kind_of(&current, &id) {
                done.push(kind);
            }
            if let Ok(options) = client.set_config_option(acp_session, &id, &value).await {
                let next = AgentChoice::from_config_options(&options);
                if !next.is_empty() {
                    current = next;
                }
            }
        }
        current
    }

    /// Tell the app a session's choices and remember them for the settings.
    fn report_choices(&self, session: &Session, choices: Vec<AgentChoice>) {
        if choices.is_empty() {
            return;
        }
        if let Err(e) = choices::remember(&self.ctx.config_dir, session.agent, &choices) {
            eprintln!("cerboid: remembering the choices of {}: {e}", agents::name_of(session.agent));
        }
        self.emit(session, SessionEventBody::Options { choices });
    }

    /// Change a model or effort choice of a live session.
    pub async fn set_option(self: &Arc<Self>, session_id: &str, option: &str, value: &str) -> Result<Vec<AgentChoice>, RpcError> {
        let session = self.known(session_id).ok_or_else(|| self.missing(session_id))?;
        let live = session.live().ok_or_else(|| failed("the session has ended"))?;
        if choices::kind_of(&live.choices(), option).is_none() {
            return Err(failed(format!("the agent offers no choice {option}")));
        }
        let options = live.client.set_config_option(&live.acp_session, option, value).await.map_err(|e| failed(e.to_string()))?;
        let next = AgentChoice::from_config_options(&options);
        let next = if next.is_empty() {
            // An agent that answers nothing: the value it was told.
            let mut same = live.choices();
            if let Some(c) = same.iter_mut().find(|c| c.id == option) {
                c.current = Some(value.to_string());
            }
            same
        } else {
            next
        };
        *live.choices.lock().unwrap_or_else(|e| e.into_inner()) = next.clone();
        self.report_choices(&session, next.clone());
        Ok(next)
    }

    /// An agent's choices and defaults, for the settings. Agilo's models are
    /// asked from its API; the others' are those its last session reported.
    pub async fn agent_options(self: &Arc<Self>, agent: AgentKind) -> Result<AgentOptionsInfo, RpcError> {
        let defaults = choices::defaults(&self.ctx.config_dir, agent);
        let known = if agent == AgentKind::Agilo {
            let config_dir = self.ctx.config_dir.clone();
            tokio::task::spawn_blocking(move || crate::agilo::choices_for_settings(&config_dir)).await.ok().flatten()
        } else {
            None
        };
        let known = known.or_else(|| choices::remembered(&self.ctx.config_dir, agent));
        Ok(AgentOptionsInfo { known: known.is_some(), choices: known.unwrap_or_default(), defaults })
    }

    /// Store an agent's defaults for its new sessions.
    pub async fn set_agent_defaults(self: &Arc<Self>, agent: AgentKind, defaults: AgentDefaults) -> Result<AgentOptionsInfo, RpcError> {
        choices::set_defaults(&self.ctx.config_dir, agent, defaults).map_err(failed)?;
        self.agent_options(agent).await
    }

    // ── The driver ───────────────────────────────────────────────────────────

    async fn drive(self: Arc<Self>, session: Arc<Session>, live: Arc<Live>, mut events: AcpEvents, mut done: mpsc::UnboundedReceiver<PromptDone>) {
        loop {
            tokio::select! {
                biased;
                event = events.recv() => match event {
                    Some(AcpEvent::Exited(info)) => {
                        self.on_exit(&session, &live, &info);
                        return;
                    }
                    Some(event) => self.handle_event(&session, &live, event),
                    // The stream ended without an exit event (it was taken
                    // elsewhere): the agent's end is still told.
                    None => {
                        if let Some(info) = live.client.exit_info() {
                            self.on_exit(&session, &live, &info);
                        }
                        return;
                    }
                },
                Some(PromptDone::Finished(result)) = done.recv() => {
                    // Everything the agent said before the turn ended is in
                    // the stream by now: write it first.
                    while let Ok(event) = events.try_recv() {
                        if let AcpEvent::Exited(info) = event {
                            self.on_exit(&session, &live, &info);
                            return;
                        }
                        self.handle_event(&session, &live, event);
                    }
                    self.finish_turn(&session, result);
                }
            }
        }
    }

    fn handle_event(self: &Arc<Self>, session: &Arc<Session>, live: &Arc<Live>, event: AcpEvent) {
        match event {
            AcpEvent::Update(note) => self.on_update(session, live, note),
            AcpEvent::Permission(request) => {
                tokio::spawn(Arc::clone(self).on_permission(Arc::clone(session), Arc::clone(live), request));
            }
            AcpEvent::Refused { .. } | AcpEvent::Notification { .. } | AcpEvent::Warning(_) | AcpEvent::Exited(_) => {}
        }
    }

    fn on_update(&self, session: &Session, live: &Live, note: SessionNotification) {
        if note.session_id != live.acp_session {
            return;
        }
        match note.update {
            SessionUpdate::AgentMessageChunk { content, .. } => {
                if let Some(text) = content.as_text() {
                    self.emit(session, SessionEventBody::AgentText { text: truncate(text, CHUNK_CHARS) });
                }
            }
            SessionUpdate::AgentThoughtChunk { content, .. } => {
                if let Some(text) = content.as_text() {
                    self.emit(session, SessionEventBody::AgentThought { text: truncate(text, CHUNK_CHARS) });
                }
            }
            SessionUpdate::ToolCall(call) => {
                let id = clip(&call.tool_call_id, ID_CHARS);
                if is_cerbo_search(&call.title) {
                    let mut searches = live.searches.lock().unwrap_or_else(|e| e.into_inner());
                    if searches.len() >= TOOL_MEMORY {
                        searches.clear();
                    }
                    searches.insert(id.clone(), call.title.clone());
                }
                self.emit(
                    session,
                    SessionEventBody::ToolCall {
                        id,
                        title: truncate(&call.title, SUMMARY_CHARS),
                        kind: clip(call.kind.as_ref().map_or("other", |k| k.as_str()), ID_CHARS),
                        status: clip(call.status.as_ref().map_or("pending", |s| s.as_str()), ID_CHARS),
                        input_summary: input_summary(call.raw_input.as_ref()),
                    },
                );
            }
            SessionUpdate::ToolCallUpdate(update) => {
                let id = clip(&update.tool_call_id, ID_CHARS);
                let status = clip(update.status.as_ref().map_or("in_progress", |s| s.as_str()), ID_CHARS);
                let text = update
                    .content
                    .as_ref()
                    .and_then(|c| {
                        c.iter().find_map(|c| match c {
                            ToolCallContent::Content { content } => content.as_text().map(str::to_string),
                            _ => None,
                        })
                    })
                    .or_else(|| update.raw_output.as_ref().map(summarize_value));
                // A finished search of cerbo shows how many pages it found
                // instead of the list itself.
                let count = (status == "completed")
                    .then(|| live.searches.lock().unwrap_or_else(|e| e.into_inner()).remove(&id))
                    .flatten()
                    .and_then(|_| result_count(text.as_deref(), update.raw_output.as_ref()))
                    .map(count_summary);
                let text = count.or_else(|| text.map(|t| truncate(&t, TOOL_TEXT_CHARS)));
                let title = update.title.as_deref().filter(|t| !t.is_empty()).map(|t| truncate(t, SUMMARY_CHARS));
                let input = input_summary(update.raw_input.as_ref());
                self.emit(session, SessionEventBody::ToolUpdate { id, status, output_summary: text, title, input_summary: input });
            }
            SessionUpdate::Other { kind, raw } if kind == "config_option_update" => {
                let next = raw.get("configOptions").map(AgentChoice::from_config_options).unwrap_or_default();
                if !next.is_empty() && next != live.choices() {
                    *live.choices.lock().unwrap_or_else(|e| e.into_inner()) = next.clone();
                    self.report_choices(session, next);
                }
            }
            SessionUpdate::Other { kind, raw } if kind == "usage_update" => {
                // How full the context window is (change `agent-context-pill`).
                if let Some(report) = cerbo_core::rpc::UsageReport::from_acp(&raw) {
                    self.emit(session, SessionEventBody::Usage(report));
                }
            }
            // History replay, plans and mode updates: not part of the feed.
            SessionUpdate::UserMessageChunk { .. } | SessionUpdate::Plan { .. } | SessionUpdate::Other { .. } => {}
        }
    }

    fn finish_turn(&self, session: &Session, result: Result<StopReason, AcpError>) {
        match result {
            Ok(reason) => {
                self.emit(session, SessionEventBody::TurnEnded { stop_reason: reason.as_str().to_string() });
                self.set_state(session, SessionState::Idle, None, None);
            }
            // The agent is gone: the driver reports that.
            Err(AcpError::Exited(_)) => {}
            Err(e) => {
                self.emit(session, SessionEventBody::Error { message: e.to_string() });
                self.emit(session, SessionEventBody::TurnEnded { stop_reason: "error".to_string() });
                self.set_state(session, SessionState::Idle, None, None);
            }
        }
    }

    /// The agent process ended. If nobody asked for it, the session failed;
    /// there is no retry.
    fn on_exit(&self, session: &Session, live: &Live, info: &crate::acp::ExitInfo) {
        if session.ending.load(Ordering::SeqCst) {
            return;
        }
        self.cancel_approvals_of(session, live, ApprovalOutcome::Cancelled);
        *session.live.lock().unwrap_or_else(|e| e.into_inner()) = None;
        live.socket.lock().unwrap_or_else(|e| e.into_inner()).take();
        let text = info.to_string();
        let reason = text.split("; stderr:").next().unwrap_or(&text).to_string();
        let tail = Some(info.stderr_tail.trim().to_string()).filter(|t| !t.is_empty());
        self.set_state(session, SessionState::Failed, Some(reason), tail);
    }

    /// End every approval of a session that still waits: its tool cards and the
    /// vault writes of its agent.
    fn cancel_approvals_of(&self, session: &Session, live: &Live, outcome: ApprovalOutcome) {
        live.tool_approvals.lock().unwrap_or_else(|e| e.into_inner()).clear();
        for pending in self.approvals.list(Some(&session.vault)) {
            if pending.session.as_deref() != Some(session.id.as_str()) {
                continue;
            }
            match outcome {
                ApprovalOutcome::Rejected => {
                    let _ = self.approvals.answer(pending.id, false);
                }
                _ => {
                    self.approvals.cancel(pending.id);
                }
            }
        }
    }

    // ── Tool permission (D3) ─────────────────────────────────────────────────

    async fn on_permission(self: Arc<Self>, session: Arc<Session>, live: Arc<Live>, request: PermissionRequest) {
        if request.session_id != live.acp_session || request.is_cancelled() {
            // Another session's, or of a turn that was cancelled while this
            // waited in the queue: answered `cancelled`, no card.
            request.cancel();
            return;
        }
        // A text-only session uses no tool at all: refused, no card.
        if live.text_only {
            match permission::option_for(ApprovalOutcome::Rejected, &request.options) {
                Some(option) => {
                    let _ = request.select(&option);
                }
                None => request.cancel(),
            }
            return;
        }
        let mode = agent::get_permission(&self.ctx, &session.vault);
        if permission::decide(mode, &request.tool_call) == permission::Decision::Allow
            && let Some(option) = permission::option_for(ApprovalOutcome::Approved, &request.options)
        {
            let _ = request.select(&option);
            return;
        }
        let tool = &request.tool_call;
        let title = tool.title.clone().or_else(|| tool.name.clone()).unwrap_or_else(|| "a tool".to_string());
        let diff = tool.content.as_ref().and_then(|c| {
            c.iter().find_map(|c| match c {
                ToolCallContent::Diff { old_text, new_text, .. } => Some(crate::ops::unified_diff(old_text.as_deref().unwrap_or(""), new_text)),
                _ => None,
            })
        });
        // An agent may ask without end: past the cap, the answer is no.
        if live.tool_approvals.lock().unwrap_or_else(|e| e.into_inner()).len() >= rpc::MAX_PENDING_PER_AGENT {
            match permission::option_for(ApprovalOutcome::Rejected, &request.options) {
                Some(option) => {
                    let _ = request.select(&option);
                }
                None => request.cancel(),
            }
            return;
        }
        let timeout = self.approval_wait();
        let (id, rx) = self.approvals.request(
            approvals::Request {
                vault: session.vault.clone(),
                vault_name: session.vault_name.clone(),
                agent: agents::name_of(session.agent).to_string(),
                action: "tool".to_string(),
                page: None,
                summary: format!("{} wants to use: {}", agent_title(session.agent), truncate(&title, SUMMARY_CHARS)),
                diff,
                session: Some(session.id.clone()),
                tool_title: Some(truncate(&title, SUMMARY_CHARS)),
                tool_kind: Some(permission::kind_word(tool.kind.as_ref())),
            },
            timeout,
        );
        live.tool_approvals.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
        // A cancel that ran between the first look and the card has not seen
        // this card: end it here.
        if request.is_cancelled() {
            self.approvals.cancel(id);
        }
        let outcome = self.approvals.wait(id, rx, timeout).await;
        live.tool_approvals.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        match permission::option_for(outcome, &request.options) {
            Some(option) => {
                let _ = request.select(&option);
            }
            None => request.cancel(),
        }
    }

    // ── Messages ─────────────────────────────────────────────────────────────

    /// Send a message to the agent. Answers at once; the turn runs on.
    pub fn send(
        self: &Arc<Self>,
        session: &str,
        text: String,
        context: Vec<PageRef>,
        open: Option<OpenState>,
        files: Vec<cerbo_core::rpc::MessageFile>,
        read_page: &dyn Fn(&str) -> Option<String>,
    ) -> Result<(), RpcError> {
        // Too many or too large: refused before anything is kept.
        let files = attachments::receive(files).map_err(failed)?;
        let session = self.known(session).ok_or_else(|| self.missing(session))?;
        if session.lock().meta.state == SessionState::Starting {
            return Err(failed("the agent is still starting"));
        }
        let live = session.live().ok_or_else(|| failed("the session has ended; start a new one or resume it"))?;
        if !files.is_empty() && session.lock().meta.state == SessionState::Working {
            return Err(failed("the agent is still working on the previous message"));
        }
        let mut stored = Vec::with_capacity(files.len());
        for file in files {
            let (name, path) = self.store.write_file(&session.vault, &session.id, &file.name, &file.bytes).map_err(failed)?;
            let info = AttachmentInfo { name: file.name.clone(), mime_type: file.mime_type.clone(), size: file.bytes.len() as u64, file: name };
            stored.push(attachments::Stored { file, info, path });
        }
        {
            let mut inner = session.lock();
            match inner.meta.state {
                SessionState::Working => return Err(failed("the agent is still working on the previous message")),
                SessionState::Idle => inner.meta.state = SessionState::Working,
                SessionState::Starting => return Err(failed("the agent is still starting")),
                _ => return Err(failed("the session is not ready for a message")),
            }
        }
        let vault = session.vault.clone();
        let host = {
            let current = agent::get_host(&self.ctx, &session.vault);
            let mut told = live.told_host.lock().unwrap_or_else(|e| e.into_inner());
            let note = host_note_if_changed(told.as_ref(), &current);
            *told = Some(current);
            note
        };
        let open = open.and_then(|open| {
            let mut told = live.told_open.lock().unwrap_or_else(|e| e.into_inner());
            (told.as_ref() != Some(&open)).then(|| {
                let note = open_note(&open);
                *told = Some(open);
                note
            })
        });
        let note = match (host, open) {
            (Some(host), Some(open)) => Some(format!("{host}\n{open}")),
            (Some(host), None) => Some(host),
            (None, open) => open,
        };
        let transcript = live.context.lock().unwrap_or_else(|e| e.into_inner()).take();
        // The agent's text also names the stored files; the feed keeps the
        // person's own words.
        let prompt_text = match attachments::note(&stored) {
            Some(files) if text.trim().is_empty() => files,
            Some(files) => format!("{text}\n\n{files}"),
            None => text.clone(),
        };
        let mut blocks = build_prompt(&prompt_text, &vault, &context, &live.caps, transcript, note, read_page);
        blocks.extend(stored.iter().map(|file| attachments::block(file, &live.caps)));
        let attachments = stored.into_iter().map(|file| file.info).collect();
        self.emit(&session, SessionEventBody::UserMessage { text, context, attachments });
        self.emit(&session, SessionEventBody::State { state: SessionState::Working, reason: None, stderr_tail: None });
        let done = live.done.clone();
        tokio::spawn(async move {
            let result = live.client.prompt(&live.acp_session, &blocks).await;
            let _ = done.send(PromptDone::Finished(result));
        });
        Ok(())
    }

    fn missing(&self, id: &str) -> RpcError {
        if self.store.find(id).is_some() {
            failed("the session is not running (it ended, or the daemon restarted); resume it or start a new one")
        } else {
            failed(format!("no such session: {id}"))
        }
    }

    /// Cancel the agent's current turn; the session stays open.
    pub fn cancel(self: &Arc<Self>, session: &str) -> Result<(), RpcError> {
        let session = self.known(session).ok_or_else(|| self.missing(session))?;
        let live = session.live().ok_or_else(|| failed("the session has ended"))?;
        if session.lock().meta.state != SessionState::Working {
            return Ok(());
        }
        // The cards of the turn end first; then the agent is told to stop.
        let waiting: Vec<u64> = live.tool_approvals.lock().unwrap_or_else(|e| e.into_inner()).drain().collect();
        for id in waiting {
            self.approvals.cancel(id);
        }
        live.client.cancel(&live.acp_session);
        Ok(())
    }

    // ── End, delete, list ────────────────────────────────────────────────────

    /// End a session: its waiting approvals are rejected, the agent process
    /// stops, the socket goes. Ending an ended session does nothing.
    pub async fn end(self: &Arc<Self>, session: &str) -> Result<(), RpcError> {
        let session = self.known(session).ok_or_else(|| self.missing(session))?;
        self.end_session(&session, ApprovalOutcome::Rejected).await;
        Ok(())
    }

    async fn end_session(&self, session: &Arc<Session>, how: ApprovalOutcome) {
        self.end_session_for(session, how, None).await;
    }

    /// [`Self::end_session`], telling the feed why when `reason` is given.
    async fn end_session_for(&self, session: &Arc<Session>, how: ApprovalOutcome, reason: Option<&str>) {
        session.ending.store(true, Ordering::SeqCst);
        let live = session.live.lock().unwrap_or_else(|e| e.into_inner()).take();
        let reason = reason.map(str::to_string);
        let Some(live) = live else {
            let state = session.lock().meta.state;
            if !matches!(state, SessionState::Ended | SessionState::Failed) {
                self.set_state(session, SessionState::Ended, reason, None);
            }
            return;
        };
        self.cancel_approvals_of(session, &live, how);
        live.client.shutdown().await;
        live.socket.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.set_state(session, SessionState::Ended, reason, None);
    }

    /// Delete an ended or failed session and its feed.
    pub fn delete(&self, session: &str) -> Result<(), RpcError> {
        let meta = self.find_meta(session).ok_or_else(|| failed(format!("no such session: {session}")))?;
        if self.known(session).and_then(|s| s.live()).is_some() || self.starting(session) {
            return Err(failed("the session is running: end it first"));
        }
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).remove(session);
        self.store.delete(&meta.vault, &meta.id).map_err(failed)
    }

    /// The sessions of a vault (all without), newest first. A session whose
    /// agent is not running here (the daemon restarted since) shows as ended.
    pub fn list(&self, vault: Option<&str>) -> Vec<SessionInfo> {
        self.settle_stored(vault);
        self.store
            .list(vault)
            .into_iter()
            .map(|stored| {
                if let Some(session) = self.known(&stored.id) {
                    let running = session.live().is_some() || self.starting(&stored.id);
                    let mut info = session.info();
                    if !running && matches!(info.state, SessionState::Starting | SessionState::Idle | SessionState::Working) {
                        info.state = SessionState::Ended;
                    }
                    info
                } else {
                    let mut info = stored.info();
                    if matches!(info.state, SessionState::Starting | SessionState::Idle | SessionState::Working) {
                        info.state = SessionState::Ended;
                    }
                    info
                }
            })
            .collect()
    }

    /// A session's stored feed after `after_seq`, at most `limit` events.
    pub fn events(&self, session: &str, after_seq: Option<u64>, limit: usize) -> Result<Vec<SessionEvent>, RpcError> {
        let meta = self.find_meta(session).ok_or_else(|| failed(format!("no such session: {session}")))?;
        if self.known(session).is_none() {
            self.settle_stored_one(&meta);
        }
        Ok(self.store.read_events(&meta.vault, &meta.id, after_seq, limit))
    }

    /// The daemon stops: every agent ends, waiting approvals are cancelled.
    pub async fn shutdown(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        let sessions: Vec<Arc<Session>> = self.sessions.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
        for session in sessions {
            self.end_session(&session, ApprovalOutcome::Cancelled).await;
        }
    }

    /// End every session because the daemon exits for `reason` (an update,
    /// change `restart-stale-daemon` D2): their waiting approvals are
    /// rejected and each session ends with `reason` in its feed.
    pub async fn shutdown_for(&self, reason: &str) {
        self.stopping.store(true, Ordering::SeqCst);
        let sessions: Vec<Arc<Session>> = self.sessions.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
        for session in sessions {
            self.end_session_for(&session, ApprovalOutcome::Rejected, Some(reason)).await;
        }
    }
}

/// Discard what is waiting in the event stream (the replay of `session/load`).
/// An exit among it is returned: the agent is gone and the start has failed.
fn drain_updates(events: &mut AcpEvents) -> Option<Arc<crate::acp::ExitInfo>> {
    while let Ok(event) = events.try_recv() {
        if let AcpEvent::Exited(info) = event {
            return Some(info);
        }
    }
    None
}

/// Whether a tool call title names one of the cerbo search tools (OpenCode
/// `cerbo_search_text`, Claude `mcp__cerbo__search_semantic`, `cerbo/search_text`,
/// `cerbo__search_hybrid`).
fn is_cerbo_search(title: &str) -> bool {
    let title = title.to_ascii_lowercase();
    title.contains("cerbo")
        && ["search_text", "search_semantic", "search_hybrid"].iter().any(|tool| title.contains(tool))
}

/// How many results a cerbo search returned, from the text of its MCP result
/// (a JSON list, as the tool prints it, or `search_hybrid`'s `{hits, note?}`)
/// or from the raw output.
fn result_count(text: Option<&str>, raw: Option<&Value>) -> Option<usize> {
    fn count_in(value: &Value) -> Option<usize> {
        match value {
            Value::Array(items) => Some(items.len()),
            Value::Object(map) => {
                if let Some(Value::Array(items)) = map.get("results").or_else(|| map.get("hits")) {
                    return Some(items.len());
                }
                // An MCP result: {"content": [{"type": "text", "text": "[...]"}]}
                let content = map.get("content")?.as_array()?;
                content.iter().find_map(|c| c.get("text")?.as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()).and_then(|v| count_in(&v)))
            }
            Value::String(text) => serde_json::from_str::<Value>(text).ok().and_then(|v| count_in(&v)),
            _ => None,
        }
    }
    text.and_then(|t| serde_json::from_str::<Value>(t).ok()).and_then(|v| count_in(&v)).or_else(|| raw.and_then(count_in))
}

fn count_summary(count: usize) -> String {
    if count == 1 { "1 result".to_string() } else { format!("{count} results") }
}

/// The blocks of a prompt: an earlier transcript (resume), the text, and each
/// attached page as embedded text where the agent takes it, else as a link.
/// The blocks of a prompt in vault `vault`. Each attached page is named by
/// its absolute IRI `cerbo://<vault>/<uuid>`, the same name the index, SPARQL
/// and the MCP tools give it. `PageRef::path` holds the page UUID; an entry
/// that is not one names no page and is left out.
/// `note` says what is open in the window ([`open_note`]); it goes right
/// before the person's text.
fn build_prompt(
    text: &str,
    vault: &str,
    context: &[PageRef],
    caps: &AgentCapabilities,
    transcript: Option<String>,
    note: Option<String>,
    read_page: &dyn Fn(&str) -> Option<String>,
) -> Vec<ContentBlock> {
    let mut blocks = Vec::new();
    if let Some(transcript) = transcript {
        blocks.push(ContentBlock::text(transcript));
    }
    if let Some(note) = note {
        blocks.push(ContentBlock::text(note));
    }
    // A message can be its context alone (a comment chip): no empty text block then.
    if !text.trim().is_empty() {
        blocks.push(ContentBlock::text(text));
    }
    for page in context {
        if let Some(quote) = &page.quote {
            blocks.push(ContentBlock::text(quote_block(vault, page, quote)));
            continue;
        }
        let Ok(uuid) = uuid::Uuid::parse_str(&page.path) else {
            eprintln!("Warning: context page {:?} is not a page UUID; not sent to the agent", page.path);
            continue;
        };
        let uuid = uuid.hyphenated().to_string();
        let uri = cerbo_core::uri::absolute(vault, &uuid);
        let embedded = caps.prompt.embedded_context.then(|| read_page(&uuid)).flatten();
        match embedded {
            Some(content) => blocks.push(ContentBlock::Resource {
                resource: ResourceContents::Text { uri, text: content, mime_type: Some("text/markdown".to_string()) },
            }),
            None => blocks.push(ContentBlock::ResourceLink {
                name: page.title.clone(),
                uri,
                mime_type: Some("text/markdown".to_string()),
                size: None,
                title: Some(page.title.clone()),
                description: None,
            }),
        }
    }
    blocks
}

/// Whether two host access settings look the same to an agent: while host
/// access is off, its kept path list is not shared, so edits to it do not
/// count as a change.
fn same_host_access(a: &cerbo_core::host_access::HostSettings, b: &cerbo_core::host_access::HostSettings) -> bool {
    a.enabled == b.enabled && (!a.enabled || a.paths == b.paths)
}

/// The host access note to add to this message, or `None` when nothing the
/// agent was told changed, or while host access is (and was) off.
fn host_note_if_changed(
    told: Option<&cerbo_core::host_access::HostSettings>,
    current: &cerbo_core::host_access::HostSettings,
) -> Option<String> {
    if told.is_some_and(|previous| same_host_access(previous, current)) {
        return None;
    }
    if !current.enabled && !told.is_some_and(|previous| previous.enabled) {
        return None;
    }
    Some(host_note(current))
}

/// The note that tells the agent which paths outside the vault are shared
/// with it, each with its mode.
fn host_note(settings: &cerbo_core::host_access::HostSettings) -> String {
    if !settings.enabled {
        return "(Cerbo: host access is now off for this vault: files outside the vault are not shared with you. \
                This is not part of the message.)"
            .to_string();
    }
    if settings.paths.is_empty() {
        return "(Cerbo: host access is on for files outside the vault, but the person shared no paths with you: \
                every path asks the person first. Use host_list, host_read and host_write with absolute paths. \
                This is not part of the message.)"
            .to_string();
    }
    let mut note = String::from(
        "(Cerbo: host access is on for files outside the vault. The person shared these paths with you:",
    );
    for path in &settings.paths {
        let mode = if path.write { "read and write" } else { "read only" };
        note.push_str(&format!("\n- {} ({mode})", path.path.display()));
    }
    note.push_str(
        "\nPaths under them work with host_list, host_read and host_write without asking; any other path asks \
         the person first. This is not part of the message.)",
    );
    note
}

/// The note that tells the agent what is open in Cerbo: the object in the
/// main area and the sidebar view, as `[title](cerbo:///<uuid>)` links.
fn open_note(open: &OpenState) -> String {
    fn link(r: &cerbo_core::rpc::OpenRef) -> String {
        let title: String = r.title.chars().flat_map(|c| match c {
            '\\' | '[' | ']' => vec!['\\', c],
            c => vec![c],
        }).collect();
        format!("[{title}](cerbo:///{})", r.uuid)
    }
    let object = match &open.object {
        Some(object) => {
            let kind = match object.object_type.as_str() {
                "Note" | "Product" | "Source" | "" => "the note",
                "Database" => "the database",
                "Canvas" => "the canvas",
                "Attachment" => "the attachment",
                "Ontology" => "the ontology",
                "Memory" => "the memory",
                "View" => "the view",
                _ => "the object",
            };
            if object.temporary {
                // "the note" → "the temporary note": it is found by its UUID
                // only, and is not in the vault's lists or searches.
                let kind = kind.replacen("the ", "the temporary ", 1);
                format!("{kind} {} (not part of the vault unless they save it)", link(object))
            } else {
                format!("{kind} {}", link(object))
            }
        }
        None => "no object".to_string(),
    };
    let view = match &open.view {
        Some(view) => format!("; the sidebar shows the view {}", link(view)),
        None => String::new(),
    };
    format!("(Cerbo: the person has {object} open{view}. This says where they are; it is not part of their message.)")
}

/// A quoted passage as prompt text: its source (the object's title and IRI,
/// or the agent chat) and the passage as a Markdown quote.
fn quote_block(vault: &str, entry: &PageRef, quote: &str) -> String {
    let source = match uuid::Uuid::parse_str(&entry.path) {
        Ok(uuid) => format!("\"{}\" ({})", entry.title, cerbo_core::uri::absolute(vault, &uuid.hyphenated().to_string())),
        Err(_) => "the agent chat".to_string(),
    };
    let body: Vec<String> = quote.lines().map(|l| if l.is_empty() { ">".to_string() } else { format!("> {l}") }).collect();
    let mut block = format!("Quoted from {source}:\n{}", body.join("\n"));
    if let Some(comment) = entry.comment.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        block.push_str(&format!("\n\nComment: {comment}"));
    }
    block
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(seq: u64, body: SessionEventBody) -> SessionEvent {
        SessionEvent { seq, at: "t".into(), body }
    }

    #[test]
    fn claude_is_named_as_the_panel_names_it() {
        assert_eq!(agent_title(AgentKind::Claude), "Claude Agent");
    }

    #[test]
    fn titles_come_from_the_first_line() {
        assert_eq!(title_of("\n  Plan the trip  \nsecond"), "Plan the trip");
        assert_eq!(title_of("   "), DEFAULT_TITLE);
        let long = "x".repeat(200);
        assert_eq!(title_of(&long).chars().count(), TITLE_CHARS + 1);
    }

    #[test]
    fn the_transcript_joins_chunks_and_skips_the_noise() {
        let events = vec![
            ev(1, SessionEventBody::UserMessage { text: "hi".into(), context: vec![], attachments: vec![] }),
            ev(2, SessionEventBody::AgentText { text: "hel".into() }),
            ev(3, SessionEventBody::AgentText { text: "lo".into() }),
            ev(4, SessionEventBody::AgentThought { text: "secret".into() }),
            ev(5, SessionEventBody::PageChanged { path: "p1".into(), files: Vec::new(), before: None, after: None }),
            ev(6, SessionEventBody::UserMessage { text: "bye".into(), context: vec![], attachments: vec![] }),
        ];
        let text = transcript_summary(&events);
        assert!(text.contains("User: hi\nAgent: hello\n(the agent changed the page p1)\nUser: bye"), "{text}");
        assert!(!text.contains("secret"));
    }

    #[test]
    fn an_exit_among_the_replay_is_not_thrown_away() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        tx.send(AcpEvent::Warning("noise".into())).unwrap();
        assert!(drain_updates(&mut rx).is_none());
        let info = Arc::new(crate::acp::ExitInfo { code: Some(7), signal: None, success: false, stderr_tail: "boom 137".into(), reason: None });
        tx.send(AcpEvent::Warning("more noise".into())).unwrap();
        tx.send(AcpEvent::Exited(Arc::clone(&info))).unwrap();
        let found = drain_updates(&mut rx).expect("the exit is reported");
        assert_eq!(found.code, Some(7));
        // It makes a start failure that says how the agent ended.
        let failure = StartFailure::of(&AcpError::Exited(found), None);
        assert!(failure.reason.contains("exited with code 7") && failure.stderr_tail.as_deref() == Some("boom 137"), "{}", failure.reason);
    }

    #[test]
    fn search_results_are_counted_from_the_mcp_text() {
        let list = "[\n  {\"uuid\": \"a\"},\n  {\"uuid\": \"b\"}\n]";
        assert_eq!(result_count(Some(list), None), Some(2));
        assert_eq!(result_count(Some("[]"), None), Some(0));
        assert_eq!(result_count(Some("page text"), None), None);
        // From a raw MCP result when the content has no text.
        let raw = json!({"content": [{"type": "text", "text": "[1, 2, 3]"}]});
        assert_eq!(result_count(None, Some(&raw)), Some(3));
        assert_eq!(result_count(Some("nope"), Some(&json!([1]))), Some(1));
        assert_eq!(result_count(Some("{\"results\": [1, 2]}"), None), Some(2));
        assert_eq!(result_count(Some("{\"hits\": [1, 2, 3], \"note\": \"words only\"}"), None), Some(3));
        assert_eq!(count_summary(1), "1 result");
        assert_eq!(count_summary(12), "12 results");
        assert!(is_cerbo_search("cerbo_search_text") && is_cerbo_search("mcp__cerbo__search_semantic") && is_cerbo_search("cerbo/search_text"));
        assert!(is_cerbo_search("cerbo__search_hybrid") && is_cerbo_search("mcp__cerbo__search_hybrid"));
        assert!(!is_cerbo_search("cerbo_read_page") && !is_cerbo_search("grep search_text"));
    }

    #[test]
    fn clipping_cuts_without_a_mark_and_truncating_with_one() {
        assert_eq!(clip("abcdef", 3), "abc");
        assert_eq!(truncate("abcdef", 3), "abc…");
        assert_eq!(truncate("abc", 3), "abc");
    }

    #[test]
    fn a_long_transcript_keeps_its_end() {
        let events = vec![
            ev(1, SessionEventBody::UserMessage { text: "a".repeat(TRANSCRIPT_CHARS), context: vec![], attachments: vec![] }),
            ev(2, SessionEventBody::UserMessage { text: "the end".into(), context: vec![], attachments: vec![] }),
        ];
        let text = transcript_summary(&events);
        assert!(text.contains("the end"));
        assert!(text.contains('…'));
    }

    const VAULT: &str = "b2c3bff2-312f-4636-b26b-ff2d8352b55c";
    const PAGE: &str = "00000000-0000-4000-8000-000000000137";

    #[test]
    fn pages_are_embedded_only_where_the_agent_takes_them() {
        let page = PageRef { path: PAGE.into(), title: "Vendor".into(), ..Default::default() };
        let iri = format!("cerbo://{VAULT}/{PAGE}");
        let read = |uuid: &str| (uuid == PAGE).then(|| "body".to_string());
        let mut caps = AgentCapabilities::default();
        let links = build_prompt("hi", VAULT, std::slice::from_ref(&page), &caps, None, None, &read);
        assert_eq!(links.len(), 2);
        assert!(matches!(&links[1], ContentBlock::ResourceLink { uri, .. } if *uri == iri));
        caps.prompt.embedded_context = true;
        let embedded = build_prompt("hi", VAULT, std::slice::from_ref(&page), &caps, Some("old".into()), None, &read);
        assert_eq!(embedded.len(), 3);
        assert!(matches!(&embedded[2], ContentBlock::Resource { resource: ResourceContents::Text { text, uri, .. } } if text == "body" && *uri == iri));
        // A page that cannot be read falls back to a link.
        let none = |_: &str| None;
        let fallback = build_prompt("hi", VAULT, std::slice::from_ref(&page), &caps, None, None, &none);
        assert!(matches!(&fallback[1], ContentBlock::ResourceLink { .. }));
    }

    #[test]
    fn a_context_entry_that_is_not_a_page_uuid_is_left_out() {
        let read = |_: &str| None;
        let upper = PageRef { path: PAGE.to_uppercase(), title: "Vendor".into(), ..Default::default() };
        let bad = PageRef { path: "p137".into(), title: "Nope".into(), ..Default::default() };
        let blocks = build_prompt("hi", VAULT, &[bad, upper], &AgentCapabilities::default(), None, None, &read);
        assert_eq!(blocks.len(), 2, "only the text and the real page");
        assert!(matches!(&blocks[1], ContentBlock::ResourceLink { uri, .. } if *uri == format!("cerbo://{VAULT}/{PAGE}")));
    }

    #[test]
    fn a_quote_is_sent_as_text_with_its_source() {
        let read = |_: &str| Some("the whole page".to_string());
        let mut caps = AgentCapabilities::default();
        caps.prompt.embedded_context = true;
        let from_page = PageRef { path: PAGE.into(), title: "Vendor".into(), quote: Some("net 137 days\n\npaid".into()), comment: Some("too long".into()) };
        let from_chat = PageRef { path: String::new(), title: "Chat".into(), quote: Some("as I said".into()), comment: None };
        let blocks = build_prompt("hi", VAULT, &[from_page, from_chat], &caps, None, None, &read);
        assert_eq!(blocks.len(), 3);
        let text = |b: &ContentBlock| match b {
            ContentBlock::Text { text } => text.clone(),
            other => panic!("not text: {other:?}"),
        };
        assert_eq!(text(&blocks[1]), format!("Quoted from \"Vendor\" (cerbo://{VAULT}/{PAGE}):\n> net 137 days\n>\n> paid\n\nComment: too long"));
        assert_eq!(text(&blocks[2]), "Quoted from the agent chat:\n> as I said");
    }

    #[test]
    fn a_comment_alone_is_sent_without_an_empty_text_block() {
        let quote = PageRef { path: PAGE.into(), title: "Vendor".into(), quote: Some("net 137 days".into()), comment: Some("too long".into()) };
        let blocks = build_prompt("  ", VAULT, &[quote], &AgentCapabilities::default(), None, None, &|_| None);
        assert_eq!(blocks.len(), 1);
        assert!(matches!(&blocks[0], ContentBlock::Text { text } if text.starts_with("Quoted from \"Vendor\"")), "{blocks:?}");
    }

    #[test]
    fn the_open_note_names_the_object_and_the_view_before_the_text() {
        use cerbo_core::rpc::OpenRef;
        let open = OpenState {
            object: Some(OpenRef { uuid: PAGE.into(), title: "Plan [draft]".into(), object_type: "Note".into(), temporary: false }),
            view: Some(OpenRef { uuid: "v".into(), title: "All notes".into(), object_type: "View".into(), temporary: false }),
        };
        let note = open_note(&open);
        assert_eq!(
            note,
            format!("(Cerbo: the person has the note [Plan \\[draft\\]](cerbo:///{PAGE}) open; the sidebar shows the view [All notes](cerbo:///v). This says where they are; it is not part of their message.)")
        );
        let nothing = open_note(&OpenState { object: None, view: None });
        assert!(nothing.contains("has no object open."), "{nothing}");
        let db = OpenState { object: Some(OpenRef { uuid: "d".into(), title: "Books".into(), object_type: "Database".into(), temporary: false }), view: None };
        assert!(open_note(&db).contains("the database [Books](cerbo:///d)"));

        let report = OpenState {
            object: Some(OpenRef { uuid: "r".into(), title: "Q4 report".into(), object_type: "Note".into(), temporary: true }),
            view: None,
        };
        assert!(
            open_note(&report).contains("has the temporary note [Q4 report](cerbo:///r) (not part of the vault unless they save it) open."),
            "{}",
            open_note(&report)
        );

        let blocks = build_prompt("hi", VAULT, &[], &AgentCapabilities::default(), Some("old".into()), Some(note.clone()), &|_| None);
        let texts: Vec<String> = blocks
            .iter()
            .map(|b| match b {
                ContentBlock::Text { text } => text.clone(),
                other => panic!("not text: {other:?}"),
            })
            .collect();
        assert_eq!(texts, ["old".to_string(), note, "hi".to_string()]);
    }

    #[test]
    fn the_host_note_lists_shared_paths_and_modes() {
        use cerbo_core::host_access::{HostPath, HostSettings};
        let settings = HostSettings {
            enabled: true,
            paths: vec![
                HostPath { path: "/data/in".into(), write: false },
                HostPath { path: "/data/out".into(), write: true },
            ],
        };
        let note = host_note(&settings);
        assert!(note.contains("/data/in (read only)"), "{note}");
        assert!(note.contains("/data/out (read and write)"), "{note}");
        assert!(note.contains("any other path asks the person first"), "{note}");
        assert!(note.contains("not part of the message"), "{note}");
        let none = host_note(&HostSettings { enabled: true, paths: vec![] });
        assert!(none.contains("shared no paths") && none.contains("every path asks"), "{none}");
        let off = host_note(&HostSettings::default());
        assert!(off.contains("host access is now off") && off.contains("not shared"), "{off}");
    }

    #[test]
    fn the_host_note_is_added_only_when_the_setting_changes() {
        use cerbo_core::host_access::{HostPath, HostSettings};
        let path = |p: &str, write| HostPath { path: p.into(), write };
        let off = HostSettings::default();
        let on = HostSettings { enabled: true, paths: vec![path("/data/in", false)] };
        let wider = HostSettings { enabled: true, paths: vec![path("/data/in", true), path("/data/out", false)] };

        // Off from the start: nothing is told and nothing is shared.
        assert!(host_note_if_changed(None, &off).is_none());
        // Turning on (even before any path is added) tells the agent.
        let first = host_note_if_changed(Some(&off), &on).unwrap();
        assert!(first.contains("/data/in (read only)"), "{first}");
        // Same setting again: no note.
        assert!(host_note_if_changed(Some(&on), &on).is_none());
        // A changed path or mode is told.
        let second = host_note_if_changed(Some(&on), &wider).unwrap();
        assert!(second.contains("/data/in (read and write)") && second.contains("/data/out (read only)"), "{second}");
        // Turning off after being on tells the agent.
        let stopped = host_note_if_changed(Some(&wider), &off).unwrap();
        assert!(stopped.contains("host access is now off"), "{stopped}");
        // Editing paths while off stays silent.
        let hidden = HostSettings { enabled: false, paths: vec![path("/data/x", true)] };
        assert!(host_note_if_changed(Some(&off), &hidden).is_none());
        // Turning it back on reports the hidden list.
        let back = host_note_if_changed(Some(&hidden), &wider).unwrap();
        assert!(back.contains("/data/out (read only)"), "{back}");
    }

    #[test]
    fn the_transcript_keeps_quotes() {
        let quote = PageRef { path: PAGE.into(), title: "Vendor".into(), quote: Some("net 137 days".into()), comment: Some("too long".into()) };
        let events = vec![ev(1, SessionEventBody::UserMessage { text: "why?".into(), context: vec![quote], attachments: vec![] })];
        assert!(transcript_summary(&events).contains("User: why?\n(quoted from \"Vendor\": net 137 days — comment: too long)"));
    }
}
