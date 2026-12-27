//! The wire protocol between `cerboid` and its clients (the desktop app, the
//! `cerbo` CLI, the MCP shim).
//!
//! One JSON object per line over a Unix socket (design D3). A connection
//! starts with a handshake: the client sends [`ClientHello`], the daemon
//! answers [`ServerMessage::Welcome`] or, when the protocol versions differ,
//! [`ServerMessage::Error`] with code [`CODE_PROTOCOL_MISMATCH`] and closes.
//! After that the client sends [`Request`]s, each with an id, and the daemon
//! answers each with a [`ServerMessage::Response`] carrying the same id.
//! Responses may arrive in any order. A client that sent [`Call::Subscribe`]
//! also receives [`ServerMessage::Event`] lines at any time.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(unix)]
pub mod client;
#[cfg(unix)]
pub mod launch;

/// Bumped whenever a message changes in a way an older peer cannot read.
///
/// 2: an agent's hello names the one vault it is bound to.
/// 3: [`Call::PageEdit`] may carry `base_version`; an older daemon would
///    silently ignore it and overwrite a newer page.
/// 4: agent sessions (`agent_list`, `session_*`, [`Event::Session`]) and tool
///    approvals ([`ApprovalInfo`] gained `session`, `tool_title`, `tool_kind`);
///    an older daemon would answer the new calls with a parse error.
/// 5: [`Event::Resync`] (a client that fell behind is told to read again; an
///    older client cannot parse an event kind it does not know) and the
///    `ephemeral` flag of [`Call::SessionCreate`].
/// 6: [`Call::GitCommit`]; an older daemon would answer it with a parse error.
/// 7: [`Event::RemoteAhead`] (an older client cannot parse an event kind it
///    does not know) and the `remote_changes` flag of [`Call::Subscribe`].
/// 8: [`Call::GitSync`], [`Call::GitResolve`] and [`Call::GitAbort`]; an
///    older daemon would answer them with a parse error. [`Event::SyncConflict`]
///    (an older client cannot parse an event kind it does not know).
/// 9: [`Call::GitStatus`], [`Call::GitLog`], [`Call::GitShow`] and
///    [`Call::GitDraftRequest`]; an older daemon would answer them with a
///    parse error. The [`Call::Permission`] answer gained `git`.
/// 10: the `exit` flag of [`Call::GitCommit`]; an older daemon would ignore
///    it and commit with `Cerbo-Trigger: user`.
/// 11: `expected` and `deadline_ms` of [`Call::GitCommit`], the `fingerprint`
///    of the [`Call::GitDraftRequest`] answer and `text_only` of
///    [`Call::SessionCreate`]; an older daemon would ignore them and commit
///    changes the person did not see, after the deadline, or let the drafting
///    agent use its tools.
/// 12: [`Call::GitConflicts`]; an older daemon would answer it with a parse
///    error.
/// 13: [`Call::VaultFetch`] and the [`CODE_NOT_FETCHED`] error; an older
///    daemon would answer the call with a parse error.
/// 14: the `auth` of [`Call::GitSync`] and [`Call::VaultFetch`] and the
///    [`CODE_AUTH_REQUIRED`] error; an older daemon would ignore the
///    credentials and fail without saying the remote needs them.
/// 15: [`Call::VaultClose`] and the [`CODE_IN_USE`] error; an older daemon
///    would answer the call with a parse error and keep serving a vault
///    whose folder is being moved.
/// 16: [`Call::GitInit`] and [`Call::GitRemote`]; an older daemon would
///    answer them with a parse error.
/// 17: [`Call::PagesOfClass`] and the column-semantics database edits
///    (`updateColumn`, `renameOption`, `setTableClass`); an older daemon
///    would answer them with a parse error.
/// 18: [`Call::MemoryWrite`] may carry `base_version`; an older daemon would
///    silently ignore it and overwrite a newer memory.
/// 19: `GitPageVersions` and [`Call::GitRestore`]; an older daemon would
///    answer them with a parse error.
/// 20: [`Call::GitObjectVersions`] replaces `GitPageVersions`, `GitRestore`
///    brings back every file of an object, and `page_changed` session events
///    carry `files`; the object type `Product` is called `Note` (spec
///    `object-types`). An older client would ask for page versions only.
/// 21: [`Call::SearchHybrid`], and `types` and `annotated` on
///    [`Call::SearchText`], whose answer is now ranked hits with `score`; an
///    older daemon would answer the new call with a parse error and silently
///    ignore the filters.
/// 22: [`Call::CanvasList`], [`Call::CanvasRead`], [`Call::CanvasCreate`] and
///    [`Call::CanvasEdit`] and the object type `Canvas` (spec
///    `agent-canvas-tools`); an older daemon would answer them with a parse
///    error.
/// 23: temporary objects (spec `temporary-objects`): the `temporary` flag of
///    [`Call::PageCreate`], [`Call::DatabaseCreate`] and
///    [`Call::CanvasCreate`], which an older daemon would ignore and write
///    into the vault; [`Call::TemporaryList`], [`Call::TemporarySave`],
///    [`Call::TemporaryDiscard`], [`Call::TemporaryClear`] and
///    [`Event::TemporaryChanged`].
/// 24: [`Call::GitDiscard`] and [`Call::TrashEmpty`], the `commit` of
///    [`Call::GitObjectVersions`] is optional, and [`Call::TrashList`]
///    entries carry `kind` and `entry` (change `add-vault-history`); an older
///    daemon would answer the new calls with a parse error.
pub const PROTOCOL_VERSION: u32 = 24;

/// Error code of a refused handshake.
pub const CODE_PROTOCOL_MISMATCH: &str = "protocol_mismatch";
/// Error code for a malformed line.
pub const CODE_BAD_REQUEST: &str = "bad_request";
/// Error code for a vault the daemon does not serve.
pub const CODE_UNKNOWN_VAULT: &str = "unknown_vault";
/// Error code when the daemon is stopping and takes no more writes.
pub const CODE_SHUTTING_DOWN: &str = "shutting_down";
/// Error code for a failed vault operation; the message says why.
pub const CODE_FAILED: &str = "failed";
/// Error code for an agent write to a vault whose agent permission is `read`.
pub const CODE_READ_ONLY: &str = "read_only";
/// Error code for an agent write that a person rejected.
pub const CODE_REJECTED: &str = "rejected";
/// Error code for an agent write nobody answered in time.
pub const CODE_TIMED_OUT: &str = "timed_out";
/// Error code for a call an agent connection may not make.
pub const CODE_FORBIDDEN: &str = "forbidden";
/// Error code for an approved change that was not applied because the page
/// changed after the agent asked.
pub const CODE_CONFLICT: &str = "conflict";
/// Error code for an agent connection that already has the most approval
/// requests waiting that it may have ([`MAX_PENDING_PER_AGENT`]).
pub const CODE_TOO_MANY_PENDING: &str = "too_many_pending";
/// Error code the blocking client gives when no answer came within its
/// time limit. The request may still be pending in the daemon.
pub const CODE_CLIENT_TIMEOUT: &str = "client_timeout";

/// Error code for a session call the daemon cannot serve (yet, or on this
/// build).
pub const CODE_UNAVAILABLE: &str = "unavailable";

/// Error code for a call about a registered vault whose data is not fetched:
/// an uninitialised submodule of a code project (spec `vault-git`,
/// "Uninitialised submodule"). [`Call::VaultFetch`] fetches it.
pub const CODE_NOT_FETCHED: &str = "not_fetched";

/// Error code for a person's [`Call::GitSync`] or [`Call::VaultFetch`] whose
/// remote wants a user name and token that were not given, or refused the
/// ones given (spec `vault-git-credentials`, "Asking for credentials"). The
/// desktop asks in a dialog and calls again with `auth`. Never given to an
/// agent: an agent's sync fails with [`CODE_FAILED`] and nobody is asked.
pub const CODE_AUTH_REQUIRED: &str = "auth_required";

/// Error code for a person's [`Call::GitSync`] or [`Call::VaultFetch`] whose
/// SSH key file is encrypted and no passphrase was given or the one given was
/// wrong (change `add-ssh-remotes`; spec `vault-git-credentials`, "Key
/// passphrase"). `data` is `{"key": <path>, "wrong": bool}`; the desktop asks
/// and calls again with [`SshAnswer::passphrase`].
pub const CODE_SSH_PASSPHRASE_REQUIRED: &str = "ssh_passphrase_required";

/// Error code for a person's [`Call::GitSync`] or [`Call::VaultFetch`] whose
/// SSH host is not in `known_hosts` (spec `vault-git-credentials`, "SSH host
/// key check"). `data` is the [`crate::git::ssh::HostKey`]; the desktop asks
/// and calls again with [`SshAnswer::trust_host`] set to its fingerprint.
pub const CODE_SSH_HOST_UNKNOWN: &str = "ssh_host_unknown";

/// Error code for a [`Call::VaultClose`] refused because an agent session, an
/// agent connection or a pending approval uses the vault (spec
/// `vault-storage`, "Move a vault"), or because another move holds it closed.
pub const CODE_IN_USE: &str = "in_use";

/// The user name and token a person typed after a [`CODE_AUTH_REQUIRED`]
/// answer. The daemon uses them for this one call and stores them in the OS
/// credential store only once the call succeeded with them. Never accepted
/// from an agent ([`AGENT_GIT_ARGUMENTS`]); its `Debug` output never shows
/// the token.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitAuth {
    pub username: String,
    pub token: String,
}

impl std::fmt::Debug for GitAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitAuth").field("username", &self.username).field("token", &"<redacted>").finish()
    }
}

/// What a person answered after a [`CODE_SSH_PASSPHRASE_REQUIRED`] or
/// [`CODE_SSH_HOST_UNKNOWN`] error (change `add-ssh-remotes`): the key's
/// passphrase, which the daemon keeps in memory until it exits and never
/// writes, or the fingerprint of the host key to trust, which is added to
/// `known_hosts` only when the server presents exactly that key. Never
/// accepted from an agent; its `Debug` output never shows the passphrase.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshAnswer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_host: Option<String>,
}

impl std::fmt::Debug for SshAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshAnswer")
            .field("passphrase", &self.passphrase.as_ref().map(|_| "<redacted>"))
            .field("trust_host", &self.trust_host)
            .finish()
    }
}

/// How many approval requests one agent connection may have waiting at once.
pub const MAX_PENDING_PER_AGENT: usize = 137;

/// What kind of program is on the other end. Agent connections are subject to
/// the vault's agent permission; app and CLI connections are not (design D5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    App,
    Cli,
    Agent,
}

/// Who caused a change, as told in a [`Event::PageChanged`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    App,
    Cli,
    Agent,
    /// Someone edited the files directly, outside every client.
    External,
}

impl From<ClientKind> for Origin {
    fn from(kind: ClientKind) -> Self {
        match kind {
            ClientKind::App => Origin::App,
            ClientKind::Cli => Origin::Cli,
            ClientKind::Agent => Origin::Agent,
        }
    }
}

/// The client's first line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientHello {
    pub hello: Hello,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    pub client: ClientKind,
    /// A name for logs, the change log and approval prompts, such as the agent
    /// CLI's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The vault (id, name or path) an agent connection is bound to. Required
    /// for [`ClientKind::Agent`]: the daemon refuses an agent without one, and
    /// then refuses any call that names another vault. Ignored for the app
    /// and the CLI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault: Option<String>,
}

/// A request line: an id chosen by the client plus the call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    #[serde(flatten)]
    pub call: Call,
}

/// An error answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: String,
    pub message: String,
    /// What a client needs to act on the error (the SSH host key to ask
    /// about); absent for most errors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.to_string(), message: message.into(), data: None }
    }

    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(CODE_FAILED, message)
    }
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for RpcError {}

/// Whether a page was changed or is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Changed,
    Removed,
}

/// What happened to a temporary object, as told in an
/// [`Event::TemporaryChanged`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemporaryChange {
    /// An agent made it: the window opens it.
    Created,
    Changed,
    /// It is an object of the vault now.
    Saved,
    Removed,
}

/// An agent change waiting for a person (`approve` mode).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalInfo {
    pub id: u64,
    /// Vault id.
    pub vault: String,
    pub vault_name: String,
    /// The agent's name.
    pub agent: String,
    /// `create`, `edit`, `rename`, `move`, `trash` or `link` for a vault
    /// change; `tool` for an agent session asking to run one of its own tools
    /// (then `tool_title` and `tool_kind` are set).
    pub action: String,
    /// For `tool`: the id of the agent session that asks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// For `tool`: the agent's title for the tool call, such as a command line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_title: Option<String>,
    /// For `tool`: the agent's kind of tool, as in [`SessionEventBody::ToolCall`]
    /// (`read`, `edit`, `execute`, `fetch`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_kind: Option<String>,
    /// The page it is about; none for a page that does not exist yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// One line saying what will change.
    pub summary: String,
    /// For an edit or a new page, the difference as a unified diff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    /// Unix seconds when it was asked.
    pub requested: u64,
    /// Unix seconds after which it counts as rejected.
    pub deadline: u64,
}

/// How an approval request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalOutcome {
    Approved,
    Rejected,
    TimedOut,
    /// The daemon stopped, or the vault went away, before anyone answered.
    Cancelled,
}

// ── Agent sessions ───────────────────────────────────────────────────────────

/// Which agent CLI a session runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Opencode,
    Claude,
    /// Agilo, the agent built into Cerbo (`cerbo-agilo`).
    Agilo,
    /// Codex through the ACP adapter `codex-acp`.
    Codex,
    /// Google Antigravity through `agy acp`.
    Antigravity,
}

/// What [`Call::AgentList`] says about one agent CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    pub agent: AgentKind,
    /// Whether a session with it can be started.
    pub available: bool,
    /// Why not, when it is not available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Where its binary was found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Whether it is signed in, where that can be told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logged_in: Option<bool>,
}

/// What an [`AgentChoice`] chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentChoiceKind {
    /// ACP config option category `model`.
    Model,
    /// ACP config option category `thought_level`.
    Effort,
}

/// One value an agent offers for an [`AgentChoice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoiceValue {
    pub value: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A model or effort choice an agent offers (change `add-agent-model-choice`):
/// an ACP session config option of category `model` or `thought_level`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentChoice {
    /// The agent's config option id (what [`Call::SessionOptionSet`] names).
    pub id: String,
    pub kind: AgentChoiceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    pub values: Vec<ChoiceValue>,
}

impl AgentChoice {
    /// The model and effort choices of an ACP `configOptions` array, model
    /// first; other categories and other option types are left out.
    pub fn from_config_options(options: &Value) -> Vec<AgentChoice> {
        let Some(all) = options.as_array() else { return Vec::new() };
        let mut out: Vec<AgentChoice> = all
            .iter()
            .filter_map(|o| {
                let kind = match o.get("category").and_then(Value::as_str)? {
                    "model" => AgentChoiceKind::Model,
                    "thought_level" => AgentChoiceKind::Effort,
                    _ => return None,
                };
                if o.get("type").and_then(Value::as_str).is_some_and(|t| t != "select") {
                    return None;
                }
                let values = flatten_options(o.get("options")?);
                Some(AgentChoice {
                    id: o.get("id")?.as_str()?.to_string(),
                    kind,
                    current: o.get("currentValue").and_then(Value::as_str).map(str::to_string),
                    values,
                })
            })
            .collect();
        out.sort_by_key(|c| c.kind != AgentChoiceKind::Model);
        // One of each kind: the first the agent lists.
        out.dedup_by_key(|c| c.kind);
        out
    }
}

/// The values of a select option: a plain list, or groups of them
/// (`[{group, name, options: [...]}]`).
fn flatten_options(options: &Value) -> Vec<ChoiceValue> {
    let mut out = Vec::new();
    for o in options.as_array().into_iter().flatten() {
        if let Some(inner) = o.get("options") {
            out.extend(flatten_options(inner));
            continue;
        }
        let Some(value) = o.get("value").and_then(Value::as_str) else { continue };
        out.push(ChoiceValue {
            value: value.to_string(),
            name: o.get("name").and_then(Value::as_str).unwrap_or(value).to_string(),
            description: o.get("description").and_then(Value::as_str).map(str::to_string),
        });
    }
    out
}

/// The defaults a person chose for an agent's new sessions; `None` leaves
/// the agent's own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentDefaults {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// What [`Call::AgentOptions`] answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentOptionsInfo {
    /// The choices the agent offered last (Agilo: asked from its API now).
    pub choices: Vec<AgentChoice>,
    pub defaults: AgentDefaults,
    /// Whether `choices` are known; false before the agent's first session.
    pub known: bool,
}

/// The state of an agent session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Starting,
    Idle,
    Working,
    Ended,
    Failed,
}

/// What the person attached to a message as context: an object (a page or
/// any other), or a passage quoted from one or from the agent chat.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PageRef {
    /// The object's UUID. The agent receives it as `cerbo://<vault>/<uuid>`.
    /// Empty for a passage quoted from the agent chat.
    pub path: String,
    pub title: String,
    /// The selected passage. With a quote the agent gets the passage and its
    /// source, not the whole object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    /// The person's comment on the quote; the agent gets it with the quote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

/// The most files one message carries.
pub const MAX_ATTACHMENTS: usize = 10;
/// The most bytes of one attached file.
pub const MAX_ATTACHMENT_BYTES: u64 = 10 * 1024 * 1024;
/// The most bytes of all the files of one message.
pub const MAX_MESSAGE_ATTACHMENT_BYTES: u64 = 20 * 1024 * 1024;

/// A file sent with a message (change `agent-attachments`): its bytes travel
/// in the call, base64.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MessageFile {
    pub name: String,
    /// The media type the client knows; empty when it knows none.
    #[serde(default)]
    pub mime_type: String,
    /// The bytes, base64 (standard alphabet, padded).
    pub data: String,
}

impl MessageFile {
    pub fn from_bytes(name: impl Into<String>, mime_type: impl Into<String>, bytes: &[u8]) -> Self {
        use base64::Engine;
        Self { name: name.into(), mime_type: mime_type.into(), data: base64::engine::general_purpose::STANDARD.encode(bytes) }
    }

    /// The file's bytes; an error names the file whose data is not base64.
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.decode(self.data.as_bytes()).map_err(|e| format!("the attachment {} is not valid base64: {e}", self.name))
    }
}

/// A file of a message as the feed records it: no bytes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AttachmentInfo {
    pub name: String,
    pub mime_type: String,
    /// Bytes.
    pub size: u64,
    /// The name of the stored file in the session's files directory.
    pub file: String,
}

/// What is open in the window that sends a message: the object in the main
/// area and the sidebar view (change `agent-sees-open-object`). The agent is
/// told when it differs from what its session was last told.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OpenState {
    /// The object in the main area; none when nothing is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<OpenRef>,
    /// The view the sidebar shows, the default one included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<OpenRef>,
}

/// An open object or view: its UUID, title and object type (`Note` for a
/// note, `Database`, `View`, ...).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OpenRef {
    pub uuid: String,
    pub title: String,
    #[serde(rename = "objectType", default)]
    pub object_type: String,
    /// A temporary object (spec `temporary-objects`): not in the vault.
    #[serde(default, skip_serializing_if = "is_false")]
    pub temporary: bool,
}

/// One agent session, as listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    /// Vault id.
    pub vault: String,
    pub agent: AgentKind,
    pub title: String,
    pub state: SessionState,
    /// RFC 3339.
    pub created_at: String,
    /// RFC 3339.
    pub updated_at: String,
    /// Whether [`Call::SessionCreate`] with `resume_from` can continue it.
    pub resumable: bool,
    /// Whether the agent runs in the sandbox.
    pub sandboxed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// The model and effort choices of a live session.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<AgentChoice>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// One entry of a session's feed. `seq` grows by one per event within a
/// session, from 1, and is what [`Call::SessionEvents`] pages by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionEvent {
    pub seq: u64,
    /// RFC 3339.
    pub at: String,
    pub body: SessionEventBody,
}

/// How a resumed session got its history back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResumeHow {
    /// The agent loaded its own session.
    Load,
    /// The stored transcript was sent to a new agent session.
    Transcript,
}

/// What happened, tagged by `type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SessionEventBody {
    UserMessage {
        text: String,
        #[serde(default)]
        context: Vec<PageRef>,
        /// The files sent with the message; absent in older feeds.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<AttachmentInfo>,
    },
    AgentText { text: String },
    AgentThought { text: String },
    ToolCall {
        id: String,
        title: String,
        kind: String,
        status: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input_summary: Option<String>,
    },
    ToolUpdate {
        id: String,
        status: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output_summary: Option<String>,
        /// A new title, when the agent names the call only once its input is known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// The input, when the agent sends it after the call itself (Claude Code
        /// announces a call with an empty `{}` and fills it in an update).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input_summary: Option<String>,
    },
    ApprovalRequested { approval: Box<ApprovalInfo> },
    ApprovalResolved { approval_id: u64, outcome: ApprovalOutcome },
    /// An agent write applied to an object. A diffable object (spec
    /// `object-types`) also carries `files`: each text file the write changed,
    /// with its text from just before and just after it; an attachment, a
    /// trashed object and texts over 256 KiB together carry none. `before`
    /// and `after` are `page.md`'s texts in feeds written before `files`
    /// (change `agent-change-diff`): read, never written.
    PageChanged {
        path: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<FileTexts>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<String>,
    },
    TurnEnded { stop_reason: String },
    State {
        state: SessionState,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stderr_tail: Option<String>,
    },
    Resumed { how: ResumeHow },
    /// The session's model and effort choices, as the agent reports them.
    Options { choices: Vec<AgentChoice> },
    Error { message: String },
    /// How full the context window is, as the agent reports it (ACP
    /// `usage_update`; change `agent-context-pill`).
    Usage(UsageReport),
}

/// One `usage_update` of an agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageReport {
    /// Tokens in the context window now.
    pub used: u64,
    /// The window's size, when the agent knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// The session's cost so far in millionths of a US dollar, when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_micro_usd: Option<u64>,
    /// Tokens spent in the session (all requests), when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spent: Option<u64>,
    /// What fills the window, as far as the agent tells.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<UsagePart>,
    /// The parts (and `used`, without the API's count) are estimates.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub estimated: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsagePart {
    pub label: String,
    pub tokens: u64,
}

impl UsageReport {
    /// From an ACP `usage_update`; Cerbo's own extras come in its `_meta`
    /// (`cerbo/parts`, `cerbo/spent`, `cerbo/estimated`). `None` without `used`.
    pub fn from_acp(update: &serde_json::Value) -> Option<Self> {
        use serde_json::Value;
        let used = update.get("used").and_then(Value::as_u64)?;
        let size = update.get("size").and_then(Value::as_u64).filter(|s| *s > 0);
        let cost_micro_usd = update
            .get("cost")
            .filter(|c| c.get("currency").and_then(Value::as_str).is_none_or(|cur| cur.eq_ignore_ascii_case("USD")))
            .and_then(|c| c.get("amount"))
            .and_then(Value::as_f64)
            .filter(|a| a.is_finite() && *a >= 0.0)
            .map(|a| (a * 1_000_000.0).round() as u64);
        let meta = update.get("_meta");
        let parts = meta
            .and_then(|m| m.get("cerbo/parts"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|p| {
                        let label: String = p.get("label")?.as_str()?.chars().take(60).collect();
                        Some(UsagePart { label, tokens: p.get("tokens")?.as_u64()? })
                    })
                    .take(12)
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            used,
            size,
            cost_micro_usd,
            spent: meta.and_then(|m| m.get("cerbo/spent")).and_then(Value::as_u64),
            parts,
            estimated: meta.and_then(|m| m.get("cerbo/estimated")).and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

/// One text file of an object around an agent's write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileTexts {
    /// Relative to the object's folder: `page.md`, `tables/Tasks.csv`.
    pub path: String,
    pub before: String,
    pub after: String,
}

/// Something the daemon tells subscribed clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// An object of a vault changed: written, created, trashed, or edited
    /// outside Cerbo.
    PageChanged { vault: String, page: String, change: ChangeKind, origin: Origin },
    /// A temporary object of a vault was made, changed, saved into the vault
    /// or deleted (spec `temporary-objects`). Sent to app and CLI connections
    /// only.
    TemporaryChanged { vault: String, object: String, change: TemporaryChange },
    /// The list of served vaults changed.
    VaultsChanged,
    /// An agent asked for a change that waits for a person.
    ApprovalRequested { approval: ApprovalInfo },
    /// A pending request ended; clients drop it from their queue.
    ApprovalResolved { vault: String, approval: u64, outcome: ApprovalOutcome },
    /// Something happened in an agent session. Sent to app and CLI
    /// connections only, never to agent connections.
    Session { vault: String, session: String, event: SessionEvent },
    /// This connection fell behind and the daemon dropped events for it: read
    /// the state again (`session_list`, `session_events` after the last `seq`
    /// held, `approval_list`). Sent to app and CLI connections only.
    Resync,
    /// A background fetch found commits on the remote branch that the local
    /// branch lacks (spec `vault-git` "Notify about remote changes"). Sent
    /// once per new remote head, to app and CLI connections only.
    RemoteAhead {
        vault: String,
        /// The vault branch.
        branch: String,
        /// The full id of the remote head announced.
        head: String,
        /// How many commits the local branch lacks.
        count: usize,
        /// Their subjects, newest first (at most
        /// [`crate::git::fetch::MAX_SUBJECTS`]).
        subjects: Vec<String>,
    },
    /// A sync stopped on conflicts (spec `vault-git` "Conflicts stop sync"),
    /// whoever ran it (the desktop, the CLI or an agent), so a person sees
    /// them. Sent to app and CLI connections only.
    SyncConflict {
        vault: String,
        /// The vault branch.
        branch: String,
        /// How many remote commits the merge brings in.
        remote_commits: usize,
        /// The open conflicts.
        conflicts: Vec<SyncConflictInfo>,
    },
}

/// One open conflict of an [`Event::SyncConflict`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncConflictInfo {
    /// The object's uuid, or the path of a vault file outside the objects.
    pub object: String,
    pub title: String,
    pub kind: crate::git::ConflictKind,
}

impl Event {
    /// The id of the vault this event is about, if any.
    pub fn vault(&self) -> Option<&str> {
        match self {
            Event::PageChanged { vault, .. }
            | Event::TemporaryChanged { vault, .. }
            | Event::ApprovalResolved { vault, .. }
            | Event::Session { vault, .. }
            | Event::RemoteAhead { vault, .. }
            | Event::SyncConflict { vault, .. } => Some(vault),
            Event::ApprovalRequested { approval } => Some(&approval.vault),
            Event::VaultsChanged | Event::Resync => None,
        }
    }
}

/// A line the daemon sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Welcome { protocol: u32, daemon_version: String, pid: u32 },
    Response {
        id: u64,
        #[serde(default)]
        result: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<RpcError>,
    },
    Event { event: Event },
    /// A connection-level failure (refused handshake, unreadable first line).
    Error { error: RpcError },
}

impl ServerMessage {
    pub fn ok(id: u64, result: Value) -> Self {
        Self::Response { id, result, error: None }
    }

    pub fn err(id: u64, error: RpcError) -> Self {
        Self::Response { id, result: Value::Null, error: Some(error) }
    }
}

/// What a client asks. Calls that change a vault report [`Call::is_write`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum Call {
    /// Liveness check; answers `"pong"`.
    Ping,
    /// Version, process id, uptime and the vaults served: a [`StatusInfo`].
    Status,
    /// The vaults served: a list of [`VaultInfo`]. An agent connection sees
    /// only its own vault.
    Vaults,
    /// Stop after queued writes finish.
    Stop,
    /// Fetch the data of a registered vault that is an uninitialised
    /// submodule of a code project (spec `vault-git`, "Uninitialised
    /// submodule"): only that submodule is initialised and checked out, its
    /// attachments downloaded, and the vault is then served. `vault` is the
    /// registered id or folder. Answers `{"vault": <id>, "path",
    /// "not_downloaded": [...]}`; the id is the one in the fetched
    /// `cerbo.toml`, which the registry now holds. Not for agent connections.
    /// `auth` is what the person typed after a [`CODE_AUTH_REQUIRED`] answer.
    VaultFetch {
        vault: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auth: Option<GitAuth>,
        /// A person's answer for an SSH remote ([`SshAnswer`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ssh: Option<SshAnswer>,
    },
    /// Stop serving a registered vault (id or folder) so its folder can be
    /// moved (spec `vault-storage`, "Move a vault"; design D4): refused with
    /// [`CODE_IN_USE`] while an agent session, an agent connection or a
    /// pending approval uses it; otherwise its queued writes finish, its
    /// watcher and fetch timer stop, and it stays closed for as long as this
    /// connection is open. When the connection ends, the daemon reads the
    /// vault list again and serves the vault where the registry then puts
    /// it. Answers `{"vault": <id>, "path": <folder it was served from>}`.
    /// Not for agent connections.
    VaultClose { vault: String },
    /// Receive [`Event`]s on this connection, for one vault or all. An agent
    /// connection only gets the page events of its own vault.
    Subscribe {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vault: Option<String>,
        /// The client shows [`Event::RemoteAhead`] to a person: only such a
        /// connection gets it, and a remote head counts as announced only
        /// once it was written to one. Ignored for agent connections.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remote_changes: bool,
    },

    /// The pending approval requests, of one vault or all: a list of
    /// [`ApprovalInfo`]. Not for agent connections.
    ApprovalList {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vault: Option<String>,
    },
    /// Approve or reject a pending request. Not for agent connections.
    ApprovalAnswer { approval: u64, approve: bool },
    /// The last applied agent changes of a vault, oldest first: a list of
    /// [`crate::agent::ChangeEntry`]. Not for agent connections.
    AgentChanges {
        vault: String,
        #[serde(default = "default_log_limit")]
        limit: usize,
    },
    /// The agent permission of a vault: `{"permission": "read" | "auto" |
    /// "approve", "approval_timeout_secs": n, "host": bool}`; the second is how
    /// long a write may wait for an approval, so a client can wait that long
    /// for its answer; the third says whether host access is on. Read-only knowledge, so agent connections may ask; it lets
    /// the MCP shim list only the tools that can work.
    Permission { vault: String },

    // Host access: files outside the vault. They never go through the vault's
    // write queue; the daemon judges each one by the vault's host access
    // setting and may ask a person first. Agent connections only.
    /// List a directory outside the vault.
    HostList { vault: String, path: String },
    /// Read a chunk of a text file outside the vault.
    HostRead {
        vault: String,
        path: String,
        #[serde(default)]
        offset: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<usize>,
    },
    /// Create or replace a text file outside the vault.
    HostWrite { vault: String, path: String, content: String },

    // Reads
    /// Whether the semantic index is built, usable and current, and how many pages have embeddings.
    IndexStatus { vault: String },
    /// The objects in the vault trash, newest first: `{"uuid", "kind",
    /// "title", "deleted", "entry"}` each.
    TrashList { vault: String },
    /// The prefixes the vault can annotate with.
    OntologyList { vault: String },
    /// The declared types of one prefix's ontology.
    OntologyTypes { vault: String, prefix: String },
    PageList { vault: String },
    PageRead { vault: String, page: String },
    /// The attachments of one page, or of the whole vault without `page`.
    AttachmentList {
        vault: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<String>,
    },
    /// Metadata and the stored file's absolute path of one attachment.
    AttachmentInfo { vault: String, attachment: String },
    /// Every link in the vault as `{from, to}` pairs, live targets only.
    Links { vault: String },
    Backlinks { vault: String, page: String },
    OutgoingLinks { vault: String, page: String },
    /// Word search (spec `full-text-search`): pages ranked by the word
    /// index; a query in double quotes matches literally.
    SearchText {
        vault: String,
        query: String,
        #[serde(default = "default_limit")]
        limit: usize,
        #[serde(default)]
        types: Vec<String>,
        #[serde(default)]
        annotated: Vec<String>,
    },
    /// Hybrid search (spec `hybrid-search`): the word and meaning rankings
    /// fused; `{hits, note?}`, words alone with a note without embeddings.
    SearchHybrid {
        vault: String,
        query: String,
        #[serde(default = "default_limit")]
        limit: usize,
        #[serde(default)]
        types: Vec<String>,
        #[serde(default)]
        annotated: Vec<String>,
    },
    SearchSemantic {
        vault: String,
        query: String,
        #[serde(default = "default_limit")]
        limit: usize,
        #[serde(default)]
        types: Vec<String>,
        #[serde(default)]
        annotated: Vec<String>,
    },
    Similar {
        vault: String,
        page: String,
        #[serde(default = "default_limit")]
        limit: usize,
        #[serde(default)]
        types: Vec<String>,
        #[serde(default)]
        annotated: Vec<String>,
    },
    /// Run a SPARQL query; the result is the SPARQL JSON results document
    /// (JSON-LD for CONSTRUCT and DESCRIBE).
    Sparql { vault: String, query: String },
    /// The vault's views (spec `vault-views`): a list of `{uuid, title}`.
    ViewList { vault: String },
    /// One view with its objects looked up and its query nodes run.
    ViewGet { vault: String, view: String },
    /// The vault's memories without their bodies (spec `agent-memory`).
    MemoryList { vault: String },
    /// One memory with its body.
    MemoryRead { vault: String, memory: String },
    /// The vault's databases as `{uuid, title, virtualPath, tables}` (spec
    /// `agent-database-tools`).
    DatabaseList { vault: String },
    /// One database with its tables, columns, row ids and rows.
    DatabaseRead { vault: String, database: String },
    /// The vault's canvases as `{uuid, title, virtualPath, nodes, edges}`, the
    /// last two counts (spec `agent-canvas-tools`).
    CanvasList { vault: String },
    /// One canvas: its title, `version`, nodes and edges as JSON Canvas, and
    /// the title of the object each `file` card names.
    CanvasRead { vault: String, canvas: String },
    /// The pages of a class for a page picker: `{pages, filtered, note?}`.
    /// All pages with a note when the index cannot answer (spec
    /// `database-editing`, "Page picker narrowed by class").
    PagesOfClass { vault: String, class: String },

    // Writes
    /// Add a file as an Attachment object (change `agent-attachment-tools`):
    /// from `file`, a path, or from `url`, an http(s) address; exactly one.
    AttachmentCreate {
        vault: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
        /// The attachment's title; the default is the file's name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// The attachment's virtual path (its folder).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// Change an attachment's title; its stored file keeps its name.
    AttachmentRename { vault: String, attachment: String, title: String },
    /// Move an attachment to a folder, or to the root without `path`.
    AttachmentMove {
        vault: String,
        attachment: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// Move an attachment to the vault trash.
    AttachmentTrash { vault: String, attachment: String },
    PageCreate {
        vault: String,
        title: String,
        /// The page text; the default is a heading with the title.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content: Option<String>,
        /// The page's virtual path (its folder).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// Make a temporary object, outside the vault (spec
        /// `temporary-objects`).
        #[serde(default, skip_serializing_if = "is_false")]
        temporary: bool,
    },
    /// Replace the page's text. With `base_version`, the `version` that
    /// [`Call::PageRead`] returned for the text the new content was written
    /// against, the daemon refuses with [`CODE_CONFLICT`] when the page is
    /// not that text any more. The check runs inside the write queue.
    PageEdit {
        vault: String,
        page: String,
        content: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base_version: Option<String>,
    },
    PageRename { vault: String, page: String, title: String },
    /// Set or clear (`None`) the page's virtual path.
    PageMove {
        vault: String,
        page: String,
        #[serde(default)]
        path: Option<String>,
    },
    /// Move the page to the vault trash.
    PageTrash { vault: String, page: String },
    /// Create a memory, or replace the memory `memory` (spec `agent-memory`).
    /// An agent's call is applied without approval under `approve` and
    /// `auto`, refused under `read`, and committed on its own in a git vault.
    MemoryWrite {
        vault: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        memory: Option<String>,
        title: String,
        description: String,
        kind: String,
        #[serde(default)]
        body: String,
        /// The `version` of the memory the new one was written against; a
        /// memory that changed since is not replaced.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base_version: Option<String>,
    },
    /// Move a memory to the vault trash, as [`Call::MemoryWrite`] is judged.
    MemoryDelete { vault: String, memory: String },
    /// Append a link to `to` at the end of page `from`.
    LinkAdd { vault: String, from: String, to: String },
    /// Rebuild the vault's semantic index (a full index run, without embeddings).
    IndexRebuild { vault: String },
    /// Put a page back from the trash.
    PageRestore { vault: String, page: String },
    /// Import an ontology file from an http(s) address; asks a person under `approve`.
    OntologyImport {
        vault: String,
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prefix: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        namespace: Option<String>,
    },
    /// Create a vault-owned ontology with its own prefix.
    OntologyCreate {
        vault: String,
        prefix: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    /// Create a view: an alternative sidebar tree over objects. The answer holds
    /// the new view's `uuid`.
    ViewCreate {
        vault: String,
        title: String,
        #[serde(default)]
        nodes: Vec<crate::view::ViewNode>,
    },
    /// Replace a view's whole tree, and its title when given.
    ViewUpdate {
        vault: String,
        view: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default)]
        nodes: Vec<crate::view::ViewNode>,
    },
    /// Move a view to the vault trash; its pages are not touched.
    ViewDelete { vault: String, view: String },
    /// Create a database with its first table. The answer holds its `uuid`.
    DatabaseCreate {
        vault: String,
        title: String,
        /// The database's virtual path (its folder).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// Make a temporary object, outside the vault (spec
        /// `temporary-objects`).
        #[serde(default, skip_serializing_if = "is_false")]
        temporary: bool,
    },
    /// Apply one edit to a database: a table, a column or a row. The answer
    /// is the database after the edit, with the id of a row `addRow` made.
    DatabaseEdit { vault: String, database: String, edit: crate::database_edit::DatabaseEdit },
    /// Create an empty canvas. The answer holds its `uuid`.
    CanvasCreate {
        vault: String,
        title: String,
        /// The canvas's virtual path (its folder).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// Make a temporary object, outside the vault (spec
        /// `temporary-objects`).
        #[serde(default, skip_serializing_if = "is_false")]
        temporary: bool,
    },
    /// The temporary objects of a vault, oldest first: `[{uuid, title,
    /// type, virtualPath}]` (spec `temporary-objects`). A person's clients
    /// only.
    TemporaryList { vault: String },
    /// Make a temporary object an object of the vault, with the same uuid. A
    /// person's clients only.
    TemporarySave { vault: String, object: String },
    /// Delete a temporary object at once. A person's clients only.
    TemporaryDiscard { vault: String, object: String },
    /// Delete every vault's temporary objects (the app quits or starts). A
    /// person's clients only.
    TemporaryClear {},
    /// Apply operations to a canvas, all or none (design D5). With
    /// `base_version`, the `version` the operations were made against, a
    /// canvas changed since is refused with [`CODE_CONFLICT`]. The answer is
    /// the canvas after the edit and the ids the operations `added`.
    CanvasEdit {
        vault: String,
        canvas: String,
        operations: Vec<crate::canvas_edit::CanvasOp>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base_version: Option<String>,
    },
    /// Add a type to a vault-owned ontology.
    OntologyAddType {
        vault: String,
        prefix: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comment: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<String>,
    },
    /// Commit every uncommitted change to the vault's data (a git-backed
    /// vault only), through the vault's write queue. `body` is the optional
    /// message body; subject and trailers are Cerbo's. The trigger is `user`
    /// for the app and the CLI and `agent` for an agent. Answers
    /// `{"committed": false}` when there was nothing to commit, else
    /// `{"committed": true, "commit", "branch", "subject", "message",
    /// "objects", "files", "other_files"}`. With `exit`, the commit the
    /// desktop makes while quitting (`Cerbo-Trigger: exit`, spec
    /// `application-lifecycle`): a person's client only, agents cannot pass it.
    ///
    /// `expected` (a person's client only; ignored for agents) is the
    /// `fingerprint` of the [`Call::GitDraftRequest`] answer the person saw:
    /// when the uncommitted changes are not those any more, nothing is
    /// committed and the answer is a [`CODE_CONFLICT`] error. `deadline_ms`
    /// (milliseconds since the Unix epoch) is when the commit must have begun
    /// writing by; past it nothing is committed and the answer is a
    /// [`CODE_TIMED_OUT`] error.
    GitCommit {
        vault: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        exit: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        deadline_ms: Option<u64>,
    },
    /// Sync a git-backed vault with `origin` through the vault's write queue
    /// (spec `vault-git` "Manual sync"): fetch, merge (fast-forward when
    /// possible), push, fetching and merging once more when the push is
    /// rejected; never forced. Refused while vault data has uncommitted
    /// changes. A sync stopped on conflicts is resumed: its conflicts are
    /// answered while any is open, else the merge commit is made and pushed.
    /// With `merge_only`, only the local step runs (merge `origin/<branch>`
    /// as already fetched), for a client that fetches and pushes itself with
    /// its own credentials (the CLI); `start` is then the head its sync
    /// started from. Answers a [`crate::git::SyncReport`] (or, with
    /// `merge_only`, a [`crate::git::MergeStep`]): `{"status": "merged",
    /// "outcome", "head", "remote_commits", "merge_commit"?, "needs_push",
    /// "pushed"?, "retried"}` or `{"status": "conflicts", "conflicts": [...]}`.
    /// A remote that wants credentials none of the stored ones satisfy is a
    /// [`CODE_AUTH_REQUIRED`] error for a person's client, which may call
    /// again with `auth` (the user name and token the person typed).
    GitSync {
        vault: String,
        #[serde(default, skip_serializing_if = "is_false")]
        merge_only: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auth: Option<GitAuth>,
        /// A person's answer for an SSH remote ([`SshAnswer`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ssh: Option<SshAnswer>,
    },
    /// Resolve the open conflicts of `object` (a uuid, or a file's path) of a
    /// sync that stopped on conflicts, through the vault's write queue:
    /// `resolution` is `ours` or `theirs`, or `content` holds the page's new
    /// text (a text conflict only). With `kind`, only the conflict of that
    /// kind. Answers a [`crate::git::ResolveReport`] (`{"resolved",
    /// "remaining"}`); once none remains, [`Call::GitSync`] makes the merge
    /// commit and pushes.
    GitResolve {
        vault: String,
        object: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resolution: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<crate::git::ConflictKind>,
    },
    /// Abort a sync that stopped on conflicts, through the vault's write
    /// queue: the working tree and the local branch go back to how they were
    /// before sync started. Answers `{"branch", "head"}`.
    GitAbort { vault: String },
    /// Enable git on a vault that is not git-backed, through the vault's
    /// write queue (spec `vault-git`, "Enable git on an existing vault";
    /// change `add-git-setup-in-vault-info`, design D1): the repository on
    /// `main`, `origin` set to `remote` when given, and the first commit,
    /// authored with the identity from git config, else from Cerbo's
    /// settings. Answers a [`crate::git::InitReport`] (`{"branch", "commit",
    /// "remote", "gitattributes_written", "other_files"}`). A person's client
    /// only: refused to agents with [`CODE_FORBIDDEN`].
    GitInit {
        vault: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remote: Option<String>,
    },
    /// Set `origin` of a git-backed vault to `url`, through the vault's
    /// write queue (spec `vault-git`, "Set the remote"): added, replaced
    /// (the old remote-tracking refs dropped) or, for the same URL, left as
    /// it is. Nothing is fetched or pushed. Answers `{"remote", "changed"}`.
    /// A person's client only: refused to agents with [`CODE_FORBIDDEN`].
    GitRemote { vault: String, url: String },
    /// Uncommitted changes of a git-backed vault in vault terms, and how its
    /// branch stands against `origin` as last fetched (spec `agent-vault-git`
    /// "Read tools"): `{"branch", "clean", "objects", "files", "other_files",
    /// "has_remote", "ahead", "behind", "last_fetch"}`. Never a remote URL.
    GitStatus { vault: String },
    /// Commits reachable from HEAD, newest first, with subject, body and
    /// parsed `Cerbo-*` trailers: a list of [`crate::git::LogEntry`]. With
    /// `object` (a uuid), only the commits that changed it, each with that
    /// object's `changes`. At most `limit` (default 50, at most 1000).
    GitLog {
        vault: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        object: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<usize>,
    },
    /// One commit (a hex id; HEAD when omitted) with its objects and the text
    /// diff of each changed page: a [`crate::git::CommitShow`].
    GitShow {
        vault: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        commit: Option<String>,
    },
    /// What commit `commit` changed in object `object`'s text files: a
    /// [`crate::git::ObjectVersions`] (the History tab's Preview, spec
    /// `vault-git`). Without `commit`: how the object now differs from HEAD
    /// (the vault history's View diff). Reads only.
    GitObjectVersions {
        vault: String,
        object: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        commit: Option<String>,
    },
    /// Put object `object` back as HEAD has it and commit nothing (the vault
    /// history's Discard changes, spec `vault-git`): `{"result"}`, one of
    /// `reverted`, `trashed` (an object HEAD does not hold in the vault goes
    /// to the trash), `restored` (it was trashed or gone) and `unchanged`. A
    /// person's client only.
    GitDiscard { vault: String, object: String },
    /// Remove every entry of the vault trash for good: `{"removed": n}`
    /// (spec `object-trash`, "Emptying the trash"). A person's client only,
    /// at every agent level.
    TrashEmpty { vault: String },
    /// Bring object `object` back as commit `commit` left it (all its files,
    /// its title and folder) and commit that alone as a new commit on top: a
    /// [`crate::git::CommitReport`], or `{"committed": false}` when nothing
    /// changed. A person's client only (the History tab's Restore).
    GitRestore { vault: String, object: String, commit: String },
    /// The request to send an agent so it drafts the body of the commit a
    /// person is about to make (spec `agent-vault-git` "Drafting a commit
    /// message"): a [`crate::git::DraftRequest`] with a `fingerprint` of the
    /// changes it describes (pass it back as `expected` of
    /// [`Call::GitCommit`]), or `null` when there is nothing to commit. Reads
    /// only; needs no write permission.
    GitDraftRequest { vault: String },
    /// The sync of a git-backed vault that stopped on conflicts, as a
    /// person's conflict list shows it (spec `vault-git` "Conflicts stop
    /// sync"): `null` when no sync is stopped, else `{"branch",
    /// "remote_commits", "interrupted", "conflicts"}`, each open conflict with
    /// `object`, `title`, `kind`, `deleted_on`? (`local` or `remote`),
    /// `properties`?, its files' `base`, `local` and `remote` texts, and for
    /// a text conflict the page's texts as `base`, `local`, `remote` and
    /// `merged` (the page as it is now, with conflict markers). Reads only.
    GitConflicts { vault: String },

    // Agent sessions. None of these are for agent connections.
    /// The agent CLIs and whether each can run: a list of [`AgentInfo`].
    AgentList {},
    /// Start a session in a vault: answers a [`SessionInfo`] at once, in the
    /// `starting` state; the agent's start finishes in the background and is
    /// told by `state` events (`idle`, or `failed` with the reason). With
    /// `resume_from`, continue that earlier session of the same vault. With
    /// `ephemeral`, the daemon ends the session when this connection closes.
    /// With `text_only`, the agent only answers in text: it gets no `cerbo`
    /// tools and every tool permission it asks for is refused without a card
    /// (the commit message draft, whose prompt holds page text).
    SessionCreate {
        vault: String,
        agent: AgentKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resume_from: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        ephemeral: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        text_only: bool,
    },
    /// Send a message to the agent; answers null once it is accepted. The
    /// turn's progress arrives as [`Event::Session`].
    SessionSend {
        session: String,
        text: String,
        #[serde(default)]
        context: Vec<PageRef>,
        /// What is open in the sending window; absent from older clients.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        open: Option<OpenState>,
        /// Files sent with the message; absent from older clients.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<MessageFile>,
    },
    /// Cancel the agent's current turn.
    SessionCancel { session: String },
    /// End the session and stop the agent process.
    SessionEnd { session: String },
    /// The sessions of a vault or all, newest first: a list of [`SessionInfo`].
    SessionList {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vault: Option<String>,
    },
    /// Delete an ended session and its stored feed.
    SessionDelete { session: String },
    /// Replay a session's stored feed: a list of [`SessionEvent`] with `seq`
    /// greater than `after_seq` (all when absent), at most `limit`.
    SessionEvents {
        session: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after_seq: Option<u64>,
        #[serde(default = "default_events_limit")]
        limit: usize,
    },
    /// Change a model or effort choice (`option`, an [`AgentChoice`] id) of
    /// a live session: answers the session's new choices.
    SessionOptionSet { session: String, option: String, value: String },
    /// An agent's choices and defaults for the settings: an
    /// [`AgentOptionsInfo`].
    AgentOptions { agent: AgentKind },
    /// Store an agent's defaults for new sessions; answers the
    /// [`AgentOptionsInfo`].
    AgentDefaultsSet {
        agent: AgentKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        effort: Option<String>,
    },
}

fn default_limit() -> usize {
    10
}

fn default_events_limit() -> usize {
    500
}

fn default_log_limit() -> usize {
    50
}

impl Call {
    /// True for `agent_list` and the `session_*` calls; agent connections
    /// may not make them.
    pub fn is_session_call(&self) -> bool {
        matches!(
            self,
            Call::AgentList {}
                | Call::AgentOptions { .. }
                | Call::AgentDefaultsSet { .. }
                | Call::SessionOptionSet { .. }
                | Call::SessionCreate { .. }
                | Call::SessionSend { .. }
                | Call::SessionCancel { .. }
                | Call::SessionEnd { .. }
                | Call::SessionList { .. }
                | Call::SessionDelete { .. }
                | Call::SessionEvents { .. }
        )
    }

    /// True for calls that change a vault; they go through its write queue.
    pub fn is_write(&self) -> bool {
        matches!(
            self,
            Call::PageCreate { .. }
                | Call::PageEdit { .. }
                | Call::PageRename { .. }
                | Call::PageMove { .. }
                | Call::PageTrash { .. }
                | Call::AttachmentCreate { .. }
                | Call::AttachmentRename { .. }
                | Call::AttachmentMove { .. }
                | Call::AttachmentTrash { .. }
                | Call::MemoryWrite { .. }
                | Call::MemoryDelete { .. }
                | Call::LinkAdd { .. }
                | Call::OntologyCreate { .. }
                | Call::OntologyAddType { .. }
                | Call::OntologyImport { .. }
                | Call::IndexRebuild { .. }
                | Call::PageRestore { .. }
                | Call::ViewCreate { .. }
                | Call::ViewUpdate { .. }
                | Call::ViewDelete { .. }
                | Call::DatabaseCreate { .. }
                | Call::DatabaseEdit { .. }
                | Call::CanvasCreate { .. }
                | Call::CanvasEdit { .. }
                | Call::GitCommit { .. }
                | Call::GitSync { .. }
                | Call::GitResolve { .. }
                | Call::GitAbort { .. }
                | Call::GitInit { .. }
                | Call::GitRemote { .. }
                | Call::GitRestore { .. }
                | Call::GitDiscard { .. }
                | Call::TrashEmpty { .. }
        )
    }

    /// True for the calls that only a person's client may make, whatever the
    /// vault's agent level: the person-only git calls, and emptying the
    /// trash, which destroys what an agent's delete only moved there.
    pub fn is_person_only(&self) -> bool {
        self.is_person_only_git() || matches!(self, Call::TrashEmpty { .. })
    }

    /// True for the git calls that only a person's client may make: abort
    /// puts the branch back, and no agent tool offers it (spec
    /// `agent-vault-git`); enabling git and setting the remote choose where
    /// vault data goes (spec `vault-git`, "Set the remote"). Agents sync and
    /// resolve through `git_sync` and `git_resolve`, judged by the vault
    /// permission.
    pub fn is_person_only_git(&self) -> bool {
        matches!(
            self,
            Call::GitAbort { .. }
                | Call::GitInit { .. }
                | Call::GitRemote { .. }
                | Call::GitRestore { .. }
                | Call::GitDiscard { .. }
        )
    }

    /// True for the calls about a vault's git repository.
    pub fn is_git(&self) -> bool {
        matches!(
            self,
            Call::GitCommit { .. }
                | Call::GitSync { .. }
                | Call::GitResolve { .. }
                | Call::GitAbort { .. }
                | Call::GitInit { .. }
                | Call::GitRemote { .. }
                | Call::GitStatus { .. }
                | Call::GitLog { .. }
                | Call::GitShow { .. }
                | Call::GitObjectVersions { .. }
                | Call::GitRestore { .. }
                | Call::GitDiscard { .. }
                | Call::GitDraftRequest { .. }
                | Call::GitConflicts { .. }
        )
    }

    /// True for the memory writes: an agent's is applied without approval
    /// unless the vault is `read` (spec `agent-memory`).
    pub fn is_memory_write(&self) -> bool {
        matches!(self, Call::MemoryWrite { .. } | Call::MemoryDelete { .. })
    }

    /// True for the calls that reach files outside the vault.
    pub fn is_host(&self) -> bool {
        matches!(self, Call::HostList { .. } | Call::HostRead { .. } | Call::HostWrite { .. })
    }

    /// What a write does, in the word the change log and approval prompts use.
    pub fn action(&self) -> Option<&'static str> {
        Some(match self {
            Call::PageCreate { .. } => "create",
            Call::PageEdit { .. } => "edit",
            Call::PageRename { .. } => "rename",
            Call::PageMove { .. } => "move",
            Call::PageTrash { .. } => "trash",
            Call::AttachmentCreate { .. } => "attachment_create",
            Call::AttachmentRename { .. } => "attachment_rename",
            Call::AttachmentMove { .. } => "attachment_move",
            Call::AttachmentTrash { .. } => "attachment_delete",
            Call::MemoryWrite { .. } => "memory_write",
            Call::MemoryDelete { .. } => "memory_delete",
            Call::LinkAdd { .. } => "link",
            Call::OntologyCreate { .. } => "ontology",
            Call::OntologyAddType { .. } => "add_type",
            Call::OntologyImport { .. } => "import_ontology",
            Call::IndexRebuild { .. } => "reindex",
            Call::PageRestore { .. } => "restore",
            Call::ViewCreate { .. } => "view_create",
            Call::ViewUpdate { .. } => "view_update",
            Call::ViewDelete { .. } => "view_delete",
            Call::DatabaseCreate { .. } => "database_create",
            Call::DatabaseEdit { .. } => "database_edit",
            Call::CanvasCreate { .. } => "canvas_create",
            Call::CanvasEdit { .. } => "canvas_edit",
            Call::GitCommit { .. } => "git_commit",
            Call::GitSync { .. } => "git_sync",
            Call::GitResolve { .. } => "git_resolve",
            Call::GitAbort { .. } => "git_abort",
            Call::GitInit { .. } => "git_init",
            Call::GitRemote { .. } => "git_remote",
            Call::GitRestore { .. } => "git_restore",
            Call::GitDiscard { .. } => "git_discard",
            Call::TrashEmpty { .. } => "trash_empty",
            _ => return None,
        })
    }

    /// The vault the call is about, as the client named it.
    pub fn vault(&self) -> Option<&str> {
        match self {
            Call::Ping
            | Call::Status
            | Call::Vaults
            | Call::VaultFetch { .. }
            | Call::VaultClose { .. }
            | Call::Stop
            | Call::TemporaryClear {}
            | Call::Subscribe { .. }
            | Call::ApprovalList { .. }
            | Call::ApprovalAnswer { .. }
            | Call::AgentList {}
            | Call::AgentOptions { .. }
            | Call::AgentDefaultsSet { .. }
            | Call::SessionOptionSet { .. }
            | Call::SessionSend { .. }
            | Call::SessionCancel { .. }
            | Call::SessionEnd { .. }
            | Call::SessionDelete { .. }
            | Call::SessionEvents { .. } => None,
            Call::SessionList { vault } => vault.as_deref(),
            Call::AgentChanges { vault, .. }
            | Call::Permission { vault }
            | Call::HostList { vault, .. }
            | Call::HostRead { vault, .. }
            | Call::HostWrite { vault, .. }
            | Call::PageList { vault }
            | Call::TemporaryList { vault }
            | Call::TemporarySave { vault, .. }
            | Call::TemporaryDiscard { vault, .. }
            | Call::PageRead { vault, .. }
            | Call::AttachmentList { vault, .. }
            | Call::AttachmentInfo { vault, .. }
            | Call::AttachmentCreate { vault, .. }
            | Call::AttachmentRename { vault, .. }
            | Call::AttachmentMove { vault, .. }
            | Call::AttachmentTrash { vault, .. }
            | Call::Links { vault }
            | Call::Backlinks { vault, .. }
            | Call::OutgoingLinks { vault, .. }
            | Call::SearchText { vault, .. }
            | Call::SearchHybrid { vault, .. }
            | Call::SearchSemantic { vault, .. }
            | Call::Similar { vault, .. }
            | Call::Sparql { vault, .. }
            | Call::ViewList { vault }
            | Call::ViewGet { vault, .. }
            | Call::MemoryList { vault }
            | Call::MemoryRead { vault, .. }
            | Call::MemoryWrite { vault, .. }
            | Call::MemoryDelete { vault, .. }
            | Call::ViewCreate { vault, .. }
            | Call::ViewUpdate { vault, .. }
            | Call::ViewDelete { vault, .. }
            | Call::DatabaseList { vault }
            | Call::DatabaseRead { vault, .. }
            | Call::PagesOfClass { vault, .. }
            | Call::DatabaseCreate { vault, .. }
            | Call::DatabaseEdit { vault, .. }
            | Call::CanvasList { vault }
            | Call::CanvasRead { vault, .. }
            | Call::CanvasCreate { vault, .. }
            | Call::CanvasEdit { vault, .. }
            | Call::PageCreate { vault, .. }
            | Call::PageEdit { vault, .. }
            | Call::PageRename { vault, .. }
            | Call::PageMove { vault, .. }
            | Call::PageTrash { vault, .. }
            | Call::SessionCreate { vault, .. }
            | Call::LinkAdd { vault, .. }
            | Call::IndexStatus { vault }
            | Call::TrashList { vault }
            | Call::IndexRebuild { vault }
            | Call::PageRestore { vault, .. }
            | Call::OntologyImport { vault, .. }
            | Call::OntologyList { vault }
            | Call::OntologyTypes { vault, .. }
            | Call::OntologyCreate { vault, .. }
            | Call::OntologyAddType { vault, .. }
            | Call::GitCommit { vault, .. }
            | Call::GitSync { vault, .. }
            | Call::GitResolve { vault, .. }
            | Call::GitAbort { vault }
            | Call::GitInit { vault, .. }
            | Call::GitRemote { vault, .. }
            | Call::GitStatus { vault }
            | Call::GitLog { vault, .. }
            | Call::GitShow { vault, .. }
            | Call::GitObjectVersions { vault, .. }
            | Call::GitRestore { vault, .. }
            | Call::GitDiscard { vault, .. }
            | Call::TrashEmpty { vault }
            | Call::GitDraftRequest { vault }
            | Call::GitConflicts { vault } => Some(vault),
        }
    }
}

/// The answer to [`Call::Status`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusInfo {
    pub version: String,
    pub protocol: u32,
    pub pid: u32,
    pub uptime_secs: u64,
    /// Resident memory of the daemon in KiB, where the system tells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_kb: Option<u64>,
    pub vaults: Vec<VaultInfo>,
}

/// One served vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultInfo {
    pub id: String,
    pub name: String,
    pub path: String,
}

// ── Version-independent administration ───────────────────────────────────────
//
// The rest of the protocol changes between versions, so a client of one
// version cannot talk to a daemon of another, not even to stop it. These two
// lines are the exception and never change shape: instead of a hello, the
// first line of a connection may be an [`AdminRequest`]; the daemon answers
// one [`AdminReply`] line, whatever its protocol version, and closes. A daemon
// that predates them answers with an error line or closes, which the client
// reads as "not supported".

/// What an admin line asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdminAction {
    /// Say who you are.
    Status,
    /// Say who you are, then stop after queued writes finish.
    Stop,
    /// Say who you are, then exit gracefully for `reason` (change
    /// `restart-stale-daemon` D2): stop accepting connections, finish the
    /// queued writes, end agent sessions and reject pending approvals naming
    /// the reason ([`shutdown_reason_text`]).
    /// `{"admin":{"shutdown":{"reason":"update","from_protocol":14}}}`.
    ///
    /// `from_protocol` is the asking client's protocol version. The daemon
    /// exits only when it is higher than its own (design D1, enforced on the
    /// daemon's side too); otherwise it only answers. So a request meant for
    /// an old daemon that reaches the new one another client has meanwhile
    /// started is harmless: its reply carries the new protocol.
    /// A daemon older than this variant does not understand it and answers
    /// with an error line, which the client reads as "not supported".
    Shutdown { reason: String, from_protocol: u32 },
}

/// The [`AdminAction::Shutdown`] reason a newer client gives an older daemon
/// it replaces.
pub const SHUTDOWN_REASON_UPDATE: &str = "update";

/// What agents and sessions are told when the daemon exits for `reason`.
pub fn shutdown_reason_text(reason: &str) -> String {
    match reason {
        SHUTDOWN_REASON_UPDATE => "Cerbo was updated".to_string(),
        other => other.to_string(),
    }
}

/// The first line of an administration connection: `{"admin":"status"}`,
/// `{"admin":"stop"}` or `{"admin":{"shutdown":{"reason":"update","from_protocol":14}}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminRequest {
    pub admin: AdminAction,
}

/// What the daemon says about itself to an admin line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminInfo {
    pub protocol: u32,
    pub version: String,
    pub pid: u32,
    pub uptime_secs: u64,
}

/// The daemon's answer to an [`AdminRequest`]: `{"admin":{...}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminReply {
    pub admin: AdminInfo,
}

/// Judge a peer's protocol version. Shared by the daemon and by the clients,
/// so both sides decide a mismatch the same way.
pub fn check_protocol(peer_protocol: u32) -> Result<(), RpcError> {
    if peer_protocol == PROTOCOL_VERSION {
        return Ok(());
    }
    Err(RpcError::new(
        CODE_PROTOCOL_MISMATCH,
        format!(
            "this program speaks protocol {PROTOCOL_VERSION} but the other side speaks {peer_protocol}: \
             restart the daemon (`cerbo daemon stop`, then start it again)"
        ),
    ))
}

/// The arguments an agent may give each git call (spec `agent-vault-git`
/// "No credentials or raw git for agents"). None takes a remote URL, a
/// refspec, a branch name or a force flag; `merge_only` and `start` of
/// [`Call::GitSync`] are for a person's CLI, which fetches and pushes itself.
pub const AGENT_GIT_ARGUMENTS: [(&str, &[&str]); 8] = [
    ("git_status", &["vault"]),
    ("git_log", &["vault", "object", "limit"]),
    ("git_show", &["vault", "commit"]),
    ("git_commit", &["vault", "body"]),
    ("git_draft_request", &["vault"]),
    ("git_sync", &["vault"]),
    ("git_resolve", &["vault", "object", "resolution", "content", "kind"]),
    ("git_abort", &["vault"]),
];

/// Check a request line from an agent before it is read as a [`Call`]: a git
/// call with any argument it does not take is refused as an invalid argument
/// (serde would silently drop it, and the call would run without it). Other
/// methods pass.
pub fn check_agent_git_arguments(request: &Value) -> Result<(), RpcError> {
    let Some(method) = request.get("method").and_then(Value::as_str) else { return Ok(()) };
    let Some((_, allowed)) = AGENT_GIT_ARGUMENTS.iter().find(|(m, _)| *m == method) else { return Ok(()) };
    let Some(params) = request.get("params").and_then(Value::as_object) else { return Ok(()) };
    let mut unknown: Vec<&str> = params.keys().map(String::as_str).filter(|k| !allowed.contains(k)).collect();
    if unknown.is_empty() {
        return Ok(());
    }
    unknown.sort_unstable();
    Err(RpcError::new(
        CODE_BAD_REQUEST,
        format!(
            "invalid argument for {method}: it does not take {}; it takes only {}. Git tools never take a remote \
             URL, refspec, branch or force flag; nothing was done",
            unknown.join(", "),
            allowed.iter().filter(|a| **a != "vault").copied().collect::<Vec<_>>().join(", ")
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_usage_update_becomes_a_report() {
        let claude = serde_json::json!({"sessionUpdate": "usage_update", "used": 74000, "size": 200000, "cost": {"amount": 0.137, "currency": "USD"}});
        let r = UsageReport::from_acp(&claude).unwrap();
        assert_eq!((r.used, r.size, r.cost_micro_usd, r.spent, r.estimated), (74000, Some(200000), Some(137000), None, false));
        let agilo = serde_json::json!({"used": 3000, "size": 0, "_meta": {"cerbo/spent": 9000, "cerbo/estimated": true,
            "cerbo/parts": [{"label": "System prompt", "tokens": 700}, {"label": "Tools", "tokens": 1900}, {"bad": 1}]}});
        let r = UsageReport::from_acp(&agilo).unwrap();
        assert_eq!(r.size, None, "a size of 0 is unknown");
        assert_eq!(r.spent, Some(9000));
        assert!(r.estimated);
        assert_eq!(r.parts, vec![UsagePart { label: "System prompt".into(), tokens: 700 }, UsagePart { label: "Tools".into(), tokens: 1900 }]);
        assert!(UsageReport::from_acp(&serde_json::json!({"size": 1})).is_none());
        // Other currencies are not shown as dollars.
        assert_eq!(UsageReport::from_acp(&serde_json::json!({"used": 1, "cost": {"amount": 1.0, "currency": "EUR"}})).unwrap().cost_micro_usd, None);
        // The event keeps its fields flat next to `type`.
        let ev = serde_json::to_value(SessionEventBody::Usage(UsageReport { used: 5, size: Some(10), ..Default::default() })).unwrap();
        assert_eq!(ev, serde_json::json!({"type": "usage", "used": 5, "size": 10}));
    }

    #[test]
    fn agents_git_calls_refuse_arguments_they_do_not_take() {
        let ok = serde_json::json!({"id": 1, "method": "git_commit", "params": {"vault": "v", "body": "b"}});
        assert!(check_agent_git_arguments(&ok).is_ok());
        for (method, key) in [
            ("git_sync", "remote"),
            ("git_sync", "url"),
            ("git_sync", "force"),
            ("git_sync", "merge_only"),
            ("git_commit", "branch"),
            ("git_log", "refspec"),
        ] {
            let request = serde_json::json!({"id": 1, "method": method, "params": {"vault": "v", key: "x"}});
            let err = check_agent_git_arguments(&request).unwrap_err();
            assert_eq!(err.code, CODE_BAD_REQUEST);
            assert!(err.message.contains("invalid argument") && err.message.contains(key), "{}", err.message);
        }
        // Other methods are not judged here.
        let other = serde_json::json!({"id": 1, "method": "page_read", "params": {"vault": "v", "extra": 1}});
        assert!(check_agent_git_arguments(&other).is_ok());
        // Every agent git method is a real call.
        for (method, _) in AGENT_GIT_ARGUMENTS {
            let line = format!(r#"{{"id":1,"method":"{method}","params":{{"vault":"v","object":"o"}}}}"#);
            let parsed = serde_json::from_str::<Request>(&line);
            assert!(parsed.is_ok_and(|r| r.call.is_git()), "{method}");
        }
    }

    fn round_trip<T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug>(value: T) -> String {
        let line = serde_json::to_string(&value).unwrap();
        assert!(!line.contains('\n'), "a message is one line");
        let back: T = serde_json::from_str(&line).unwrap();
        assert_eq!(back, value);
        line
    }

    #[test]
    fn discard_and_trash_empty_are_person_only_writes() {
        let discard = Call::GitDiscard { vault: "abc".into(), object: "o".into() };
        let line = round_trip(Request { id: 137, call: discard.clone() });
        assert_eq!(line, r#"{"id":137,"method":"git_discard","params":{"vault":"abc","object":"o"}}"#);
        assert!(discard.is_write() && discard.is_git() && discard.is_person_only_git() && discard.is_person_only());
        let empty = Call::TrashEmpty { vault: "abc".into() };
        let line = round_trip(Request { id: 137, call: empty.clone() });
        assert_eq!(line, r#"{"id":137,"method":"trash_empty","params":{"vault":"abc"}}"#);
        assert!(empty.is_write() && !empty.is_git() && !empty.is_person_only_git() && empty.is_person_only());
        assert_eq!(empty.vault(), Some("abc"));
        // The uncommitted versions: no commit.
        let line = round_trip(Request {
            id: 137,
            call: Call::GitObjectVersions { vault: "abc".into(), object: "o".into(), commit: None },
        });
        assert_eq!(line, r#"{"id":137,"method":"git_object_versions","params":{"vault":"abc","object":"o"}}"#);
    }

    #[test]
    fn git_init_and_git_remote_round_trip_as_person_only_writes() {
        let line = round_trip(Request { id: 137, call: Call::GitInit { vault: "abc".into(), remote: None } });
        assert_eq!(line, r#"{"id":137,"method":"git_init","params":{"vault":"abc"}}"#);
        let line = round_trip(Request {
            id: 137,
            call: Call::GitInit { vault: "abc".into(), remote: Some("https://forge.example/u/notes.git".into()) },
        });
        assert_eq!(
            line,
            r#"{"id":137,"method":"git_init","params":{"vault":"abc","remote":"https://forge.example/u/notes.git"}}"#
        );
        let remote = Call::GitRemote { vault: "abc".into(), url: "https://forge.example/u/notes.git".into() };
        let line = round_trip(Request { id: 137, call: remote.clone() });
        assert_eq!(line, r#"{"id":137,"method":"git_remote","params":{"vault":"abc","url":"https://forge.example/u/notes.git"}}"#);
        for call in [Call::GitInit { vault: "abc".into(), remote: None }, remote] {
            assert!(call.is_write() && call.is_git() && call.is_person_only_git(), "{call:?}");
            assert_eq!(call.vault(), Some("abc"));
            assert!(call.action().is_some_and(|a| a.starts_with("git_")));
        }
    }

    #[test]
    fn vault_close_round_trips() {
        let line = round_trip(Request { id: 137, call: Call::VaultClose { vault: "abc".into() } });
        assert_eq!(line, r#"{"id":137,"method":"vault_close","params":{"vault":"abc"}}"#);
        assert_eq!(Call::VaultClose { vault: "abc".into() }.vault(), None, "not routed as a vault call");
        assert!(!Call::VaultClose { vault: "abc".into() }.is_write());
    }

    #[test]
    fn hello_round_trips() {
        let line = round_trip(ClientHello {
            hello: Hello {
                protocol: PROTOCOL_VERSION,
                client: ClientKind::Agent,
                name: Some("opencode".into()),
                vault: Some("Notes".into()),
            },
        });
        assert_eq!(
            line,
            format!(r#"{{"hello":{{"protocol":{PROTOCOL_VERSION},"client":"agent","name":"opencode","vault":"Notes"}}}}"#)
        );
    }

    #[test]
    fn requests_round_trip_with_their_wire_form() {
        let line = round_trip(Request { id: 137, call: Call::Ping });
        assert_eq!(line, r#"{"id":137,"method":"ping"}"#);

        let line = round_trip(Request {
            id: 1,
            call: Call::PageRead { vault: "v".into(), page: "p".into() },
        });
        assert_eq!(line, r#"{"id":1,"method":"page_read","params":{"vault":"v","page":"p"}}"#);

        round_trip(Request { id: 2, call: Call::Subscribe { vault: None, remote_changes: false } });
        let line = round_trip(Request { id: 4, call: Call::Subscribe { vault: None, remote_changes: true } });
        assert_eq!(line, r#"{"id":4,"method":"subscribe","params":{"remote_changes":true}}"#);
        round_trip(Request {
            id: 3,
            call: Call::SearchSemantic {
                vault: "v".into(),
                query: "berlin".into(),
                limit: 5,
                types: vec!["schema:Person".into()],
                annotated: vec![],
            },
        });
        let line = round_trip(Request {
            id: 3,
            call: Call::SearchHybrid {
                vault: "v".into(),
                query: "Widget 137".into(),
                limit: 5,
                types: vec![],
                annotated: vec!["schema:Place".into()],
            },
        });
        assert!(line.contains(r#""method":"search_hybrid""#), "{line}");
        // A client sending it must replace a daemon that predates it.
        const { assert!(PROTOCOL_VERSION >= 21, "search_hybrid and the search_text filters came with protocol 21") };
        assert!(!Call::SearchHybrid { vault: "v".into(), query: "x".into(), limit: 1, types: vec![], annotated: vec![] }
            .is_write());
        round_trip(Request {
            id: 3,
            call: Call::SearchText {
                vault: "v".into(),
                query: "\"cerbo:///\"".into(),
                limit: 5,
                types: vec!["schema:Product".into()],
                annotated: vec![],
            },
        });
        round_trip(Request {
            id: 4,
            call: Call::PageCreate { vault: "v".into(), title: "T".into(), content: None, path: Some("a/b".into()), temporary: false },
        });
        round_trip(Request { id: 5, call: Call::PageMove { vault: "v".into(), page: "p".into(), path: None } });
        round_trip(Request {
            id: 6,
            call: Call::ViewCreate {
                vault: "v".into(),
                title: "Trip".into(),
                nodes: vec![
                    crate::view::ViewNode::Folder {
                        name: "Cities".into(),
                        children: vec![crate::view::ViewNode::Object { uuid: "p".into() }],
                    },
                    crate::view::ViewNode::Query { name: "Open".into(), sparql: "SELECT ?page WHERE {}".into() },
                ],
            },
        });
        assert!(Call::ViewUpdate { vault: "v".into(), view: "x".into(), title: None, nodes: vec![] }.is_write());
        assert!(!Call::ViewGet { vault: "v".into(), view: "x".into() }.is_write());
        assert_eq!(Call::ViewDelete { vault: "v".into(), view: "x".into() }.action(), Some("view_delete"));
    }

    #[test]
    fn database_calls_round_trip_and_only_create_and_edit_are_writes() {
        use crate::database_edit::DatabaseEdit;
        let list = Call::DatabaseList { vault: "v".into() };
        let read = Call::DatabaseRead { vault: "v".into(), database: "d".into() };
        let create = Call::DatabaseCreate { vault: "v".into(), title: "Library".into(), path: Some("home".into()), temporary: false };
        let edit = Call::DatabaseEdit {
            vault: "v".into(),
            database: "d".into(),
            edit: DatabaseEdit::AddRow {
                table: "Books".into(),
                cells: [("Year".to_string(), "137".to_string())].into_iter().collect(),
            },
        };
        let line = round_trip(Request { id: 7, call: edit.clone() });
        assert_eq!(
            line,
            r#"{"id":7,"method":"database_edit","params":{"vault":"v","database":"d","edit":{"kind":"addRow","table":"Books","cells":{"Year":"137"}}}}"#
        );
        let pages = Call::PagesOfClass { vault: "v".into(), class: "hw:GPU".into() };
        assert_eq!(
            round_trip(Request { id: 9, call: pages.clone() }),
            r#"{"id":9,"method":"pages_of_class","params":{"vault":"v","class":"hw:GPU"}}"#
        );
        assert!(!pages.is_write() && pages.vault() == Some("v"));
        for call in [&list, &read, &create] {
            round_trip(Request { id: 8, call: call.clone() });
        }
        assert!(!list.is_write() && !read.is_write());
        assert_eq!(list.action(), None);
        assert_eq!((create.is_write(), create.action()), (true, Some("database_create")));
        assert_eq!((edit.is_write(), edit.action()), (true, Some("database_edit")));
        for call in [&list, &read, &create, &edit] {
            assert_eq!(call.vault(), Some("v"));
        }
    }

    #[test]
    fn temporary_calls_and_flag_round_trip() {
        const { assert!(PROTOCOL_VERSION >= 23, "temporary objects came with protocol 23") };
        let create = Call::PageCreate { vault: "v".into(), title: "T".into(), content: None, path: None, temporary: true };
        assert_eq!(
            round_trip(Request { id: 1, call: create }),
            r#"{"id":1,"method":"page_create","params":{"vault":"v","title":"T","temporary":true}}"#
        );
        // A request without the flag makes a vault object.
        let plain: Request = serde_json::from_str(r#"{"id":2,"method":"database_create","params":{"vault":"v","title":"T"}}"#).unwrap();
        assert!(matches!(plain.call, Call::DatabaseCreate { temporary: false, .. }));
        let save = Call::TemporarySave { vault: "v".into(), object: "o".into() };
        assert_eq!(
            round_trip(Request { id: 3, call: save.clone() }),
            r#"{"id":3,"method":"temporary_save","params":{"vault":"v","object":"o"}}"#
        );
        let list = Call::TemporaryList { vault: "v".into() };
        let discard = Call::TemporaryDiscard { vault: "v".into(), object: "o".into() };
        for call in [&save, &list, &discard] {
            round_trip(Request { id: 4, call: call.clone() });
            assert_eq!(call.vault(), Some("v"));
            // They never go through the vault's write path.
            assert!(!call.is_write());
        }
        assert_eq!(round_trip(Request { id: 5, call: Call::TemporaryClear {} }), r#"{"id":5,"method":"temporary_clear","params":{}}"#);
        assert_eq!(Call::TemporaryClear {}.vault(), None);
        let event = Event::TemporaryChanged { vault: "v".into(), object: "o".into(), change: TemporaryChange::Created };
        assert_eq!(event.vault(), Some("v"));
        assert_eq!(
            round_trip(ServerMessage::Event { event }),
            r#"{"type":"event","event":{"kind":"temporary_changed","vault":"v","object":"o","change":"created"}}"#
        );
    }

    #[test]
    fn canvas_calls_round_trip_and_only_create_and_edit_are_writes() {
        use crate::canvas_edit::CanvasOp;
        const { assert!(PROTOCOL_VERSION >= 22, "the canvas calls came with protocol 22") };
        let list = Call::CanvasList { vault: "v".into() };
        let read = Call::CanvasRead { vault: "v".into(), canvas: "c".into() };
        let create = Call::CanvasCreate { vault: "v".into(), title: "Map".into(), path: Some("projects".into()), temporary: false };
        let edit = Call::CanvasEdit {
            vault: "v".into(),
            canvas: "c".into(),
            operations: vec![CanvasOp::RemoveNode { id: "a".into() }],
            base_version: Some("00000000000000ff".into()),
        };
        assert_eq!(
            round_trip(Request { id: 7, call: edit.clone() }),
            r#"{"id":7,"method":"canvas_edit","params":{"vault":"v","canvas":"c","operations":[{"kind":"removeNode","id":"a"}],"base_version":"00000000000000ff"}}"#
        );
        // Without a base version the field is left out.
        let plain = Call::CanvasEdit { vault: "v".into(), canvas: "c".into(), operations: vec![], base_version: None };
        assert!(!round_trip(Request { id: 8, call: plain }).contains("base_version"));
        assert_eq!(
            round_trip(Request { id: 9, call: create.clone() }),
            r#"{"id":9,"method":"canvas_create","params":{"vault":"v","title":"Map","path":"projects"}}"#
        );
        for call in [&list, &read] {
            round_trip(Request { id: 8, call: call.clone() });
        }
        assert!(!list.is_write() && !read.is_write());
        assert_eq!((list.action(), read.action()), (None, None));
        assert_eq!((create.is_write(), create.action()), (true, Some("canvas_create")));
        assert_eq!((edit.is_write(), edit.action()), (true, Some("canvas_edit")));
        for call in [&list, &read, &create, &edit] {
            assert_eq!(call.vault(), Some("v"));
            assert!(!call.is_git() && !call.is_host() && !call.is_memory_write() && !call.is_person_only_git());
        }
    }

    #[test]
    fn approval_calls_and_events_round_trip() {
        round_trip(Request { id: 1, call: Call::ApprovalList { vault: None } });
        round_trip(Request { id: 2, call: Call::ApprovalAnswer { approval: 137, approve: true } });
        round_trip(Request { id: 3, call: Call::AgentChanges { vault: "v".into(), limit: 5 } });
        round_trip(Request { id: 4, call: Call::Permission { vault: "v".into() } });
        let info = ApprovalInfo {
            id: 137,
            vault: "v".into(),
            vault_name: "Notes".into(),
            agent: "opencode".into(),
            action: "edit".into(),
            session: None,
            tool_title: None,
            tool_kind: None,
            page: Some("p".into()),
            summary: "Edit \"T\"".into(),
            diff: Some("-a\n+b\n".into()),
            requested: 1,
            deadline: 601,
        };
        round_trip(ServerMessage::Event { event: Event::ApprovalRequested { approval: info.clone() } });
        round_trip(ServerMessage::Event {
            event: Event::ApprovalResolved { vault: "v".into(), approval: 137, outcome: ApprovalOutcome::TimedOut },
        });
        assert_eq!(Event::ApprovalRequested { approval: info }.vault(), Some("v"));
    }


    fn sample_session() -> SessionInfo {
        SessionInfo {
            id: "s137".into(),
            vault: "v".into(),
            agent: AgentKind::Opencode,
            title: "Plan".into(),
            state: SessionState::Working,
            created_at: "2026-11-18T10:00:00+00:00".into(),
            updated_at: "2026-11-18T10:01:00+00:00".into(),
            resumable: true,
            sandboxed: false,
            warning: None,
            choices: Vec::new(),
        }
    }

    #[test]
    fn a_message_carries_files_and_the_feed_names_them() {
        let file = MessageFile::from_bytes("shot.png", "image/png", &[137, 80, 78, 71]);
        assert_eq!(file.bytes().unwrap(), vec![137, 80, 78, 71]);
        assert!(MessageFile { data: "not base64!".into(), ..file.clone() }.bytes().unwrap_err().contains("shot.png"));
        let line = serde_json::to_string(&Request {
            id: 1,
            call: Call::SessionSend { session: "s".into(), text: String::new(), context: vec![], open: None, attachments: vec![file.clone()] },
        })
        .unwrap();
        assert!(line.contains(r#""attachments":[{"name":"shot.png","mime_type":"image/png","data":"iVBORw=="}]"#), "{line}");
        let back: Request = serde_json::from_str(&line).unwrap();
        assert_eq!(back.call, Call::SessionSend { session: "s".into(), text: String::new(), context: vec![], open: None, attachments: vec![file] });
        // An old feed line has no attachments; a new one without files writes none.
        let old: SessionEventBody = serde_json::from_str(r#"{"type":"user_message","text":"x","context":[]}"#).unwrap();
        assert_eq!(old, SessionEventBody::UserMessage { text: "x".into(), context: vec![], attachments: vec![] });
        assert!(!serde_json::to_string(&old).unwrap().contains("attachments"));
        let with = SessionEventBody::UserMessage {
            text: String::new(),
            context: vec![],
            attachments: vec![AttachmentInfo { name: "shot.png".into(), mime_type: "image/png".into(), size: 4, file: "1-shot.png".into() }],
        };
        let json = serde_json::to_string(&with).unwrap();
        assert_eq!(serde_json::from_str::<SessionEventBody>(&json).unwrap(), with);
    }

    #[test]
    fn session_calls_round_trip_with_their_wire_form() {
        let line = round_trip(Request { id: 1, call: Call::AgentList {} });
        assert_eq!(line, r#"{"id":1,"method":"agent_list","params":{}}"#);
        let line = round_trip(Request {
            id: 2,
            call: Call::SessionCreate { vault: "v".into(), agent: AgentKind::Claude, resume_from: None, ephemeral: false, text_only: false },
        });
        assert_eq!(line, r#"{"id":2,"method":"session_create","params":{"vault":"v","agent":"claude"}}"#);
        round_trip(Request {
            id: 3,
            call: Call::SessionCreate { vault: "v".into(), agent: AgentKind::Opencode, resume_from: Some("s1".into()), ephemeral: false, text_only: false },
        });
        let line = round_trip(Request {
            id: 4,
            call: Call::SessionSend {
                session: "s".into(),
                text: "hi".into(),
                context: vec![
                    PageRef { path: "a/b".into(), title: "B".into(), ..Default::default() },
                    PageRef { path: String::new(), title: "Chat".into(), quote: Some("net 137 days".into()), comment: Some("why?".into()) },
                ],
                open: None,
                attachments: Vec::new(),
            },
        });
        assert_eq!(
            line,
            r#"{"id":4,"method":"session_send","params":{"session":"s","text":"hi","context":[{"path":"a/b","title":"B"},{"path":"","title":"Chat","quote":"net 137 days","comment":"why?"}]}}"#
        );
        round_trip(Request { id: 5, call: Call::SessionCancel { session: "s".into() } });
        round_trip(Request { id: 6, call: Call::SessionEnd { session: "s".into() } });
        round_trip(Request { id: 7, call: Call::SessionList { vault: None } });
        round_trip(Request { id: 8, call: Call::SessionList { vault: Some("v".into()) } });
        round_trip(Request { id: 9, call: Call::SessionDelete { session: "s".into() } });
        let line = round_trip(Request {
            id: 10,
            call: Call::SessionEvents { session: "s".into(), after_seq: Some(137), limit: 50 },
        });
        assert_eq!(line, r#"{"id":10,"method":"session_events","params":{"session":"s","after_seq":137,"limit":50}}"#);
    }

    #[test]
    fn session_call_params_take_their_defaults() {
        let req: Request =
            serde_json::from_str(r#"{"id":1,"method":"session_send","params":{"session":"s","text":"x"}}"#).unwrap();
        assert_eq!(req.call, Call::SessionSend { session: "s".into(), text: "x".into(), context: vec![], open: None, attachments: Vec::new() });
        let req: Request = serde_json::from_str(
            r#"{"id":1,"method":"session_send","params":{"session":"s","text":"x","open":{"object":{"uuid":"u","title":"Index","objectType":"Note"},"view":{"uuid":"v","title":"All notes","objectType":"View"}}}}"#,
        )
        .unwrap();
        let Call::SessionSend { open: Some(open), .. } = req.call else { panic!("no open state: {:?}", req.call) };
        assert_eq!(open.object.unwrap().title, "Index");
        assert_eq!(open.view.unwrap().object_type, "View");
        let req: Request = serde_json::from_str(r#"{"id":1,"method":"session_events","params":{"session":"s"}}"#).unwrap();
        assert_eq!(req.call, Call::SessionEvents { session: "s".into(), after_seq: None, limit: 500 });
    }

    #[test]
    fn session_calls_know_their_vault_and_kind() {
        assert!(Call::AgentList {}.is_session_call());
        assert!(Call::SessionEnd { session: "s".into() }.is_session_call());
        assert!(!Call::Ping.is_session_call());
        assert_eq!(Call::SessionList { vault: Some("v".into()) }.vault(), Some("v"));
        assert_eq!(Call::SessionList { vault: None }.vault(), None);
        assert_eq!(
            Call::SessionCreate { vault: "v".into(), agent: AgentKind::Claude, resume_from: None, ephemeral: false, text_only: false }.vault(),
            Some("v")
        );
        assert!(!Call::SessionSend { session: "s".into(), text: "x".into(), context: vec![], open: None, attachments: Vec::new() }.is_write());
    }

    #[test]
    fn agent_and_session_info_round_trip() {
        let line = round_trip(AgentInfo {
            agent: AgentKind::Opencode,
            available: false,
            reason: Some("not installed".into()),
            path: None,
            version: None,
            logged_in: None,
        });
        assert_eq!(line, r#"{"agent":"opencode","available":false,"reason":"not installed"}"#);
        round_trip(AgentInfo {
            agent: AgentKind::Claude,
            available: true,
            reason: None,
            path: Some("/bin/claude".into()),
            version: Some("2.0".into()),
            logged_in: Some(true),
        });
        let line = round_trip(sample_session());
        assert!(!line.contains("warning"), "{line}");
        round_trip(SessionInfo { warning: Some("no sandbox".into()), sandboxed: true, ..sample_session() });
        let choice = AgentChoice {
            id: "model".into(),
            kind: AgentChoiceKind::Model,
            current: Some("m137".into()),
            values: vec![ChoiceValue { value: "m137".into(), name: "M 137".into(), description: None }],
        };
        round_trip(SessionInfo { choices: vec![choice.clone()], ..sample_session() });
        round_trip(SessionEventBody::Options { choices: vec![choice] });
        let line = round_trip(Request {
            id: 2,
            call: Call::SessionOptionSet { session: "s137".into(), option: "effort".into(), value: "high".into() },
        });
        assert_eq!(line, r#"{"id":2,"method":"session_option_set","params":{"session":"s137","option":"effort","value":"high"}}"#);
        round_trip(Request { id: 3, call: Call::AgentDefaultsSet { agent: AgentKind::Claude, model: Some("sonnet".into()), effort: None } });
        for (state, word) in [
            (SessionState::Starting, "starting"),
            (SessionState::Idle, "idle"),
            (SessionState::Working, "working"),
            (SessionState::Ended, "ended"),
            (SessionState::Failed, "failed"),
        ] {
            assert_eq!(serde_json::to_string(&state).unwrap(), format!("\"{word}\""));
        }
    }

    fn tool_approval() -> ApprovalInfo {
        ApprovalInfo {
            id: 137,
            vault: "v".into(),
            vault_name: "Notes".into(),
            agent: "opencode".into(),
            action: "tool".into(),
            session: Some("s137".into()),
            tool_title: Some("ls -la".into()),
            tool_kind: Some("execute".into()),
            page: None,
            summary: "Run: ls -la".into(),
            diff: None,
            requested: 1,
            deadline: 601,
        }
    }

    #[test]
    fn every_session_event_body_round_trips_with_its_tag() {
        let bodies = [
            (SessionEventBody::UserMessage { text: "hi".into(), context: vec![], attachments: vec![] }, "user_message"),
            (SessionEventBody::AgentText { text: "a".into() }, "agent_text"),
            (SessionEventBody::AgentThought { text: "t".into() }, "agent_thought"),
            (
                SessionEventBody::ToolCall {
                    id: "t1".into(),
                    title: "Read".into(),
                    kind: "read".into(),
                    status: "pending".into(),
                    input_summary: Some("a.md".into()),
                },
                "tool_call",
            ),
            (
                SessionEventBody::ToolUpdate { id: "t1".into(), status: "completed".into(), output_summary: None, title: None, input_summary: None },
                "tool_update",
            ),
            (SessionEventBody::ApprovalRequested { approval: Box::new(tool_approval()) }, "approval_requested"),
            (
                SessionEventBody::ApprovalResolved { approval_id: 137, outcome: ApprovalOutcome::Approved },
                "approval_resolved",
            ),
            (SessionEventBody::PageChanged { path: "a/b".into(), files: Vec::new(), before: None, after: None }, "page_changed"),
            (SessionEventBody::TurnEnded { stop_reason: "end_turn".into() }, "turn_ended"),
            (
                SessionEventBody::State {
                    state: SessionState::Failed,
                    reason: Some("exited".into()),
                    stderr_tail: Some("boom".into()),
                },
                "state",
            ),
            (SessionEventBody::Resumed { how: ResumeHow::Load }, "resumed"),
            (SessionEventBody::Error { message: "x".into() }, "error"),
        ];
        for (body, tag) in bodies {
            let line = round_trip(SessionEvent { seq: 1, at: "2026-11-18T10:00:00+00:00".into(), body });
            assert!(line.contains(&format!(r#""body":{{"type":"{tag}""#)), "{line}");
        }
        let line = round_trip(SessionEvent {
            seq: 2,
            at: "t".into(),
            body: SessionEventBody::Resumed { how: ResumeHow::Transcript },
        });
        assert!(line.contains(r#""how":"transcript""#), "{line}");
        // The context may be omitted.
        let body: SessionEventBody = serde_json::from_str(r#"{"type":"user_message","text":"x"}"#).unwrap();
        assert_eq!(body, SessionEventBody::UserMessage { text: "x".into(), context: vec![], attachments: vec![] });
    }

    #[test]
    fn the_session_event_is_delivered_with_its_vault() {
        let event = Event::Session {
            vault: "v".into(),
            session: "s137".into(),
            event: SessionEvent { seq: 3, at: "t".into(), body: SessionEventBody::AgentText { text: "hello".into() } },
        };
        let line = round_trip(ServerMessage::Event { event: event.clone() });
        assert_eq!(
            line,
            r#"{"type":"event","event":{"kind":"session","vault":"v","session":"s137","event":{"seq":3,"at":"t","body":{"type":"agent_text","text":"hello"}}}}"#
        );
        assert_eq!(event.vault(), Some("v"));
    }

    #[test]
    fn a_vault_approval_keeps_its_old_wire_form_and_a_tool_approval_adds_fields() {
        let old = ApprovalInfo {
            id: 1,
            vault: "v".into(),
            vault_name: "N".into(),
            agent: "a".into(),
            action: "edit".into(),
            session: None,
            tool_title: None,
            tool_kind: None,
            page: Some("p".into()),
            summary: "s".into(),
            diff: None,
            requested: 1,
            deadline: 2,
        };
        let line = round_trip(old);
        assert!(!line.contains("session") && !line.contains("tool_"), "{line}");
        // A version-3 line without the new fields still reads.
        let parsed: ApprovalInfo = serde_json::from_str(
            r#"{"id":1,"vault":"v","vault_name":"N","agent":"a","action":"edit","summary":"s","requested":1,"deadline":2}"#,
        )
        .unwrap();
        assert_eq!(parsed.session, None);
        let line = round_trip(tool_approval());
        assert!(line.contains(r#""session":"s137""#) && line.contains(r#""tool_kind":"execute""#), "{line}");
    }

    #[test]
    fn only_writes_have_an_action_word() {
        assert_eq!(Call::PageTrash { vault: "v".into(), page: "p".into() }.action(), Some("trash"));
        assert_eq!(Call::Ping.action(), None);
        assert_eq!(Call::PageList { vault: "v".into() }.action(), None);
    }

    #[test]
    fn omitted_params_take_their_defaults() {
        let req: Request =
            serde_json::from_str(r#"{"id":9,"method":"search_text","params":{"vault":"v","query":"x"}}"#).unwrap();
        assert_eq!(
            req.call,
            Call::SearchText { vault: "v".into(), query: "x".into(), limit: 10, types: vec![], annotated: vec![] }
        );
        let req: Request =
            serde_json::from_str(r#"{"id":9,"method":"search_hybrid","params":{"vault":"v","query":"x"}}"#).unwrap();
        assert_eq!(
            req.call,
            Call::SearchHybrid { vault: "v".into(), query: "x".into(), limit: 10, types: vec![], annotated: vec![] }
        );
    }

    #[test]
    fn an_unknown_method_is_an_error_not_a_panic() {
        assert!(serde_json::from_str::<Request>(r#"{"id":1,"method":"format_disk"}"#).is_err());
    }

    #[test]
    fn server_messages_round_trip() {
        round_trip(ServerMessage::Welcome { protocol: PROTOCOL_VERSION, daemon_version: "0.1.0".into(), pid: 137 });
        round_trip(ServerMessage::ok(1, serde_json::json!({"a": [1, 2]})));
        round_trip(ServerMessage::err(2, RpcError::failed("no such page")));
        round_trip(ServerMessage::Event {
            event: Event::PageChanged {
                vault: "v".into(),
                page: "p".into(),
                change: ChangeKind::Changed,
                origin: Origin::External,
            },
        });
        round_trip(ServerMessage::Event { event: Event::VaultsChanged });
        let line = round_trip(ServerMessage::Event { event: Event::Resync });
        assert_eq!(line, r#"{"type":"event","event":{"kind":"resync"}}"#);
        let ahead = Event::RemoteAhead {
            vault: "v".into(),
            branch: "main".into(),
            head: "abc137".into(),
            count: 137,
            subjects: vec!["Edit \"Berlin trip\"".into()],
        };
        assert_eq!(ahead.vault(), Some("v"));
        let line = round_trip(ServerMessage::Event { event: ahead });
        assert!(line.contains(r#""kind":"remote_ahead""#), "{line}");
        let conflict = Event::SyncConflict {
            vault: "v".into(),
            branch: "main".into(),
            remote_commits: 137,
            conflicts: vec![SyncConflictInfo {
                object: "7f3a".into(),
                title: "Berlin trip".into(),
                kind: crate::git::ConflictKind::Text,
            }],
        };
        assert_eq!(conflict.vault(), Some("v"));
        let line = round_trip(ServerMessage::Event { event: conflict });
        assert!(line.contains(r#""kind":"sync_conflict""#) && line.contains(r#""kind":"text""#), "{line}");
        round_trip(ServerMessage::Error { error: RpcError::new(CODE_BAD_REQUEST, "x") });
    }

    #[test]
    fn a_success_response_has_no_error_field() {
        let line = serde_json::to_string(&ServerMessage::ok(1, Value::Null)).unwrap();
        assert!(!line.contains("error"), "{line}");
    }

    #[test]
    fn writes_are_the_calls_that_change_a_vault() {
        assert!(
            Call::PageEdit { vault: "v".into(), page: "p".into(), content: "c".into(), base_version: None }.is_write()
        );
        assert!(Call::PageTrash { vault: "v".into(), page: "p".into() }.is_write());
        assert!(!Call::PageRead { vault: "v".into(), page: "p".into() }.is_write());
        assert!(!Call::Sparql { vault: "v".into(), query: "ASK {}".into() }.is_write());
        assert!(!Call::Stop.is_write());
    }

    #[test]
    fn admin_lines_have_a_frozen_wire_form() {
        // These strings are what every daemon version must keep
        // understanding: changing them breaks `cerbo daemon stop` across
        // upgrades.
        assert_eq!(serde_json::to_string(&AdminRequest { admin: AdminAction::Stop }).unwrap(), r#"{"admin":"stop"}"#);
        assert_eq!(
            serde_json::to_string(&AdminRequest { admin: AdminAction::Status }).unwrap(),
            r#"{"admin":"status"}"#
        );
        assert_eq!(
            serde_json::to_string(&AdminRequest {
                admin: AdminAction::Shutdown { reason: SHUTDOWN_REASON_UPDATE.into(), from_protocol: 137 }
            })
            .unwrap(),
            r#"{"admin":{"shutdown":{"reason":"update","from_protocol":137}}}"#
        );
        assert_eq!(shutdown_reason_text(SHUTDOWN_REASON_UPDATE), "Cerbo was updated");
        let reply: AdminReply =
            serde_json::from_str(r#"{"admin":{"protocol":137,"version":"9","pid":1,"uptime_secs":2}}"#).unwrap();
        assert_eq!(reply.admin.protocol, 137);
        // A hello is not an admin line, so the two never get confused.
        assert!(serde_json::from_str::<AdminRequest>(r#"{"hello":{"protocol":3,"client":"cli"}}"#).is_err());
    }

    #[test]
    fn an_edit_without_a_base_version_has_the_old_wire_form() {
        let line = round_trip(Request {
            id: 1,
            call: Call::PageEdit { vault: "v".into(), page: "p".into(), content: "c".into(), base_version: None },
        });
        assert!(!line.contains("base_version"), "{line}");
        round_trip(Request {
            id: 2,
            call: Call::PageEdit {
                vault: "v".into(),
                page: "p".into(),
                content: "c".into(),
                base_version: Some("00ff".into()),
            },
        });
    }

    #[test]
    fn a_protocol_mismatch_tells_the_user_to_restart_the_daemon() {
        assert!(check_protocol(PROTOCOL_VERSION).is_ok());
        let err = check_protocol(PROTOCOL_VERSION + 1).unwrap_err();
        assert_eq!(err.code, CODE_PROTOCOL_MISMATCH);
        assert!(err.message.contains("restart the daemon"), "{}", err.message);
    }

    #[test]
    fn a_page_change_from_an_older_feed_reads_without_texts() {
        let body: SessionEventBody = serde_json::from_str(r#"{"type":"page_changed","path":"p"}"#).unwrap();
        assert_eq!(body, SessionEventBody::PageChanged { path: "p".into(), files: Vec::new(), before: None, after: None });
    }

    #[test]
    fn a_page_change_carries_its_files_and_reads_old_texts() {
        let files = vec![FileTexts { path: "tables/Tasks.csv".into(), before: "a".into(), after: "b".into() }];
        let body = SessionEventBody::PageChanged { path: "p".into(), files, before: None, after: None };
        let json = serde_json::to_string(&body).unwrap();
        assert_eq!(json, r#"{"type":"page_changed","path":"p","files":[{"path":"tables/Tasks.csv","before":"a","after":"b"}]}"#);
        let old: SessionEventBody =
            serde_json::from_str(r#"{"type":"page_changed","path":"p","before":"x","after":"y"}"#).unwrap();
        assert!(matches!(old, SessionEventBody::PageChanged { before: Some(b), after: Some(a), .. } if b == "x" && a == "y"));
    }
}
