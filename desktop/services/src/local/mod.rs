//! Files: vaults, objects, the index, settings. Owns the watcher and the open
//! vault's index.

mod attachments;
mod canvases;
mod databases;
mod import;
mod index;
mod links;
mod migration;
mod objects;
mod ontologies;
mod opener;
mod pages;
mod search_history;
mod semantic;
mod settings;
mod storage;
mod temporary;
mod vaults;
mod views;
mod watcher;

pub use attachments::FetchedAttachment;
pub use import::{ImportPhase, ImportProgress, ImportTarget};
pub use links::hand_over;
pub use migration::MigrationDone;
pub use objects::{TrashEntry, object_types};
pub use ontologies::NewType;
pub use semantic::{SemanticPhase, SemanticProgress, SparqlResult};
pub use settings::GtkSettings;
pub use storage::FolderRename;
pub use vaults::NotFetched;

use crate::{AppEvent, ServiceResult, Services};
use cerbo_core::CerboContext;
use cerbo_core::app_lock::AppLock;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// What this half keeps between calls.
#[derive(Default)]
pub(crate) struct State {
    /// Queues this process's index work.
    gate: Arc<semantic::IndexGate>,
    /// The vault the person sees, with its watcher.
    open: Mutex<Option<watcher::OpenVault>>,
    /// The page texts this app saved, so the watcher does not report them.
    own_writes: Arc<watcher::OwnWrites>,
    /// One load-change-save of a settings file at a time.
    settings: Mutex<()>,
    /// Keeps bulk rewrites of vaults (a migration by the CLI) out while this
    /// app may be saving.
    presence: Mutex<Option<AppLock>>,
    links: Mutex<Option<links::Listener>>,
}

impl State {
    pub fn new(_ctx: &CerboContext) -> ServiceResult<Self> {
        Ok(Self::default())
    }
}

/// A lock whose holder panicked still guards usable data here.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What must happen before the first vault opens. Nothing here stops the app:
/// each failure is a warning.
pub(crate) fn start(services: &Arc<Services>) -> ServiceResult<()> {
    services.rename_id_folders();
    if let Err(e) = services.link_listen() {
        eprintln!("Warning: cerbo: links from other applications will not reach this window: {e}");
    }
    *lock(&services.local.presence) = AppLock::shared(&services.context().cache_dir)
        .inspect_err(|e| eprintln!("Warning: could not take the app lock: {e}"))
        .ok();
    // What a crash left.
    services.clear_temporary_if_first();
    Ok(())
}

impl Services {
    pub(crate) fn local_stop(&self) {
        self.close_open_vault();
        self.clear_temporary_if_first();
        if let Some(listener) = lock(&self.local.links).take() {
            listener.stop();
        }
        lock(&self.local.presence).take();
    }

    /// The app that takes the links is the first one that runs; a second one
    /// must not delete what the first still shows.
    fn clear_temporary_if_first(&self) {
        if lock(&self.local.links).is_none() {
            return;
        }
        if let Err(e) = self.temporary_clear() {
            eprintln!("Warning: could not delete the temporary objects: {e}");
        }
    }

    /// Run a change of vault files. A guide file (`README.md`, `AGENTS.md`)
    /// that could not follow it is reported to the window.
    fn changing<T>(&self, work: impl FnOnce() -> Result<T, String>) -> ServiceResult<T> {
        let (out, warnings) = cerbo_core::guide::collecting_warnings(work);
        if !warnings.is_empty() {
            for warning in &warnings {
                eprintln!("Warning: {warning}");
            }
            self.emit(AppEvent::GuideWarnings(warnings));
        }
        Ok(out?)
    }
}
