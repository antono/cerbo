//! The vault's MCP server: `cerbo mcp --vault <name-or-path>` serves it over
//! stdio for agent CLIs, and Agilo on Android gets it in-process (`serve`).
//!
//! It is a shim (design D5): every tool call is forwarded to the daemon over a
//! connection that announces itself as an agent, and the shim opens no vault.
//! Permission is decided in the daemon alone; the shim only asks for the level
//! so it can leave the write tools out of the list at `read`.

pub mod guide;

use cerbo_core::agent::AgentPermission;
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{launch, Call, ClientKind, RpcError, CODE_CLIENT_TIMEOUT, CODE_UNKNOWN_VAULT};
use cerbo_core::CerboContext;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, InitializeRequestParams, InitializeResult, ListResourcesResult, ListToolsResult,
    PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, Resource,
    ResourceContents, ServerCapabilities, ServerConfig, SubscriptionFilter,
};
use rmcp::service::{NotificationContext, RequestContext, SubscriptionContext};
use rmcp::transport::stdio;
use rmcp::{tool, tool_handler, tool_router, ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde::Deserialize;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The tools that change the vault. Not listed at `read`.
pub(crate) const WRITE_TOOLS: [&str; 28] = [
    "attachment_create",
    "attachment_rename",
    "attachment_move",
    "attachment_delete",
    "page_create",
    "page_update",
    "page_rename",
    "page_move",
    "page_delete",
    "page_add_link",
    "ontology_create",
    "ontology_add_type",
    "ontology_import",
    "index_rebuild",
    "page_restore",
    "view_create",
    "view_update",
    "view_delete",
    "database_create",
    "database_edit",
    "canvas_create",
    "canvas_edit",
    "git_commit",
    "git_sync",
    "git_resolve",
    "memory_create",
    "memory_update",
    "memory_delete",
];

/// The tools that reach files outside the vault. Listed only while the vault's
/// host access is on.
pub(crate) const HOST_TOOLS: [&str; 3] = ["host_list", "host_read", "host_write"];

/// The git tools (spec `agent-vault-git`). Listed only in a git-backed vault;
/// `git_commit`, `git_sync` and `git_resolve` also only when the agent may
/// write.
pub(crate) const GIT_TOOLS: [&str; 6] = ["git_status", "git_log", "git_show", "git_commit", "git_sync", "git_resolve"];

/// What a write that waits for approval gets on top of the approval time
/// limit before the shim gives up on the daemon's answer: the write queue may
/// hold it up a little after the approval.
const APPROVAL_MARGIN: Duration = Duration::from_secs(60);

/// The approval time limit assumed when the daemon does not say (its default).
const DEFAULT_APPROVAL_SECS: u64 = 600;

/// How long a write waits for the daemon's answer, given the approval time
/// limit the daemon reported: the limit and a margin, so an approval answered
/// late is still seen by the agent, never reported as a failure while it
/// applies afterwards.
fn write_wait(approval_secs: Option<u64>) -> Duration {
    Duration::from_secs(approval_secs.unwrap_or(DEFAULT_APPROVAL_SECS)) + APPROVAL_MARGIN
}

/// How long the shim waits for the daemon's answer to `call`, a write or host
/// call, given the approval time limit the daemon reported. A `git_sync` talks
/// to the remote before and after its approval (fetch and merge with the LFS
/// downloads, then the approved push with its uploads), and those network
/// steps have no time limit of the daemon's, so no wait of the shim's could
/// cover them: it waits until the daemon answers or the connection closes,
/// never reporting a sync as failed while its push still goes through.
fn call_wait(call: &Call, approval_secs: Option<u64>) -> Duration {
    match call {
        Call::GitSync { .. } => SYNC_WAIT,
        _ => write_wait(approval_secs),
    }
}

/// A wait with no practical end (the socket read timeout saturates).
const SYNC_WAIT: Duration = Duration::from_secs(100 * 365 * 24 * 60 * 60);

/// What the agent is told when the daemon did not answer in time.
const TIMEOUT_MESSAGE: &str = "the daemon did not answer in time. The connection was closed, so a change that was \
still waiting for approval or in the write queue is dropped and not applied, but one that was being applied at that \
moment may still have gone through. Read the page again before trying again.";

/// The version the server reports: Cerbo's (a Nix build sets `CERBO_VERSION`),
/// else the daemon crate's.
const SERVER_VERSION: &str = match option_env!("CERBO_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// How often the shim checks whether the vault's permission changed.
const PERMISSION_POLL: Duration = Duration::from_secs(1);

const INSTRUCTIONS: &str = "Tools for one Cerbo vault: a local-first markdown wiki. Pages are identified by UUID and \
link to each other as cerbo:///<uuid>. Read tools always work. Tools that change the vault are only offered when the \
user allowed it; a change may wait for the user's approval, and deleting a page moves it to the vault trash. A view is \
an alternative sidebar tree over the same pages (folders, page references, SPARQL queries): make one to group pages \
for a task instead of moving them. When an answer is a detailed report that does not fit a chat reply (long, with \
sections, a big table, a diagram) and you have the create tools, do not write it into the chat: choose the object \
that fits it (page_create for prose, database_create for rows, canvas_create for a diagram of cards and arrows), \
create it with `temporary: true`, fill it, and reply with a short summary and a link to it. A temporary object opens \
for the user at once, never waits for approval, is not part of the vault and is deleted when Cerbo closes unless the \
user saves it; create a vault object only when the user asked to keep the result.";

/// One vault's link to the daemon: idle connections, reused and replaced as
/// needed. A call takes a connection for its whole duration, so a change that
/// waits for approval does not block reads.
struct Link {
    paths: DaemonPaths,
    /// A socket given with `--socket` or `CERBO_SOCKET` (an agent's session
    /// socket, design D9): connect there and never start a daemon.
    socket: Option<std::path::PathBuf>,
    vault: String,
    name: Mutex<Option<String>>,
    idle: Mutex<Vec<Client>>,
    /// How long a plain call waits, when not the client's own 60 s. Tests
    /// make it short to prove that writes do not use it.
    default_timeout: Option<Duration>,
}

impl Link {
    fn new(paths: DaemonPaths, vault: String, name: Option<String>) -> Self {
        Self { paths, socket: None, vault, name: Mutex::new(name), idle: Mutex::new(Vec::new()), default_timeout: None }
    }

    fn take(&self) -> Result<Client, RpcError> {
        if let Some(client) = self.idle.lock().unwrap_or_else(|e| e.into_inner()).pop() {
            return Ok(client);
        }
        let name = self.name.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // The connection is bound to this shim's one vault.
        let name = name.as_deref().or(Some("cerbo mcp"));
        let mut client = match &self.socket {
            Some(socket) => Client::connect_bound(socket, ClientKind::Agent, name, &self.vault)
                .map_err(|e| RpcError::failed(format!("cannot reach the session socket {}: {e}", socket.display())))?,
            None => launch::connect_or_start(&self.paths, ClientKind::Agent, name, Some(&self.vault))?,
        };
        if let Some(timeout) = self.default_timeout {
            client.set_default_timeout(timeout);
        }
        Ok(client)
    }

    fn give_back(&self, client: Client) {
        self.idle.lock().unwrap_or_else(|e| e.into_inner()).push(client);
    }

    /// Run `call`. A read is repeated once on a new connection when the old
    /// one had died (the daemon restarted); a write is never repeated, since
    /// it may have applied.
    fn run(&self, call: Call) -> Result<Value, RpcError> {
        // A host write may have applied too, so it is not repeated either.
        let retry = !call.is_write() && !matches!(call, Call::HostWrite { .. });
        let mut client = self.take()?;
        let result = if call.is_write() || call.is_host() {
            // A write may wait for a person: wait for the answer at least
            // until the approval deadline, not for the short read limit.
            let secs = client
                .call(Call::Permission { vault: self.vault.clone() })
                .ok()
                .and_then(|v| v["approval_timeout_secs"].as_u64());
            let wait = call_wait(&call, secs);
            client.call_with_timeout(call.clone(), wait)
        } else {
            client.call(call.clone())
        };
        match result {
            Ok(value) => {
                self.give_back(client);
                Ok(value)
            }
            // No answer in time. The connection is dropped, not reused:
            // closing it makes the daemon cancel a change that still waits
            // for approval and drop one that is queued but not yet applied.
            // One already being applied may still go through, so the agent
            // is told the outcome is unknown.
            Err(e) if e.code == CODE_CLIENT_TIMEOUT => Err(RpcError::new(CODE_CLIENT_TIMEOUT, TIMEOUT_MESSAGE)),
            Err(e) if client.call(Call::Ping).is_ok() => {
                self.give_back(client);
                Err(e)
            }
            Err(e) if !retry => Err(e),
            Err(_) => {
                // The connection is dead; drop it, and the idle ones with it.
                self.idle.lock().unwrap_or_else(|e| e.into_inner()).clear();
                let mut fresh = self.take()?;
                let result = fresh.call(call);
                self.give_back(fresh);
                result
            }
        }
    }

    async fn call(self: &Arc<Self>, call: Call) -> Result<Value, RpcError> {
        let link = Arc::clone(self);
        tokio::task::spawn_blocking(move || link.run(call))
            .await
            .unwrap_or_else(|_| Err(RpcError::failed("the call crashed")))
    }

    /// The vault's permission, whether its host access is on and whether it
    /// is git-backed. When the daemon cannot say: `read`, off and no git, the
    /// safe answer.
    async fn state(self: &Arc<Self>) -> (AgentPermission, bool, bool) {
        let answer = self.call(Call::Permission { vault: self.vault.clone() }).await.ok();
        let permission = answer
            .as_ref()
            .and_then(|v| v["permission"].as_str().and_then(|s| s.parse().ok()))
            .unwrap_or_default();
        let host = answer.as_ref().and_then(|v| v["host"].as_bool()).unwrap_or(false);
        let git = answer.as_ref().and_then(|v| v["git"].as_bool()).unwrap_or(false);
        (permission, host, git)
    }
}

// ── Tool parameters ──────────────────────────────────────────────────────────

#[derive(Deserialize, schemars::JsonSchema)]
struct GuideParams {
    /// `usage` (default), `management`, `ontology` or `memory`.
    topic: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SessionReadParams {
    /// Session id from `session_list`.
    session: String,
    /// Return events whose `seq` is greater than this (the last `seq` you read).
    after_seq: Option<u64>,
    /// Most events to return: default 100, at most 1000.
    limit: Option<u32>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct MemoryParams {
    /// UUID of the memory.
    memory: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct MemoryCreateParams {
    /// A short title, one line.
    title: String,
    /// One line that says what the memory is about; the memory index shows it at the start of every session.
    description: String,
    /// `user`, `feedback`, `project` or `reference` (see the `memory` guide).
    kind: String,
    /// The memory in markdown. Link the pages it is about as [title](cerbo:///<uuid>).
    body: String,
    /// Not for this tool: only pages, databases and canvases can be temporary.
    temporary: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct MemoryUpdateParams {
    /// UUID of the memory to replace.
    memory: String,
    /// The new title, one line.
    title: String,
    /// The new one-line description; the memory index shows it at the start of every session.
    description: String,
    /// `user`, `feedback`, `project` or `reference` (see the `memory` guide).
    kind: String,
    /// The whole new body in markdown. Link the pages it is about as [title](cerbo:///<uuid>).
    body: String,
    /// The `version` that memory_read returned for the memory your new text is based on.
    base_version: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct PageParams {
    /// UUID of the page.
    page: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct HostListParams {
    /// Absolute path of a directory outside the vault.
    path: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct HostReadParams {
    /// Absolute path of a text file outside the vault.
    path: String,
    /// Byte offset to start at; use the `next_offset` of the previous answer to continue. Default 0.
    offset: Option<u64>,
    /// Return at most this many bytes (default and maximum 140288).
    limit: Option<usize>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct HostWriteParams {
    /// Absolute path of the file to create or replace, outside the vault. Its folder must exist.
    path: String,
    /// The whole text of the file.
    content: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct OntologyTypesParams {
    /// The prefix, as in `[Text]{prefix:Type}`, for example `schema` or `ex`.
    prefix: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct OntologyCreateParams {
    /// A new prefix: letters, digits, `-`, `_` or `.`, starting with a letter. It must not be in use.
    prefix: String,
    /// A human title for the vocabulary. Default: `Vocabulary: <prefix>`.
    title: Option<String>,
    /// Not for this tool: only pages, databases and canvases can be temporary.
    temporary: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct OntologyImportParams {
    /// An http or https address of an ontology file (Turtle, RDF/XML...).
    url: String,
    /// A new prefix for it, to use in annotations. Give it together with `namespace`, or neither.
    prefix: Option<String>,
    /// The namespace IRI the ontology's names live in, such as `https://example.org/vocab#`.
    namespace: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct OntologyAddTypeParams {
    /// The prefix of a vocabulary owned by this vault (see ontology_list, `vaultOwned`).
    prefix: String,
    /// The type's name: letters, digits, `_` and `-`, starting with a letter, such as `Recipe`.
    name: String,
    /// A human label. Default: the name.
    label: Option<String>,
    /// A sentence saying what the type means.
    comment: Option<String>,
    /// A broader type: a name in the same vocabulary, or `prefix:Name` such as `schema:CreativeWork`.
    parent: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct AttachmentParams {
    /// UUID of a page: list only its attachments. Omit for the whole vault.
    page: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct AttachmentIdParams {
    /// UUID of the attachment.
    attachment: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct AttachmentCreateParams {
    /// The absolute path of the file to add (a `file://` address works too): a file the person sent with a
    /// message of this session, or a file outside the vault. Give `file` or `url`, not both.
    file: Option<String>,
    /// An http or https address to download the file from. Give `file` or `url`, not both.
    url: Option<String>,
    /// The attachment's title. Default: the file's name. Keep the extension, it tells the media type.
    title: Option<String>,
    /// The folder, such as `trips/berlin`. Omit for the root.
    path: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct AttachmentRenameParams {
    /// UUID of the attachment.
    attachment: String,
    /// The new title.
    title: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct AttachmentMoveParams {
    /// UUID of the attachment.
    attachment: String,
    /// The new folder, such as `trips/berlin`. Omit to move the attachment to the root.
    path: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SearchParams {
    /// What to look for.
    query: String,
    /// Return at most this many pages (default 10).
    limit: Option<usize>,
    /// Keep only pages of this type, as `prefix:Class` (for example
    /// `schema:Recipe`) or a full IRI. Applied before `limit`.
    #[serde(rename = "type")]
    class: Option<String>,
    /// Keep only pages carrying an annotation of this type, as `prefix:Type`
    /// (for example `schema:Place`) or a full IRI. Applied before `limit`.
    annotated: Option<String>,
}

impl SearchParams {
    /// The `limit` (default 10) and the filters as the search calls take them.
    fn split(self) -> (String, usize, Vec<String>, Vec<String>) {
        (self.query, self.limit.unwrap_or(10), self.class.into_iter().collect(), self.annotated.into_iter().collect())
    }
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SparqlParams {
    /// A read-only SPARQL query over the vault's semantic index.
    query: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct CreateParams {
    /// Title of the new page.
    title: String,
    /// The page's markdown. Default: a heading with the title.
    content: Option<String>,
    /// Folder of the page, such as `projects/2026`. Default: the root.
    path: Option<String>,
    /// `true` makes a temporary object: shown to the person at once, kept outside the vault and deleted when
    /// Cerbo closes unless they save it. For a detailed report. Default: an object of the vault.
    temporary: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct EditParams {
    /// UUID of the page.
    page: String,
    /// The new markdown of the whole page. It replaces the old content.
    content: String,
    /// The `version` that page_read returned for the text you based this edit
    /// on. Always pass it: the edit is then refused with a conflict when the
    /// page changed since you read it, instead of overwriting the change.
    base_version: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct RenameParams {
    /// UUID of the page.
    page: String,
    /// The new title.
    title: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct MoveParams {
    /// UUID of the page.
    page: String,
    /// The new folder, such as `notes/rust`. Omit to move the page to the root.
    path: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LinkParams {
    /// UUID of the page that gets the link, appended at its end.
    from: String,
    /// UUID of the page to link to.
    to: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct DatabaseParams {
    /// UUID of the database.
    database: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct DatabaseCreateParams {
    /// Title of the new database.
    title: String,
    /// Folder of the database, such as `projects/2026`. Default: the root.
    path: Option<String>,
    /// `true` makes a temporary object: shown to the person at once, kept outside the vault and deleted when
    /// Cerbo closes unless they save it. For a detailed report. Default: an object of the vault.
    temporary: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct DatabaseEditParams {
    /// UUID of the database.
    database: String,
    /// One edit, an object with `kind` and that kind's fields: `addTable` {}; `renameTable` {table, name};
    /// `deleteTable` {table}; `setTableClass` {table, class?} (what each row is, such as `schema:Product`; empty
    /// clears it); `addColumn` {table, name, type, ref?}; `renameColumn` {table, column, name}; `updateColumn`
    /// {table, column, type?, ref?, multiple?, unit?, unit_iri?, property?, class?, options?} (only what is given
    /// changes; an empty `unit`, `unit_iri`, `property` or `class` clears it; `options` is the whole list of
    /// `{value, iri?}` and replaces the old one); `setColumnType` {table, column, type, ref?} (an `updateColumn`
    /// with only a type); `renameOption` {table, column, option, name} (renames an `enum` option and the cells
    /// that hold it); `deleteColumn` {table, column}; `addRow` {table, cells?}; `updateRow` {table, id, cells};
    /// `deleteRow` {table, id}; `assignIds` {table}. `cells` maps column names to text values; a cell of a
    /// `multiple` column is an array of values or one text with a value per line. Column types: string, number,
    /// bool, date, datetime (2026-12-18T10:30:00Z), duration (ISO 8601, PT1H30M), url, email, enum (one of the
    /// column's `options`), ref (a row id of the table named in `ref`), page (a cerbo:///<uuid> link) and file
    /// (a cerbo:///<uuid> of an attachment). `multiple` is for enum, ref, page and file. `property`, `class` and
    /// each option's `iri` are prefixed names (`hw:gpu`) or `<IRI>`s; they say what the column, its values and
    /// an option mean in the knowledge graph, and never make a write fail.
    edit: serde_json::Map<String, Value>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct CanvasParams {
    /// UUID of the canvas.
    canvas: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct CanvasCreateParams {
    /// Title of the new canvas.
    title: String,
    /// Folder of the canvas, such as `projects/2026`. Default: the root.
    path: Option<String>,
    /// `true` makes a temporary object: shown to the person at once, kept outside the vault and deleted when
    /// Cerbo closes unless they save it. For a detailed report. Default: an object of the vault.
    temporary: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct CanvasEditParams {
    /// UUID of the canvas.
    canvas: String,
    /// The operations, applied in order and all or none; each an object with `kind` and that kind's fields:
    /// `addNode` {node}; `updateNode` {id, fields}; `removeNode` {id} (also removes its edges); `addEdge` {edge};
    /// `updateEdge` {id, fields}; `removeEdge` {id}. A node is JSON Canvas: {id?, type, x, y, width, height,
    /// color?} and, by type, `text` {text} (markdown), `file` {file: "cerbo:///<uuid>" of a vault object, subpath?},
    /// `link` {url} or `group` {label?, background?, backgroundStyle?}. An edge is {id?, fromNode, toNode,
    /// fromSide?, toSide? (top, right, bottom, left), fromEnd?, toEnd? (none, arrow), color?, label?}. A node or
    /// edge without an id gets one; an edge must come after the nodes it joins. `fields` holds only what changes;
    /// `null` removes an optional field, and `id` and `type` cannot change. `color` is "1" to "6" or "#rrggbb".
    operations: Vec<serde_json::Map<String, Value>>,
    /// The `version` from canvas_read (or the last canvas_edit). When given, the edit is refused if the canvas
    /// changed since; read it again and redo the edit.
    base_version: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ViewParams {
    /// UUID of the view.
    view: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ViewCreateParams {
    /// The view's title.
    title: String,
    /// The tree, an array of nodes: `{"kind": "folder", "name": "...", "children": [...]}`,
    /// `{"kind": "object", "uuid": "..."}` (any existing vault object; the same object may
    /// appear many times; the older `"page"` kind still reads) and
    /// `{"kind": "query", "name": "...", "sparql": "SELECT ?page WHERE {...}"}`.
    nodes: Vec<Value>,
    /// Not for this tool: only pages, databases and canvases can be temporary.
    temporary: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ViewUpdateParams {
    /// UUID of the view.
    view: String,
    /// The new title; omit to keep it.
    title: Option<String>,
    /// The whole new tree, replacing the old one; same shape as in `view_create`.
    nodes: Vec<Value>,
}

/// No arguments. Any argument given is refused: git tools never take a
/// remote URL, refspec, branch name or force flag.
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoParams {}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct GitLogParams {
    /// UUID of a page or other object: only the commits that changed it, each with its `changes`.
    object: Option<String>,
    /// Return at most this many commits, newest first (default 50, at most 1000).
    limit: Option<usize>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct GitShowParams {
    /// The commit id from git_log (full, or at least 4 hex digits). Omit for the latest commit.
    commit: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct GitCommitParams {
    /// The body of the commit message: a few sentences saying what changed and why. Cerbo writes the
    /// subject and trailers itself.
    body: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct GitResolveParams {
    /// The `object` of a conflict git_sync listed: a page's UUID, or a file's path.
    object: String,
    /// `ours` keeps the local side, `theirs` takes the remote side. Omit it when you give `content`.
    resolution: Option<String>,
    /// For a text conflict: the whole merged text of the page. Omit it when you give `resolution`.
    content: Option<String>,
    /// Only the conflict of this kind (`text`, `title`, `property` or `deleted`) when the object has several.
    kind: Option<String>,
}

/// The tree an agent sent, or the error to hand back to it.
fn view_nodes(nodes: Vec<Value>) -> Result<Vec<cerbo_core::view::ViewNode>, RpcError> {
    serde_json::from_value(Value::Array(nodes))
        .map_err(|e| RpcError::failed(format!("the nodes are not a valid view tree: {e}")))
}

// ── The server ───────────────────────────────────────────────────────────────

#[derive(Clone)]
struct VaultServer {
    link: Arc<Link>,
    /// The vault's memory index, read when the server started (spec
    /// `agent-memory`, "Memory index at session start").
    memory_index: Option<String>,
    /// The vault's id, as the daemon reported it; `None` from an older daemon.
    vault_id: Option<String>,
}

/// A tool answer: the daemon's JSON as text, or an error result carrying the
/// daemon's message (an unknown page is an error naming the UUID, not a crash).
/// The refusal of `temporary: true` on a tool whose objects cannot be
/// temporary (spec `temporary-objects`); nothing is created.
fn not_temporary(flag: Option<bool>, what: &str) -> Option<Result<CallToolResult, ErrorData>> {
    flag.unwrap_or(false).then(|| {
        answer(Err(RpcError::failed(format!(
            "{what} cannot be temporary, so nothing was created: only page_create, database_create and \
             canvas_create take `temporary`"
        ))))
    })
}

fn answer(result: Result<Value, RpcError>) -> Result<CallToolResult, ErrorData> {
    Ok(match result {
        Ok(value) => {
            let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
            CallToolResult::success(vec![ContentBlock::text(text)])
        }
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e.message)]),
    })
}

#[tool_router]
impl VaultServer {
    fn new(link: Arc<Link>, memory_index: Option<String>, vault_id: Option<String>) -> Self {
        Self { link, memory_index, vault_id }
    }

    #[tool(description = "List what you remember about this vault: every memory as {uuid, title, description, kind}.")]
    async fn memory_list(&self) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::MemoryList { vault: self.vault() }).await)
    }

    #[tool(description = "Read one memory with its markdown body and `version`. Pass that version as `base_version` to memory_update.")]
    async fn memory_read(&self, Parameters(p): Parameters<MemoryParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::MemoryRead { vault: self.vault(), memory: p.memory }).await)
    }

    #[tool(
        description = "Remember something new about this vault or the person: create a memory and get its uuid. \
                       Never waits for approval; in a git vault it is committed on its own. If a memory about the \
                       same thing exists, use memory_update instead of adding a second one. Link the pages, \
                       databases, views or ontologies it is about, and every vault object it mentions, as \
                       `cerbo:///<uuid>`. See the `memory` guide for what is worth remembering."
    )]
    async fn memory_create(&self, Parameters(p): Parameters<MemoryCreateParams>) -> Result<CallToolResult, ErrorData> {
        if let Some(refusal) = not_temporary(p.temporary, "a memory") {
            return refusal;
        }
        answer(
            self.link
                .call(Call::MemoryWrite {
                    vault: self.vault(),
                    memory: None,
                    title: p.title,
                    description: p.description,
                    kind: p.kind,
                    body: p.body,
                    base_version: None,
                })
                .await,
        )
    }

    #[tool(
        description = "Replace a memory as a whole: its title, description, kind and body. Always pass \
                       `base_version`, the `version` from the memory_read your new text is based on: if the memory \
                       changed since, the update is refused with a conflict and the memory is left as it is; read \
                       it again and redo the update. Never waits for approval; in a git vault it is committed on \
                       its own."
    )]
    async fn memory_update(&self, Parameters(p): Parameters<MemoryUpdateParams>) -> Result<CallToolResult, ErrorData> {
        answer(
            self.link
                .call(Call::MemoryWrite {
                    vault: self.vault(),
                    memory: Some(p.memory),
                    title: p.title,
                    description: p.description,
                    kind: p.kind,
                    body: p.body,
                    base_version: p.base_version,
                })
                .await,
        )
    }

    #[tool(description = "Forget a memory that turned out wrong or no longer holds: move it to the vault trash.")]
    async fn memory_delete(&self, Parameters(p): Parameters<MemoryParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::MemoryDelete { vault: self.vault(), memory: p.memory }).await)
    }

    fn vault(&self) -> String {
        self.link.vault.clone()
    }

    #[tool(
        description = "List the stored sessions of this vault, newest first, with their id, agent, title, state \
                       and times. Read one session's history with session_read. Sessions of other agents in this \
                       vault are included; other vaults are not."
    )]
    async fn session_list(&self) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::SessionList { vault: Some(self.vault()) }).await)
    }

    #[tool(
        description = "Read the stored history of one session of this vault, including sessions of other agents: \
                       messages, tool calls, page changes, approvals and outcomes, as {seq, at, body} events. Pass \
                       the last `seq` as `after_seq` to continue and `limit` to cap one answer (default 100, at \
                       most 1000)."
    )]
    async fn session_read(&self, Parameters(p): Parameters<SessionReadParams>) -> Result<CallToolResult, ErrorData> {
        let limit = p.limit.map(|l| l as usize).filter(|l| *l > 0).unwrap_or(100).min(1000);
        answer(self.link.call(Call::SessionEvents { session: p.session, after_seq: p.after_seq, limit }).await)
    }

    #[tool(
        description = "Read a guide for working with this vault. `topic` is `usage` (finding and reading: which \
                       search to use, how to read scores), `management` (changing pages safely, folders, links, \
                       deleting, approvals), `ontology` (types and prefixes, known ontologies, the RDF graph, \
                       SPARQL recipes, creating types) or `memory` (what is worth remembering, the four kinds, \
                       saving and deleting memories). Without a topic you get `usage`. Each guide describes only \
                       the tools you were given. Read the one you need before you start."
    )]
    async fn guide(&self, Parameters(p): Parameters<GuideParams>) -> Result<CallToolResult, ErrorData> {
        let id = p.topic.as_deref().map(str::trim).filter(|t| !t.is_empty()).unwrap_or("usage");
        let Some(topic) = crate::mcp::guide::topic(id) else {
            return Ok(CallToolResult::error(vec![ContentBlock::text(format!(
                "no guide named {id:?}: the topics are {}",
                crate::mcp::guide::ids()
            ))]));
        };
        let (permission, host, git) = self.link.state().await;
        Ok(CallToolResult::success(vec![ContentBlock::text(topic.render(permission.can_write(), host, git))]))
    }

    #[tool(description = "List every page of the vault as {uuid, title, virtualPath}.")]
    async fn page_list(&self) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::PageList { vault: self.vault() }).await)
    }

    #[tool(
        description = "Read one page: its title, markdown content, metadata and `version`. Pass that version as \
                       `base_version` to page_update, so an edit built on this read cannot overwrite a change made \
                       after it. `memories` lists what you remember about this page (the memories that link to it, \
                       as {uuid, title, description, kind}): follow them while you work on it."
    )]
    async fn page_read(&self, Parameters(p): Parameters<PageParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::PageRead { vault: self.vault(), page: p.page }).await)
    }

    #[tool(
        description = "Find pages by their words and by meaning at once: the default search. Use it for exact names \
                       and for descriptions, in any language. Returns {hits: [{uuid, title, score, matched, section?, \
                       snippet?}], note?}: `matched` lists the searches that found a hit (`words`, `meaning`), `section` \
                       the part of a long page that matched best, `score` (0–1) only compares hits of one query. \
                       Without embeddings it returns word matches and a `note` saying so. `type` and `annotated` \
                       filter before `limit`."
    )]
    async fn search_hybrid(&self, Parameters(p): Parameters<SearchParams>) -> Result<CallToolResult, ErrorData> {
        let (query, limit, types, annotated) = p.split();
        answer(self.link.call(Call::SearchHybrid { vault: self.vault(), query, limit, types, annotated }).await)
    }

    #[tool(
        description = "Find pages by their words, ranked by relevance: word forms in Russian and English match, any \
                       word of the query matches, and a title match weighs most. Returns {uuid, title, score, snippet}; \
                       a score only compares hits of one query. Put the whole query in double quotes to find exact \
                       text, such as code, a URL or a `cerbo:///` link. `type` and `annotated` filter before `limit`."
    )]
    async fn search_text(&self, Parameters(p): Parameters<SearchParams>) -> Result<CallToolResult, ErrorData> {
        let (query, limit, types, annotated) = p.split();
        answer(self.link.call(Call::SearchText { vault: self.vault(), query, limit, types, annotated }).await)
    }

    #[tool(
        description = "Find pages by meaning only, in any language. Returns {uuid, title, score, section?}; `section` \
                       names the part of a long page that matched best. `type` and `annotated` filter before `limit`."
    )]
    async fn search_semantic(&self, Parameters(p): Parameters<SearchParams>) -> Result<CallToolResult, ErrorData> {
        let (query, limit, types, annotated) = p.split();
        answer(self.link.call(Call::SearchSemantic { vault: self.vault(), query, limit, types, annotated }).await)
    }

    #[tool(description = "List the pages that link to a page and the views that list it, as {uuid, title, objectType}; objectType is View for a view.")]
    async fn page_backlinks(&self, Parameters(p): Parameters<PageParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::Backlinks { vault: self.vault(), page: p.page }).await)
    }

    #[tool(description = "List the objects a page links to, as {uuid, title}.")]
    async fn page_links(&self, Parameters(p): Parameters<PageParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::OutgoingLinks { vault: self.vault(), page: p.page }).await)
    }

    #[tool(description = "List attachments of one page, or of the whole vault.")]
    async fn attachment_list(&self, Parameters(p): Parameters<AttachmentParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::AttachmentList { vault: self.vault(), page: p.page }).await)
    }

    #[tool(
        description = "Read one attachment: its title, media type, size in bytes, folder and the absolute `path` of \
                       its stored file, which a file tool can read. The file's content is not returned."
    )]
    async fn attachment_read(&self, Parameters(p): Parameters<AttachmentIdParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::AttachmentInfo { vault: self.vault(), attachment: p.attachment }).await)
    }

    #[tool(
        description = "Add a file to the vault as an attachment: from `file`, the path of a file the person sent \
                       with a message or of a file outside the vault, or from `url`, an http(s) address. The source \
                       is copied and kept. Returns the new uuid and `reference`, the markdown to put into a page \
                       so the page shows or links the file. May wait for the user's approval; a file outside \
                       the paths the user allowed always does."
    )]
    async fn attachment_create(
        &self,
        Parameters(p): Parameters<AttachmentCreateParams>,
    ) -> Result<CallToolResult, ErrorData> {
        answer(
            self.link
                .call(Call::AttachmentCreate { vault: self.vault(), file: p.file, url: p.url, title: p.title, path: p.path })
                .await,
        )
    }

    #[tool(
        description = "Change the title of an attachment; its stored file keeps its name, and links to it keep \
                       working. May wait for the user's approval."
    )]
    async fn attachment_rename(
        &self,
        Parameters(p): Parameters<AttachmentRenameParams>,
    ) -> Result<CallToolResult, ErrorData> {
        answer(
            self.link
                .call(Call::AttachmentRename { vault: self.vault(), attachment: p.attachment, title: p.title })
                .await,
        )
    }

    #[tool(description = "Move an attachment to a folder, or to the root without a path. May wait for the user's approval.")]
    async fn attachment_move(&self, Parameters(p): Parameters<AttachmentMoveParams>) -> Result<CallToolResult, ErrorData> {
        answer(
            self.link.call(Call::AttachmentMove { vault: self.vault(), attachment: p.attachment, path: p.path }).await,
        )
    }

    #[tool(
        description = "Delete an attachment by moving it to the vault trash; page_restore puts it back. The pages \
                       that link to it are not edited. May wait for the user's approval."
    )]
    async fn attachment_delete(&self, Parameters(p): Parameters<AttachmentIdParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::AttachmentTrash { vault: self.vault(), attachment: p.attachment }).await)
    }

    #[tool(description = "Run a read-only SPARQL query over the vault's semantic index; returns SPARQL JSON results.")]
    async fn sparql_query(&self, Parameters(p): Parameters<SparqlParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::Sparql { vault: self.vault(), query: p.query }).await)
    }

    #[tool(description = "List the vault's views as {uuid, title, default}; the default view \"All notes\" comes first and cannot be changed. A view is an alternative sidebar tree over the vault's objects.")]
    async fn view_list(&self) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::ViewList { vault: self.vault() }).await)
    }

    #[tool(
        description = "Read a view's tree: folders, objects (a deleted object is marked missing) and the pages each \
                       query node finds. `memories` lists the memories that link to this view ({uuid, title, \
                       description, kind})."
    )]
    async fn view_read(&self, Parameters(p): Parameters<ViewParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::ViewGet { vault: self.vault(), view: p.view }).await)
    }

    #[tool(
        description = "Create a view: an alternative sidebar tree over existing objects, for one task. It does not move \
                       or copy objects. Every object must exist and every query must run, or nothing is created. May \
                       wait for the user's approval."
    )]
    async fn view_create(&self, Parameters(p): Parameters<ViewCreateParams>) -> Result<CallToolResult, ErrorData> {
        if let Some(refusal) = not_temporary(p.temporary, "a view") {
            return refusal;
        }
        let call = view_nodes(p.nodes).map(|nodes| Call::ViewCreate { vault: self.vault(), title: p.title, nodes });
        match call {
            Ok(call) => answer(self.link.call(call).await),
            Err(e) => answer(Err(e)),
        }
    }

    #[tool(
        description = "Replace a view's whole tree, and its title when given. Read the view first and send the full tree. \
                       May wait for the user's approval."
    )]
    async fn view_update(&self, Parameters(p): Parameters<ViewUpdateParams>) -> Result<CallToolResult, ErrorData> {
        let call = view_nodes(p.nodes)
            .map(|nodes| Call::ViewUpdate { vault: self.vault(), view: p.view, title: p.title, nodes });
        match call {
            Ok(call) => answer(self.link.call(call).await),
            Err(e) => answer(Err(e)),
        }
    }

    #[tool(description = "Delete a view by moving it to the vault trash; its objects are not touched. May wait for the user's approval.")]
    async fn view_delete(&self, Parameters(p): Parameters<ViewParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::ViewDelete { vault: self.vault(), view: p.view }).await)
    }

    #[tool(
        description = "List the vault's databases (tables of rows) as {uuid, title, virtualPath, tables}. Databases \
                       are not pages: page_list and the page tools do not show their rows."
    )]
    async fn database_list(&self) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::DatabaseList { vault: self.vault() }).await)
    }

    #[tool(
        description = "Read one database: its title and each table with its `class` (what a row is, when set), its \
                       columns ({name, type, ref} and, where set, `multiple`, `unit`, `unit_iri`, `property`, `class` \
                       and `options` [{value, iri?}], as written in the schema), the id of each row (`ids`) and the \
                       rows (`rows`, cells in column order; a multiple cell holds one value per line). Use the row \
                       ids with database_edit. `warnings` lists names that do not resolve to an IRI. `memories` lists the memories that link to this database ({uuid, title, \
                       description, kind}): follow them while you work on it."
    )]
    async fn database_read(&self, Parameters(p): Parameters<DatabaseParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::DatabaseRead { vault: self.vault(), database: p.database }).await)
    }

    #[tool(
        description = "Create a database with one table \"Table\" and one column \"Name\". Returns its uuid; add \
                       columns and rows with database_edit. May wait for the user's approval. With \
                       `temporary: true` it is a temporary database for a detailed report: opened for the person at \
                       once, never waiting for approval, not part of the vault."
    )]
    async fn database_create(
        &self,
        Parameters(p): Parameters<DatabaseCreateParams>,
    ) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::DatabaseCreate {
            vault: self.vault(),
            title: p.title,
            path: p.path,
            temporary: p.temporary.unwrap_or(false),
        }).await)
    }

    #[tool(
        description = "Apply one edit to a database: a table, a column, its meaning or a row (see `edit`). Rows are \
                       addressed by their id from database_read; a cell must fit its column's type or nothing is \
                       written. Rows and columns with a meaning are part of the vault graph, so sparql_query finds \
                       them. Returns \
                       the database after the edit and, for addRow, the new row's `rowId`. May wait for the user's \
                       approval."
    )]
    async fn database_edit(&self, Parameters(p): Parameters<DatabaseEditParams>) -> Result<CallToolResult, ErrorData> {
        let edit = match serde_json::from_value(Value::Object(p.edit)) {
            Ok(edit) => edit,
            Err(e) => return answer(Err(RpcError::failed(format!("not a database edit: {e}")))),
        };
        answer(self.link.call(Call::DatabaseEdit { vault: self.vault(), database: p.database, edit }).await)
    }

    #[tool(
        description = "List the vault's canvases (boards of cards and arrows, JSON Canvas) as {uuid, title, \
                       virtualPath, nodes, edges}, the last two counts. Canvases are not pages: page_list does not \
                       show their cards."
    )]
    async fn canvas_list(&self) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::CanvasList { vault: self.vault() }).await)
    }

    #[tool(
        description = "Read one canvas: its title, `version`, `nodes` (cards: text, file, link, group, with \
                       position and size) and `edges` (arrows between cards, with optional label), as JSON Canvas. \
                       A `file` card names a vault object as `file: cerbo:///<uuid>`; it comes back with that \
                       object's `objectTitle`, which is looked up for you and is not stored (leave it out of \
                       edits). Pass `version` as `base_version` to canvas_edit. `memories` lists the memories that \
                       link to this canvas ({uuid, title, description, kind}). Refused for an object that is not a \
                       canvas."
    )]
    async fn canvas_read(&self, Parameters(p): Parameters<CanvasParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::CanvasRead { vault: self.vault(), canvas: p.canvas }).await)
    }

    #[tool(
        description = "Create an empty canvas, in an optional folder `path`. Returns its uuid; add cards and \
                       arrows with canvas_edit. May wait for the user's approval. With `temporary: true` it is a \
                       temporary canvas for a detailed report: opened for the person at once, never waiting for \
                       approval, not part of the vault."
    )]
    async fn canvas_create(&self, Parameters(p): Parameters<CanvasCreateParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::CanvasCreate {
            vault: self.vault(),
            title: p.title,
            path: p.path,
            temporary: p.temporary.unwrap_or(false),
        }).await)
    }

    #[tool(
        description = "Change a canvas with a list of operations (see `operations`), applied together or not at \
                       all: if one fails, the error names it (operations[i]) and the canvas is unchanged. An edge \
                       labelled with a prefixed name (`schema:author`) or <IRI> between two `file` cards becomes a \
                       triple between their objects in the vault graph. Returns the canvas after the edit, the ids \
                       the operations `added` in order, and the `nodes` and `edges` counts. May wait for the \
                       user's approval."
    )]
    async fn canvas_edit(&self, Parameters(p): Parameters<CanvasEditParams>) -> Result<CallToolResult, ErrorData> {
        let mut operations = Vec::with_capacity(p.operations.len());
        for (i, op) in p.operations.into_iter().enumerate() {
            match serde_json::from_value(Value::Object(op)) {
                Ok(op) => operations.push(op),
                Err(e) => return answer(Err(RpcError::failed(format!("operations[{i}] is not a canvas operation: {e}")))),
            }
        }
        answer(
            self.link
                .call(Call::CanvasEdit {
                    vault: self.vault(),
                    canvas: p.canvas,
                    operations,
                    base_version: p.base_version,
                })
                .await,
        )
    }

    #[tool(
        description = "List a directory outside the vault. A path the user did not allow waits for the user's \
                       approval; some places are never available."
    )]
    async fn host_list(&self, Parameters(p): Parameters<HostListParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::HostList { vault: self.vault(), path: p.path }).await)
    }

    #[tool(
        description = "Read a text file outside the vault, in chunks: pass `next_offset` as `offset` to continue. \
                       A path the user did not allow waits for the user's approval; some places are never available."
    )]
    async fn host_read(&self, Parameters(p): Parameters<HostReadParams>) -> Result<CallToolResult, ErrorData> {
        answer(
            self.link
                .call(Call::HostRead { vault: self.vault(), path: p.path, offset: p.offset.unwrap_or(0), limit: p.limit })
                .await,
        )
    }

    #[tool(
        description = "Create or replace a text file outside the vault. Allowed only under a path the user opened for \
                       writing; any other path waits for the user's approval. The call may wait. Files inside the \
                       vault are changed with the page tools, not with this."
    )]
    async fn host_write(&self, Parameters(p): Parameters<HostWriteParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::HostWrite { vault: self.vault(), path: p.path, content: p.content }).await)
    }

    #[tool(
        description = "List the prefixes you can use in annotations `[Text]{prefix:Type}`: built-in ones such as \
                       `schema` and `foaf`, and the vault's own, with `vaultOwned` marking the vocabularies that \
                       accept new types."
    )]
    async fn ontology_list(&self) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::OntologyList { vault: self.vault() }).await)
    }

    #[tool(
        description = "List the types and properties a vocabulary declares, with labels, descriptions and parent \
                       types. Check this before creating a type. A prefix with no ontology object (such as `owl`) declares \
                       nothing here, but any name of a built-in vocabulary still works in an annotation. `memories` lists the memories that link \
                       to the vault's ontology of this prefix ({uuid, title, description, kind})."
    )]
    async fn ontology_read(&self, Parameters(p): Parameters<OntologyTypesParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::OntologyTypes { vault: self.vault(), prefix: p.prefix }).await)
    }

    #[tool(
        description = "Say whether the vault's semantic index (the RDF graph SPARQL and search use) is built, usable \
                       and current. `pages` and `embeddedPages` count pages (memories apart, in `embeddedMemories`); \
                       `stalePages` are pages changed since their last embedding, which the next search by meaning \
                       embeds again; `graphStale` says the graph must be rebuilt; `stale` is true when either holds. \
                       `wordIndex` is `current`, `stale` or `missing`."
    )]
    async fn index_status(&self) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::IndexStatus { vault: self.vault() }).await)
    }

    #[tool(
        description = "Rebuild the semantic index from the vault's files (without embeddings). Use it when \
                       index_status says graphStale or unusable, or when SPARQL results miss pages you know exist. May \
                       take a while."
    )]
    async fn index_rebuild(&self) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::IndexRebuild { vault: self.vault() }).await)
    }

    #[tool(
        description = "Fetch an ontology file from an http(s) address and store it as an Ontology object, optionally \
                       registering a prefix for it. May wait for the user's approval. Imported ontologies cannot be extended with \
                       ontology_add_type."
    )]
    async fn ontology_import(&self, Parameters(p): Parameters<OntologyImportParams>) -> Result<CallToolResult, ErrorData> {
        answer(
            self.link
                .call(Call::OntologyImport { vault: self.vault(), url: p.url, prefix: p.prefix, namespace: p.namespace })
                .await,
        )
    }

    #[tool(description = "List the objects in the vault trash (pages, databases, canvases, views, memories and the rest), newest first, as {uuid, kind, title, deleted, entry}.")]
    async fn trash_list(&self) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::TrashList { vault: self.vault() }).await)
    }

    #[tool(
        description = "Put an object (a page, database, canvas, view or memory) back from the trash (the newest \
                       entry of that UUID). Refused when an object with the UUID exists. May wait for the user's approval."
    )]
    async fn page_restore(&self, Parameters(p): Parameters<PageParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::PageRestore { vault: self.vault(), page: p.page }).await)
    }

    #[tool(
        description = "Create a vocabulary owned by this vault, with a new prefix, to hold types of your own. \
                       Returns its prefix and namespace. May wait for the user's approval."
    )]
    async fn ontology_create(&self, Parameters(p): Parameters<OntologyCreateParams>) -> Result<CallToolResult, ErrorData> {
        if let Some(refusal) = not_temporary(p.temporary, "an ontology") {
            return refusal;
        }
        answer(self.link.call(Call::OntologyCreate { vault: self.vault(), prefix: p.prefix, title: p.title }).await)
    }

    #[tool(
        description = "Add a type to a vocabulary owned by this vault (not to `schema`, `foaf` or imported ones). \
                       Adding a type that exists changes nothing and returns it. Afterwards `[Text]{prefix:Name}` \
                       works. May wait for the user's approval."
    )]
    async fn ontology_add_type(&self, Parameters(p): Parameters<OntologyAddTypeParams>) -> Result<CallToolResult, ErrorData> {
        answer(
            self.link
                .call(Call::OntologyAddType {
                    vault: self.vault(),
                    prefix: p.prefix,
                    name: p.name,
                    label: p.label,
                    comment: p.comment,
                    parent: p.parent,
                })
                .await,
        )
    }

    #[tool(description = "Create a page. Returns its UUID. May wait for the user's approval. With `temporary: true` it is \
                           a temporary page for a detailed report: opened for the person at once, never waiting for \
                           approval, not part of the vault.")]
    async fn page_create(&self, Parameters(p): Parameters<CreateParams>) -> Result<CallToolResult, ErrorData> {
        answer(
            self.link
                .call(Call::PageCreate {
                    vault: self.vault(),
                    title: p.title,
                    content: p.content,
                    path: p.path,
                    temporary: p.temporary.unwrap_or(false),
                })
                .await,
        )
    }

    #[tool(
        description = "Replace the whole markdown of a page. Always pass `base_version`, the `version` from the \
                       page_read call your new text is based on: if the page changed since, the edit is refused with \
                       a conflict and the page is left as it is; read it again and redo the edit. Without it the \
                       edit overwrites whatever the page holds. May wait for the user's approval."
    )]
    async fn page_update(&self, Parameters(p): Parameters<EditParams>) -> Result<CallToolResult, ErrorData> {
        answer(
            self.link
                .call(Call::PageEdit {
                    vault: self.vault(),
                    page: p.page,
                    content: p.content,
                    base_version: p.base_version,
                })
                .await,
        )
    }

    #[tool(description = "Change the title of a page. May wait for the user's approval.")]
    async fn page_rename(&self, Parameters(p): Parameters<RenameParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::PageRename { vault: self.vault(), page: p.page, title: p.title }).await)
    }

    #[tool(description = "Move a page to a folder, or to the root without a path. May wait for the user's approval.")]
    async fn page_move(&self, Parameters(p): Parameters<MoveParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::PageMove { vault: self.vault(), page: p.page, path: p.path }).await)
    }

    #[tool(description = "Delete a page by moving it to the vault trash, where the user can recover it. May wait for the user's approval.")]
    async fn page_delete(&self, Parameters(p): Parameters<PageParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::PageTrash { vault: self.vault(), page: p.page }).await)
    }

    #[tool(
        description = "Show the vault's uncommitted changes as objects (pages, attachments, views) with what \
                       changed in each, commits ahead of and behind the remote as last fetched, and when it was \
                       last fetched. Takes no arguments."
    )]
    async fn git_status(&self, Parameters(_): Parameters<NoParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::GitStatus { vault: self.vault() }).await)
    }

    #[tool(
        description = "List commits newest first with subject, body and parsed Cerbo trailers (objects and their \
                       changes, trigger, resolved conflicts, co-authors). With `object`, only the commits that \
                       changed that page or object, each with its `changes`."
    )]
    async fn git_log(&self, Parameters(p): Parameters<GitLogParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::GitLog { vault: self.vault(), object: p.object, limit: p.limit }).await)
    }

    #[tool(
        description = "Show one commit: its message, the objects it changed and the text diff of each changed \
                       page, labelled by page title. `commit` is an id from git_log; omit it for the latest."
    )]
    async fn git_show(&self, Parameters(p): Parameters<GitShowParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::GitShow { vault: self.vault(), commit: p.commit }).await)
    }

    #[tool(
        description = "Commit every uncommitted change of the vault. Cerbo writes the subject and trailers; you \
                       give the `body`. Returns the commit id and subject, or `committed: false` when there was \
                       nothing to commit. May wait for the user's approval, which shows the full message."
    )]
    async fn git_commit(&self, Parameters(p): Parameters<GitCommitParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::GitCommit { vault: self.vault(), body: Some(p.body), exit: false, expected: None, deadline_ms: None }).await)
    }

    #[tool(
        description = "Sync the vault with its remote: fetch, merge the remote's commits, and push the local ones. \
                       Refused while there are uncommitted changes: commit them with git_commit first. Takes no \
                       arguments. If the merge stops on conflicts, the result lists each one with its kind and the \
                       base, local and remote texts: resolve each with git_resolve, then call git_sync again to \
                       make the merge commit and push. The push may wait for the user's approval."
    )]
    async fn git_sync(&self, Parameters(_): Parameters<NoParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::GitSync { vault: self.vault(), merge_only: false, start: None, auth: None, ssh: None }).await)
    }

    #[tool(
        description = "Resolve a conflict that git_sync reported: `resolution` `ours` (keep the local side) or \
                       `theirs` (take the remote side), or, for a text conflict, `content` with the whole merged \
                       page text. Recorded in the merge commit as resolved by you. Returns the conflicts still \
                       open; when none is left, call git_sync. May wait for the user's approval, which shows the \
                       result against both sides."
    )]
    async fn git_resolve(&self, Parameters(p): Parameters<GitResolveParams>) -> Result<CallToolResult, ErrorData> {
        let kind = match p.kind.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
            None => None,
            Some(text) => match serde_json::from_value::<cerbo_core::git::ConflictKind>(Value::String(text.to_string())) {
                Ok(kind) => Some(kind),
                Err(_) => {
                    return Ok(CallToolResult::error(vec![ContentBlock::text(format!(
                        "invalid argument for git_resolve: kind {text:?} is not text, title, property or deleted"
                    ))]));
                }
            },
        };
        let resolution = p.resolution.map(|r| r.trim().to_ascii_lowercase()).filter(|r| !r.is_empty());
        answer(
            self.link
                .call(Call::GitResolve { vault: self.vault(), object: p.object, resolution, content: p.content, kind })
                .await,
        )
    }

    #[tool(description = "Append a link to page `to` at the end of page `from`. May wait for the user's approval.")]
    async fn page_add_link(&self, Parameters(p): Parameters<LinkParams>) -> Result<CallToolResult, ErrorData> {
        answer(self.link.call(Call::LinkAdd { vault: self.vault(), from: p.from, to: p.to }).await)
    }
}

#[tool_handler]
impl ServerHandler for VaultServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().enable_tool_list_changed().enable_resources().build())
            .with_server_info(rmcp::model::Implementation::new("cerbo", SERVER_VERSION))
            .with_instructions(instructions(self.memory_index.as_deref(), self.vault_id.as_deref()))
    }

    /// The agent's name for the change log and approval prompts is the MCP
    /// client's own name, unless `--name` was given.
    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        {
            let mut name = self.link.name.lock().unwrap_or_else(|e| e.into_inner());
            if name.is_none() {
                *name = Some(request.client_info.name.clone());
            }
        }
        context.peer.set_peer_info(request.clone());
        self.negotiate_initialize(&request)
    }

    /// Write tools are listed only while the vault allows the agent to change
    /// it. The daemon enforces this on every write regardless.
    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let mut router = Self::tool_router();
        let (permission, host, git) = self.link.state().await;
        if !git {
            for name in GIT_TOOLS {
                router.disable_route(name);
            }
        }
        if !permission.can_write() {
            for name in WRITE_TOOLS {
                router.disable_route(name);
            }
        }
        if !host {
            for name in HOST_TOOLS {
                router.disable_route(name);
            }
        }
        Ok(ListToolsResult {
            tools: router.list_all(),
            ..Default::default()
        })
    }

    /// The guides as resources, for clients that show or attach resources.
    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let resources = crate::mcp::guide::TOPICS
            .iter()
            .map(|t| {
                Resource::new(crate::mcp::guide::uri(t), format!("guide-{}", t.id))
                    .with_title(t.title)
                    .with_description(t.about)
                    .with_mime_type("text/markdown")
            })
            .collect();
        Ok(ListResourcesResult::with_all_items(resources))
    }

    /// A guide, rendered for what this session may do, like the guide tool.
    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let Some(topic) = crate::mcp::guide::topic_of_uri(&request.uri) else {
            return Err(ErrorData::resource_not_found(format!("no such resource: {}", request.uri), None));
        };
        let (permission, host, git) = self.link.state().await;
        let text = topic.render(permission.can_write(), host, git);
        Ok(ReadResourceResult::new(vec![
            ResourceContents::text(text, request.uri.clone()).with_mime_type("text/markdown"),
        ])
        .into())
    }

    /// Tell the client when the user changes the vault's permission, so the
    /// tool list is read again. This is the `initialize` lifecycle; clients
    /// on the stateless one (protocol 2026-07-28, opened with
    /// `server/discover`) never send `initialized` and use `listen` instead.
    async fn on_initialized(&self, context: NotificationContext<RoleServer>) {
        let link = Arc::clone(&self.link);
        let peer = context.peer.clone();
        tokio::spawn(watch_tool_list(link, move || {
            let peer = peer.clone();
            async move { peer.notify_tool_list_changed().await.is_ok() }
        }));
    }

    /// Only tool list changes are offered on `subscriptions/listen`.
    fn accepted_subscription_filter(&self, _requested: &SubscriptionFilter) -> Option<SubscriptionFilter> {
        Some(SubscriptionFilter::builder().tools_list_changed().build())
    }

    /// The stateless lifecycle's way to hear of tool list changes: the same
    /// watch as `on_initialized`, for as long as the subscription is open.
    async fn listen(&self, context: SubscriptionContext) -> Result<(), ErrorData> {
        if context.accepted().tools_list_changed != Some(true) {
            context.cancelled().await;
            return Ok(());
        }
        let sink = context.sink().clone();
        let watch = watch_tool_list(Arc::clone(&self.link), move || {
            let sink = sink.clone();
            async move { sink.notify_tool_list_changed().await.is_ok() }
        });
        tokio::select! {
            () = context.cancelled() => {}
            () = watch => {}
        }
        Ok(())
    }
}

/// Poll the vault's permission and host access, and call `notify` each time
/// the tool list they decide changes. Returns when `notify` fails (the client
/// is gone or the subscription closed).
async fn watch_tool_list<F, Fut>(link: Arc<Link>, notify: F)
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let mut last = link.state().await;
    loop {
        tokio::time::sleep(PERMISSION_POLL).await;
        let now = link.state().await;
        let changed = now.0.can_write() != last.0.can_write() || now.1 != last.1 || now.2 != last.2;
        if changed && !notify().await {
            return;
        }
        last = now;
    }
}

/// The names of every tool the server can offer, whatever the permissions.
#[cfg(test)]
pub(crate) fn tool_names() -> Vec<String> {
    VaultServer::tool_router().list_all().into_iter().map(|t| t.name.to_string()).collect()
}

/// Run the server until the client closes stdin.
/// The socket to use instead of the user's daemon: `--socket`, else a
/// non-empty `CERBO_SOCKET`.
/// The server instructions: what the tools are for, where the guides are,
/// and the vault's memory index.
fn instructions(memory_index: Option<&str>, vault_id: Option<&str>) -> String {
    let memory = match memory_index {
        Some(index) => format!(
            "\n\nWhat you remember about this vault (title — description (uuid), by kind; read a body with \
             memory_read, keep them current with memory_create, memory_update and memory_delete):\n{index}"
        ),
        None => "\n\nYou remember nothing about this vault yet.".to_string(),
    };
    format!("{INSTRUCTIONS} {} {}{memory}", links(vault_id), crate::mcp::guide::SUMMARY)
}

/// How to link what a reply names: absolute `cerbo://<vault>/<uuid>` links
/// open from any application that hands `cerbo:` links to Cerbo (spec
/// `desktop-agent-panel`); without the vault's id (an older daemon), the
/// vault-local form, which only Cerbo's own agent panel opens.
fn links(vault_id: Option<&str>) -> String {
    let (form, id) = match vault_id {
        Some(id) => (format!("cerbo://{id}/<uuid>"), format!("This vault's id is {id}. ")),
        None => ("cerbo:///<uuid>".to_string(), String::new()),
    };
    format!(
        "{id}When a reply names a page, attachment, view or vocabulary of the vault, link it as [title]({form}) with the \
         UUID from a tool result (never invented): the user opens it in Cerbo with a click, also from outside Cerbo. In \
         page text keep the short form [title](cerbo:///<uuid>). A cerbo:// link in the person's message names an object \
         of the vault: read it with page_read when you need it."
    )
}

pub fn socket_override(flag: Option<std::path::PathBuf>, env: Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    flag.or_else(|| env.filter(|v| !v.is_empty()).map(std::path::PathBuf::from))
}

/// `cerbo mcp`: serve the vault's tools over stdio until the client closes it.
pub async fn run(
    ctx: &CerboContext,
    vault: String,
    name: Option<String>,
    socket: Option<std::path::PathBuf>,
) -> Result<(), String> {
    let socket = socket_override(socket, std::env::var_os("CERBO_SOCKET"));
    let (stdin, stdout) = stdio();
    serve_on(ctx, vault, name, socket, stdin, stdout).await
}

/// Serve the vault's tools over any byte stream (Agilo in-process on Android
/// reads and writes an in-memory pipe), until the client closes it.
pub async fn serve_on<R, W>(
    ctx: &CerboContext,
    vault: String,
    name: Option<String>,
    socket: Option<std::path::PathBuf>,
    reader: R,
    writer: W,
) -> Result<(), String>
where
    R: tokio::io::AsyncRead + Send + Unpin + 'static,
    W: tokio::io::AsyncWrite + Send + Unpin + 'static,
{
    let paths = DaemonPaths::for_user(&ctx.cache_dir);
    let mut link = Link::new(paths, vault.clone(), name);
    link.socket = socket;
    let link = Arc::new(link);

    // Start the daemon now, and refuse a vault it does not serve, so a wrong
    // `--vault` fails at once with a message instead of at the first tool call.
    let probe = Arc::clone(&link);
    let outcome = tokio::task::spawn_blocking(move || {
        let mut client = probe.take()?;
        let answer = client.call(Call::Permission { vault: probe.vault.clone() });
        probe.give_back(client);
        answer
    })
    .await
    .map_err(|e| e.to_string())?;
    let vault_id = match outcome {
        Ok(answer) => answer["vault"].as_str().map(str::to_string),
        Err(e) => {
            return Err(if e.code == CODE_UNKNOWN_VAULT {
                format!("the vault {vault:?} is not registered: add it with `cerbo vault add <name> <path>` (see `cerbo vault list`)")
            } else {
                e.message
            })
        }
    };

    // The memory index is read once, at the start of the session: a memory
    // written during it is in the next session's index.
    let memories = Arc::clone(&link);
    let memory_index = tokio::task::spawn_blocking(move || memories.run(Call::MemoryList { vault: memories.vault.clone() }))
        .await
        .ok()
        .and_then(Result::ok)
        .and_then(|list| serde_json::from_value::<Vec<cerbo_core::memory::MemoryEntry>>(list).ok())
        .and_then(|entries| cerbo_core::memory::memory_index(&entries, cerbo_core::memory::INDEX_LIMIT));
    let service = VaultServer::new(link, memory_index, vault_id).serve((reader, writer)).await.map_err(|e| format!("cannot start the MCP server: {e}"))?;
    service.waiting().await.map_err(|e| format!("the MCP server stopped: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_beats_the_environment_and_empty_means_unset() {
        use std::ffi::OsString;
        use std::path::PathBuf;
        let env = Some(OsString::from("/env.sock"));
        assert_eq!(socket_override(Some("/flag.sock".into()), env.clone()), Some(PathBuf::from("/flag.sock")));
        assert_eq!(socket_override(None, env), Some(PathBuf::from("/env.sock")));
        assert_eq!(socket_override(None, Some(OsString::new())), None);
        assert_eq!(socket_override(None, None), None);
    }

    #[test]
    fn a_socket_override_never_starts_a_daemon() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = DaemonPaths::in_dir(tmp.path().join("run"));
        let mut link = Link::new(paths.clone(), "notes".into(), None);
        link.socket = Some(tmp.path().join("missing.sock"));
        let err = link.take().err().expect("no socket, no connection");
        assert!(err.message.contains("session socket"), "{}", err.message);
        assert!(!paths.dir.exists(), "no daemon directory was created");
    }

    #[test]
    fn replies_link_with_the_vault_id_when_the_daemon_gives_it() {
        let id = "00000000-0000-4000-8000-000000000137";
        let text = instructions(None, Some(id));
        assert!(text.contains(&format!("This vault's id is {id}.")), "{text}");
        assert!(text.contains(&format!("[title](cerbo://{id}/<uuid>)")), "{text}");
        assert!(text.contains("page text keep the short form [title](cerbo:///<uuid>)"), "{text}");
        let old = instructions(None, None);
        assert!(old.contains("link it as [title](cerbo:///<uuid>)"), "{old}");
        assert!(!old.contains("vault's id"), "{old}");
    }

    #[test]
    fn the_instructions_say_to_put_a_detailed_report_into_a_temporary_object() {
        let text = instructions(None, None);
        assert!(text.contains("detailed report"), "{text}");
        assert!(text.contains("`temporary: true`"), "{text}");
        assert!(text.contains("a short summary and a link"), "{text}");
        for tool in ["page_create", "database_create", "canvas_create"] {
            assert!(text.contains(tool), "{tool} is not named: {text}");
        }
    }

    #[test]
    fn only_pages_databases_and_canvases_take_temporary() {
        assert!(not_temporary(None, "a view").is_none());
        assert!(not_temporary(Some(false), "a view").is_none());
        let refused = not_temporary(Some(true), "a memory").unwrap().unwrap();
        assert_eq!(refused.is_error, Some(true));
        let said = serde_json::to_string(&refused.content).unwrap();
        assert!(said.contains("a memory cannot be temporary, so nothing was created"), "{said}");
        // The three create tools that take it say so in their schema.
        let tools = VaultServer::tool_router().list_all();
        let takes = |name: &str| {
            let tool = tools.iter().find(|t| t.name == name).unwrap();
            serde_json::to_string(&tool.input_schema).unwrap().contains("temporary object")
        };
        for name in ["page_create", "database_create", "canvas_create"] {
            assert!(takes(name), "{name} does not describe `temporary`");
        }
        for name in ["memory_create", "view_create", "ontology_create"] {
            assert!(!takes(name), "{name} must not offer `temporary`");
        }
    }

    #[test]
    fn a_write_waits_past_the_approval_deadline() {
        // The plain call limit is 60 s; an approval may take 10 minutes.
        assert!(write_wait(None) > Duration::from_secs(DEFAULT_APPROVAL_SECS));
        assert_eq!(write_wait(Some(137)), Duration::from_secs(137) + APPROVAL_MARGIN);
        assert!(write_wait(Some(1)) > Duration::from_secs(1));
        assert!(write_wait(Some(3600)) >= Duration::from_secs(3600 + 1));
    }

    #[test]
    fn a_sync_waits_past_its_network_steps() {
        // A git_sync's fetch and push run outside the approval window, so its
        // wait is not bounded by the approval limit and margin.
        let sync = Call::GitSync { vault: "v".into(), merge_only: false, start: None, auth: None, ssh: None };
        assert_eq!(call_wait(&sync, Some(137)), SYNC_WAIT);
        assert!(call_wait(&sync, Some(137)) > write_wait(Some(137)) * 1000);
        let commit = Call::GitCommit { vault: "v".into(), body: None, exit: false, expected: None, deadline_ms: None };
        assert_eq!(call_wait(&commit, Some(137)), write_wait(Some(137)));
    }

    use cerbo_core::rpc::{Request, ServerMessage, CODE_CLIENT_TIMEOUT as TIMEOUT, PROTOCOL_VERSION};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    /// A daemon that answers the permission query at once (approval limit 1 s)
    /// but takes `slow` to answer anything else.
    fn slow_daemon(paths: &DaemonPaths, slow: Duration) {
        paths.prepare_dir().unwrap();
        let listener = UnixListener::bind(&paths.socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut out = stream;
                    let mut line = String::new();
                    let _ = reader.read_line(&mut line); // the hello
                    let welcome =
                        ServerMessage::Welcome { protocol: PROTOCOL_VERSION, daemon_version: "test".into(), pid: 137 };
                    let _ = writeln!(out, "{}", serde_json::to_string(&welcome).unwrap());
                    loop {
                        line.clear();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        let Ok(request) = serde_json::from_str::<Request>(line.trim_end()) else { continue };
                        let result = match request.call {
                            Call::Permission { .. } => serde_json::json!({ "permission": "approve", "approval_timeout_secs": 1 }),
                            _ => {
                                std::thread::sleep(slow);
                                serde_json::json!({ "uuid": "answered late" })
                            }
                        };
                        let _ = writeln!(out, "{}", serde_json::to_string(&ServerMessage::ok(request.id, result)).unwrap());
                    }
                });
            }
        });
    }

    fn link_with_short_default(paths: DaemonPaths) -> Link {
        let mut link = Link::new(paths, "notes".into(), Some("test".into()));
        link.default_timeout = Some(Duration::from_millis(100));
        link
    }

    #[test]
    fn link_run_waits_for_a_write_past_the_plain_call_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = DaemonPaths::in_dir(tmp.path().join("run"));
        slow_daemon(&paths, Duration::from_millis(500));
        let link = link_with_short_default(paths);
        let edit = Call::PageEdit {
            vault: "notes".into(),
            page: "p".into(),
            content: "c".into(),
            base_version: None,
        };

        // The answer comes after the plain call limit (100 ms here) and long
        // before the approval deadline (1 s + margin): a write must wait for it.
        // With a plain `client.call` this would be a client timeout.
        let answer = link.run(edit).expect("a write waits for the approval deadline, not the plain call limit");
        assert_eq!(answer["uuid"], "answered late");

        // Control: the injected limit is really in force for everything else,
        // so the test above can tell the two apart.
        let err = link.run(Call::PageRead { vault: "notes".into(), page: "p".into() }).unwrap_err();
        assert_eq!(err.code, TIMEOUT);
    }

    #[test]
    fn the_timeout_message_does_not_promise_the_change_was_not_applied() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = DaemonPaths::in_dir(tmp.path().join("run"));
        slow_daemon(&paths, Duration::from_millis(500));
        let link = link_with_short_default(paths);

        let err: RpcError = link.run(Call::PageRead { vault: "notes".into(), page: "p".into() }).unwrap_err();
        assert_eq!(err.code, TIMEOUT);
        assert!(!err.message.contains("cancelled and not applied"), "{}", err.message);
        assert!(err.message.contains("may still have gone through"), "{}", err.message);
        assert!(err.message.contains("Read the page again"), "{}", err.message);
    }

    /// A daemon that answers only the permission query: `auto` while `write`
    /// is set, else `read`. `asked` counts the queries.
    fn permission_daemon(
        paths: &DaemonPaths,
        write: Arc<std::sync::atomic::AtomicBool>,
        asked: Arc<std::sync::atomic::AtomicUsize>,
    ) {
        paths.prepare_dir().unwrap();
        let listener = UnixListener::bind(&paths.socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let write = Arc::clone(&write);
                let asked = Arc::clone(&asked);
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut out = stream;
                    let mut line = String::new();
                    let _ = reader.read_line(&mut line); // the hello
                    let welcome =
                        ServerMessage::Welcome { protocol: PROTOCOL_VERSION, daemon_version: "test".into(), pid: 137 };
                    let _ = writeln!(out, "{}", serde_json::to_string(&welcome).unwrap());
                    loop {
                        line.clear();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        let Ok(request) = serde_json::from_str::<Request>(line.trim_end()) else { continue };
                        asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        let level = if write.load(std::sync::atomic::Ordering::SeqCst) { "auto" } else { "read" };
                        let result = serde_json::json!({ "permission": level, "approval_timeout_secs": 1, "host": false });
                        let _ = writeln!(out, "{}", serde_json::to_string(&ServerMessage::ok(request.id, result)).unwrap());
                    }
                });
            }
        });
    }

    /// Claude Code opens the stateless lifecycle (protocol 2026-07-28): no
    /// `initialize`, so no `initialized`, and tool list changes arrive only on
    /// a `subscriptions/listen` request. A permission change during the session
    /// must reach it there, or the agent keeps the read-only tool list.
    #[tokio::test]
    async fn a_permission_change_reaches_a_stateless_client_through_its_subscription() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

        let tmp = tempfile::tempdir().unwrap();
        let paths = DaemonPaths::in_dir(tmp.path().join("run"));
        let write = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        permission_daemon(&paths, Arc::clone(&write), Arc::clone(&asked));
        let link = Arc::new(Link::new(paths, "notes".into(), Some("test".into())));

        let (client_side, server_side) = tokio::io::duplex(64 * 1024);
        let (server_read, server_write) = tokio::io::split(server_side);
        tokio::spawn(async move {
            if let Ok(service) = VaultServer::new(link, None, None).serve((server_read, server_write)).await {
                let _ = service.waiting().await;
            }
        });
        let (client_read, mut client_write) = tokio::io::split(client_side);
        let mut lines = tokio::io::BufReader::new(client_read).lines();

        let listen = serde_json::json!({
            "jsonrpc": "2.0",
            "id": "watch-137",
            "method": "subscriptions/listen",
            "params": {
                "_meta": {
                    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                    "io.modelcontextprotocol/clientCapabilities": {}
                },
                "notifications": { "toolsListChanged": true }
            }
        });
        client_write.write_all(format!("{listen}\n").as_bytes()).await.unwrap();

        // Read lines until one has `method`, failing after a few seconds.
        async fn next_method(lines: &mut tokio::io::Lines<impl tokio::io::AsyncBufRead + Unpin>) -> Value {
            loop {
                let line = tokio::time::timeout(Duration::from_secs(5), lines.next_line())
                    .await
                    .expect("the server said nothing in time")
                    .unwrap()
                    .expect("the server closed the stream");
                let message: Value = serde_json::from_str(&line).unwrap();
                assert!(message.get("error").is_none(), "{message}");
                if message.get("method").is_some() {
                    return message;
                }
            }
        }

        let ack = next_method(&mut lines).await;
        assert_eq!(ack["method"], "notifications/subscriptions/acknowledged", "{ack}");
        assert_eq!(ack["params"]["notifications"]["toolsListChanged"], true, "{ack}");

        // The user lets the agent change the vault, once the watch has read
        // the level it starts from (`read`).
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while asked.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            assert!(std::time::Instant::now() < deadline, "the watch never asked for the permission");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        write.store(true, std::sync::atomic::Ordering::SeqCst);
        let changed = next_method(&mut lines).await;
        assert_eq!(changed["method"], "notifications/tools/list_changed", "{changed}");
        assert_eq!(changed["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"], "watch-137", "{changed}");
    }
}
