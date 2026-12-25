//! The desktop's link to the daemon, for agent sessions only (change
//! `add-agent-panel`, task group 1c; a subset of `add-cerboid-daemon` 7.1-7.2).
//!
//! Page and index commands stay in-process (that move is `add-cerboid-daemon`
//! 7.3 and later). This module keeps two kinds of connection to the daemon:
//!
//! - one **event connection**, owned by a thread that connects (starting the
//!   daemon when none answers), subscribes, forwards what it hears to the
//!   webview and, when the connection breaks, reconnects with backoff;
//! - a small **pool** of call connections, used by the Tauri commands, so a
//!   slow call (starting an agent) never holds up an approval answer.
//!
//! The webview hears three Tauri events: `agent-connection` (a
//! [`ConnectionStatus`]), `agent-event` (a daemon [`Event`] of the kinds
//! `session`, `approval_requested`, `approval_resolved`, `resync`) and
//! `git-event` (`remote_ahead`, `sync_conflict`: add-vault-git 9.3, 9.4).
//! Everything else the daemon says is of no interest here and is dropped.

use crate::get_context;
use cerbo_core::agent as agent_registry;
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::launch::connect_or_replace;
use cerbo_core::rpc::{AgentKind, Call, ClientKind, Event, MessageFile, OpenState, PageRef, RpcError, CODE_CLIENT_TIMEOUT};
use serde::Serialize;
use serde_json::Value;
use std::str::FromStr;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// Tauri event: the connection to the daemon changed ([`ConnectionStatus`]).
pub const CONNECTION_EVENT: &str = "agent-connection";
/// Tauri event: the daemon sent a session or approval [`Event`].
pub const EVENT_EVENT: &str = "agent-event";
/// Tauri event: the daemon sent a git [`Event`] (`remote_ahead`,
/// `sync_conflict`).
pub const GIT_EVENT: &str = "git-event";

/// The name the daemon logs and shows in approval prompts for this client.
const CLIENT_NAME: &str = "cerbo-desktop";

/// What the status area says after the app replaced a daemon of an older
/// protocol version (change `restart-stale-daemon` D3).
pub const HANDOVER_NOTE: &str = "Restarted Cerbo's background service after an update";

/// A note for the next `connected` status, left by the connector (the
/// handover note).
type Note = Arc<Mutex<Option<String>>>;

/// How the event thread paces itself.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// First wait after a failed connection.
    pub backoff_start: Duration,
    /// The wait never grows beyond this.
    pub backoff_max: Duration,
    /// How long the pump waits for an event before it checks the connection.
    pub tick: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            backoff_start: Duration::from_millis(500),
            backoff_max: Duration::from_secs(10),
            tick: Duration::from_secs(2),
        }
    }
}

/// The wait after a connection that failed after `previous`.
fn next_backoff(previous: Duration, timing: &Timing) -> Duration {
    (previous * 2).min(timing.backoff_max)
}

/// Whether the desktop can talk to the daemon right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConnectionStatus {
    /// `connecting`, `connected` or `unavailable`.
    pub state: &'static str,
    /// Why the daemon is unavailable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daemon_version: Option<String>,
    /// A short note for the status area, such as [`HANDOVER_NOTE`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

impl ConnectionStatus {
    fn connecting() -> Self {
        Self { state: "connecting", message: None, daemon_version: None, notice: None }
    }
    fn connected(version: String, notice: Option<String>) -> Self {
        Self { state: "connected", message: None, daemon_version: Some(version), notice }
    }
    fn unavailable(message: String) -> Self {
        Self { state: "unavailable", message: Some(message), daemon_version: None, notice: None }
    }
}

/// What the event thread reports.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    Connection(ConnectionStatus),
    Event(Event),
}

type Connector = Arc<dyn Fn(&DaemonPaths) -> Result<Client, RpcError> + Send + Sync>;
type Sink = Arc<dyn Fn(Notice) + Send + Sync>;

struct Shared {
    paths: DaemonPaths,
    connect: Connector,
    status: Mutex<ConnectionStatus>,
    /// Idle call connections.
    pool: Mutex<Vec<Client>>,
    /// Wakes the event thread out of its backoff wait.
    wake: Mutex<Sender<()>>,
    /// The window listens for remote changes ([`DaemonLink::show_remote_changes`]):
    /// the event connection subscribes with `remote_changes` from then on.
    remote_changes: AtomicBool,
    /// Shown with the next `connected` status.
    note: Note,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The managed state of the app: one link to the daemon.
#[derive(Clone)]
pub struct DaemonLink {
    shared: Arc<Shared>,
}

impl DaemonLink {
    /// Connect to the daemon at `paths` with `connect`, report to `sink`, and
    /// keep doing so until the process ends. Returns at once.
    pub fn spawn(paths: DaemonPaths, connect: Connector, sink: Sink, timing: Timing) -> Self {
        Self::spawn_with_note(paths, connect, sink, timing, Note::default())
    }

    /// [`Self::spawn`] with a note `connect` may leave for the next
    /// `connected` status (the handover note).
    fn spawn_with_note(paths: DaemonPaths, connect: Connector, sink: Sink, timing: Timing, note: Note) -> Self {
        let (wake_tx, wake_rx) = channel();
        let shared = Arc::new(Shared {
            paths,
            connect,
            status: Mutex::new(ConnectionStatus::connecting()),
            pool: Mutex::new(Vec::new()),
            wake: Mutex::new(wake_tx),
            remote_changes: AtomicBool::new(false),
            note,
        });
        let thread_shared = shared.clone();
        std::thread::Builder::new()
            .name("daemon-events".into())
            .spawn(move || event_loop(thread_shared, sink, wake_rx, timing))
            .expect("spawn the daemon event thread");
        Self { shared }
    }

    /// The link of the real app: the user's daemon, started if absent, with
    /// the webview as the sink.
    pub fn for_app(app: &AppHandle) -> Result<Self, String> {
        let ctx = get_context(app)?;
        let paths = DaemonPaths::for_user(&ctx.cache_dir);
        // A daemon of an older protocol is replaced on the way (spec
        // `daemon-version-handover`), and the status area says so.
        let note = Note::default();
        let left = note.clone();
        let connect: Connector = Arc::new(move |paths| {
            let connected = connect_or_replace(paths, ClientKind::App, Some(CLIENT_NAME), None)?;
            if connected.handover.is_some() {
                *lock(&left) = Some(HANDOVER_NOTE.to_string());
            }
            Ok(connected.client)
        });
        let handle = app.clone();
        let sink: Sink = Arc::new(move |notice| {
            let result = match &notice {
                Notice::Connection(status) => handle.emit(CONNECTION_EVENT, status),
                Notice::Event(event) if is_git_event(event) => handle.emit(GIT_EVENT, event),
                Notice::Event(event) => handle.emit(EVENT_EVENT, event),
            };
            if let Err(e) = result {
                eprintln!("Warning: could not tell the window about the daemon: {e}");
            }
        });
        Ok(Self::spawn_with_note(paths, connect, sink, Timing::default(), note))
    }

    pub fn status(&self) -> ConnectionStatus {
        lock(&self.shared.status).clone()
    }

    /// The window listens for `git-event` now, so it can show remote changes
    /// (spec `vault-git` "Notify about remote changes"): the event connection
    /// subscribes with `remote_changes`, within one tick. Until then the
    /// daemon keeps a remote head unannounced, so none is lost to a window
    /// that was not ready to show it.
    pub fn show_remote_changes(&self) {
        self.shared.remote_changes.store(true, Ordering::SeqCst);
    }

    /// Skip the backoff wait: connect again now.
    pub fn retry(&self) {
        // A closed channel means the thread is gone, which only happens at exit.
        let _ = lock(&self.shared.wake).send(());
    }

    /// A connection of its own, outside the pool: for work that subscribes
    /// to events or must not wait behind a pooled call (the commit-message
    /// draft, the commit at exit).
    pub fn connect_fresh(&self) -> Result<Client, RpcError> {
        (self.shared.connect)(&self.shared.paths)
    }

    /// One call on a pooled connection (a new one when none is idle).
    pub fn call(&self, call: Call) -> Result<Value, RpcError> {
        let pooled = lock(&self.shared.pool).pop();
        let mut client = match pooled {
            Some(client) => client,
            None => (self.shared.connect)(&self.shared.paths)?,
        };
        match client.call(call) {
            Ok(value) => {
                lock(&self.shared.pool).push(client);
                Ok(value)
            }
            Err(error) => {
                // The daemon answered (a refusal, an unknown session): the
                // connection is fine. Anything else may have broken it.
                if !is_transport_failure(&error) {
                    lock(&self.shared.pool).push(client);
                }
                Err(error)
            }
        }
    }
}

/// An error that says the connection itself failed, not the call.
fn is_transport_failure(error: &RpcError) -> bool {
    error.code == CODE_CLIENT_TIMEOUT
        || error.message.starts_with("send:")
        || error.message == "the daemon closed the connection"
}

fn set_status(shared: &Shared, sink: &Sink, status: ConnectionStatus) {
    {
        let mut current = lock(&shared.status);
        if *current == status {
            return;
        }
        *current = status.clone();
    }
    sink(Notice::Connection(status));
}

/// Whether the window wants to hear of `event`: the Agent tab, or the git
/// notifications ([`is_git_event`]).
fn forwarded(event: &Event) -> bool {
    matches!(
        event,
        Event::Session { .. }
            | Event::ApprovalRequested { .. }
            | Event::ApprovalResolved { .. }
            | Event::TemporaryChanged { .. }
            | Event::Resync
    )
        || is_git_event(event)
}

/// The events that go out as `git-event`.
fn is_git_event(event: &Event) -> bool {
    matches!(event, Event::RemoteAhead { .. } | Event::SyncConflict { .. })
}

fn event_loop(shared: Arc<Shared>, sink: Sink, wake: Receiver<()>, timing: Timing) {
    let mut delay = timing.backoff_start;
    loop {
        set_status(&shared, &sink, ConnectionStatus::connecting());
        let failure = connect_and_pump(&shared, &sink, &timing);
        // Connections made before the break may be dead as well.
        lock(&shared.pool).clear();
        set_status(&shared, &sink, ConnectionStatus::unavailable(failure));
        match wake.recv_timeout(delay) {
            Ok(()) => delay = timing.backoff_start,
            Err(RecvTimeoutError::Timeout) => delay = next_backoff(delay, &timing),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Retries queued while we waited count once.
        while wake.try_recv().is_ok() {}
    }
}

/// Connect, subscribe and forward events until the connection breaks or
/// cannot be made; the answer says why. The caller handles backoff.
fn connect_and_pump(shared: &Shared, sink: &Sink, timing: &Timing) -> String {
    pump(shared, sink, timing).unwrap_err_or_else()
}

/// `Result` with no success type: the pump only ever ends with a reason.
trait ReasonOnly {
    fn unwrap_err_or_else(self) -> String;
}

impl ReasonOnly for Result<std::convert::Infallible, String> {
    fn unwrap_err_or_else(self) -> String {
        match self {
            Ok(never) => match never {},
            Err(reason) => reason,
        }
    }
}

fn pump(shared: &Shared, sink: &Sink, timing: &Timing) -> Result<std::convert::Infallible, String> {
    let mut client = (shared.connect)(&shared.paths).map_err(|e| e.message)?;
    // `remote_changes` stays off until the window listens for remote changes
    // (add-vault-git 9.3): a head is noted as announced once it reaches a
    // client that asked for it, so it must not be taken before it can be shown.
    let mut remote_changes = shared.remote_changes.load(Ordering::SeqCst);
    client.call(Call::Subscribe { vault: None, remote_changes }).map_err(|e| format!("subscribe: {}", e.message))?;
    let notice = lock(&shared.note).take();
    set_status(shared, sink, ConnectionStatus::connected(client.welcome().daemon_version.clone(), notice));
    loop {
        if !remote_changes && shared.remote_changes.load(Ordering::SeqCst) {
            remote_changes = true;
            client
                .call(Call::Subscribe { vault: None, remote_changes })
                .map_err(|e| format!("subscribe: {}", e.message))?;
        }
        match client.next_event(timing.tick) {
            Ok(Some(event)) => {
                if forwarded(&event) {
                    sink(Notice::Event(event));
                }
            }
            // Nothing came: either quiet, or the daemon is gone (the reader
            // cannot tell the two apart), so ask.
            Ok(None) => {
                client
                    .call_with_timeout(Call::Ping, Duration::from_secs(5))
                    .map_err(|e| format!("the daemon stopped answering: {}", e.message))?;
            }
            Err(e) => return Err(e),
        }
    }
}

// ── Tauri commands ───────────────────────────────────────────────────────────

/// What a command reports on failure: the daemon's code and message, so the
/// webview can tell "no daemon" from "the daemon said no".
#[derive(Debug, Serialize)]
pub struct CommandError {
    pub code: String,
    pub message: String,
    /// What the window needs to act on the error (the SSH host key to ask
    /// about, the key file whose passphrase is needed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl From<RpcError> for CommandError {
    fn from(e: RpcError) -> Self {
        Self { code: e.code, message: e.message, data: e.data }
    }
}

impl From<String> for CommandError {
    fn from(message: String) -> Self {
        Self { code: "failed".into(), message, data: None }
    }
}

pub(crate) async fn call(link: State<'_, DaemonLink>, call: Call) -> Result<Value, CommandError> {
    let link = link.inner().clone();
    tauri::async_runtime::spawn_blocking(move || link.call(call))
        .await
        .map_err(|e| CommandError::from(format!("the call did not finish: {e}")))?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn agent_list(link: State<'_, DaemonLink>) -> Result<Value, CommandError> {
    call(link, Call::AgentList {}).await
}

#[tauri::command]
pub async fn session_create(
    link: State<'_, DaemonLink>,
    vault: String,
    agent: AgentKind,
    resume_from: Option<String>,
) -> Result<Value, CommandError> {
    call(link, Call::SessionCreate { vault, agent, resume_from, ephemeral: false, text_only: false }).await
}

#[tauri::command]
pub async fn session_send(
    link: State<'_, DaemonLink>,
    session: String,
    text: String,
    context: Vec<PageRef>,
    open: Option<OpenState>,
    attachments: Option<Vec<MessageFile>>,
) -> Result<Value, CommandError> {
    call(link, Call::SessionSend { session, text, context, open, attachments: attachments.unwrap_or_default() }).await
}

/// Read files dropped on the agent panel (the OS gives their paths), within
/// the limits of a message (change `agent-attachments`). A file that is too
/// large is refused by name before it is read.
#[tauri::command]
pub async fn agent_read_files(paths: Vec<String>) -> Result<Vec<MessageFile>, CommandError> {
    tauri::async_runtime::spawn_blocking(move || read_dropped(&paths)).await.map_err(|e| CommandError::from(format!("the files were not read: {e}")))?.map_err(CommandError::from)
}

fn read_dropped(paths: &[String]) -> Result<Vec<MessageFile>, String> {
    use cerbo_core::rpc::{MAX_ATTACHMENTS, MAX_ATTACHMENT_BYTES, MAX_MESSAGE_ATTACHMENT_BYTES};
    const MIB: u64 = 1024 * 1024;
    if paths.len() > MAX_ATTACHMENTS {
        return Err(format!("a message takes at most {MAX_ATTACHMENTS} attachments"));
    }
    let mut total = 0u64;
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let path = std::path::Path::new(path);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".to_string());
        let meta = std::fs::metadata(path).map_err(|e| format!("{name}: {e}"))?;
        if !meta.is_file() {
            return Err(format!("{name} is not a file"));
        }
        if meta.len() > MAX_ATTACHMENT_BYTES {
            return Err(format!("{name} is over {} MiB", MAX_ATTACHMENT_BYTES / MIB));
        }
        total += meta.len();
        if total > MAX_MESSAGE_ATTACHMENT_BYTES {
            return Err(format!("the attachments of a message may be {} MiB together at most", MAX_MESSAGE_ATTACHMENT_BYTES / MIB));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        // The type is told by the name: the daemon knows the extensions.
        files.push(MessageFile::from_bytes(name, "", &bytes));
    }
    Ok(files)
}

/// What the system clipboard holds for a message (change
/// `agent-attachment-tools`): the files a file manager copied, else a picture
/// as `pasted-image.png`. The composer asks when the webview's paste event
/// carried neither. GTK's clipboard is read on the main thread; empty off Linux.
#[tauri::command]
pub async fn agent_clipboard_files(app: tauri::AppHandle) -> Result<Vec<MessageFile>, CommandError> {
    #[cfg(target_os = "linux")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = tx.send(linux_clipboard());
        })
        .map_err(|e| CommandError::from(e.to_string()))?;
        let held = tauri::async_runtime::spawn_blocking(move || rx.recv().map_err(|e| e.to_string()))
            .await
            .map_err(|e| CommandError::from(e.to_string()))?
            .map_err(CommandError::from)?;
        match held {
            Clipboard::Paths(paths) => agent_read_files(paths).await,
            Clipboard::Picture(png) => Ok(vec![pasted_picture(&png).map_err(CommandError::from)?]),
            Clipboard::Nothing => Ok(Vec::new()),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        Ok(Vec::new())
    }
}

/// What [`agent_clipboard_files`] found on the clipboard.
#[cfg(target_os = "linux")]
enum Clipboard {
    Paths(Vec<String>),
    /// A picture, encoded as PNG.
    Picture(Vec<u8>),
    Nothing,
}

#[cfg(target_os = "linux")]
fn linux_clipboard() -> Clipboard {
    let paths: Vec<String> =
        crate::page::linux_clipboard_uris().iter().filter_map(|uri| crate::page::file_uri_to_path(uri)).collect();
    if !paths.is_empty() {
        return Clipboard::Paths(paths);
    }
    let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
    match clipboard.wait_for_image().and_then(|picture| picture.save_to_bufferv("png", &[]).ok()) {
        Some(png) => Clipboard::Picture(png),
        None => Clipboard::Nothing,
    }
}

/// A picture from the clipboard as a message's file, within a file's limit.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn pasted_picture(png: &[u8]) -> Result<MessageFile, String> {
    use cerbo_core::rpc::MAX_ATTACHMENT_BYTES;
    if png.len() as u64 > MAX_ATTACHMENT_BYTES {
        return Err(format!("the picture on the clipboard is over {} MiB", MAX_ATTACHMENT_BYTES / (1024 * 1024)));
    }
    Ok(MessageFile::from_bytes("pasted-image.png".to_string(), "image/png", png))
}

#[tauri::command]
pub async fn session_cancel(link: State<'_, DaemonLink>, session: String) -> Result<Value, CommandError> {
    call(link, Call::SessionCancel { session }).await
}

#[tauri::command]
pub async fn session_option_set(link: State<'_, DaemonLink>, session: String, option: String, value: String) -> Result<Value, CommandError> {
    call(link, Call::SessionOptionSet { session, option, value }).await
}

#[tauri::command]
pub async fn agent_options(link: State<'_, DaemonLink>, agent: AgentKind) -> Result<Value, CommandError> {
    call(link, Call::AgentOptions { agent }).await
}

#[tauri::command]
pub async fn agent_defaults_set(
    link: State<'_, DaemonLink>,
    agent: AgentKind,
    model: Option<String>,
    effort: Option<String>,
) -> Result<Value, CommandError> {
    call(link, Call::AgentDefaultsSet { agent, model, effort }).await
}

#[tauri::command]
pub async fn session_end(link: State<'_, DaemonLink>, session: String) -> Result<Value, CommandError> {
    call(link, Call::SessionEnd { session }).await
}

#[tauri::command]
pub async fn session_list(link: State<'_, DaemonLink>, vault: Option<String>) -> Result<Value, CommandError> {
    call(link, Call::SessionList { vault }).await
}

#[tauri::command]
pub async fn session_delete(link: State<'_, DaemonLink>, session: String) -> Result<Value, CommandError> {
    call(link, Call::SessionDelete { session }).await
}

#[tauri::command]
pub async fn session_events(
    link: State<'_, DaemonLink>,
    session: String,
    after_seq: Option<u64>,
    limit: usize,
) -> Result<Value, CommandError> {
    call(link, Call::SessionEvents { session, after_seq, limit }).await
}

#[tauri::command]
pub async fn approval_list(link: State<'_, DaemonLink>, vault: Option<String>) -> Result<Value, CommandError> {
    call(link, Call::ApprovalList { vault }).await
}

#[tauri::command]
pub async fn approval_answer(
    link: State<'_, DaemonLink>,
    approval: u64,
    approve: bool,
) -> Result<Value, CommandError> {
    call(link, Call::ApprovalAnswer { approval, approve }).await
}

/// The agent permission of a vault: `read`, `auto` or `approve`. Read from
/// the registry file, as `cerbo vault agent` does: the daemon looks at the
/// file on its next write, so there is no call for it.
#[tauri::command]
pub fn vault_agent_permission_get(app: AppHandle, vault_id: String) -> Result<String, CommandError> {
    let ctx = get_context(&app)?;
    known_vault(&ctx, &vault_id)?;
    Ok(agent_registry::get_permission(&ctx, &vault_id).as_str().to_string())
}

/// Set the agent permission of a vault; answers the level now in force.
#[tauri::command]
pub fn vault_agent_permission_set(
    app: AppHandle,
    vault_id: String,
    level: String,
) -> Result<String, CommandError> {
    let ctx = get_context(&app)?;
    known_vault(&ctx, &vault_id)?;
    let level = agent_registry::AgentPermission::from_str(&level)?;
    agent_registry::set_permission(&ctx, &vault_id, level)?;
    Ok(agent_registry::get_permission(&ctx, &vault_id).as_str().to_string())
}

/// The settings of Agilo, the built-in agent: `{base_url, model, has_key,
/// configured}`. Never the key itself (spec `agilo-agent`).
#[tauri::command]
pub fn agilo_settings_get(app: AppHandle) -> Result<cerbo_core::agilo::AgiloSettingsView, CommandError> {
    let ctx = get_context(&app)?;
    Ok(cerbo_core::agilo::view(&ctx.config_dir)?)
}

/// Save Agilo's settings. An empty `api_key` keeps the stored one;
/// `clear_key` removes it. A new key is checked against the API first, with a
/// request that runs no model (change `improve-agilo-setup`, D2); a refused
/// key is not saved. Answers the settings now in force. The daemon reads the
/// file at each session start, so nothing else is needed. Async: the check
/// waits on the network, off the main thread.
#[tauri::command]
pub async fn agilo_settings_set(
    app: AppHandle,
    base_url: String,
    model: String,
    api_key: Option<String>,
    clear_key: Option<bool>,
) -> Result<cerbo_core::agilo::AgiloSettingsView, CommandError> {
    let ctx = get_context(&app)?;
    let clear_key = clear_key.unwrap_or(false);
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let new_key = api_key.as_deref().map(str::trim).filter(|k| !k.is_empty() && !clear_key);
        if let Some(key) = new_key {
            cerbo_core::agilo::normalize(&base_url, &model)?;
            cerbo_core::agilo::check_key(&base_url, key, AGILO_KEY_CHECK_TIMEOUT)?;
        }
        cerbo_core::agilo::save(&ctx.config_dir, &base_url, &model, api_key.as_deref(), clear_key)?;
        cerbo_core::agilo::view(&ctx.config_dir)
    })
    .await
    .map_err(|e| CommandError::from(format!("saving Agilo's settings crashed: {e}")))?;
    Ok(saved?)
}

/// How long the key check of `agilo_settings_set` waits for the API.
const AGILO_KEY_CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The host access of a vault, as the app shows it: `{enabled, paths: [{path,
/// write}]}`. Read from the registry file; the daemon looks at it on every
/// host call.
#[tauri::command]
pub fn vault_agent_host_get(app: AppHandle, vault_id: String) -> Result<Value, CommandError> {
    let ctx = get_context(&app)?;
    known_vault(&ctx, &vault_id)?;
    Ok(host_json(&agent_registry::get_host(&ctx, &vault_id)))
}

/// Turn host access of a vault on or off; the list is kept. Answers the
/// setting now in force.
#[tauri::command]
pub fn vault_agent_host_set_enabled(app: AppHandle, vault_id: String, enabled: bool) -> Result<Value, CommandError> {
    let ctx = get_context(&app)?;
    known_vault(&ctx, &vault_id)?;
    agent_registry::set_host_enabled(&ctx, &vault_id, enabled)?;
    Ok(host_json(&agent_registry::get_host(&ctx, &vault_id)))
}

/// Allow a path (`write` lets the agent write there, not only read). Answers
/// the setting and, for a very wide entry, a `warning`.
#[tauri::command]
pub fn vault_agent_host_path_add(
    app: AppHandle,
    vault_id: String,
    path: String,
    write: bool,
) -> Result<Value, CommandError> {
    let ctx = get_context(&app)?;
    known_vault(&ctx, &vault_id)?;
    let accepted = agent_registry::add_host_path_checked(&ctx, &vault_id, path.trim(), write)?;
    let mut out = host_json(&agent_registry::get_host(&ctx, &vault_id));
    out["warning"] = accepted.warning.map_or(Value::Null, Value::String);
    Ok(out)
}

/// Stop allowing a path. Answers the setting now in force.
#[tauri::command]
pub fn vault_agent_host_path_remove(app: AppHandle, vault_id: String, path: String) -> Result<Value, CommandError> {
    let ctx = get_context(&app)?;
    known_vault(&ctx, &vault_id)?;
    let given = std::path::PathBuf::from(&path);
    let real = std::fs::canonicalize(&given).unwrap_or(given);
    agent_registry::remove_host_path(&ctx, &vault_id, &real)?;
    Ok(host_json(&agent_registry::get_host(&ctx, &vault_id)))
}

/// The MCP servers of this host's setup for `agent`, each with the vault's
/// switch from its `mcp.toml` (change `agent-mcp-switches`). A broken
/// `mcp.toml` is an error, so the settings can say so.
#[tauri::command]
pub fn vault_agent_mcp_list(app: AppHandle, vault_id: String, agent: AgentKind) -> Result<Value, CommandError> {
    let ctx = get_context(&app)?;
    let root = vault_root(&ctx, &vault_id)?;
    let servers = cerbo_core::agent_mcp::list(agent, &cerbo_core::agent_mcp::McpHostPaths::from_env(), &root)?;
    Ok(serde_json::json!({ "servers": servers }))
}

/// Switch the MCP server `name` on or off for the vault's agents; applies to
/// sessions started after it. Answers the list for `agent`, as
/// [`vault_agent_mcp_list`] does.
#[tauri::command]
pub fn vault_agent_mcp_set(app: AppHandle, vault_id: String, agent: AgentKind, name: String, enabled: bool) -> Result<Value, CommandError> {
    let ctx = get_context(&app)?;
    let root = vault_root(&ctx, &vault_id)?;
    cerbo_core::agent_mcp::set_switch(&root, &name, enabled)?;
    vault_agent_mcp_list(app, vault_id, agent)
}

fn vault_root(ctx: &cerbo_core::CerboContext, vault_id: &str) -> Result<std::path::PathBuf, CommandError> {
    cerbo_core::vault::get_vault_path(ctx, vault_id).ok_or_else(|| CommandError::from(format!("vault not found: {vault_id}")))
}

fn host_json(host: &cerbo_core::host_access::HostSettings) -> Value {
    serde_json::json!({
        "enabled": host.enabled,
        "paths": host.paths.iter().map(|p| serde_json::json!({ "path": p.path, "write": p.write })).collect::<Vec<_>>(),
    })
}

fn known_vault(ctx: &cerbo_core::CerboContext, vault_id: &str) -> Result<(), CommandError> {
    cerbo_core::vault::get_vault_path(ctx, vault_id)
        .map(|_| ())
        .ok_or_else(|| CommandError::from(format!("vault not found: {vault_id}")))
}

#[tauri::command]
pub fn daemon_status(link: State<'_, DaemonLink>) -> ConnectionStatus {
    link.status()
}

#[tauri::command]
pub fn daemon_retry(link: State<'_, DaemonLink>) -> ConnectionStatus {
    link.retry();
    link.status()
}

/// Start the link at app start. A failure to find the user's directories only
/// means the Agent tab shows no daemon; the app runs on.
pub fn start(app: &AppHandle) {
    match DaemonLink::for_app(app) {
        Ok(link) => {
            app.manage(link);
        }
        Err(e) => {
            eprintln!("Warning: no link to the daemon: {e}");
            let paths = DaemonPaths::in_dir(std::env::temp_dir().join("cerbo-no-daemon"));
            let failure = e.clone();
            let connect: Connector = Arc::new(move |_| Err(RpcError::failed(failure.clone())));
            let sink: Sink = Arc::new(|_| {});
            app.manage(DaemonLink::spawn(paths, connect, sink, Timing::default()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::rpc::{
        ApprovalOutcome, ClientHello, Request, ServerMessage, SessionEvent, SessionEventBody, PROTOCOL_VERSION,
    };
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    #[test]
    fn dropped_files_are_read_within_the_limits() {
        let dir = tempfile::tempdir().unwrap();
        let small = dir.path().join("notes 137.txt");
        std::fs::write(&small, b"net 137 days").unwrap();
        let files = read_dropped(&[small.to_string_lossy().into_owned()]).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].name.as_str(), files[0].mime_type.as_str()), ("notes 137.txt", ""));
        assert_eq!(files[0].bytes().unwrap(), b"net 137 days");

        let big = dir.path().join("big.bin");
        std::fs::File::create(&big).unwrap().set_len(cerbo_core::rpc::MAX_ATTACHMENT_BYTES + 1).unwrap();
        assert_eq!(read_dropped(&[big.to_string_lossy().into_owned()]).unwrap_err(), "big.bin is over 10 MiB");
        assert!(read_dropped(&[dir.path().to_string_lossy().into_owned()]).unwrap_err().ends_with("is not a file"));
        assert!(read_dropped(&[dir.path().join("gone").to_string_lossy().into_owned()]).unwrap_err().starts_with("gone: "));
        let many: Vec<String> = (0..11).map(|_| small.to_string_lossy().into_owned()).collect();
        assert!(read_dropped(&many).unwrap_err().contains("at most 10"));
    }

    #[test]
    fn a_pasted_picture_is_a_png_file_within_the_limit() {
        let file = pasted_picture(&[137, 80, 78, 71]).unwrap();
        assert_eq!((file.name.as_str(), file.mime_type.as_str()), ("pasted-image.png", "image/png"));
        assert_eq!(file.bytes().unwrap(), [137, 80, 78, 71]);
        let big = vec![0u8; cerbo_core::rpc::MAX_ATTACHMENT_BYTES as usize + 1];
        assert_eq!(pasted_picture(&big).unwrap_err(), "the picture on the clipboard is over 10 MiB");
    }

    fn fast() -> Timing {
        Timing {
            backoff_start: Duration::from_millis(20),
            backoff_max: Duration::from_millis(80),
            tick: Duration::from_millis(40),
        }
    }

    fn session_event(seq: u64) -> Event {
        Event::Session {
            vault: "v".into(),
            session: "s".into(),
            event: SessionEvent {
                seq,
                at: "2026-01-01T00:00:00Z".into(),
                body: SessionEventBody::AgentText { text: format!("hello {seq}") },
            },
        }
    }

    fn write_line<T: Serialize>(stream: &mut std::os::unix::net::UnixStream, message: &T) {
        let mut line = serde_json::to_vec(message).unwrap();
        line.push(b'\n');
        stream.write_all(&line).unwrap();
    }

    /// A daemon that welcomes each client, answers every call with null and,
    /// after the answer to `subscribe`, sends `events`. The first connection
    /// is dropped once the events are sent; later ones stay open.
    fn fake_daemon(listener: UnixListener, events: Vec<Event>) {
        fake_daemon_with(listener, events, true);
    }

    /// [`fake_daemon`], keeping the first connection open unless `drop_first`.
    fn fake_daemon_with(listener: UnixListener, events: Vec<Event>, drop_first: bool) {
        std::thread::spawn(move || {
            for (n, stream) in listener.incoming().enumerate() {
                let Ok(mut stream) = stream else { return };
                let events = events.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let _hello: ClientHello = serde_json::from_str(line.trim_end()).unwrap();
                    write_line(
                        &mut stream,
                        &ServerMessage::Welcome {
                            protocol: PROTOCOL_VERSION,
                            daemon_version: "fake".into(),
                            pid: 1,
                        },
                    );
                    loop {
                        line.clear();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        let request: Request = serde_json::from_str(line.trim_end()).unwrap();
                        write_line(&mut stream, &ServerMessage::ok(request.id, Value::Null));
                        if matches!(request.call, Call::Subscribe { .. }) {
                            for event in &events {
                                write_line(&mut stream, &ServerMessage::Event { event: event.clone() });
                            }
                            if drop_first && n == 0 {
                                return; // drop the connection: the daemon "restarts"
                            }
                        }
                    }
                });
            }
        });
    }

    fn collect(link_notices: &Receiver<Notice>, count: usize) -> Vec<Notice> {
        (0..count)
            .map(|_| link_notices.recv_timeout(Duration::from_secs(5)).expect("a notice in time"))
            .collect()
    }

    #[test]
    fn forwards_events_and_reconnects_after_the_daemon_drops() {
        let dir = tempfile::tempdir().unwrap();
        let paths = DaemonPaths::in_dir(dir.path().to_path_buf());
        let listener = UnixListener::bind(&paths.socket).unwrap();
        fake_daemon(listener, vec![session_event(1)]);

        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let sink: Sink = Arc::new(move |notice| {
            let _ = lock(&tx).send(notice);
        });
        let connect: Connector =
            Arc::new(|paths| Client::connect(&paths.socket, ClientKind::App, Some("test")).map_err(|e| RpcError::failed(e.to_string())));
        let link = DaemonLink::spawn(paths, connect, sink, fast());

        // The first "connecting" is the initial status and is not announced.
        let notices = collect(&rx, 6);
        let states: Vec<&str> = notices
            .iter()
            .map(|n| match n {
                Notice::Connection(c) => c.state,
                Notice::Event(_) => "event",
            })
            .collect();
        assert_eq!(states, ["connected", "event", "unavailable", "connecting", "connected", "event"]);
        assert_eq!(link.status().state, "connected");
    }

    #[test]
    fn a_handover_left_by_the_connector_is_noted_in_the_status() {
        let dir = tempfile::tempdir().unwrap();
        let paths = DaemonPaths::in_dir(dir.path().to_path_buf());
        let listener = UnixListener::bind(&paths.socket).unwrap();
        // Kept open: a reconnect would take the note before the checks below.
        fake_daemon_with(listener, vec![], false);
        let note = Note::default();
        let left = note.clone();
        // Stands in for `connect_or_replace` reporting a handover.
        let connect: Connector = Arc::new(move |paths| {
            *lock(&left) = Some(HANDOVER_NOTE.to_string());
            Client::connect(&paths.socket, ClientKind::App, Some("test")).map_err(|e| RpcError::failed(e.to_string()))
        });
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let sink: Sink = Arc::new(move |notice| {
            let _ = lock(&tx).send(notice);
        });
        let link = DaemonLink::spawn_with_note(paths, connect, sink, fast(), note);
        let first = collect(&rx, 1);
        let Notice::Connection(status) = &first[0] else { panic!("{first:?}") };
        assert_eq!(status.state, "connected");
        assert_eq!(status.notice.as_deref(), Some(HANDOVER_NOTE));
        assert_eq!(link.status().notice.as_deref(), Some(HANDOVER_NOTE));
        let json = serde_json::to_value(link.status()).unwrap();
        assert_eq!(json["notice"], "Restarted Cerbo's background service after an update");
    }

    #[test]
    fn calls_use_a_second_connection_and_return_the_answer() {
        let dir = tempfile::tempdir().unwrap();
        let paths = DaemonPaths::in_dir(dir.path().to_path_buf());
        let listener = UnixListener::bind(&paths.socket).unwrap();
        fake_daemon(listener, vec![]);
        let connect: Connector =
            Arc::new(|paths| Client::connect(&paths.socket, ClientKind::App, Some("test")).map_err(|e| RpcError::failed(e.to_string())));
        let link = DaemonLink::spawn(paths, connect, Arc::new(|_| {}), fast());
        assert_eq!(link.call(Call::Ping).unwrap(), Value::Null);
        assert_eq!(link.call(Call::Ping).unwrap(), Value::Null);
        assert_eq!(lock(&link.shared.pool).len(), 1, "the connection is reused");
    }

    #[test]
    fn an_unreachable_daemon_is_reported_and_retried() {
        let dir = tempfile::tempdir().unwrap();
        let paths = DaemonPaths::in_dir(dir.path().to_path_buf());
        let connect: Connector = Arc::new(|_| Err(RpcError::failed("no daemon here")));
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let sink: Sink = Arc::new(move |notice| {
            let _ = lock(&tx).send(notice);
        });
        let link = DaemonLink::spawn(paths, connect, sink, fast());
        let first = collect(&rx, 1);
        assert_eq!(first, vec![Notice::Connection(ConnectionStatus::unavailable("no daemon here".into()))]);
        link.retry();
        assert_eq!(link.status().state, "unavailable");
        assert!(link.call(Call::Ping).is_err());
    }

    #[test]
    fn backoff_doubles_up_to_the_maximum() {
        let t = Timing::default();
        let mut d = t.backoff_start;
        let mut seen = vec![d];
        for _ in 0..6 {
            d = next_backoff(d, &t);
            seen.push(d);
        }
        assert_eq!(seen[1], Duration::from_secs(1));
        assert_eq!(*seen.last().unwrap(), Duration::from_secs(10));
    }

    #[test]
    fn remote_changes_are_asked_for_once_the_window_listens() {
        let dir = tempfile::tempdir().unwrap();
        let paths = DaemonPaths::in_dir(dir.path().to_path_buf());
        let listener = UnixListener::bind(&paths.socket).unwrap();
        let (seen_tx, seen_rx) = channel();
        let seen_tx = Mutex::new(seen_tx);
        recording_daemon(listener, move |call| {
            if let Call::Subscribe { remote_changes, .. } = call {
                let _ = lock(&seen_tx).send(remote_changes);
            }
        });
        let connect: Connector =
            Arc::new(|paths| Client::connect(&paths.socket, ClientKind::App, Some("test")).map_err(|e| RpcError::failed(e.to_string())));
        let link = DaemonLink::spawn(paths, connect, Arc::new(|_| {}), fast());
        assert!(!seen_rx.recv_timeout(Duration::from_secs(5)).unwrap(), "asked before the window listens");
        link.show_remote_changes();
        assert!(seen_rx.recv_timeout(Duration::from_secs(5)).unwrap(), "not asked once the window listens");
    }

    /// A daemon that welcomes each client and answers every call with null,
    /// telling `seen` of each.
    fn recording_daemon(listener: UnixListener, seen: impl Fn(Call) + Send + Sync + 'static) {
        let seen = Arc::new(seen);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let seen = seen.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    write_line(
                        &mut stream,
                        &ServerMessage::Welcome { protocol: PROTOCOL_VERSION, daemon_version: "fake".into(), pid: 1 },
                    );
                    loop {
                        line.clear();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        let request: Request = serde_json::from_str(line.trim_end()).unwrap();
                        write_line(&mut stream, &ServerMessage::ok(request.id, Value::Null));
                        seen(request.call);
                    }
                });
            }
        });
    }

    #[test]
    fn git_events_are_forwarded_on_their_own_channel() {
        let ahead = Event::RemoteAhead { vault: "v".into(), branch: "main".into(), head: "h".into(), count: 3, subjects: vec![] };
        let conflict = Event::SyncConflict { vault: "v".into(), branch: "main".into(), remote_commits: 1, conflicts: vec![] };
        for event in [&ahead, &conflict] {
            assert!(forwarded(event));
            assert!(is_git_event(event));
        }
        assert!(!is_git_event(&session_event(1)));
        assert!(!is_git_event(&Event::Resync));
    }

    #[test]
    fn only_session_approval_and_git_events_are_forwarded() {
        assert!(forwarded(&session_event(1)));
        assert!(forwarded(&Event::ApprovalResolved { vault: "v".into(), approval: 137, outcome: ApprovalOutcome::Approved }));
        assert!(!forwarded(&Event::VaultsChanged));
        assert!(forwarded(&Event::Resync), "a window that fell behind must be told");
    }

    #[test]
    fn transport_failures_are_told_from_refusals() {
        assert!(is_transport_failure(&RpcError::failed("the daemon closed the connection")));
        assert!(is_transport_failure(&RpcError::new(CODE_CLIENT_TIMEOUT, "slow")));
        assert!(!is_transport_failure(&RpcError::failed("no such session")));
    }
}
