//! The open vault's index: the worker that keeps it current, and links
//! between objects.

use super::lock;
use super::semantic::{IndexGate, refresh_embeddings_quietly};
use crate::{AppEvent, EventSink, IndexError, ServiceResult, Services};
use cerbo_core::VaultContext;
use cerbo_core::class_pages::{self, ClassPages};
use cerbo_core::prefix_map::PrefixMap;
use cerbo_core::semantic::{BacklinkEntry, IndexLocation, IndexOptions, SemanticError, SemanticIndex, query_prefixes};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Quiet time after the last file event before the index catches up, so one
/// save (several files, temp file and rename) becomes one update.
const DEBOUNCE: Duration = Duration::from_millis(300);
/// How often changed pages are embedded. Links follow every save within
/// [`DEBOUNCE`]; the model is expensive, so its work waits.
const EMBED_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// Pause before an update that failed is tried again, e.g. while the CLI
/// holds the index.
const RETRY_DELAY: Duration = Duration::from_secs(2);

/// The worker's progress on the open vault.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum IndexStatus {
    /// The first catch-up has not finished yet.
    #[default]
    Building,
    /// The first catch-up has failed every time so far, last with this error.
    Failed(SemanticError),
    /// An update has succeeded. Later failures are left to the next question,
    /// which catches up itself.
    Ready,
}

impl IndexStatus {
    /// The status after an update with `result`, and whether that is news.
    fn after(&self, result: Result<(), &SemanticError>, recovered: bool) -> (Self, bool) {
        match (self, result) {
            (Self::Ready, Ok(())) => (Self::Ready, recovered),
            (_, Ok(())) => (Self::Ready, true),
            (Self::Ready, Err(_)) => (Self::Ready, false),
            // Only another kind of failure is news: a message that merely
            // varies between attempts would reload the panels on every retry.
            (Self::Failed(old), Err(e)) => {
                (Self::Failed(e.clone()), std::mem::discriminant(old) != std::mem::discriminant(e))
            }
            (Self::Building, Err(e)) => (Self::Failed(e.clone()), true),
        }
    }
}

/// What the watcher tells the worker.
pub(crate) enum IndexEvent {
    /// Files of this object changed.
    Object(String),
    /// Events were lost: look at everything.
    Rescan,
}

pub(crate) struct IndexWorker {
    pub vault: String,
    pub vault_ctx: VaultContext,
    pub sink: EventSink,
    pub gate: Arc<IndexGate>,
    pub full_scan_needed: Arc<AtomicBool>,
    pub status: Arc<Mutex<IndexStatus>>,
}

impl IndexWorker {
    /// Apply watcher events until the watcher is dropped. A full scan runs
    /// first, after lost events and after a failed update.
    pub fn run(&self, rx: Receiver<IndexEvent>) {
        let mut pending: Vec<String> = Vec::new();
        let mut failed = false;
        let mut embed_dirty = false;
        let mut next_embed = Instant::now() + EMBED_INTERVAL;
        loop {
            if !self.full_scan_needed.load(Ordering::SeqCst) && pending.is_empty() {
                match rx.recv_timeout(next_embed.saturating_duration_since(Instant::now())) {
                    Ok(event) => self.collect(event, &mut pending),
                    Err(RecvTimeoutError::Timeout) => {
                        self.embed_if_dirty(&mut embed_dirty, &mut next_embed);
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            loop {
                match rx.recv_timeout(DEBOUNCE) {
                    Ok(event) => self.collect(event, &mut pending),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }

            let result = self.update(&pending);
            pending.clear();
            let recovered = result.is_ok() && std::mem::take(&mut failed);
            self.note(result.as_ref().map(drop), recovered);
            if let Err(e) = result {
                eprintln!("Warning: index update failed, retrying with a full scan: {e}");
                self.full_scan_needed.store(true, Ordering::SeqCst);
                failed = true;
                std::thread::sleep(RETRY_DELAY);
            } else {
                embed_dirty = true;
                // A busy stretch of saves can keep the worker from ever
                // waiting above, so the pass is due here as well.
                if Instant::now() >= next_embed {
                    self.embed_if_dirty(&mut embed_dirty, &mut next_embed);
                }
            }
        }
    }

    fn update(&self, pending: &[String]) -> Result<(), SemanticError> {
        let full = self.full_scan_needed.swap(false, Ordering::SeqCst);
        let _turn = self.gate.hold();
        let mut index = SemanticIndex::open(&self.vault_ctx, IndexOptions::default())?;
        if full { index.catch_up(None) } else { index.catch_up_paths(pending) }.map(drop)
    }

    fn note(&self, result: Result<(), &SemanticError>, recovered: bool) {
        let mut status = lock(&self.status);
        let (next, news) = status.after(result, recovered);
        *status = next;
        drop(status);
        if news {
            let vault = self.vault.clone();
            (self.sink)(match result {
                Ok(()) => AppEvent::IndexReady { vault },
                Err(e) => AppEvent::IndexFailed { vault, message: e.to_string() },
            });
        }
    }

    /// The periodic embedding pass. After a failure the pages stay dirty.
    fn embed_if_dirty(&self, dirty: &mut bool, next: &mut Instant) {
        *next = Instant::now() + EMBED_INTERVAL;
        if !*dirty {
            return;
        }
        match refresh_embeddings_quietly(&self.gate, &self.vault_ctx) {
            Ok(_) => *dirty = false,
            Err(e) => eprintln!("Warning: background embedding failed, retrying in {EMBED_INTERVAL:?}: {e}"),
        }
    }

    fn collect(&self, event: IndexEvent, pending: &mut Vec<String>) {
        match event {
            IndexEvent::Object(uuid) if pending.contains(&uuid) => {}
            IndexEvent::Object(uuid) => pending.push(uuid),
            IndexEvent::Rescan => self.full_scan_needed.store(true, Ordering::SeqCst),
        }
    }
}

impl Services {
    /// Objects that link to `uuid`.
    pub fn backlinks(&self, vault: &str, uuid: &str) -> Result<Vec<BacklinkEntry>, IndexError> {
        self.with_index(vault, uuid, |index, id| index.backlinks(id))
    }

    /// Objects `uuid` links to.
    pub fn outgoing_links(&self, vault: &str, uuid: &str) -> Result<Vec<BacklinkEntry>, IndexError> {
        self.with_index(vault, uuid, |index, id| index.outgoing_links(id))
    }

    /// Ask the open vault's index about an object, once it is built.
    fn with_index<T>(
        &self,
        vault: &str,
        uuid: &str,
        ask: impl FnOnce(&SemanticIndex, &str) -> Result<T, SemanticError>,
    ) -> Result<T, IndexError> {
        let vault_ctx = self.index_ctx(vault)?;
        let (status, full_scan_needed) = match &*lock(&self.local.open) {
            Some(open) if open.id == vault => (Arc::clone(&open.status), Arc::clone(&open.full_scan_needed)),
            _ => return Err(IndexError::Unavailable { message: "the vault is not open".into() }),
        };
        match &*lock(&status) {
            IndexStatus::Building => return Err(IndexError::Building),
            IndexStatus::Failed(e) => return Err(e.clone().into()),
            IndexStatus::Ready => {}
        }
        let _turn = self.local.gate.hold();
        let mut index = SemanticIndex::open(&vault_ctx, IndexOptions::default())?;
        // The watcher keeps the index current; only lost events or a failed
        // update make a full scan necessary here.
        if index.state().stale || full_scan_needed.swap(false, Ordering::SeqCst) {
            index.catch_up(None).inspect_err(|_| full_scan_needed.store(true, Ordering::SeqCst))?;
        }
        // Object folders are named by the lowercase uuid the index uses.
        Ok(ask(&index, &uuid.to_ascii_lowercase())?)
    }

    /// Pages typed as `class`, for a database's reference column. Never waits
    /// for the index: while it is in use, every page comes back with a note.
    pub fn pages_of_class(&self, vault: &str, class: &str) -> ServiceResult<ClassPages> {
        let ctx = self.vault_ctx(vault)?;
        let Some(_turn) = self.local.gate.try_hold() else {
            return Ok(class_pages::all_pages(&ctx, "the index is busy, so all pages are listed")?);
        };
        Ok(class_pages::pages_of_class(&self.index_ctx(vault)?, &ctx, class)?)
    }

    /// The vault's prefixes and their namespaces: `cerbo:`, the built-in ones
    /// and those of `cerbo.toml`, which win. A vocabulary of the vault itself
    /// has its absolute address, as in query results.
    pub fn prefixes(&self, vault: &str) -> ServiceResult<BTreeMap<String, String>> {
        let vault_ctx = self.index_ctx(vault)?;
        let id = IndexLocation::for_vault(&vault_ctx.global.cache_dir, &vault_ctx.vault_path)
            .map_err(|e| e.to_string())?
            .vault_id;
        Ok(resolved_prefixes(&PrefixMap::load_vault(&vault_ctx)?, &id))
    }
}

fn resolved_prefixes(map: &PrefixMap, vault_id: &str) -> BTreeMap<String, String> {
    // Later entries win, as in a query.
    query_prefixes(map, vault_id).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failing_first_catch_up_is_shown_not_loaded_forever() {
        let busy = SemanticError::IndexBusy;
        let broken = SemanticError::Io("index storage: 137".into());

        let (status, news) = IndexStatus::Building.after(Err(&busy), false);
        assert_eq!(status, IndexStatus::Failed(busy.clone()));
        assert!(news);
        assert_eq!(IndexError::from(busy.clone()), IndexError::Busy);

        assert_eq!(status.after(Err(&busy), false), (IndexStatus::Failed(busy.clone()), false));
        let (status, news) = status.after(Err(&broken), false);
        assert_eq!(status, IndexStatus::Failed(broken.clone()));
        assert!(news);
        assert!(matches!(IndexError::from(broken), IndexError::Unavailable { .. }));

        assert_eq!(status.after(Ok(()), true), (IndexStatus::Ready, true));
    }

    #[test]
    fn a_failure_whose_message_varies_is_not_announced_again() {
        let first = SemanticError::Io("index storage: 137".into());
        let again = SemanticError::Io("index storage: 138".into());
        assert_eq!(IndexStatus::Failed(first).after(Err(&again), false), (IndexStatus::Failed(again), false));
    }

    #[test]
    fn a_ready_index_announces_only_its_first_success_and_recoveries() {
        assert_eq!(IndexStatus::Building.after(Ok(()), false), (IndexStatus::Ready, true));
        assert_eq!(IndexStatus::Ready.after(Ok(()), false), (IndexStatus::Ready, false));
        assert_eq!(IndexStatus::Ready.after(Err(&SemanticError::IndexBusy), false), (IndexStatus::Ready, false));
        assert_eq!(IndexStatus::Ready.after(Ok(()), true), (IndexStatus::Ready, true));
    }

    #[test]
    fn prefixes_include_builtins_and_vault_overrides() {
        let mut map = PrefixMap::default();
        map.register("ex", "https://example.org/137/", None);
        map.register("schema", "http://schema.org/", None);
        map.register("own", "cerbo:///00000000-0000-4000-8000-000000000137#", None);
        let vault = "b2c3bff2-312f-4636-b26b-ff2d8352b55c";
        let prefixes = resolved_prefixes(&map, vault);
        assert_eq!(prefixes["ex"], "https://example.org/137/");
        assert_eq!(prefixes["schema"], "http://schema.org/");
        assert_eq!(prefixes["foaf"], "http://xmlns.com/foaf/0.1/");
        assert_eq!(prefixes["own"], format!("cerbo://{vault}/00000000-0000-4000-8000-000000000137#"));
        assert_eq!(prefixes["cerbo"], "cerbo://system/ontology/");
    }
}
