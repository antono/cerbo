//! The connection to `cerboid`.
//!
//! - One **event connection**, owned by a thread: it connects (starting the
//!   daemon when none answers), subscribes, hands on what it hears and, when
//!   the connection breaks, connects again after a growing wait.
//! - A **pool** of call connections, so a slow call (starting an agent) never
//!   holds up an approval answer.
//! - A **fresh connection** for work that may take minutes or subscribes
//!   itself (a sync, a commit message draft, the commit at quit).

use crate::{AppEvent, ServiceError, ServiceResult, Services};
use cerbo_core::CerboContext;
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::{Client, ConnectError};
use cerbo_core::rpc::launch::{Connected, connect_or_replace};
use cerbo_core::rpc::{CODE_CLIENT_TIMEOUT, Call, ClientKind, Event, RpcError};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// The name the daemon logs and shows for this client.
const CLIENT_NAME: &str = "cerbo-desktop";

/// Said once after the app replaced a daemon of an older protocol version.
const HANDOVER_NOTE: &str = "Restarted Cerbo's background service after an update";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionState {
    #[default]
    Connecting,
    Connected,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConnectionStatus {
    pub state: ConnectionState,
    /// Why it is unavailable.
    pub message: Option<String>,
    pub daemon_version: Option<String>,
    /// Said once after the app replaced a daemon of an older version.
    pub notice: Option<String>,
}

impl ConnectionStatus {
    fn connected(version: String, notice: Option<String>) -> Self {
        Self { state: ConnectionState::Connected, daemon_version: Some(version), notice, ..Self::default() }
    }

    fn unavailable(message: String) -> Self {
        Self { state: ConnectionState::Unavailable, message: Some(message), ..Self::default() }
    }
}

/// How the event thread paces itself.
#[derive(Debug, Clone, Copy)]
pub(super) struct Timing {
    /// First wait after a failed connection.
    backoff_start: Duration,
    /// The wait never grows beyond this.
    backoff_max: Duration,
    /// How long the thread waits for an event before it checks the connection.
    tick: Duration,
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

fn next_backoff(previous: Duration, timing: &Timing) -> Duration {
    (previous * 2).min(timing.backoff_max)
}

/// What the event thread reports.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Notice {
    Connection(ConnectionStatus),
    Event(Event),
}

type Connector = Box<dyn Fn(&DaemonPaths) -> Result<Connected, RpcError> + Send + Sync>;
type Sink = Box<dyn Fn(Notice) + Send>;

struct Shared {
    paths: DaemonPaths,
    connect: Connector,
    timing: Timing,
    status: Mutex<ConnectionStatus>,
    /// Idle call connections.
    pool: Mutex<Vec<Client>>,
    /// Wakes the event thread out of its wait.
    wake: Sender<()>,
    /// The window can show remote changes: the event connection subscribes
    /// with `remote_changes` from then on.
    remote_changes: AtomicBool,
    /// For the next `connected` status.
    note: Mutex<Option<String>>,
    stopping: AtomicBool,
}

impl Shared {
    fn connect(&self) -> Result<Client, RpcError> {
        let connected = (self.connect)(&self.paths)?;
        if connected.handover.is_some() {
            *lock(&self.note) = Some(HANDOVER_NOTE.to_owned());
        }
        Ok(connected.client)
    }

    fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone)]
pub(super) struct DaemonLink {
    shared: Arc<Shared>,
    /// Taken by the event thread.
    woken: Arc<Mutex<Option<Receiver<()>>>>,
}

impl DaemonLink {
    pub fn new(paths: DaemonPaths, connect: Connector, timing: Timing) -> Self {
        let (wake, woken) = channel();
        Self {
            shared: Arc::new(Shared {
                paths,
                connect,
                timing,
                status: Mutex::default(),
                pool: Mutex::default(),
                wake,
                remote_changes: AtomicBool::new(false),
                note: Mutex::default(),
                stopping: AtomicBool::new(false),
            }),
            woken: Arc::new(Mutex::new(Some(woken))),
        }
    }

    /// The link for `ctx`. With the person's own directories: their daemon,
    /// started when absent and replaced when older. A daemon inherits this
    /// process's environment, so for any other directories (tests, one area
    /// alone) none is started: it would serve the person's vaults. One that
    /// already runs for them is used.
    pub fn for_context(ctx: &CerboContext) -> Self {
        let own = cerbo_core::context::CoreContext::new()
            .is_ok_and(|user| user.config_dir == ctx.config_dir && user.cache_dir == ctx.cache_dir);
        let (paths, connect): (_, Connector) = if own {
            (
                DaemonPaths::for_user(&ctx.cache_dir),
                Box::new(|paths| connect_or_replace(paths, ClientKind::App, Some(CLIENT_NAME), None)),
            )
        } else {
            (DaemonPaths::in_dir(ctx.cache_dir.join("run")), Box::new(connect_only))
        };
        Self::new(paths, connect, Timing::default())
    }

    /// Start the event thread. It reports to `sink` until [`Self::stop`].
    pub fn run(&self, sink: Sink) -> ServiceResult<()> {
        let Some(woken) = lock(&self.woken).take() else { return Ok(()) };
        let shared = Arc::clone(&self.shared);
        std::thread::Builder::new()
            .name("daemon-events".into())
            .spawn(move || event_loop(&shared, &sink, &woken))
            .map(|_| ())
            .map_err(|e| ServiceError::failed(format!("cannot start the thread for daemon events: {e}")))
    }

    /// End the event thread within one tick and close the idle connections.
    pub fn stop(&self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        self.retry();
        lock(&self.shared.pool).clear();
    }

    pub fn paths(&self) -> &DaemonPaths {
        &self.shared.paths
    }

    pub fn status(&self) -> ConnectionStatus {
        lock(&self.shared.status).clone()
    }

    /// Until this is called the daemon keeps a new remote head unannounced,
    /// so none is lost to a window that could not show it yet.
    pub fn show_remote_changes(&self) {
        self.shared.remote_changes.store(true, Ordering::SeqCst);
    }

    /// Skip the wait: connect again now.
    pub fn retry(&self) {
        // A closed channel means the thread has ended.
        let _ = self.shared.wake.send(());
    }

    pub fn connect_fresh(&self) -> Result<Client, RpcError> {
        self.shared.connect()
    }

    /// One call on a pooled connection (a new one when none is idle).
    pub fn call(&self, call: Call) -> Result<Value, RpcError> {
        let pooled = lock(&self.shared.pool).pop();
        let mut client = match pooled {
            Some(client) => client,
            None => self.shared.connect()?,
        };
        let answer = client.call(call);
        // A refusal by the daemon leaves the connection usable.
        let usable = answer.as_ref().err().is_none_or(|e| !is_transport_failure(e));
        if usable && !self.shared.stopping() {
            lock(&self.shared.pool).push(client);
        }
        answer
    }

    /// One long call on a connection of its own: it neither holds a pooled
    /// connection nor ends at the pool's one-minute limit.
    pub fn long_call(&self, call: Call, timeout: Duration) -> Result<Value, RpcError> {
        self.connect_fresh()?.call_with_timeout(call, timeout)
    }
}

fn connect_only(paths: &DaemonPaths) -> Result<Connected, RpcError> {
    match Client::connect(&paths.socket, ClientKind::App, Some(CLIENT_NAME)) {
        Ok(client) => Ok(Connected { client, started: false, handover: None }),
        Err(ConnectError::VersionMismatch(e) | ConnectError::Rejected(e)) => Err(e),
        Err(e) => Err(RpcError::failed(e.to_string())),
    }
}

/// Whether the connection itself failed, not the call. A wrong yes only costs
/// a new connection.
fn is_transport_failure(error: &RpcError) -> bool {
    error.code == CODE_CLIENT_TIMEOUT
        || error.message.starts_with("send:")
        || error.message == "the daemon closed the connection"
        || error.message.starts_with("unreadable message from the daemon")
        // An i/o error while reading, such as a reset connection.
        || error.message.contains("(os error ")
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

fn event_loop(shared: &Shared, sink: &Sink, woken: &Receiver<()>) {
    let mut delay = shared.timing.backoff_start;
    while !shared.stopping() {
        set_status(shared, sink, ConnectionStatus::default());
        let ended = pump(shared, sink);
        // Connections made before the break may be dead as well.
        lock(&shared.pool).clear();
        let Err(reason) = ended else { return };
        set_status(shared, sink, ConnectionStatus::unavailable(reason));
        match woken.recv_timeout(delay) {
            Ok(()) => delay = shared.timing.backoff_start,
            Err(RecvTimeoutError::Timeout) => delay = next_backoff(delay, &shared.timing),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Retries asked for while we waited count once.
        while woken.try_recv().is_ok() {}
    }
}

/// Connect, subscribe and hand on events. `Err` says why the connection could
/// not be made or broke; `Ok` means the link was stopped.
fn pump(shared: &Shared, sink: &Sink) -> Result<(), String> {
    let mut client = shared.connect().map_err(|e| e.message)?;
    let mut remote_changes = shared.remote_changes.load(Ordering::SeqCst);
    let subscribe = |client: &mut Client, remote_changes| {
        client
            .call(Call::Subscribe { vault: None, remote_changes })
            .map(|_| ())
            .map_err(|e| format!("subscribe: {}", e.message))
    };
    subscribe(&mut client, remote_changes)?;
    let notice = lock(&shared.note).take();
    set_status(shared, sink, ConnectionStatus::connected(client.welcome().daemon_version.clone(), notice));
    while !shared.stopping() {
        if !remote_changes && shared.remote_changes.load(Ordering::SeqCst) {
            remote_changes = true;
            subscribe(&mut client, true)?;
        }
        match client.next_event(shared.timing.tick)? {
            Some(event) => sink(Notice::Event(event)),
            // Either quiet or gone, the reader cannot tell: ask.
            None => {
                client
                    .call_with_timeout(Call::Ping, Duration::from_secs(5))
                    .map_err(|e| format!("the daemon stopped answering: {}", e.message))?;
            }
        }
    }
    Ok(())
}

/// Read an answer of the daemon as a type.
pub(super) fn read<T: DeserializeOwned>(answer: Value) -> ServiceResult<T> {
    serde_json::from_value(answer)
        .map_err(|e| ServiceError::failed(format!("the daemon answered something unexpected: {e}")))
}

/// Start the event connection; news goes to the interface.
pub(super) fn start(services: &Arc<Services>) -> ServiceResult<()> {
    let services_of_thread = Arc::downgrade(services);
    services.daemon.link.run(Box::new(move |notice| {
        let Some(services) = services_of_thread.upgrade() else { return };
        services.emit(match notice {
            Notice::Connection(status) => AppEvent::Daemon(status),
            Notice::Event(event) => AppEvent::FromDaemon(event),
        });
    }))
}

impl Services {
    /// The connection now. Does not block.
    pub fn daemon_status(&self) -> ConnectionStatus {
        self.daemon.link.status()
    }

    /// Try again now instead of after the wait.
    pub fn daemon_retry(&self) -> ServiceResult<()> {
        self.daemon.link.retry();
        Ok(())
    }

    /// Where the daemon of this app listens.
    pub fn daemon_paths(&self) -> &DaemonPaths {
        self.daemon.link.paths()
    }

    /// One call to the daemon, starting it when needed.
    pub fn call(&self, call: Call) -> ServiceResult<Value> {
        Ok(self.daemon.link.call(call)?)
    }

    /// [`Self::call`] with the answer as a type.
    pub fn call_as<T: DeserializeOwned>(&self, call: Call) -> ServiceResult<T> {
        read(self.call(call)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::rpc::launch::Handover;
    use cerbo_core::rpc::{ClientHello, PROTOCOL_VERSION, Request, ServerMessage, SessionEvent, SessionEventBody};
    use serde::Serialize;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};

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

    fn write_line<T: Serialize>(stream: &mut UnixStream, message: &T) {
        let mut line = serde_json::to_vec(message).unwrap();
        line.push(b'\n');
        // The client may have gone.
        let _ = stream.write_all(&line);
    }

    /// Answers of a [`fake_daemon`] to one call: the messages to send, and
    /// whether to drop the connection then.
    type Script = Box<dyn Fn(usize, &Request) -> (Vec<ServerMessage>, bool) + Send + Sync>;

    /// A daemon that welcomes each client and answers as `script` says, which
    /// gets the number of the connection.
    fn fake_daemon(dir: &std::path::Path, script: Script) -> DaemonPaths {
        let paths = DaemonPaths::in_dir(dir.to_path_buf());
        let listener = UnixListener::bind(&paths.socket).unwrap();
        let script = Arc::new(script);
        std::thread::spawn(move || {
            for (n, stream) in listener.incoming().enumerate() {
                let Ok(mut stream) = stream else { return };
                let script = Arc::clone(&script);
                std::thread::spawn(move || {
                    let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                    let _: ClientHello = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
                    let welcome =
                        ServerMessage::Welcome { protocol: PROTOCOL_VERSION, daemon_version: "fake".into(), pid: 1 };
                    write_line(&mut stream, &welcome);
                    for line in lines.map_while(Result::ok) {
                        let (answers, drop_it) = script(n, &serde_json::from_str(&line).unwrap());
                        answers.iter().for_each(|a| write_line(&mut stream, a));
                        if drop_it {
                            return;
                        }
                    }
                });
            }
        });
        paths
    }

    /// Answer null; after the answer to `subscribe` send `events`, and drop
    /// the first connection then if `drop_first`: the daemon "restarts".
    fn sends(events: Vec<Event>, drop_first: bool) -> Script {
        Box::new(move |n, request| {
            let mut out = vec![ServerMessage::ok(request.id, Value::Null)];
            let subscribed = matches!(request.call, Call::Subscribe { .. });
            if subscribed {
                out.extend(events.iter().map(|e| ServerMessage::Event { event: e.clone() }));
            }
            (out, subscribed && drop_first && n == 0)
        })
    }

    fn started(paths: DaemonPaths, connect: Connector) -> (DaemonLink, Receiver<Notice>) {
        let link = DaemonLink::new(paths, connect, fast());
        let (tx, rx) = channel();
        link.run(Box::new(move |notice| drop(tx.send(notice)))).unwrap();
        (link, rx)
    }

    fn collect(notices: &Receiver<Notice>, count: usize) -> Vec<Notice> {
        (0..count).map(|_| notices.recv_timeout(Duration::from_secs(5)).expect("a notice in time")).collect()
    }

    #[test]
    fn forwards_events_and_reconnects_after_the_daemon_drops() {
        let dir = tempfile::tempdir().unwrap();
        let paths = fake_daemon(dir.path(), sends(vec![session_event(1)], true));
        let (link, rx) = started(paths, Box::new(connect_only));
        // The first "connecting" is the initial status and is not announced.
        let states: Vec<_> = collect(&rx, 6)
            .iter()
            .map(|n| match n {
                Notice::Connection(c) => format!("{:?}", c.state),
                Notice::Event(_) => "event".into(),
            })
            .collect();
        assert_eq!(states, ["Connected", "event", "Unavailable", "Connecting", "Connected", "event"]);
        assert_eq!(link.status().state, ConnectionState::Connected);
        assert_eq!(link.status().daemon_version.as_deref(), Some("fake"));
    }

    #[test]
    fn a_replaced_daemon_is_noted_in_the_status() {
        let dir = tempfile::tempdir().unwrap();
        // Kept open: a reconnect would take the note before the checks below.
        let paths = fake_daemon(dir.path(), sends(vec![], false));
        let replaced: Connector = Box::new(|paths| {
            let handover = Some(Handover { old_pid: Some(137), old_protocol: Some(1), signalled: false });
            Ok(Connected { handover, ..connect_only(paths)? })
        });
        let (link, rx) = started(paths, replaced);
        let Notice::Connection(status) = collect(&rx, 1).remove(0) else { panic!("an event before the connection") };
        assert_eq!(status.state, ConnectionState::Connected);
        assert_eq!(status.notice.as_deref(), Some("Restarted Cerbo's background service after an update"));
        assert_eq!(link.status(), status);
    }

    #[test]
    fn calls_reuse_a_connection_unless_it_broke() {
        let dir = tempfile::tempdir().unwrap();
        let paths = fake_daemon(
            dir.path(),
            Box::new(|_, request| match request.call {
                Call::Status => (vec![ServerMessage::err(request.id, RpcError::failed("no such session"))], false),
                Call::Vaults => (vec![], true),
                _ => (vec![ServerMessage::ok(request.id, Value::Null)], false),
            }),
        );
        let link = DaemonLink::new(paths, Box::new(connect_only), fast());
        let idle = || lock(&link.shared.pool).len();
        assert_eq!(link.call(Call::Ping).unwrap(), Value::Null);
        assert_eq!(link.call(Call::Ping).unwrap(), Value::Null);
        assert_eq!(idle(), 1, "the connection is reused");
        assert_eq!(link.call(Call::Status).unwrap_err().message, "no such session");
        assert_eq!(idle(), 1, "a refusal keeps it");
        link.call(Call::Vaults).unwrap_err();
        assert_eq!(idle(), 0, "a broken one is dropped");
        assert_eq!(link.call(Call::Ping).unwrap(), Value::Null);
    }

    #[test]
    fn an_unreachable_daemon_is_reported_and_retried() {
        let dir = tempfile::tempdir().unwrap();
        let paths = DaemonPaths::in_dir(dir.path().to_path_buf());
        let link = DaemonLink::new(
            paths,
            Box::new(|_| Err(RpcError::failed("no daemon here"))),
            // Only a retry can end this wait.
            Timing { backoff_start: Duration::from_secs(137), backoff_max: Duration::from_secs(137), ..fast() },
        );
        let (tx, rx) = channel();
        link.run(Box::new(move |notice| drop(tx.send(notice)))).unwrap();
        let unavailable = Notice::Connection(ConnectionStatus::unavailable("no daemon here".into()));
        assert_eq!(collect(&rx, 1), std::slice::from_ref(&unavailable));
        assert!(link.call(Call::Ping).is_err());
        link.retry();
        assert_eq!(collect(&rx, 2), [Notice::Connection(ConnectionStatus::default()), unavailable]);
    }

    #[test]
    fn a_stopped_link_says_nothing_more() {
        let dir = tempfile::tempdir().unwrap();
        let paths = fake_daemon(dir.path(), sends(vec![], false));
        let (link, rx) = started(paths, Box::new(connect_only));
        collect(&rx, 1);
        link.call(Call::Ping).unwrap();
        link.stop();
        // The sender lives in the thread: a closed channel means it ended.
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Err(RecvTimeoutError::Disconnected));
        assert!(lock(&link.shared.pool).is_empty());
    }

    #[test]
    fn backoff_doubles_up_to_the_maximum() {
        let t = Timing::default();
        let waits: Vec<_> =
            std::iter::successors(Some(t.backoff_start), |d| Some(next_backoff(*d, &t))).take(7).collect();
        assert_eq!(waits[0], Duration::from_millis(500));
        assert_eq!(waits[1], Duration::from_secs(1));
        assert_eq!(waits[6], Duration::from_secs(10));
    }

    #[test]
    fn remote_changes_are_asked_for_once_the_window_can_show_them() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, seen) = channel();
        let tx = Mutex::new(tx);
        let paths = fake_daemon(
            dir.path(),
            Box::new(move |_, request| {
                if let Call::Subscribe { remote_changes, .. } = request.call {
                    let _ = lock(&tx).send(remote_changes);
                }
                (vec![ServerMessage::ok(request.id, Value::Null)], false)
            }),
        );
        let (link, _rx) = started(paths, Box::new(connect_only));
        assert!(!seen.recv_timeout(Duration::from_secs(5)).unwrap(), "asked too early");
        link.show_remote_changes();
        assert!(seen.recv_timeout(Duration::from_secs(5)).unwrap(), "not asked once it can");
    }

    #[test]
    fn transport_failures_are_told_from_refusals() {
        for broken in ["the daemon closed the connection", "send: gone", "Connection reset by peer (os error 104)"] {
            assert!(is_transport_failure(&RpcError::failed(broken)), "{broken}");
        }
        assert!(is_transport_failure(&RpcError::new(CODE_CLIENT_TIMEOUT, "slow")));
        assert!(!is_transport_failure(&RpcError::failed("no such session")));
    }

    #[test]
    fn other_directories_than_the_persons_never_start_a_daemon() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = CerboContext { config_dir: dir.path().join("config"), cache_dir: dir.path().join("cache") };
        let link = DaemonLink::for_context(&ctx);
        assert_eq!(link.paths().socket, dir.path().join("cache/run/cerboid.sock"));
        let error = link.call(Call::Ping).unwrap_err();
        assert!(error.message.starts_with("cannot connect to "), "{error}");
        assert!(!dir.path().join("cache").exists());
    }
}
