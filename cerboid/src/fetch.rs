//! Background fetch of git-backed vaults (spec `vault-git`, "Background
//! fetch", "Notify about remote changes"; design D8).
//!
//! One timer per served vault: it fetches `origin` when the vault is opened,
//! then every `fetch_interval_minutes` (under `[git]` in the vault's
//! `cerbo.toml`, default 15; 0 turns it off). The setting is read again
//! before each wait, so a change takes effect without a restart. A vault that
//! is not git-backed, or has no `origin`, is skipped at each tick (it may
//! become git-backed later).
//!
//! A fetch only updates the remote-tracking refs ([`cerbo_core::git::fetch`]),
//! so it does not go through the vault's write queue. A failed fetch (the
//! remote is unreachable, credentials are missing) is logged, never shown as
//! a dialog; the last successful fetch time stays in the cache `state.toml`.
//!
//! When the remote branch has commits the local branch lacks, and its head
//! was not announced yet, [`Event::RemoteAhead`] is broadcast. The head is
//! recorded as announced by the connection that writes the event to a client
//! that shows it (one subscribed with `remote_changes`, see the server), not
//! here: until then every fetch broadcasts it again, so the announcement is
//! not lost when the fetch on open runs before the desktop app subscribes, or
//! while only agents and other clients that drop it are connected.

use cerbo_core::git::fetch;
use cerbo_core::rpc::Event;
use cerbo_core::CerboContext;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::broadcast;

/// How often a vault whose background fetch is off looks at its setting
/// again.
const OFF_RECHECK: Duration = Duration::from_secs(60);

/// The fetch interval of a vault, as cerboid uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interval {
    /// Read `fetch_interval_minutes` from the vault's `cerbo.toml` before
    /// each wait.
    FromVault,
    /// A fixed interval (tests).
    Every(Duration),
}

/// Set to a number of milliseconds, every vault is fetched that often
/// instead of at its own interval. For end-to-end tests, which cannot wait a
/// minute for the next fetch.
pub const TEST_INTERVAL_ENV: &str = "CERBO_TEST_FETCH_INTERVAL_MS";

impl Interval {
    /// [`Interval::FromVault`], unless [`TEST_INTERVAL_ENV`] names a valid
    /// interval.
    pub fn from_env() -> Self {
        Self::from_test_value(std::env::var(TEST_INTERVAL_ENV).ok().as_deref())
    }

    fn from_test_value(value: Option<&str>) -> Self {
        match value.map(str::trim).and_then(|v| v.parse::<u64>().ok()) {
            Some(ms) if ms > 0 => Interval::Every(Duration::from_millis(ms)),
            _ => Interval::FromVault,
        }
    }
}

/// A vault's timer; dropping it stops the timer. A fetch already running
/// on its blocking task cannot be aborted: [`FetchTimer::stop`] waits for it.
pub struct FetchTimer {
    task: tokio::task::JoinHandle<()>,
    /// Held by a running fetch, from before it starts until it ends.
    running: Arc<tokio::sync::Mutex<()>>,
    /// Set by [`FetchTimer::stop`]: no fetch starts after it.
    stopped: Arc<AtomicBool>,
}

impl FetchTimer {
    /// Stop the timer and wait until no fetch writes into the vault's git
    /// directory any more (a vault closed for a move, spec `vault-storage`).
    pub async fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.task.abort();
        // A fetch that took the lock before `stopped` was set runs to its
        // end; one that takes it after sees `stopped` and does nothing.
        let _idle = self.running.lock().await;
    }
}

impl Drop for FetchTimer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// What one vault's timer works on.
#[derive(Clone)]
pub struct Target {
    pub root: PathBuf,
    pub vault_id: String,
    pub vault_name: String,
    /// The global context: its cache holds `state.toml`.
    pub ctx: CerboContext,
}

/// Start the timer of one vault on the current runtime.
pub fn start(target: Target, interval: Interval, events: broadcast::Sender<Event>) -> FetchTimer {
    let root = target.root.clone();
    spawn_timer(root, interval, move || fetch_once(&target, &events))
}

/// The timer loop: run the blocking `job` at once, then every interval.
fn spawn_timer(root: PathBuf, interval: Interval, job: impl Fn() + Send + Sync + 'static) -> FetchTimer {
    let running = Arc::new(tokio::sync::Mutex::new(()));
    let stopped = Arc::new(AtomicBool::new(false));
    let job = Arc::new(job);
    let (lock, flag) = (Arc::clone(&running), Arc::clone(&stopped));
    let task = tokio::spawn(async move {
        loop {
            let every = match interval {
                Interval::Every(every) => Some(every),
                Interval::FromVault => {
                    let root = root.clone();
                    let minutes = tokio::task::spawn_blocking(move || fetch::fetch_interval_minutes(&root))
                        .await
                        .unwrap_or(fetch::DEFAULT_FETCH_INTERVAL_MINUTES);
                    // cerbo.toml is shared through the repository: any value
                    // must give a valid wait.
                    (minutes > 0).then(|| Duration::from_secs(minutes.saturating_mul(60)))
                }
            };
            let Some(every) = every else {
                tokio::time::sleep(OFF_RECHECK).await;
                continue;
            };
            // The guard moves into the blocking task, so it is held until
            // the fetch ends even when this loop is aborted meanwhile.
            let guard = Arc::clone(&lock).lock_owned().await;
            if flag.load(Ordering::SeqCst) {
                return;
            }
            let job = Arc::clone(&job);
            let _ = tokio::task::spawn_blocking(move || {
                let _guard = guard;
                job();
            })
            .await;
            tokio::time::sleep(every).await;
        }
    });
    FetchTimer { task, running, stopped }
}

/// Fetch the vault once and announce a new remote head. Blocking.
pub fn fetch_once(target: &Target, events: &broadcast::Sender<Event>) {
    if !cerbo_core::git::is_git_backed(&target.root) {
        return;
    }
    let report = match fetch::fetch_background(&target.root) {
        Ok(Some(report)) => report,
        Ok(None) => return,
        Err(e) => {
            // Messages carry no credentials (GitError redacts them).
            eprintln!("cerboid: background fetch of vault {} failed: {e}", target.vault_name);
            return;
        }
    };
    if let Err(e) = fetch::record_fetched(&target.ctx, &target.vault_id, chrono::Utc::now()) {
        eprintln!("cerboid: cannot note the fetch time of vault {}: {e}", target.vault_name);
    }
    if let Some(ahead) = report.ahead {
        announce(&target.ctx, &target.vault_id, ahead, events);
    }
}

/// Broadcast `ahead` unless its head was announced already.
fn announce(ctx: &CerboContext, vault_id: &str, ahead: fetch::RemoteAhead, events: &broadcast::Sender<Event>) {
    if fetch::is_announced(ctx, vault_id, &ahead.head) {
        return;
    }
    let event = Event::RemoteAhead {
        vault: vault_id.to_string(),
        branch: ahead.branch,
        head: ahead.head,
        count: ahead.count,
        subjects: ahead.subjects,
    };
    // Nobody listening is fine: it goes out again at the next fetch.
    let _ = events.send(event);
}

/// Announce again what an earlier fetch of the vault at `root` found and no
/// client showed yet, from the remote-tracking refs as they are (no
/// network). Called when a client subscribes with `remote_changes`, so a
/// remote head fetched before the desktop window listened (the fetch on open)
/// is shown now, not only after the next fetch. Blocking.
pub fn announce_pending(ctx: &CerboContext, vault_id: &str, root: &std::path::Path, events: &broadcast::Sender<Event>) {
    if !cerbo_core::git::is_git_backed(root) {
        return;
    }
    if let Ok(Some(ahead)) = fetch::remote_ahead(root) {
        announce(ctx, vault_id, ahead, events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_interval_comes_from_the_environment_value() {
        assert_eq!(Interval::from_test_value(None), Interval::FromVault);
        assert_eq!(Interval::from_test_value(Some("")), Interval::FromVault);
        assert_eq!(Interval::from_test_value(Some("0")), Interval::FromVault);
        assert_eq!(Interval::from_test_value(Some("soon")), Interval::FromVault);
        assert_eq!(Interval::from_test_value(Some("137")), Interval::Every(Duration::from_millis(137)));
    }

    /// Closing a vault for a move waits for a fetch that is running, and no
    /// fetch starts after it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stop_waits_for_a_running_fetch() {
        use std::sync::atomic::AtomicUsize;
        use std::sync::mpsc;
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = std::sync::Mutex::new(release_rx);
        let started_tx = std::sync::Mutex::new(started_tx);
        let runs = Arc::new(AtomicUsize::new(0));
        let finished = Arc::new(AtomicBool::new(false));
        let (r, f) = (Arc::clone(&runs), Arc::clone(&finished));
        let timer = spawn_timer(PathBuf::from("/nowhere"), Interval::Every(Duration::from_millis(1)), move || {
            r.fetch_add(1, Ordering::SeqCst);
            let _ = started_tx.lock().unwrap().send(());
            // The gate: the fetch runs until the test releases it.
            let _ = release_rx.lock().unwrap().recv();
            f.store(true, Ordering::SeqCst);
        });
        tokio::task::spawn_blocking(move || started_rx.recv().unwrap()).await.unwrap();
        let stop = tokio::spawn(async move {
            timer.stop().await;
            timer
        });
        tokio::time::sleep(Duration::from_millis(137)).await;
        assert!(!stop.is_finished(), "stop answers only after the running fetch ends");
        release_tx.send(()).unwrap();
        let timer = stop.await.unwrap();
        assert!(finished.load(Ordering::SeqCst));
        let after = runs.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(runs.load(Ordering::SeqCst), after, "no fetch starts after stop");
        drop(timer);
    }
}
