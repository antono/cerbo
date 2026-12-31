//! What cerbruno does behind its window: the vaults and their files, the
//! index, and the link to the daemon. Nothing here knows the toolkit.

mod daemon;
pub mod index;
mod lanes;
mod session;
mod start;
mod watch;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use cerbo_core::app_lock::AppLock;
use cerbo_core::layout::{self, Layout};
use cerbo_core::rpc;
use cerbo_core::semantic::set_sync_watched;
use cerbo_core::vault::{self, Vault};
use cerbo_core::{CerboContext, state, vault_folder, vault_identity};

pub use daemon::{DaemonLink, LinkStatus};
pub use lanes::{Lane, no_panic, skip_destructors};
pub use session::{FolderRename, Gate, NotFetched, ObjectList, Saved, VaultSession};

/// Wakes the window's thread, so that it looks for finished jobs and notices.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Something that happened without being asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// A title, type or path changed, or an object came or went.
    ObjectsChanged {
        vault: String,
    },
    /// The contents of these objects changed on disk, by us or by another
    /// program: the text of a page, a table, a canvas, an attached file.
    FilesChanged {
        vault: String,
        uuids: Vec<String>,
    },
    /// After each [`LinkStatus::Connected`], and after `rpc::Event::Resync`,
    /// events may have been missed: read again what came from the daemon.
    Link(LinkStatus),
    Daemon(Box<rpc::Event>),
    /// What could not be done besides the work asked for.
    Warnings(Vec<String>),
    /// A job panicked; its answer will never come.
    JobFailed(String),
}

/// Everything behind the window. Cheap to clone; all clones are one backend,
/// and its threads end with the last clone.
#[derive(Clone)]
pub struct Backend(Arc<Inner>);

struct Inner {
    dirs: CerboContext,
    lanes: lanes::Lanes,
    daemon: DaemonLink,
    /// Tells other programs that an app runs, from the first job on.
    presence: Mutex<Option<AppLock>>,
    waker: Mutex<Option<Waker>>,
    /// Set by a wake that came before there was a waker.
    woken: AtomicBool,
    notify: Sender<Notice>,
    notices: Mutex<Receiver<Notice>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Backend {
    /// The backend for Cerbo's config and cache folders. Returns at once; the
    /// start steps are the first job of the `Files` lane. The link to the
    /// daemon is started apart, with [`DaemonLink::start`].
    pub fn start(dirs: CerboContext) -> Backend {
        // A save then leaves a busy index alone instead of waiting for it:
        // every question catches up with the files first.
        set_sync_watched(true);
        let (notify, notices) = channel();
        let backend = Backend(Arc::new_cyclic(|inner| Inner {
            daemon: DaemonLink::new(inner.clone(), &dirs.cache_dir),
            dirs,
            lanes: lanes::Lanes::start(inner.clone()),
            presence: Mutex::new(None),
            waker: Mutex::new(None),
            woken: AtomicBool::new(false),
            notify,
            notices: Mutex::new(notices),
        }));
        backend.run(Lane::Files, start::prepare);
        backend
    }

    /// Delete the temporary objects, unless another app still shows them. Call
    /// it last, after the final save. The daemon keeps running.
    pub fn quit(&self) -> Result<(), String> {
        skip_destructors();
        start::clear_temporary(self)
    }

    /// Cerbo's own config and cache folders.
    pub fn dirs(&self) -> &CerboContext {
        &self.0.dirs
    }

    /// Call `waker` after every job and notice. The toolkit makes it only when
    /// the window starts, so what was ready before wakes it at once.
    pub fn set_waker(&self, waker: Waker) {
        *lock(&self.0.waker) = Some(waker.clone());
        if self.0.woken.swap(false, Ordering::SeqCst) {
            waker();
        }
    }

    pub fn wake(&self) {
        let waker = lock(&self.0.waker).clone();
        match waker {
            Some(waker) => waker(),
            None => self.0.woken.store(true, Ordering::SeqCst),
        }
    }

    /// Queue a notice for the window.
    pub fn notify(&self, notice: Notice) {
        // The receiver lives as long as the sender: both are in `Inner`.
        self.0.notify.send(notice).ok();
        self.wake();
    }

    pub fn next_notice(&self) -> Option<Notice> {
        lock(&self.0.notices).try_recv().ok()
    }

    /// Run `work` on `lane`, then wake the window.
    pub fn run(&self, lane: Lane, work: impl FnOnce(&Backend) + Send + 'static) {
        self.0.lanes.run(self, lane, Box::new(work));
    }

    /// Wait until everything asked of the `Files` lane so far is done. False
    /// when that takes longer than `limit`.
    pub fn finish_files(&self, limit: Duration) -> bool {
        let (done, wait) = channel();
        self.run(Lane::Files, move |_| {
            done.send(()).ok();
        });
        wait.recv_timeout(limit).is_ok()
    }

    pub fn daemon(&self) -> &DaemonLink {
        &self.0.daemon
    }

    /// Every vault Cerbo knows.
    pub fn vaults(&self) -> Result<Vec<Vault>, String> {
        Ok(vault::vault_list(&self.0.dirs)?.vaults)
    }

    /// The vault in the folder `path`, registered or not. It may be one that
    /// cannot open yet, see [`Backend::gate`].
    pub fn vault_at(&self, path: &Path) -> Result<Vault, String> {
        let path = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let layout = layout::detect(&path);
        if layout != Layout::Flat
            && let Some(vault) = self.vaults()?.into_iter().find(|v| v.path == path)
        {
            return Ok(vault);
        }
        let id = if layout == Layout::Old {
            // Only for the question: the migration gives the vault its real one.
            vault_identity::new_id()
        } else {
            layout::require_vault(&path)?;
            vault_identity::read(&path)?
                .ok_or_else(|| format!("{}: cerbo.toml has no id", path.display()))?
        };
        if let Some(vault) = vault::registered_with_id(&self.0.dirs, &id)?
            && vault.path == path
        {
            return Ok(vault);
        }
        let name = vault_folder::stem(&path)
            .or_else(|| path.file_name()?.to_str())
            .unwrap_or_default()
            .to_owned();
        Ok(Vault {
            id,
            name,
            path,
            is_auto: false,
        })
    }

    /// The vault last active in Cerbo.
    pub fn last_vault(&self) -> Result<Vault, String> {
        let id = state::load_state(&self.0.dirs)?
            .active_vault_id
            .ok_or("No vault is open in Cerbo yet. Start with: cerbruno --vault <folder>")?;
        self.vaults()?
            .into_iter()
            .find(|v| v.id == id)
            .ok_or_else(|| "The vault last open in Cerbo is no longer registered. Start with: cerbruno --vault <folder>".into())
    }

    /// Make `vault` the one that opens next time, here and in the other Cerbo
    /// apps. A vault that is not registered could not be found again, so it is
    /// not remembered.
    pub fn remember_vault(&self, vault: &str) -> Result<(), String> {
        if vault::registered_with_id(&self.0.dirs, vault)?.is_none() {
            return Ok(());
        }
        // `vault_set_active` of core refuses vaults registered automatically.
        state::update(&self.0.dirs, |state| {
            let news = state.active_vault_id.as_deref() != Some(vault);
            state.active_vault_id = Some(vault.to_owned());
            Ok(((), news))
        })
    }

    /// The object last open in `vault`; it may be gone by now.
    pub fn last_page(&self, vault: &str) -> Result<Option<String>, String> {
        let mut state = state::load_state(&self.0.dirs)?;
        Ok(state
            .vault_states
            .remove(vault)
            .and_then(|v| v.last_open_page))
    }

    pub fn remember_page(&self, vault: &str, uuid: Option<&str>) -> Result<(), String> {
        state::update(&self.0.dirs, |state| {
            let vault = state.vault_states.entry(vault.to_owned()).or_default();
            let news = vault.last_open_page.as_deref() != uuid;
            vault.last_open_page = uuid.map(str::to_owned);
            Ok(((), news))
        })
    }

    /// What must be asked before `vault` opens. Reads only.
    pub fn gate(&self, vault: &Vault) -> Gate {
        session::gate(&self.0.dirs, vault)
    }

    /// Open `vault`: bring files of older Cerbo versions up to date, then tell
    /// about every change of its files until the session is dropped. What went
    /// wrong on the way without stopping it comes as [`Notice::Warnings`].
    pub fn open(&self, vault: &Vault) -> Result<VaultSession, String> {
        VaultSession::open(self, vault)
    }
}
