//! The link to `cerboid`, which owns agents, git and temporary objects.
//!
//! One thread connects, starting or replacing the daemon when needed, passes
//! on its events and connects again when the connection breaks. Calls use
//! connections of their own, so a slow one never holds up an approval, and
//! they wait for that thread instead of starting a second daemon.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::{Client, ConnectError};
use cerbo_core::rpc::launch::connect_or_replace;
use cerbo_core::rpc::{CODE_CLIENT_TIMEOUT, CODE_UNAVAILABLE, Call, ClientKind, RpcError};
use serde_json::Value;

use crate::{Backend, Inner, Lane, Notice, lock};

/// How the daemon names this client in its log and its questions.
const NAME: &str = "cerbruno";
const REPLACED: &str = "Restarted Cerbo's background service after an update";

const FIRST_WAIT: Duration = Duration::from_millis(500);
const LONGEST_WAIT: Duration = Duration::from_secs(10);
/// How long the event thread listens before it looks whether the daemon is
/// still there and what else is asked of it.
const TICK: Duration = Duration::from_secs(2);
const PING_LIMIT: Duration = Duration::from_secs(5);
/// Covers replacing an old daemon, which has 10 s to stop, as the new one has
/// to start.
const CALL_LIMIT: Duration = Duration::from_secs(60);

/// Whether the daemon can be reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkStatus {
    Connecting,
    Connected {
        version: String,
        /// Worth telling once, such as that an old daemon was replaced.
        note: Option<String>,
    },
    Unavailable(String),
}

struct State {
    status: LinkStatus,
    /// How many attempts to connect have ended, so that a caller can tell a
    /// new failure from an old one.
    attempts: u64,
}

pub struct DaemonLink {
    backend: Weak<Inner>,
    paths: DaemonPaths,
    state: Mutex<State>,
    changed: Condvar,
    /// Ends the wait between two attempts; `None` until the link is started.
    wake: Mutex<Option<Sender<()>>>,
    /// Connections no call uses now.
    idle: Mutex<Vec<Client>>,
    remote_changes: AtomicBool,
}

impl DaemonLink {
    pub(crate) fn new(backend: Weak<Inner>, cache_dir: &Path) -> DaemonLink {
        DaemonLink {
            backend,
            paths: DaemonPaths::for_user(cache_dir),
            state: Mutex::new(State {
                status: LinkStatus::Unavailable(
                    "The link to Cerbo's background service was not started.".into(),
                ),
                attempts: 0,
            }),
            changed: Condvar::new(),
            wake: Mutex::new(None),
            idle: Mutex::default(),
            remote_changes: AtomicBool::new(false),
        }
    }

    pub(crate) fn paths(&self) -> &DaemonPaths {
        &self.paths
    }

    /// Connect, and keep connected from now on. Returns at once. It is separate
    /// from [`Backend::start`] because it may start a daemon, which stays: a
    /// snapshot or a test without agents must not leave one behind.
    pub fn start(&self) {
        let (sender, woken) = channel();
        {
            let mut wake = lock(&self.wake);
            if wake.is_some() {
                return;
            }
            *wake = Some(sender);
        }
        self.set_status(LinkStatus::Connecting);
        let Some(backend) = self.backend.upgrade().map(Backend) else {
            return;
        };
        // After the start steps, which delete temporary objects: an agent
        // could be making one for this window otherwise.
        backend.run(Lane::Files, move |backend| {
            let backend = Arc::downgrade(&backend.0);
            std::thread::Builder::new()
                .name("daemon-events".into())
                .spawn(move || keep_connected(&backend, &woken))
                .expect("the system can start a thread");
        });
    }

    pub fn status(&self) -> LinkStatus {
        lock(&self.state).status.clone()
    }

    /// Try to connect now instead of after the usual wait.
    pub fn retry(&self) {
        if let Some(wake) = &*lock(&self.wake) {
            wake.send(()).ok();
        }
    }

    /// The window can show remote changes from now on; until then the daemon
    /// keeps them.
    pub fn show_remote_changes(&self) {
        self.remote_changes.store(true, Ordering::SeqCst);
    }

    /// A short call, for the `Daemon` lane. An error with `CODE_UNAVAILABLE`
    /// means that the daemon never got it.
    pub fn call(&self, call: Call) -> Result<Value, RpcError> {
        while let Some(client) = self.take_idle() {
            match self.ask(client, call.clone(), CALL_LIMIT) {
                // The connection broke while idle, so the daemon did not hear it.
                Err(e) if e.message.starts_with("send:") => {}
                answer => return answer,
            }
        }
        self.ask(self.connect(CALL_LIMIT)?, call, CALL_LIMIT)
    }

    fn take_idle(&self) -> Option<Client> {
        lock(&self.idle).pop()
    }

    fn ask(&self, mut client: Client, call: Call, limit: Duration) -> Result<Value, RpcError> {
        let answer = client.call_with_timeout(call, limit);
        if !answer.as_ref().is_err_and(is_broken) {
            lock(&self.idle).push(client);
        }
        answer
    }

    /// A call on a connection of its own, for the `Free` lane: sync, fetch,
    /// commit, drafts. `limit` covers connecting too. After
    /// `CODE_CLIENT_TIMEOUT` the daemon may still finish it.
    pub fn call_slow(&self, call: Call, limit: Duration) -> Result<Value, RpcError> {
        let until = Instant::now() + limit;
        let mut client = self.connect(limit)?;
        client.call_with_timeout(call, left(until))
    }

    /// A connection of its own, for work that listens to events while it asks,
    /// such as the draft of a commit message. For the `Free` lane.
    pub fn connect(&self, limit: Duration) -> Result<Client, RpcError> {
        let until = Instant::now() + limit;
        loop {
            self.wait_connected(until)?;
            match Client::connect(&self.paths.socket, ClientKind::App, Some(NAME)) {
                Ok(client) => return Ok(client),
                // The daemon just went; the event thread sees it in a moment.
                Err(ConnectError::Unavailable(_)) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(ConnectError::VersionMismatch(e) | ConnectError::Rejected(e)) => return Err(e),
                Err(e) => return Err(RpcError::new(CODE_UNAVAILABLE, e.to_string())),
            }
        }
    }

    /// Wait for the attempt that runs now, or for a new one.
    fn wait_connected(&self, until: Instant) -> Result<(), RpcError> {
        let mut state = lock(&self.state);
        let before = state.attempts;
        if matches!(state.status, LinkStatus::Unavailable(_)) {
            if lock(&self.wake).is_none() {
                return Err(unavailable(&state.status));
            }
            self.retry();
        }
        loop {
            match state.status {
                LinkStatus::Connected { .. } => return Ok(()),
                LinkStatus::Unavailable(_) if state.attempts > before => {
                    return Err(unavailable(&state.status));
                }
                _ if left(until).is_zero() => return Err(unavailable(&state.status)),
                _ => {}
            }
            let waited = self.changed.wait_timeout(state, left(until));
            state = waited.unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    fn set_status(&self, status: LinkStatus) {
        let mut state = lock(&self.state);
        if status != LinkStatus::Connecting {
            state.attempts += 1;
        }
        let news = state.status != status;
        state.status = status.clone();
        drop(state);
        self.changed.notify_all();
        if news && let Some(backend) = self.backend.upgrade() {
            Backend(backend).notify(Notice::Link(status));
        }
    }
}

fn left(until: Instant) -> Duration {
    until.saturating_duration_since(Instant::now())
}

fn unavailable(status: &LinkStatus) -> RpcError {
    let why = match status {
        LinkStatus::Unavailable(why) => why,
        _ => "Cerbo's background service did not start in time.",
    };
    RpcError::new(CODE_UNAVAILABLE, why)
}

/// Whether the connection failed, not just the call.
fn is_broken(e: &RpcError) -> bool {
    e.code == CODE_CLIENT_TIMEOUT
        || e.message.starts_with("send:")
        || e.message == "the daemon closed the connection"
}

fn next_wait(wait: Duration) -> Duration {
    (wait * 2).min(LONGEST_WAIT)
}

/// The event thread. It holds the backend only for moments, so that the
/// backend can end.
fn keep_connected(backend: &Weak<Inner>, woken: &Receiver<()>) {
    let mut wait = FIRST_WAIT;
    loop {
        let Some(paths) = backend.upgrade().map(|b| b.daemon.paths.clone()) else {
            return;
        };
        let failure = match connect_or_replace(&paths, ClientKind::App, Some(NAME), None) {
            Ok(connected) => {
                let note = connected.handover.map(|_| REPLACED.to_owned());
                listen(backend, connected.client, note, &mut wait)
            }
            Err(e) => e.message,
        };
        {
            let Some(inner) = backend.upgrade() else {
                return;
            };
            // Made before the break, so they are dead as well.
            lock(&inner.daemon.idle).clear();
            inner.daemon.set_status(LinkStatus::Unavailable(failure));
        }
        match woken.recv_timeout(wait) {
            Ok(()) => wait = FIRST_WAIT,
            Err(RecvTimeoutError::Timeout) => wait = next_wait(wait),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Several calls may have asked for the same attempt.
        while woken.try_recv().is_ok() {}
        let Some(inner) = backend.upgrade() else {
            return;
        };
        inner.daemon.set_status(LinkStatus::Connecting);
    }
}

/// Pass on events until the connection breaks; says why it did.
fn listen(
    backend: &Weak<Inner>,
    mut client: Client,
    mut note: Option<String>,
    wait: &mut Duration,
) -> String {
    let mut asked = None;
    loop {
        let Some(inner) = backend.upgrade() else {
            return String::new();
        };
        let remote_changes = inner.daemon.remote_changes.load(Ordering::SeqCst);
        // The daemon announces a remote commit once, to a client that asked.
        if asked != Some(remote_changes) {
            let subscribe = Call::Subscribe {
                vault: None,
                remote_changes,
            };
            if let Err(e) = client.call(subscribe) {
                return e.message;
            }
            if asked.is_none() {
                *wait = FIRST_WAIT;
                inner.daemon.set_status(LinkStatus::Connected {
                    version: client.welcome().daemon_version.clone(),
                    note: note.take(),
                });
            }
            asked = Some(remote_changes);
        }
        drop(inner);
        match client.next_event(TICK) {
            Ok(Some(event)) => {
                if let Some(backend) = backend.upgrade().map(Backend) {
                    backend.notify(Notice::Daemon(Box::new(event)));
                }
            }
            // Quiet, or gone: the client cannot tell.
            Ok(None) => {
                if let Err(e) = client.call_with_timeout(Call::Ping, PING_LIMIT) {
                    return format!(
                        "Cerbo's background service stopped answering: {}",
                        e.message
                    );
                }
            }
            Err(e) => return e,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_up_to_ten_seconds() {
        let waits = std::iter::successors(Some(FIRST_WAIT), |w| Some(next_wait(*w)));
        let millis: Vec<_> = waits.take(7).map(|w| w.as_millis()).collect();
        assert_eq!(millis, [500, 1000, 2000, 4000, 8000, 10_000, 10_000]);
    }

    #[test]
    fn a_refusal_does_not_break_the_connection() {
        assert!(is_broken(&RpcError::failed(
            "the daemon closed the connection"
        )));
        assert!(is_broken(&RpcError::new(CODE_CLIENT_TIMEOUT, "slow")));
        assert!(!is_broken(&RpcError::failed("no such session")));
    }
}
