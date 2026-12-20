use crate::get_vault_ctx;
use crate::semantic::IndexGate;
use cerbo_core::semantic::{BacklinkEntry, IndexOptions, SemanticError, SemanticIndex};
use cerbo_core::object::{ObjectMeta, ObjectType};
use cerbo_core::VaultContext;
use std::collections::HashMap;
use notify::{RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// Quiet time after the last file event before the index catches up, so one
/// save (several files, temp file plus rename) becomes one index update.
const DEBOUNCE: Duration = Duration::from_millis(300);
/// How often changed pages are embedded in the background. The graph (links,
/// backlinks) follows every save within [`DEBOUNCE`]; the model is expensive,
/// so saved pages are only marked dirty and embedded together at most this
/// often, at a moment the vault is quiet.
const EMBED_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// Pause before retrying a catch-up that failed, e.g. while the CLI holds the
/// index.
const RETRY_DELAY: Duration = Duration::from_secs(2);
/// Emitted whenever what the backlinks panel should show may have changed:
/// the opened vault's index is built and caught up, its first catch-up failed
/// (the panel then shows why instead of loading forever), or an update
/// succeeds after a failed one (e.g. the CLI held the index). A panel that
/// shows a loading, busy or error state loads again.
pub const INDEX_READY_EVENT: &str = "semantic-index-ready";
/// Emitted when an object's `page.md` in the opened vault changed on disk,
/// whoever wrote it (the CLI, an MCP agent, a git sync, or the app itself,
/// which the editor tells apart), with [`PageFileChanged`] as payload. Pages
/// are named by vault and UUID: the frontend never sees file paths.
pub const PAGE_FILE_CHANGED_EVENT: &str = "page-file-changed";
/// Quiet time per vault before page changes are reported, so an atomic save
/// (temp file, rename) or a burst of writes becomes one event per page.
const PAGE_CHANGE_DEBOUNCE: Duration = Duration::from_millis(200);

/// Emitted when what the opened vault's lists show changed on disk: an object
/// appeared or went away, gained or lost its `page.md`, or its type, title,
/// virtual path, slug or MIME type changed — whoever did it — or the watcher
/// lost events (spec `vault-outside-changes`), with [`VaultObjectsChanged`] as
/// payload. The frontend reloads its page, object and view lists. A page save
/// changes only the text and `dateModified`, so typing does not cause it.
pub const VAULT_OBJECTS_CHANGED_EVENT: &str = "vault-objects-changed";

/// Payload of [`VAULT_OBJECTS_CHANGED_EVENT`].
#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VaultObjectsChanged {
    pub vault_id: String,
}

/// Payload of [`PAGE_FILE_CHANGED_EVENT`].
#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PageFileChanged {
    pub vault_id: String,
    pub uuid: String,
}

/// The active vault's file watcher, which keeps its semantic index current
/// (design D12, hybrid): one full catch-up when the vault opens, then only the
/// objects the watcher reports.
#[derive(Default)]
pub struct WatcherState {
    /// Replaced on every vault open; dropping it stops the old vault's worker.
    pub watcher: Mutex<Option<notify::RecommendedWatcher>>,
    /// Set when watcher events were lost or a catch-up failed: the next index
    /// update must be a full scan rather than trust the reported paths. A new
    /// flag per vault open, so the old vault's worker cannot clear it.
    pub full_scan_needed: Mutex<Arc<AtomicBool>>,
    /// How the vault-open catch-up (a build, for a vault without an index)
    /// went. A new one per vault open, like the flag above.
    pub status: Mutex<Arc<Mutex<IndexStatus>>>,
}

/// The index worker's progress on the opened vault.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum IndexStatus {
    /// The vault-open catch-up has not finished yet.
    #[default]
    Building,
    /// The vault-open catch-up has failed every time so far, last with this
    /// error; the worker keeps retrying.
    Failed(SemanticError),
    /// An update has succeeded. Later failures are left to the next request,
    /// which catches up itself.
    Ready,
}

impl IndexStatus {
    /// The status after an update with `result`, and whether the panel should
    /// load again.
    fn after(&self, result: Result<(), &SemanticError>, recovered: bool) -> (Self, bool) {
        match (self, result) {
            (Self::Ready, Ok(())) => (Self::Ready, recovered),
            (_, Ok(())) => (Self::Ready, true),
            (Self::Ready, Err(_)) => (Self::Ready, false),
            // Only a different kind of failure is announced: a message that
            // merely varies between attempts (OS details, say) would make the
            // panel reload on every retry.
            (Self::Failed(old), Err(e)) => {
                (Self::Failed(e.clone()), std::mem::discriminant(old) != std::mem::discriminant(e))
            }
            (Self::Building, Err(e)) => (Self::Failed(e.clone()), true),
        }
    }
}

/// What the watcher tells the index worker.
enum IndexEvent {
    /// Files of this object changed.
    Object(String),
    /// Events were dropped or the watcher failed: scan everything.
    Rescan,
}


/// Why `backlinks_get` has no list; the panel shows each differently and the
/// page stays open and editable in every case.
#[derive(Debug, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BacklinksError {
    /// The opened vault's index is still being built: show a loading state
    /// and load again on [`INDEX_READY_EVENT`].
    Building,
    /// Another Cerbo process held the index longer than the retry limit.
    IndexBusy,
    /// Anything else, such as an index that cannot be opened.
    Unavailable { message: String },
}

impl From<SemanticError> for BacklinksError {
    fn from(e: SemanticError) -> Self {
        match e {
            SemanticError::IndexBusy => Self::IndexBusy,
            other => Self::Unavailable { message: other.to_string() },
        }
    }
}

impl From<String> for BacklinksError {
    fn from(message: String) -> Self {
        Self::Unavailable { message }
    }
}

/// The pages linking to `uuid`, from the vault's semantic index (design D11).
/// Runs off the main thread: opening the index may wait for its lock.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn backlinks_get(
    app: AppHandle,
    _vaultId: String,
    uuid: String,
) -> Result<Vec<BacklinkEntry>, BacklinksError> {
    tauri::async_runtime::spawn_blocking(move || with_index(&app, &uuid, |index, id| index.backlinks(id)))
        .await
        .map_err(|e| BacklinksError::Unavailable { message: e.to_string() })?
}

/// The pages that `uuid` links to, from the same index and with the same
/// failure states as [`backlinks_get`] (design D6 of `add-right-panel-tabs`).
#[tauri::command]
#[allow(non_snake_case)]
pub async fn outgoing_links_get(
    app: AppHandle,
    _vaultId: String,
    uuid: String,
) -> Result<Vec<BacklinkEntry>, BacklinksError> {
    tauri::async_runtime::spawn_blocking(move || with_index(&app, &uuid, |index, id| index.outgoing_links(id)))
        .await
        .map_err(|e| BacklinksError::Unavailable { message: e.to_string() })?
}

/// An index query for the right panel: waits for the build, catches up when
/// needed, then runs `query` against the open page's lowercase UUID.
fn with_index<T>(
    app: &AppHandle,
    uuid: &str,
    query: impl FnOnce(&SemanticIndex, &str) -> Result<T, SemanticError>,
) -> Result<T, BacklinksError> {
    let ctx = get_vault_ctx(app)?;
    let watcher_state = app.state::<WatcherState>();
    let poisoned = || BacklinksError::from("watcher state lock poisoned".to_string());
    let status = Arc::clone(&*watcher_state.status.lock().map_err(|_| poisoned())?);
    let status = status.lock().map_err(|_| poisoned())?.clone();
    match status {
        IndexStatus::Building => return Err(BacklinksError::Building),
        // Busy shows as "temporarily unavailable", anything else as an error.
        IndexStatus::Failed(e) => return Err(e.into()),
        IndexStatus::Ready => {}
    }
    let full_scan_needed = Arc::clone(&*watcher_state.full_scan_needed.lock().map_err(|_| poisoned())?);

    let vault_path = ctx.config_dir.clone();
    let vault_ctx = VaultContext { vault_path, global: crate::get_context(app)? };
    // Behind this process's other index work, e.g. "Enable" (see IndexGate).
    let gate = app.state::<IndexGate>();
    let _turn = gate.hold();
    let mut index = SemanticIndex::open(&vault_ctx, IndexOptions::default())?;
    // The watcher keeps the index current; only after lost events or a failed
    // update does it need a full scan first (design D12).
    if index.state().stale || full_scan_needed.swap(false, Ordering::SeqCst) {
        if let Err(e) = index.catch_up(None) {
            full_scan_needed.store(true, Ordering::SeqCst);
            return Err(e.into());
        }
    }
    // Object directories are named by the lowercase UUID the index uses.
    Ok(query(&index, &uuid.to_ascii_lowercase())?)
}

pub fn start_watcher(
    app: &AppHandle,
    vault_id: &str,
    vault_path: PathBuf,
    watcher_state: &State<WatcherState>,
) -> Result<(), String> {
    let vault_ctx = VaultContext { vault_path, global: crate::get_context(app)? };
    let objects_dir = vault_ctx.objects_dir();
    // A new or empty vault may have no objects directory yet; the first page
    // would create it anyway, and the watcher needs it to exist.
    std::fs::create_dir_all(&objects_dir)
        .map_err(|e| format!("Failed to create {}: {e}", objects_dir.display()))?;
    // Saves never wait for the index, and one that finds it busy leaves the
    // object to the worker below, which hears of it from the watcher; marking
    // the index stale instead would make the worker rebuild it after every
    // such save.
    cerbo_core::semantic::set_sync_watched(true);
    let (tx, rx) = mpsc::channel();
    let (page_tx, page_rx) = mpsc::channel::<String>();
    // `Some(uuid)`: an object's files changed; `None`: events were lost.
    let (objects_tx, objects_rx) = mpsc::channel::<Option<String>>();

    let watched = objects_dir.clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        // Reading a file is no change. The workers below read the files an
        // event names, so passing reads on would make every event cause the
        // next one and the index would never see the vault quiet.
        if res.as_ref().is_ok_and(is_read_only) {
            return;
        }
        if let Ok(event) = &res {
            if matches!(event.kind, notify::EventKind::Create(_) | notify::EventKind::Modify(_)) {
                for uuid in event.paths.iter().filter_map(|p| page_file_uuid(&watched, p)) {
                    let _ = page_tx.send(uuid);
                }
            }
        }
        match &res {
            Ok(event) if !event.need_rescan() => {
                for uuid in event.paths.iter().filter_map(|p| object_uuid(&watched, p)) {
                    let _ = objects_tx.send(Some(uuid));
                }
            }
            _ => {
                let _ = objects_tx.send(None);
            }
        }
        let events: Vec<IndexEvent> = match res {
            Ok(event) if event.need_rescan() => vec![IndexEvent::Rescan],
            Ok(event) => event
                .paths
                .iter()
                .filter_map(|p| object_uuid(&watched, p))
                .map(IndexEvent::Object)
                .collect(),
            Err(e) => {
                eprintln!("Warning: file watcher error, the index will rescan: {e}");
                vec![IndexEvent::Rescan]
            }
        };
        for event in events {
            // The worker is gone only when this watcher is being replaced.
            let _ = tx.send(event);
        }
    })
    .map_err(|e| format!("Failed to start file watcher: {e}"))?;
    watcher
        .watch(&objects_dir, RecursiveMode::Recursive)
        .map_err(|e| format!("Failed to watch {}: {e}", objects_dir.display()))?;

    // A new vault starts with a full catch-up.
    let full_scan_needed = Arc::new(AtomicBool::new(true));
    let status = Arc::new(Mutex::new(IndexStatus::Building));
    let worker_flag = Arc::clone(&full_scan_needed);
    let worker_status = Arc::clone(&status);
    let worker_app = app.clone();
    std::thread::spawn(move || index_worker(worker_app, vault_ctx, rx, worker_flag, worker_status));
    let page_app = app.clone();
    let page_vault = vault_id.to_string();
    let page_dir = objects_dir.clone();
    std::thread::spawn(move || page_change_worker(page_app, page_vault, page_dir, page_rx));
    let objects_app = app.clone();
    let objects_vault = vault_id.to_string();
    let objects_root = objects_dir.clone();
    std::thread::spawn(move || objects_change_worker(objects_app, objects_vault, objects_root, objects_rx));

    let poisoned = "watcher state lock poisoned".to_string();
    *watcher_state.full_scan_needed.lock().map_err(|_| poisoned.clone())? = full_scan_needed;
    *watcher_state.status.lock().map_err(|_| poisoned.clone())? = status;
    *watcher_state.watcher.lock().map_err(|_| poisoned)? = Some(watcher);
    Ok(())
}

/// The name of the entry directly under `objects_dir` that `path` is in: the
/// object's UUID. Other names (temp files) are ignored by `catch_up_paths`.
fn object_uuid(objects_dir: &Path, path: &Path) -> Option<String> {
    let first = path.strip_prefix(objects_dir).ok()?.components().next()?;
    first.as_os_str().to_str().map(str::to_string)
}

/// The UUID of the object whose `page.md` `path` is: exactly
/// `<objects_dir>/<uuid>/page.md`. Temp files of atomic writes, attachments and
/// other object files are not page changes.
fn page_file_uuid(objects_dir: &Path, path: &Path) -> Option<String> {
    let mut parts = path.strip_prefix(objects_dir).ok()?.components();
    let uuid = parts.next()?.as_os_str().to_str()?;
    if parts.next()?.as_os_str() != "page.md" || parts.next().is_some() {
        return None;
    }
    // Object directories are named by a hyphenated UUID.
    let is_uuid = uuid.len() == 36
        && uuid.char_indices().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() });
    is_uuid.then(|| uuid.to_string())
}

/// An event that only reports a file being opened, read or closed unchanged.
fn is_read_only(event: &notify::Event) -> bool {
    matches!(event.kind, notify::EventKind::Access(notify::event::AccessKind::Open(_) | notify::event::AccessKind::Read | notify::event::AccessKind::Close(notify::event::AccessMode::Read | notify::event::AccessMode::Execute | notify::event::AccessMode::Any)))
        && !event.need_rescan()
}

/// What the vault's lists show of one object (spec `vault-outside-changes`,
/// design D2): `None` when its folder is gone. `dateModified`, which every
/// save stamps, is left out, so saving a page's text changes nothing here.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Listed {
    has_page: bool,
    /// `None` without a readable `meta.ttl`.
    meta: Option<ListedMeta>,
}

/// The fields of `meta.ttl` the lists show.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ListedMeta {
    object_type: ObjectType,
    title: String,
    virtual_path: Option<String>,
    slug: Option<String>,
    mime_type: Option<String>,
}

fn listed(objects_dir: &Path, uuid: &str) -> Option<Listed> {
    let dir = objects_dir.join(uuid);
    if !dir.is_dir() {
        return None;
    }
    let meta = ObjectMeta::read_from_file(&dir.join("meta.ttl"))
        .ok()
        .map(|m| ListedMeta {
            object_type: m.object_type,
            title: m.title,
            virtual_path: m.virtual_path,
            slug: m.slug,
            mime_type: m.mime_type,
        });
    Some(Listed { has_page: dir.join("page.md").is_file(), meta })
}

/// Every object of the vault, as [`listed`] sees it.
fn list_all(objects_dir: &Path) -> HashMap<String, Listed> {
    let Ok(entries) = std::fs::read_dir(objects_dir) else { return HashMap::new() };
    entries
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|name| !cerbo_core::fsio::is_temp_name(name))
        .filter_map(|uuid| listed(objects_dir, &uuid).map(|l| (uuid, l)))
        .collect()
}

/// Apply one burst of changed objects to `known`; whether the lists changed.
/// A name that is not an object folder (a temp file) is neither known nor
/// listed, so it changes nothing.
fn apply_changes(objects_dir: &Path, known: &mut HashMap<String, Listed>, uuids: &[String]) -> bool {
    let mut changed = false;
    for uuid in uuids {
        if cerbo_core::fsio::is_temp_name(uuid) {
            continue;
        }
        let now = listed(objects_dir, uuid);
        if known.get(uuid) != now.as_ref() {
            changed = true;
            match now {
                Some(l) => known.insert(uuid.clone(), l),
                None => known.remove(uuid),
            };
        }
    }
    changed
}

/// Report changes to what the vault's lists show as one
/// [`VAULT_OBJECTS_CHANGED_EVENT`] per burst, once the vault has been quiet
/// for [`PAGE_CHANGE_DEBOUNCE`]: an import of many pages makes the frontend
/// reload once, and a page save none. Ends when the watcher (and with it the
/// sender) is dropped.
fn objects_change_worker(app: AppHandle, vault_id: String, objects_dir: PathBuf, rx: mpsc::Receiver<Option<String>>) {
    let mut known = list_all(&objects_dir);
    while let Ok(first) = rx.recv() {
        let mut batch = vec![first];
        loop {
            match rx.recv_timeout(PAGE_CHANGE_DEBOUNCE) {
                Ok(next) => batch.push(next),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let changed = if batch.iter().any(Option::is_none) {
            // Events were lost: look at everything again.
            known = list_all(&objects_dir);
            true
        } else {
            let mut uuids: Vec<String> = batch.into_iter().flatten().collect();
            uuids.sort();
            uuids.dedup();
            apply_changes(&objects_dir, &mut known, &uuids)
        };
        if !changed {
            continue;
        }
        let payload = VaultObjectsChanged { vault_id: vault_id.clone() };
        if let Err(e) = app.emit(VAULT_OBJECTS_CHANGED_EVENT, &payload) {
            eprintln!("Warning: could not report a change of the vault's objects: {e}");
        }
    }
}

/// Report changed pages as [`PAGE_FILE_CHANGED_EVENT`], debounced: once the
/// vault has been quiet for [`PAGE_CHANGE_DEBOUNCE`], one event per page that
/// still exists. Ends when the watcher (and with it the sender) is dropped.
fn page_change_worker(app: AppHandle, vault_id: String, objects_dir: PathBuf, rx: mpsc::Receiver<String>) {
    while let Ok(first) = rx.recv() {
        let mut changed = vec![first];
        loop {
            match rx.recv_timeout(PAGE_CHANGE_DEBOUNCE) {
                Ok(uuid) => {
                    if !changed.contains(&uuid) {
                        changed.push(uuid);
                    }
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        for uuid in changed {
            if !objects_dir.join(&uuid).join("page.md").is_file() {
                continue;
            }
            let payload = PageFileChanged { vault_id: vault_id.clone(), uuid };
            if let Err(e) = app.emit(PAGE_FILE_CHANGED_EVENT, &payload) {
                eprintln!("Warning: could not report a page change: {e}");
            }
        }
    }
}

/// Apply watcher events to the index until the watcher is dropped. Events are
/// debounced and batched; a full scan runs first, after lost events, and after
/// any failed update (retried every [`RETRY_DELAY`]). Each result moves the
/// `status` on (see [`IndexStatus::after`]), emitting [`INDEX_READY_EVENT`]
/// when the panel should load again.
fn index_worker(
    app: AppHandle,
    vault_ctx: VaultContext,
    rx: mpsc::Receiver<IndexEvent>,
    full_scan_needed: Arc<AtomicBool>,
    status: Arc<Mutex<IndexStatus>>,
) {
    let mut pending: Vec<String> = Vec::new();
    let mut failed = false;
    // Pages saved since the last embedding pass, and when the next one is due.
    let mut embed_dirty = false;
    let mut next_embed = Instant::now() + EMBED_INTERVAL;
    loop {
        if !full_scan_needed.load(Ordering::SeqCst) && pending.is_empty() {
            match rx.recv_timeout(next_embed.saturating_duration_since(Instant::now())) {
                Ok(event) => collect(event, &mut pending, &full_scan_needed),
                Err(RecvTimeoutError::Timeout) => {
                    embed_if_dirty(&app, &vault_ctx, &mut embed_dirty, &mut next_embed);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        // Debounce: keep collecting until the vault is quiet.
        loop {
            match rx.recv_timeout(DEBOUNCE) {
                Ok(event) => collect(event, &mut pending, &full_scan_needed),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }

        let full = full_scan_needed.swap(false, Ordering::SeqCst);
        let gate = app.state::<IndexGate>();
        let turn = gate.hold();
        let result = SemanticIndex::open(&vault_ctx, IndexOptions::default()).and_then(|mut index| {
            if full {
                index.catch_up(None)
            } else {
                index.catch_up_paths(&pending)
            }
        });
        drop(turn);
        let recovered = result.is_ok() && std::mem::take(&mut failed);
        let announce = {
            let mut status = status.lock().unwrap_or_else(PoisonError::into_inner);
            let (next, announce) = status.after(result.as_ref().map(drop), recovered);
            *status = next;
            announce
        };
        if announce {
            if let Err(e) = app.emit(INDEX_READY_EVENT, ()) {
                eprintln!("Warning: could not announce the index status: {e}");
            }
        }
        pending.clear();
        if let Err(e) = result {
            eprintln!("Warning: index update failed, retrying with a full scan: {e}");
            full_scan_needed.store(true, Ordering::SeqCst);
            failed = true;
            std::thread::sleep(RETRY_DELAY);
        } else {
            // The pages are in the graph; their vectors wait for the next pass.
            embed_dirty = true;
            // A busy stretch of saves can keep the worker from ever idling in
            // the wait above, so the pass is also checked here.
            if Instant::now() >= next_embed {
                embed_if_dirty(&app, &vault_ctx, &mut embed_dirty, &mut next_embed);
            }
        }
    }
}

/// The periodic embedding pass: when pages were saved since the last one, embed
/// them (a vault without embeddings is left alone), and schedule the next pass
/// [`EMBED_INTERVAL`] from now. A failure is printed and the pages stay dirty,
/// to be retried at the next pass.
fn embed_if_dirty(app: &AppHandle, vault_ctx: &VaultContext, dirty: &mut bool, next: &mut Instant) {
    *next = Instant::now() + EMBED_INTERVAL;
    if !*dirty {
        return;
    }
    match crate::semantic::refresh_embeddings_quietly(app, vault_ctx) {
        Ok(_) => *dirty = false,
        Err(e) => eprintln!("Warning: background embedding failed, retrying in {EMBED_INTERVAL:?}: {e}"),
    }
}

fn collect(event: IndexEvent, pending: &mut Vec<String>, full_scan_needed: &AtomicBool) {
    match event {
        IndexEvent::Object(uuid) => {
            if !pending.contains(&uuid) {
                pending.push(uuid);
            }
        }
        IndexEvent::Rescan => full_scan_needed.store(true, Ordering::SeqCst),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_page_files_are_page_changes() {
        let objects = Path::new("/v/vault");
        let id = "ba079793-b2ff-4ca6-ba88-8764ce6668c3";
        let obj = objects.join(id);
        assert_eq!(page_file_uuid(objects, &obj.join("page.md")).as_deref(), Some(id));
        assert_eq!(page_file_uuid(objects, &obj.join("meta.ttl")), None);
        assert_eq!(page_file_uuid(objects, &obj.join(".cerbo-tmp-abc")), None);
        assert_eq!(page_file_uuid(objects, &obj), None);
        assert_eq!(page_file_uuid(objects, &obj.join("page.md").join("x")), None);
        assert_eq!(page_file_uuid(objects, &objects.join("not-a-uuid").join("page.md")), None);
        assert_eq!(page_file_uuid(objects, Path::new("/v/trash").join(id).join("page.md").as_path()), None);
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // fixtures write files directly
    fn only_what_the_lists_show_is_a_change() {
        let tmp = tempfile::TempDir::new().unwrap();
        let objects = tmp.path();
        let uuid = "a1b2c3d4-0000-4000-8000-000000000137".to_string();
        let dir = objects.join(&uuid);
        let meta = |title: &str, modified: &str| {
            format!(
                "@prefix schema: <https://schema.org/> .\n@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n\
                 <cerbo:///{uuid}> a schema:NoteDigitalDocument ;\n\tschema:name \"{title}\" ;\n\
                 \tschema:dateModified \"{modified}\"^^xsd:dateTime .\n"
            )
        };
        let mut known = list_all(objects);
        let one = std::slice::from_ref(&uuid);

        // A page made outside the app.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("page.md"), "# Imported\n").unwrap();
        std::fs::write(dir.join("meta.ttl"), meta("Imported", "2026-12-19T10:00:00Z")).unwrap();
        assert!(apply_changes(objects, &mut known, one));
        assert_eq!(known, list_all(objects));

        // A save: new text and dateModified, same title.
        std::fs::write(dir.join("page.md"), "# Imported\n\n137\n").unwrap();
        std::fs::write(dir.join("meta.ttl"), meta("Imported", "2026-12-19T10:01:37Z")).unwrap();
        assert!(!apply_changes(objects, &mut known, one));

        // A rename.
        std::fs::write(dir.join("meta.ttl"), meta("Renamed", "2026-12-19T10:02:00Z")).unwrap();
        assert!(apply_changes(objects, &mut known, one));

        // A temp file at the top changes nothing.
        assert!(!apply_changes(objects, &mut known, &[".cerbo-tmp-137".to_string()]));

        // Removed.
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(apply_changes(objects, &mut known, one));
        assert!(known.is_empty());
        assert!(!apply_changes(objects, &mut known, one));
    }

    #[test]
    fn object_uuid_names_the_object_directory() {
        let objects = Path::new("/v/vault");
        let uuid = "a1b2c3d4-0000-4000-8000-000000000137";
        assert_eq!(object_uuid(objects, &objects.join(uuid).join("page.md")), Some(uuid.to_string()));
        assert_eq!(object_uuid(objects, &objects.join(uuid)), Some(uuid.to_string()));
        assert_eq!(object_uuid(objects, Path::new("/v/trash/x")), None);
    }

    #[test]
    fn reading_a_file_is_not_a_change() {
        use notify::event::{AccessKind, AccessMode, CreateKind, DataChange, ModifyKind};
        use notify::{Event, EventKind};
        let read = |kind| Event::new(EventKind::Access(kind));
        assert!(is_read_only(&read(AccessKind::Open(AccessMode::Any))));
        assert!(is_read_only(&read(AccessKind::Close(AccessMode::Read))));
        assert!(is_read_only(&read(AccessKind::Read)));
        // A file closed after writing changed; so did anything else.
        assert!(!is_read_only(&read(AccessKind::Close(AccessMode::Write))));
        assert!(!is_read_only(&Event::new(EventKind::Modify(ModifyKind::Data(DataChange::Any)))));
        assert!(!is_read_only(&Event::new(EventKind::Create(CreateKind::File))));
        assert!(!is_read_only(&read(AccessKind::Read).set_flag(notify::event::Flag::Rescan)));
    }

    #[test]
    fn a_failing_vault_open_catch_up_is_shown_not_loaded_forever() {
        let busy = SemanticError::IndexBusy;
        let broken = SemanticError::Io("index storage: 137".into());

        // The first attempt fails: the panel stops loading and shows why.
        let (status, announce) = IndexStatus::Building.after(Err(&busy), false);
        assert_eq!(status, IndexStatus::Failed(busy.clone()));
        assert!(announce);
        assert!(matches!(BacklinksError::from(busy.clone()), BacklinksError::IndexBusy));

        // The same failure again changes nothing; another one is shown.
        assert_eq!(status.after(Err(&busy), false), (IndexStatus::Failed(busy.clone()), false));
        let (status, announce) = status.after(Err(&broken), false);
        assert_eq!(status, IndexStatus::Failed(broken.clone()));
        assert!(announce);
        assert!(matches!(BacklinksError::from(broken.clone()), BacklinksError::Unavailable { .. }));

        // Success at last: the panel loads the list.
        let (status, announce) = status.after(Ok(()), true);
        assert_eq!(status, IndexStatus::Ready);
        assert!(announce);
    }

    #[test]
    fn a_failure_whose_message_varies_is_not_announced_again() {
        let first = SemanticError::Io("index storage: 137".into());
        let again = SemanticError::Io("index storage: 138".into());
        let (status, announce) = IndexStatus::Failed(first).after(Err(&again), false);
        assert_eq!(status, IndexStatus::Failed(again));
        assert!(!announce);
    }

    #[test]
    fn a_ready_index_announces_only_its_first_success_and_recoveries() {
        assert_eq!(IndexStatus::Building.after(Ok(()), false), (IndexStatus::Ready, true));
        assert_eq!(IndexStatus::Ready.after(Ok(()), false), (IndexStatus::Ready, false));
        let busy = SemanticError::IndexBusy;
        assert_eq!(IndexStatus::Ready.after(Err(&busy), false), (IndexStatus::Ready, false));
        assert_eq!(IndexStatus::Ready.after(Ok(()), true), (IndexStatus::Ready, true));
    }
}

