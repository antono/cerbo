//! The vaults the daemon serves (spec "Daemon serves every registered vault").
//!
//! The list is the user's vault list (`vaults.toml` and the auto-registered
//! vaults). It is re-read when its files change, so `cerbo vault add` and
//! `vault remove` take effect without a restart.

use crate::fetch::{self, FetchTimer};
use crate::queue::WriteQueue;
use crate::watch::{self, WriteTracker};
use cerbo_core::rpc::{Event, VaultInfo};
use cerbo_core::{CerboContext, VaultContext};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::broadcast;

/// One served vault: its paths, its write queue and its watcher.
pub struct VaultHandle {
    pub info: VaultInfo,
    pub root: PathBuf,
    /// The context object and page functions take: `config_dir` is the
    /// vault root.
    pub page_ctx: CerboContext,
    pub vault_ctx: VaultContext,
    pub queue: WriteQueue,
    /// Serialises the daemon's own use of the semantic index, so its readers
    /// and its writer never fight over the index lock.
    pub index_gate: Mutex<()>,
    _watcher: Option<notify::RecommendedWatcher>,
    /// The background fetch timer; it stops when the handle is dropped. None
    /// for a store of temporary objects, which has no repository.
    _fetcher: Option<FetchTimer>,
    /// The vault's temporary objects as a handle of their own (spec
    /// `temporary-objects`), made when first asked for.
    temporary: std::sync::OnceLock<Arc<VaultHandle>>,
}

impl VaultHandle {
    /// Stop the background fetch and wait for one that is running, so no git
    /// write reaches the vault folder from it afterwards.
    pub async fn stop_fetch(&self) {
        if let Some(fetcher) = &self._fetcher {
            fetcher.stop().await;
        }
    }

    /// The store of this vault's temporary objects (spec
    /// `temporary-objects`): a handle whose root is a folder in the cache,
    /// shaped like a vault but with no `cerbo.toml`, so every operation works
    /// on it while the index, the guide files and git never see it. It has
    /// its own write queue; nothing watches or fetches it.
    pub fn temporary(&self) -> Result<Arc<VaultHandle>, String> {
        // `temporary_clear` removes the folder: it is made again here.
        let page_ctx = cerbo_core::temporary::ctx(&self.vault_ctx.global.cache_dir, &self.info.id)?;
        Ok(Arc::clone(self.temporary.get_or_init(|| {
            let root = page_ctx.config_dir.clone();
            Arc::new(VaultHandle {
                info: self.info.clone(),
                vault_ctx: VaultContext { vault_path: root.clone(), global: self.vault_ctx.global.clone() },
                root,
                page_ctx,
                queue: WriteQueue::new(),
                index_gate: Mutex::new(()),
                _watcher: None,
                _fetcher: None,
                temporary: std::sync::OnceLock::new(),
            })
        })))
    }

    /// Hold the index gate for the duration of an index operation.
    pub fn index_guard(&self) -> std::sync::MutexGuard<'_, ()> {
        self.index_gate.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The index gate at once, or `None` while other index work holds it.
    pub fn try_index_guard(&self) -> Option<std::sync::MutexGuard<'_, ()>> {
        match self.index_gate.try_lock() {
            Ok(guard) => Some(guard),
            Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
    }
}

/// How the registry watches its vaults.
#[derive(Clone)]
pub struct WatchSettings {
    pub events: broadcast::Sender<Event>,
    pub tracker: Arc<WriteTracker>,
    pub quiet: Duration,
    /// How often git-backed vaults are fetched in the background.
    pub fetch: fetch::Interval,
}

type Stamp = [Option<(SystemTime, u64)>; 2];

struct Inner {
    vaults: Vec<Arc<VaultHandle>>,
    stamp: Stamp,
    /// A listed vault could not be opened last time (its disk is not
    /// mounted yet, say): read the list again at the next check even though
    /// its files did not change.
    retry: bool,
    /// Vaults already reported as not served, so a retry does not repeat it.
    reported: Vec<(String, PathBuf)>,
    /// Every registered vault (id, root), served or not. Host access guards
    /// the data of all of them, also of a vault not served because it still
    /// has the old layout.
    registered: Vec<(String, PathBuf)>,
    /// Roots whose vault data is being fetched (an uninitialised submodule,
    /// [`Registry::begin_fetch`]): not served until the fetch is over, so a
    /// half-checked-out vault is never served, and a failed fetch that
    /// empties the folder again leaves nothing served behind.
    fetching: Vec<PathBuf>,
    /// Ids of vaults closed for a move ([`Registry::mark_closed`]): neither
    /// listed nor served, whatever the vault list says, until reopened.
    closed: Vec<String>,
}

pub struct Registry {
    ctx: CerboContext,
    watch: WatchSettings,
    inner: Mutex<Inner>,
}

impl Registry {
    /// Load the vault list and start serving it.
    pub fn new(ctx: CerboContext, watch: WatchSettings) -> Result<Self, String> {
        let registry = Self { ctx, watch, inner: Mutex::new(Inner { vaults: Vec::new(), stamp: [None, None], retry: false, reported: Vec::new(), registered: Vec::new(), fetching: Vec::new(), closed: Vec::new() }) };
        registry.refresh()?;
        Ok(registry)
    }

    /// Re-read the vault list. Returns whether the set of served vaults changed.
    pub fn refresh(&self) -> Result<bool, String> {
        let stamp = self.stamp();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if stamp == inner.stamp && !inner.retry && !inner.vaults.is_empty() {
            return Ok(false);
        }
        let listed = cerbo_core::vault::vault_list(&self.ctx)?.vaults;
        inner.stamp = stamp;
        inner.registered = listed.iter().map(|v| (v.id.clone(), v.path.clone())).collect();

        let mut next: Vec<Arc<VaultHandle>> = Vec::new();
        let mut changed = false;
        let mut skipped = false;
        for vault in &listed {
            if inner.closed.contains(&vault.id) {
                // A handle not taken yet stays as it is (hidden by `list`);
                // the vault is served again once the move is over, wherever
                // it is then.
                if let Some(handle) = inner.vaults.iter().find(|h| h.info.id == vault.id) {
                    next.push(Arc::clone(handle));
                }
                skipped = true;
                continue;
            }
            if inner.fetching.contains(&vault.path) {
                // Served once its fetch is over; look again then.
                skipped = true;
                continue;
            }
            let kept = inner
                .vaults
                .iter()
                .find(|h| h.info.id == vault.id && h.root == vault.path)
                // A folder that no longer holds vault data at all (emptied,
                // say) is not served any more; it is looked at again below.
                .filter(|h| holds_vault_data(&h.root));
            match kept {
                Some(handle) => next.push(Arc::clone(handle)),
                None => {
                    // Skip a vault whose directory is gone, and look again at
                    // every check until it reappears (an unmounted disk).
                    // Every vault folder is `<slug>.cerbo` (spec
                    // `vault-folder-name`); one without is served once renamed.
                    let usable = cerbo_core::layout::require_vault(&vault.path)
                        .and_then(|()| cerbo_core::vault_folder::require(&vault.path, Some(&vault.name)));
                    if let Err(why) = usable {
                        skipped = true;
                        let key = (vault.id.clone(), vault.path.clone());
                        if !inner.reported.contains(&key) {
                            eprintln!("cerboid: not serving vault {}: {why}; will look again", vault.name);
                            inner.reported.push(key);
                        }
                        continue;
                    }
                    next.push(Arc::new(self.open(vault)));
                    changed = true;
                }
            }
        }
        if next.len() != inner.vaults.len() {
            changed = true;
        }
        // Dropped handles stop their watcher; a queue keeps draining what it
        // already took because its worker owns the receiver.
        inner.vaults = next;
        inner.retry = skipped;
        if !skipped {
            inner.reported.clear();
        }
        // Told here, not by the caller: a lookup of a vault added a moment ago
        // also runs this, and would otherwise swallow the change.
        if changed {
            let _ = self.watch.events.send(Event::VaultsChanged);
        }
        Ok(changed)
    }

    /// Mark `root` as being fetched until [`Self::end_fetch`] (spec
    /// "Uninitialised submodule": the fetch can be retried). Refused when the
    /// vault there is served already or another fetch of it runs.
    pub fn begin_fetch(&self, root: &Path) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(served) = inner.vaults.iter().find(|h| h.root == root) {
            return Err(format!("the vault data at {} is already fetched; nothing changed", served.root.display()));
        }
        if inner.fetching.iter().any(|r| r == root) {
            return Err(format!("the vault data at {} is being fetched already", root.display()));
        }
        inner.fetching.push(root.to_path_buf());
        Ok(())
    }

    /// The fetch of `root` is over, done or failed: serve it at the next
    /// check if its data is there.
    pub fn end_fetch(&self, root: &Path) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.fetching.retain(|r| r != root);
        inner.retry = true;
    }

    /// Close the vault `id` for a move (spec `vault-storage`, "Move a
    /// vault"): from now on it is neither listed nor found, so no new
    /// request or session reaches it, but its handle stays until
    /// [`Self::take_closed`], so a move refused after this
    /// ([`Self::reopen`]) leaves it served as it was. Refused when it is
    /// closed already or being fetched.
    pub fn mark_closed(&self, id: &str) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.closed.iter().any(|c| c == id) {
            return Err(format!("the vault {id} is being moved already"));
        }
        if let Some((_, root)) = inner.registered.iter().find(|(r, _)| r == id)
            && inner.fetching.contains(root)
        {
            return Err(format!("the vault data at {} is being fetched", root.display()));
        }
        inner.closed.push(id.to_string());
        Ok(())
    }

    /// Stop serving the vault `id` closed by [`Self::mark_closed`]: its
    /// handle leaves the registry (its watcher and fetch timer stop with
    /// it) and is returned so the caller can drain its write queue.
    pub fn take_closed(&self, id: &str) -> Option<Arc<VaultHandle>> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let at = inner.vaults.iter().position(|h| h.info.id == id)?;
        let handle = inner.vaults.remove(at);
        inner.retry = true;
        drop(inner);
        let _ = self.watch.events.send(Event::VaultsChanged);
        Some(handle)
    }

    /// The move of `id` is over, done or not: list and serve it again at the
    /// next check, from the folder the vault list then names.
    pub fn reopen(&self, id: &str) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.closed.retain(|c| c != id);
        inner.retry = true;
        let kept = inner.vaults.iter().any(|h| h.info.id == id);
        drop(inner);
        // Refused before its handle was taken: it is listed again at once.
        // Otherwise the next check opens it and says so.
        if kept {
            let _ = self.watch.events.send(Event::VaultsChanged);
        }
    }

    fn open(&self, vault: &cerbo_core::vault::Vault) -> VaultHandle {
        let root = vault.path.clone();
        let vault_ctx = VaultContext { vault_path: root.clone(), global: self.ctx.clone() };
        let page_ctx = vault_ctx.page_ctx();
        // After a Cerbo upgrade the AGENTS block is replaced when the daemon
        // starts serving the vault, before its watcher runs. Written only on
        // change.
        if let Some(warning) = cerbo_core::guide::refresh_on_open(&root) {
            eprintln!("cerboid: {warning}");
        }
        // A `tree.toml` left at the root by an earlier build becomes the
        // default view object before the watcher runs (spec `vault-tree-view`,
        // "No tree.toml").
        match cerbo_core::layout_migration::move_flat_tree_file(&page_ctx) {
            Ok(None) => {}
            Ok(Some(warning)) | Err(warning) => eprintln!("cerboid: {warning}"),
        }
        // Ontologies of the old shape keep their vocabulary in `ontology.ttl`
        // (spec `ontology-management`).
        for warning in cerbo_core::ontology::migrate_storage(&page_ctx) {
            eprintln!("cerboid: {warning}");
        }
        let watcher = match watch::start(
            &root,
            vault.id.clone(),
            self.watch.events.clone(),
            Arc::clone(&self.watch.tracker),
            self.watch.quiet,
        ) {
            Ok(w) => Some(w),
            Err(e) => {
                eprintln!("cerboid: {e}; changes made outside Cerbo to {} will not be announced", vault.name);
                None
            }
        };
        let fetcher = fetch::start(
            fetch::Target {
                root: root.clone(),
                vault_id: vault.id.clone(),
                vault_name: vault.name.clone(),
                ctx: self.ctx.clone(),
            },
            self.watch.fetch,
            self.watch.events.clone(),
        );
        VaultHandle {
            info: VaultInfo {
                id: vault.id.clone(),
                name: vault.name.clone(),
                path: root.to_string_lossy().into_owned(),
            },
            root,
            page_ctx,
            vault_ctx,
            queue: WriteQueue::new(),
            index_gate: Mutex::new(()),
            _watcher: watcher,
            _fetcher: Some(fetcher),
            temporary: std::sync::OnceLock::new(),
        }
    }

    fn stamp(&self) -> Stamp {
        let of = |path: Result<PathBuf, String>| {
            let meta = std::fs::metadata(path.ok()?).ok()?;
            Some((meta.modified().ok()?, meta.len()))
        };
        [
            of(Ok(self.ctx.config_dir.join("vaults.toml"))),
            of(cerbo_core::config::auto_config_path(&self.ctx)),
        ]
    }

    /// The vaults served now.
    pub fn list(&self) -> Vec<Arc<VaultHandle>> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.vaults.iter().filter(|h| !inner.closed.contains(&h.info.id)).cloned().collect()
    }

    /// Every registered vault as (id, root), served or not: a vault that
    /// still needs `cerbo migrate` is listed here but not in [`Self::list`].
    pub fn registered(&self) -> Vec<(String, PathBuf)> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).registered.clone()
    }

    /// A registered vault by id or folder, served or not, as (id, root).
    pub fn registered_entry(&self, selector: &str) -> Option<(String, PathBuf)> {
        let wanted = canonical(Path::new(selector));
        let registered = self.registered();
        registered
            .iter()
            .find(|(id, _)| id == selector)
            .or_else(|| registered.iter().find(|(_, root)| canonical(root) == wanted))
            .cloned()
    }

    /// Find a vault by id, name or path. A vault added a moment ago is found
    /// too: an unknown name triggers one re-read of the list.
    pub fn resolve(&self, selector: &str) -> Option<Arc<VaultHandle>> {
        if let Some(found) = self.find(selector) {
            return Some(found);
        }
        self.refresh().ok()?;
        self.find(selector)
    }

    fn find(&self, selector: &str) -> Option<Arc<VaultHandle>> {
        let vaults = self.list();
        let by = |pred: &dyn Fn(&VaultHandle) -> bool| vaults.iter().find(|v| pred(v)).cloned();
        by(&|v| v.info.id == selector)
            .or_else(|| by(&|v| v.info.name == selector))
            .or_else(|| {
                let wanted = canonical(Path::new(selector));
                by(&|v| canonical(&v.root) == wanted)
            })
    }

    /// Stop taking writes and wait until every queue has finished its jobs.
    pub async fn close_all(&self) {
        for vault in self.list() {
            vault.queue.close_and_drain().await;
        }
    }
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Whether a served vault's folder still holds vault data: its `cerbo.toml`
/// or its objects folder. Only a folder with neither (emptied by a failed
/// fetch, say) stops being served; a file rewritten by a sync keeps it.
fn holds_vault_data(root: &Path) -> bool {
    cerbo_core::layout::config_file(root).exists() || cerbo_core::layout::objects_dir(root).is_dir()
}
