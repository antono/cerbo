//! Replacing a daemon of another protocol version (change
//! `restart-stale-daemon`, spec `daemon-version-handover`): a client meets a
//! stand-in old daemon on a temporary socket and must end it and start the
//! real `cerboid` binary, or refuse when it is the one that is out of date.
//!
//! The stand-ins hold the instance lock and the socket as a real daemon does.
//! One that is too old for administration lines runs as a child process (this
//! test binary run again), so it can be ended by its pid; it is the only
//! process any test here signals.

use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client;
use cerbo_core::rpc::launch::{self, Connected};
use cerbo_core::rpc::{
    AdminAction, AdminInfo, AdminReply, AdminRequest, Call, ClientKind, RpcError, ServerMessage, CODE_PROTOCOL_MISMATCH,
    PROTOCOL_VERSION,
};
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Set in the child process that plays a daemon too old for administration
/// lines: the runtime directory it serves.
const FAKE_DIR_ENV: &str = "CERBO_TEST_FAKE_OLD_DAEMON_DIR";
/// Set too when that child plays a daemon from before pids were written
/// into the lock file: it leaves the file empty.
const FAKE_NO_PID_ENV: &str = "CERBO_TEST_FAKE_OLD_DAEMON_NO_PID";
/// The shell the child is started through, with SIGTERM ignored (`trap ''
/// TERM`, kept across `exec`), for a daemon that SIGTERM does not end.
const IGNORE_TERM_SHELL: &str = "trap '' TERM; exec \"$0\" \"$@\"";

/// These tests start processes and share nothing else; one at a time keeps
/// a fork of one test from holding another's freshly written script open.
static SERIAL: Mutex<()> = Mutex::new(());

struct Env {
    _tmp: tempfile::TempDir,
    paths: DaemonPaths,
    /// Runs the real `cerboid` with this test's runtime, config and cache
    /// directories.
    launcher: PathBuf,
}

fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let run = tmp.path().join("run");
    let paths = DaemonPaths::in_dir(run.join("cerbo"));
    let launcher = tmp.path().join("cerboid-launcher");
    std::fs::write(
        &launcher,
        format!(
            "#!/bin/sh\nexport XDG_RUNTIME_DIR='{}'\nexport XDG_CONFIG_HOME='{}'\nexport XDG_CACHE_HOME='{}'\nexec '{}' \"$@\"\n",
            run.display(),
            tmp.path().join("config").display(),
            tmp.path().join("cache").display(),
            env!("CARGO_BIN_EXE_cerboid"),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755)).unwrap();
    Env { _tmp: tmp, paths, launcher }
}

impl Env {
    fn connect(&self) -> Result<Connected, RpcError> {
        launch::connect_or_replace_with(&self.paths, Some(&self.launcher), ClientKind::App, Some("test"), None)
    }
}

impl Drop for Env {
    /// Stop the real daemon a test started, so none outlives the test.
    fn drop(&mut self) {
        if let Ok(info) = client::admin(&self.paths.socket, AdminAction::Stop)
            && info.protocol == PROTOCOL_VERSION
        {
            let deadline = Instant::now() + Duration::from_secs(20);
            while self.paths.daemon_alive() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// ── Stand-in old daemons ─────────────────────────────────────────────────────

/// How a stand-in answers.
#[derive(Clone, Copy)]
struct Old {
    protocol: u32,
    /// Answers `status` and `stop` administration lines.
    knows_admin: bool,
    /// Also answers the `shutdown` administration line.
    knows_shutdown: bool,
    /// The pid it says it has.
    pid: u32,
    /// Writes its pid into its lock file; daemons from before
    /// administration lines did not.
    writes_pid: bool,
    /// Answers a request to exit but keeps running (a hung daemon).
    ignores_exit: bool,
}

/// Hold the lock (with `old.pid` in it when it `writes_pid`) and serve the socket until `stop` is
/// set or an exit is asked for; then remove the socket and free the lock.
/// Every administration line it gets is noted in `heard`.
fn serve_old(paths: &DaemonPaths, old: Old, stop: &AtomicBool, heard: &Mutex<Vec<AdminAction>>) {
    paths.prepare_dir().unwrap();
    let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&paths.lock).unwrap();
    lock.try_lock().unwrap();
    lock.set_len(0).unwrap();
    if old.writes_pid {
        (&lock).write_all(old.pid.to_string().as_bytes()).unwrap();
    }
    let listener = UnixListener::bind(&paths.socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    while !stop.load(Ordering::SeqCst) {
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut line = String::new();
        let _ = BufReader::new(&stream).read_line(&mut line);
        let mut out = stream;
        let admin = serde_json::from_str::<AdminRequest>(line.trim()).ok().map(|r| r.admin);
        let understood = match &admin {
            Some(AdminAction::Status | AdminAction::Stop) => old.knows_admin,
            Some(AdminAction::Shutdown { .. }) => old.knows_shutdown,
            None => false,
        };
        if let Some(action) = admin.clone().filter(|_| understood) {
            // Noted before the answer, so a client that has its answer can
            // rely on `heard` holding the request.
            heard.lock().unwrap().push(action.clone());
            let info = AdminInfo { protocol: old.protocol, version: "0.0.7".into(), pid: old.pid, uptime_secs: 137 };
            let _ = writeln!(out, "{}", serde_json::to_string(&AdminReply { admin: info }).unwrap());
            // As cerboid does: a shutdown only from a newer client.
            let exits = match &action {
                AdminAction::Status => false,
                AdminAction::Stop => true,
                AdminAction::Shutdown { from_protocol, .. } => *from_protocol > old.protocol,
            } && !old.ignores_exit;
            if exits {
                break;
            }
        } else {
            if let Some(action) = admin {
                heard.lock().unwrap().push(action);
            }
            // What an old daemon says to anything it does not know.
            let error = RpcError::new(
                CODE_PROTOCOL_MISMATCH,
                format!("this program speaks protocol {} but the other side speaks {PROTOCOL_VERSION}", old.protocol),
            );
            let _ = writeln!(out, "{}", serde_json::to_string(&ServerMessage::Error { error }).unwrap());
        }
    }
    // Stop accepting, then go as a daemon goes: socket first, lock last.
    drop(listener);
    let _ = std::fs::remove_file(&paths.socket);
    drop(lock);
}

/// A stand-in on a thread of this process.
struct OldInProcess {
    stop: Arc<AtomicBool>,
    heard: Arc<Mutex<Vec<AdminAction>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl OldInProcess {
    fn start(paths: &DaemonPaths, old: Old) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let heard = Arc::new(Mutex::new(Vec::new()));
        let (paths_t, stop_t, heard_t) = (paths.clone(), Arc::clone(&stop), Arc::clone(&heard));
        let thread = std::thread::spawn(move || serve_old(&paths_t, old, &stop_t, &heard_t));
        wait_until("the old daemon's socket", || paths.socket.exists() && paths.daemon_alive());
        Self { stop, heard, thread: Some(thread) }
    }

    fn heard(&self) -> Vec<AdminAction> {
        self.heard.lock().unwrap().clone()
    }

    fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for OldInProcess {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Not a test: the body of the child process that plays a daemon too old
/// for administration lines. Returns at once in a normal test run.
#[test]
fn fake_old_daemon_process() {
    let Some(dir) = std::env::var_os(FAKE_DIR_ENV) else { return };
    let paths = DaemonPaths::in_dir(PathBuf::from(dir));
    let writes_pid = std::env::var_os(FAKE_NO_PID_ENV).is_none();
    let old = Old { protocol: 3, knows_admin: false, knows_shutdown: false, pid: std::process::id(), writes_pid, ignores_exit: false };
    // Runs until SIGTERM ends the process.
    serve_old(&paths, old, &AtomicBool::new(false), &Mutex::new(Vec::new()));
}

fn spawn_old_process(paths: &DaemonPaths) -> std::process::Child {
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "fake_old_daemon_process", "--nocapture", "--test-threads=1"])
        .env(FAKE_DIR_ENV, &paths.dir)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    wait_until("the old daemon process", || paths.socket.exists() && paths.lock_pid() == Some(child.id()));
    child
}

/// Like [`spawn_old_process`], for a process that ignores SIGTERM: it is
/// started through `sh`, which `exec`s it with the signal ignored.
fn spawn_old_process_ignoring_sigterm(paths: &DaemonPaths) -> std::process::Child {
    let child = std::process::Command::new("sh")
        .args(["-c", IGNORE_TERM_SHELL])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "fake_old_daemon_process", "--nocapture", "--test-threads=1"])
        .env(FAKE_DIR_ENV, &paths.dir)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    wait_until("the old daemon process", || paths.socket.exists() && paths.lock_pid() == Some(child.id()));
    child
}

/// The error of a client whose old daemon does not go: it names the pid and
/// tells the user to stop it (spec `daemon-version-handover`).
fn assert_still_runs(error: &RpcError, pid: u32, what: &str) {
    let message = &error.message;
    assert!(message.contains(&format!("cerboid (pid {pid}) {what} after 10s")), "{message}");
    assert!(message.contains("`cerbo daemon stop`"), "{message}");
}

/// Like [`spawn_old_process`], for a daemon from before pids were written
/// into the lock file: the file stays empty, and the process is named
/// `cerboid` (run through a link of that name in `dir`), as a real one is.
fn spawn_old_process_without_pid(paths: &DaemonPaths, dir: &std::path::Path) -> std::process::Child {
    let exe = dir.join("cerboid");
    std::os::unix::fs::symlink(std::env::current_exe().unwrap(), &exe).unwrap();
    let child = std::process::Command::new(&exe)
        .args(["--exact", "fake_old_daemon_process", "--nocapture", "--test-threads=1"])
        .env(FAKE_DIR_ENV, &paths.dir)
        .env(FAKE_NO_PID_ENV, "1")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    wait_until("the old daemon process", || {
        paths.socket.exists() && launch::socket_peer_pid(&paths.socket) == Some(child.id())
    });
    assert_eq!(paths.lock_pid(), None, "its lock file names no process");
    child
}

fn assert_new_daemon_serves(env: &Env, connected: &mut Connected) {
    assert_eq!(connected.client.welcome().protocol, PROTOCOL_VERSION);
    assert_eq!(connected.client.call(Call::Ping).unwrap(), json!("pong"));
    let pid = connected.client.welcome().pid;
    assert_ne!(pid, std::process::id(), "the real cerboid binary serves now");
    assert_eq!(env.paths.lock_pid(), Some(pid), "the new daemon holds the instance lock");
}

/// The request to exit that an updated client sends.
fn update_shutdown() -> AdminAction {
    AdminAction::Shutdown { reason: "update".into(), from_protocol: PROTOCOL_VERSION }
}

// ── Replace an older daemon ──────────────────────────────────────────────────

/// Spec scenario "Desktop after an update": the app of protocol 14 meets a
/// cerboid of protocol 7, which exits when asked; a new one starts.
#[test]
fn an_older_daemon_is_asked_to_exit_and_a_new_one_serves() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let env = env();
    let old = OldInProcess::start(
        &env.paths,
        Old { protocol: 7, knows_admin: true, knows_shutdown: true, pid: std::process::id(), writes_pid: true, ignores_exit: false },
    );

    let mut connected = env.connect().expect("the old daemon is replaced");
    let handover = connected.handover.clone().expect("a handover happened");
    assert_eq!(handover.old_protocol, Some(7));
    assert_eq!(handover.old_pid, Some(std::process::id()));
    assert!(!handover.signalled, "a daemon that understands the request is never signalled");
    assert_eq!(
        old.heard(),
        vec![AdminAction::Status, update_shutdown()],
        "asked for its protocol, then to exit for an update"
    );
    assert!(!old.is_running());
    assert_new_daemon_serves(&env, &mut connected);

    // The next client just connects: nothing more to replace.
    let again = env.connect().unwrap();
    assert!(again.handover.is_none());
    assert!(!again.started);
}

/// A daemon that knows administration lines but not the request to exit
/// for an update is stopped with the plain stop line, still not signalled.
#[test]
fn a_daemon_without_the_shutdown_line_is_stopped_with_the_stop_line() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let env = env();
    let old = OldInProcess::start(
        &env.paths,
        Old { protocol: 7, knows_admin: true, knows_shutdown: false, pid: std::process::id(), writes_pid: true, ignores_exit: false },
    );

    let mut connected = env.connect().expect("the old daemon is replaced");
    assert!(!connected.handover.as_ref().unwrap().signalled);
    assert_eq!(
        old.heard(),
        vec![AdminAction::Status, update_shutdown(), AdminAction::Status, AdminAction::Stop],
        "asked to exit, then, still the same old daemon, to stop"
    );
    assert_new_daemon_serves(&env, &mut connected);
}

/// Spec scenario "Two clients at once": exactly one new cerboid runs and
/// both clients are connected to it.
#[test]
fn two_updated_clients_at_once_end_up_on_one_new_daemon() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let env = env();
    let _old = OldInProcess::start(
        &env.paths,
        Old { protocol: 7, knows_admin: true, knows_shutdown: true, pid: std::process::id(), writes_pid: true, ignores_exit: false },
    );

    let barrier = std::sync::Barrier::new(2);
    let pids: Vec<u32> = std::thread::scope(|s| {
        let clients: Vec<_> = (0..2)
            .map(|_| {
                s.spawn(|| {
                    barrier.wait();
                    let mut connected = env.connect().expect("each client connects");
                    assert_eq!(connected.client.call(Call::Ping).unwrap(), json!("pong"));
                    connected.client.welcome().pid
                })
            })
            .collect();
        clients.into_iter().map(|c| c.join().unwrap()).collect()
    });
    assert_eq!(pids[0], pids[1], "both clients talk to the same daemon");
    assert_eq!(env.paths.lock_pid(), Some(pids[0]));
    let mut connected = env.connect().unwrap();
    assert_eq!(connected.client.welcome().pid, pids[0], "and it is the only one");
    assert!(connected.handover.is_none());
    assert_new_daemon_serves(&env, &mut connected);
}

/// A request to exit meant for an old daemon that reaches a daemon of the
/// asking client's own protocol (another client replaced the old one in
/// between) only gets an answer: the daemon and its clients carry on.
#[test]
fn a_shutdown_from_a_client_of_the_same_protocol_is_only_answered() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let env = env();
    let mut connected = env.connect().expect("a daemon starts");
    let pid = connected.client.welcome().pid;

    let answer = client::admin(&env.paths.socket, update_shutdown()).unwrap();
    assert_eq!((answer.pid, answer.protocol), (pid, PROTOCOL_VERSION));
    // An older client may not make it exit either (design D1).
    let older = AdminAction::Shutdown { reason: "update".into(), from_protocol: PROTOCOL_VERSION - 1 };
    assert_eq!(client::admin(&env.paths.socket, older).unwrap().pid, pid);

    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(connected.client.call(Call::Ping).unwrap(), json!("pong"), "the connected client keeps working");
    assert!(env.paths.daemon_alive());
    assert_eq!(env.paths.lock_pid(), Some(pid));
}

// ── Daemon too old to be asked ───────────────────────────────────────────────

/// A daemon that does not understand administration lines is ended with
/// SIGTERM to the pid in its pid file, which owns the socket.
#[test]
fn a_daemon_too_old_to_be_asked_is_ended_by_its_pid() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let env = env();
    let mut old = spawn_old_process(&env.paths);
    let old_pid = old.id();

    let connected = env.connect();
    if connected.is_err() {
        // Fail with the client's error, not hang on a child still running.
        let _ = old.kill();
    }
    let status = old.wait().unwrap();
    let mut connected = connected.expect("the old daemon is replaced");
    let handover = connected.handover.clone().unwrap();
    assert_eq!(handover.old_pid, Some(old_pid));
    assert_eq!(handover.old_protocol, None, "too old to say its protocol");
    assert!(handover.signalled);
    use std::os::unix::process::ExitStatusExt;
    // SIGTERM is 15 on every Unix Cerbo runs on.
    assert_eq!(status.signal(), Some(15), "ended by SIGTERM: {status:?}");
    assert_new_daemon_serves(&env, &mut connected);
}

/// A real daemon too old for administration lines also predates the pid in
/// its lock file: the `cerboid` process that owns the socket is ended.
#[test]
fn a_daemon_too_old_to_write_its_pid_is_ended_as_the_socket_owner() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let env = env();
    let mut old = spawn_old_process_without_pid(&env.paths, env._tmp.path());
    let old_pid = old.id();

    let connected = env.connect();
    if connected.is_err() {
        // Fail with the client's error, not hang on a child still running.
        let _ = old.kill();
    }
    let status = old.wait().unwrap();
    let mut connected = connected.expect("the old daemon is replaced");
    let handover = connected.handover.clone().unwrap();
    assert_eq!(handover.old_pid, Some(old_pid));
    assert!(handover.signalled);
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(status.signal(), Some(15), "ended by SIGTERM: {status:?}");
    assert_new_daemon_serves(&env, &mut connected);
}

/// Spec scenario "Pid file of another process": no signal is sent and the
/// client fails naming the pid.
#[test]
fn a_pid_file_naming_another_process_is_never_signalled() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let env = env();
    let mut bystander = std::process::Command::new("sleep").arg("60").spawn().unwrap();
    let pid = bystander.id();
    // The socket belongs to this test process; the pid file names `sleep`.
    let old = OldInProcess::start(&env.paths, Old { protocol: 3, knows_admin: false, knows_shutdown: false, pid, writes_pid: true, ignores_exit: false });

    let error = env.connect().err().expect("the client must fail");
    assert!(error.message.contains(&format!("process {pid}")), "{}", error.message);
    assert!(error.message.contains("nothing was signalled"), "{}", error.message);
    assert!(bystander.try_wait().unwrap().is_none(), "the process named in the pid file still runs");
    assert!(old.is_running(), "the old daemon was left alone");
    assert!(old.heard().iter().all(|a| *a == AdminAction::Status), "it was only asked who it is: {:?}", old.heard());
    bystander.kill().unwrap();
    bystander.wait().unwrap();
}

/// Spec: "If the daemon still runs after 10 seconds, the client SHALL fail
/// naming the pid and telling the user to stop it" — for a daemon that
/// answers the request to exit but keeps running.
#[test]
fn an_older_daemon_that_does_not_exit_when_asked_fails_the_client() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let env = env();
    let pid = std::process::id();
    let old = OldInProcess::start(
        &env.paths,
        Old { protocol: 7, knows_admin: true, knows_shutdown: true, pid, writes_pid: true, ignores_exit: true },
    );

    let started = Instant::now();
    let error = env.connect().err().expect("the client must fail");
    assert!(started.elapsed() >= launch::HANDOVER_TIMEOUT, "it waited the handover time first");
    assert_still_runs(&error, pid, "was asked to exit for an update but still runs");
    assert_eq!(old.heard(), vec![AdminAction::Status, update_shutdown()], "asked once, never signalled");
    assert!(old.is_running(), "the old daemon was left running");
}

/// The same for a daemon too old to be asked, which SIGTERM does not end.
#[test]
fn a_daemon_that_survives_sigterm_fails_the_client() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let env = env();
    let mut old = spawn_old_process_ignoring_sigterm(&env.paths);
    let pid = old.id();

    let result = env.connect();
    let still_running = old.try_wait().unwrap().is_none();
    let _ = old.kill();
    let _ = old.wait();
    let error = result.err().expect("the client must fail");
    assert!(still_running, "the old daemon ignored SIGTERM");
    assert_still_runs(&error, pid, "was sent SIGTERM but still runs");
}

// ── Older client never replaces a newer daemon ───────────────────────────────

/// Spec scenario "Old CLI": a client of a lower protocol fails with the
/// update message and the daemon keeps running.
#[test]
fn an_older_client_never_stops_a_newer_daemon() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let env = env();
    let newer = PROTOCOL_VERSION + 1;
    let old = OldInProcess::start(
        &env.paths,
        Old { protocol: newer, knows_admin: true, knows_shutdown: true, pid: std::process::id(), writes_pid: true, ignores_exit: false },
    );

    let error = env.connect().err().expect("an older client must fail");
    assert_eq!(error.code, CODE_PROTOCOL_MISMATCH);
    assert_eq!(
        error.message,
        format!(
            "this cerbo (protocol {PROTOCOL_VERSION}) is older than the running cerboid (protocol {newer}); update Cerbo"
        )
    );
    assert_eq!(old.heard(), vec![AdminAction::Status], "never asked to exit");
    assert!(old.is_running(), "the newer daemon keeps running");
    assert!(env.paths.daemon_alive());
}
