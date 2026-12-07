//! Finding and starting the daemon (design D9: connect first, start only if
//! nothing answers, so no path can create two daemons; the daemon's own
//! single-instance lock settles a race), and replacing a daemon of an older
//! protocol version (change `restart-stale-daemon`).

use super::client::{self, AdminError, Client, ConnectError};
use super::{AdminAction, ClientKind, RpcError, CODE_PROTOCOL_MISMATCH, PROTOCOL_VERSION, SHUTDOWN_REASON_UPDATE};
use crate::daemon_paths::DaemonPaths;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Environment variable naming the `cerboid` binary to start.
pub const DAEMON_BIN_ENV: &str = "CERBOID_BIN";

/// How long a started daemon gets to accept connections.
const START_TIMEOUT: Duration = Duration::from_secs(10);

/// The `cerboid` binary: `$CERBOID_BIN`, else the one beside the running
/// program, else the first on `PATH`.
pub fn find_daemon_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(DAEMON_BIN_ENV).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(path));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(sibling) = exe.parent().map(|dir| dir.join("cerboid"))
        && sibling.is_file()
    {
        return Some(sibling);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join("cerboid")).find(|p| p.is_file())
}

/// Start `cerboid` detached from this process (its own process group, no
/// terminal) and wait until it accepts connections.
pub fn start_daemon(
    paths: &DaemonPaths,
    kind: ClientKind,
    name: Option<&str>,
    vault: Option<&str>,
) -> Result<Client, RpcError> {
    start_daemon_with(paths, None, kind, name, vault)
}

/// [`start_daemon`] with the `cerboid` binary given (`None`: [`find_daemon_binary`]).
pub fn start_daemon_with(
    paths: &DaemonPaths,
    bin: Option<&Path>,
    kind: ClientKind,
    name: Option<&str>,
    vault: Option<&str>,
) -> Result<Client, RpcError> {
    let bin = bin.map(Path::to_path_buf).or_else(find_daemon_binary).ok_or_else(|| {
        RpcError::failed(format!(
            "cannot start the daemon: no `cerboid` next to this program or in PATH (set {DAEMON_BIN_ENV})"
        ))
    })?;
    let spawn = || {
        Command::new(&bin)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| RpcError::failed(format!("cannot start {}: {e}", bin.display())))
    };
    let mut child = spawn()?;

    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        match Client::connect_full(&paths.socket, kind, name, vault, super::PROTOCOL_VERSION) {
            Ok(client) => return Ok(client),
            Err(ConnectError::Unavailable(_)) => {}
            Err(ConnectError::Rejected(error) | ConnectError::VersionMismatch(error)) => return Err(error),
            Err(other) => return Err(RpcError::failed(other.to_string())),
        }
        // A start that failed ends the process. One that exited cleanly lost
        // the race to a daemon that was still shutting down (it held the
        // instance lock a moment longer than its socket): start again.
        if let Ok(Some(status)) = child.try_wait() {
            if !status.success() {
                return Err(RpcError::failed(format!(
                    "{} stopped at start-up ({status}); run it in a terminal to see why",
                    bin.display()
                )));
            }
            std::thread::sleep(Duration::from_millis(100));
            child = spawn()?;
        }
        if Instant::now() >= deadline {
            return Err(RpcError::failed(format!(
                "the daemon did not accept connections within {}s",
                START_TIMEOUT.as_secs()
            )));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Connect to the running daemon, or start one and connect to that. A
/// daemon of an older protocol version is replaced first ([`connect_or_replace`]).
pub fn connect_or_start(
    paths: &DaemonPaths,
    kind: ClientKind,
    name: Option<&str>,
    vault: Option<&str>,
) -> Result<Client, RpcError> {
    connect_or_replace(paths, kind, name, vault).map(|connected| connected.client)
}

// ── Replacing a daemon of an older protocol (change `restart-stale-daemon`) ──

/// How long an old daemon gets to exit after it was asked or signalled.
pub const HANDOVER_TIMEOUT: Duration = Duration::from_secs(10);

/// What happened to a daemon of an older protocol version that a client
/// replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handover {
    /// The old daemon's process id, when it was known.
    pub old_pid: Option<u32>,
    /// Its protocol version; `None` when it was too old to say.
    pub old_protocol: Option<u32>,
    /// Whether it was ended with SIGTERM because it did not understand the
    /// request to exit.
    pub signalled: bool,
}

/// A connection made by [`connect_or_replace`].
pub struct Connected {
    pub client: Client,
    /// This call started a daemon (or found one another client had just
    /// started).
    pub started: bool,
    /// The daemon of an older protocol that was replaced on the way.
    pub handover: Option<Handover>,
}

/// Connect to the running daemon, or start one. A daemon whose protocol
/// version is lower than this program's is asked to exit (or, too old for
/// that, ended with SIGTERM once it is known to own the socket), and a new
/// one is started (spec `daemon-version-handover`). A daemon of a higher
/// protocol version is never touched: this program is the one to update.
pub fn connect_or_replace(
    paths: &DaemonPaths,
    kind: ClientKind,
    name: Option<&str>,
    vault: Option<&str>,
) -> Result<Connected, RpcError> {
    connect_or_replace_with(paths, None, kind, name, vault)
}

/// [`connect_or_replace`] with the `cerboid` binary given (`None`:
/// [`find_daemon_binary`]).
pub fn connect_or_replace_with(
    paths: &DaemonPaths,
    bin: Option<&Path>,
    kind: ClientKind,
    name: Option<&str>,
    vault: Option<&str>,
) -> Result<Connected, RpcError> {
    let connect = || Client::connect_full(&paths.socket, kind, name, vault, PROTOCOL_VERSION);
    match connect() {
        Ok(client) => Ok(Connected { client, started: false, handover: None }),
        Err(ConnectError::Unavailable(_)) => {
            let client = start_daemon_with(paths, bin, kind, name, vault)?;
            Ok(Connected { client, started: true, handover: None })
        }
        Err(ConnectError::VersionMismatch(_)) => {
            let (client, handover) = replace_stale(paths, &connect)?;
            let client = match client {
                Some(client) => client,
                None => start_daemon_with(paths, bin, kind, name, vault)?,
            };
            Ok(Connected { client, started: true, handover: Some(handover) })
        }
        Err(ConnectError::Rejected(error)) => Err(error),
        Err(other) => Err(RpcError::failed(other.to_string())),
    }
}

/// The error of a client older than the running daemon (design D1).
pub fn older_client_error(daemon_protocol: u32) -> RpcError {
    RpcError::new(
        CODE_PROTOCOL_MISMATCH,
        format!(
            "this cerbo (protocol {PROTOCOL_VERSION}) is older than the running cerboid (protocol {daemon_protocol}); \
             update Cerbo"
        ),
    )
}

/// Make the daemon of another protocol version at `paths` go away, so a new
/// one can be started (design D2). `connect` connects with this program's
/// protocol: it tells when the old daemon is gone, or when another client
/// already started the new one, which the answer then carries.
pub fn replace_stale(
    paths: &DaemonPaths,
    connect: &dyn Fn() -> Result<Client, ConnectError>,
) -> Result<(Option<Client>, Handover), RpcError> {
    let deadline = || Instant::now() + HANDOVER_TIMEOUT;
    match client::admin(&paths.socket, AdminAction::Status) {
        Ok(info) if info.protocol > PROTOCOL_VERSION => Err(older_client_error(info.protocol)),
        Ok(info) => {
            let handover = Handover { old_pid: Some(info.pid), old_protocol: Some(info.protocol), signalled: false };
            // Our own protocol: another client replaced the old daemon
            // meanwhile. Otherwise ask the old one to exit.
            if info.protocol < PROTOCOL_VERSION {
                let asked = client::admin(
                    &paths.socket,
                    AdminAction::Shutdown { reason: SHUTDOWN_REASON_UPDATE.to_string(), from_protocol: PROTOCOL_VERSION },
                );
                // Whatever answered `Ok` exited only if it was older than
                // us: the request names our protocol, so a new daemon that
                // another client started meanwhile just answers and stays.
                match asked {
                    Ok(answer) if answer.protocol > PROTOCOL_VERSION => {
                        return Err(older_client_error(answer.protocol));
                    }
                    Err(AdminError::Unsupported) => {
                        // Knows administration lines but not this one: a
                        // plain stop also finishes its queued writes. The
                        // stop line cannot name our protocol (old daemons
                        // know it as it is), so first make sure the same old
                        // daemon still answers.
                        match client::admin(&paths.socket, AdminAction::Status) {
                            Ok(now) if now.pid == info.pid && now.protocol < PROTOCOL_VERSION => {
                                if client::admin(&paths.socket, AdminAction::Stop) == Err(AdminError::Unsupported) {
                                    return signal_stale(paths, connect);
                                }
                            }
                            Ok(now) if now.protocol > PROTOCOL_VERSION => return Err(older_client_error(now.protocol)),
                            // Replaced or gone meanwhile: wait below.
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            let client = wait_replaced(paths, connect, deadline()).map_err(|e| {
                e.unwrap_or_else(|| {
                    still_running(info.pid, "was asked to exit for an update but still runs")
                })
            })?;
            Ok((client, handover))
        }
        Err(AdminError::Unsupported) => signal_stale(paths, connect),
        // Gone between the two connections: another client asked it to exit.
        Err(AdminError::Unavailable(_) | AdminError::Failed(_)) => {
            let pid = paths.lock_pid();
            let client = wait_replaced(paths, connect, deadline()).map_err(|e| {
                e.unwrap_or_else(|| match pid {
                    Some(pid) => still_running(pid, "speaks another protocol version and still runs"),
                    None => RpcError::failed(
                        "cerboid speaks another protocol version and still runs: stop it with `cerbo daemon stop`",
                    ),
                })
            })?;
            Ok((client, Handover { old_pid: pid, old_protocol: None, signalled: false }))
        }
    }
}

/// End a daemon too old to understand administration lines with SIGTERM:
/// only the process its pid file names, and only after checking that this
/// process owns the daemon socket (design D2.2).
fn signal_stale(
    paths: &DaemonPaths,
    connect: &dyn Fn() -> Result<Client, ConnectError>,
) -> Result<(Option<Client>, Handover), RpcError> {
    // Daemons from before administration lines also wrote no pid into the
    // lock file: then the `cerboid` process behind the socket is the one.
    let pid = paths.lock_pid().or_else(|| socket_daemon_pid(&paths.socket)).ok_or_else(|| {
        RpcError::failed(
            "cerboid speaks an older protocol version, is too old to be asked to exit, and neither its pid file nor \
             its socket names its process: end the `cerboid` process yourself (for example `pkill -x cerboid`), \
             then try again",
        )
    })?;
    if !socket_owned_by(&paths.socket, pid) {
        return Err(RpcError::failed(format!(
            "cerboid speaks an older protocol version and is too old to be asked to exit, but its pid file names \
             process {pid}, which does not own the daemon socket {}: nothing was signalled. End the old `cerboid` \
             yourself (for example `pkill -x cerboid`), then try again",
            paths.socket.display()
        )));
    }
    // SAFETY: plain `kill(2)` on a process id; no memory is involved.
    if unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) } != 0 {
        let why = std::io::Error::last_os_error();
        return Err(still_running(pid, &format!("could not be stopped ({why})")));
    }
    let client = wait_replaced(paths, connect, Instant::now() + HANDOVER_TIMEOUT)
        .map_err(|e| e.unwrap_or_else(|| still_running(pid, "was sent SIGTERM but still runs")))?;
    Ok((client, Handover { old_pid: Some(pid), old_protocol: None, signalled: true }))
}

fn still_running(pid: u32, what: &str) -> RpcError {
    RpcError::failed(format!(
        "cerboid (pid {pid}) {what} after {}s. Run `cerbo daemon stop`, then `cerbo daemon start` \
         (or end it with `kill {pid}`)",
        HANDOVER_TIMEOUT.as_secs()
    ))
}

/// Wait until the old daemon is gone (`Ok(None)`: nobody holds the lock and
/// nothing answers) or a daemon of our protocol answers (`Ok(Some)`, started
/// by another client). `Err(None)` when `deadline` passed; `Err(Some)` when
/// the new daemon refused the connection.
fn wait_replaced(
    paths: &DaemonPaths,
    connect: &dyn Fn() -> Result<Client, ConnectError>,
    deadline: Instant,
) -> Result<Option<Client>, Option<RpcError>> {
    loop {
        match connect() {
            Ok(client) => return Ok(Some(client)),
            Err(ConnectError::Rejected(error)) => return Err(Some(error)),
            Err(ConnectError::Unavailable(_)) if !paths.daemon_alive() => return Ok(None),
            // Still the old daemon, or one that is starting or stopping.
            Err(_) => {}
        }
        if Instant::now() >= deadline {
            return Err(None);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether process `pid` owns the daemon socket at `socket`: it is the
/// process that listens on it (`SO_PEERCRED` of a test connection), or it
/// holds the listening socket (`/proc/<pid>/fd`, which also covers a socket
/// systemd created and handed over). Where neither can be checked, never.
#[cfg(target_os = "linux")]
pub fn socket_owned_by(socket: &Path, pid: u32) -> bool {
    socket_peer_pid(socket) == Some(pid) || holds_listening_socket(pid, socket)
}

#[cfg(not(target_os = "linux"))]
pub fn socket_owned_by(_socket: &Path, _pid: u32) -> bool {
    false
}

/// The `cerboid` process that listens on `socket`, for a daemon that wrote no
/// pid into its lock file: the [`socket_peer_pid`] when that process is named
/// `cerboid`. Never pid 0 or 1, and never anything else that listens there
/// (under systemd socket activation that is systemd, which is never
/// signalled).
#[cfg(target_os = "linux")]
pub fn socket_daemon_pid(socket: &Path) -> Option<u32> {
    let pid = socket_peer_pid(socket).filter(|pid| *pid > 1)?;
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    (comm.trim() == "cerboid").then_some(pid)
}

#[cfg(not(target_os = "linux"))]
pub fn socket_daemon_pid(_socket: &Path) -> Option<u32> {
    None
}

/// The process that listens on `socket`, from `SO_PEERCRED` of a connection.
#[cfg(target_os = "linux")]
pub fn socket_peer_pid(socket: &Path) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let stream = std::os::unix::net::UnixStream::connect(socket).ok()?;
    let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `cred` and `len` are valid for the call and `len` is its size.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast::<libc::c_void>(),
            &mut len,
        )
    };
    (rc == 0 && cred.pid > 0).then_some(cred.pid as u32)
}

#[cfg(not(target_os = "linux"))]
pub fn socket_peer_pid(_socket: &Path) -> Option<u32> {
    None
}

/// Whether `pid` has the listening socket bound to `socket` among its open
/// files: the socket's inode from `/proc/net/unix`, matched against the
/// `socket:[inode]` links in `/proc/<pid>/fd`.
#[cfg(target_os = "linux")]
fn holds_listening_socket(pid: u32, socket: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(table) = std::fs::read("/proc/net/unix") else { return false };
    let wanted = socket.as_os_str().as_bytes();
    // Num RefCount Protocol Flags Type St Inode Path
    let inodes: Vec<String> = table
        .split(|b| *b == b'\n')
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&[u8]> = line.split(|b| *b == b' ').filter(|f| !f.is_empty()).collect();
            (fields.len() >= 8 && fields[7..].join(&b' ').as_slice() == wanted)
                .then(|| String::from_utf8_lossy(fields[6]).into_owned())
        })
        .collect();
    if inodes.is_empty() {
        return false;
    }
    let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { return false };
    fds.flatten().any(|fd| {
        std::fs::read_link(fd.path()).is_ok_and(|target| {
            let target = target.to_string_lossy();
            inodes.iter().any(|inode| target == format!("socket:[{inode}]"))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn the_listening_process_owns_its_socket_and_another_does_not() {
        let tmp = tempfile::tempdir().unwrap();
        let socket = tmp.path().join("cerboid.sock");
        let _listener = UnixListener::bind(&socket).unwrap();
        let me = std::process::id();
        assert!(socket_owned_by(&socket, me));

        let mut other = Command::new("sleep").arg("30").spawn().unwrap();
        assert!(!socket_owned_by(&socket, other.id()), "a process that does not hold the socket");
        other.kill().unwrap();
        other.wait().unwrap();
        assert!(!socket_owned_by(&tmp.path().join("nothing.sock"), me), "no socket, no owner");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_holder_of_a_listening_socket_is_found_in_proc() {
        let tmp = tempfile::tempdir().unwrap();
        let socket = tmp.path().join("cerboid.sock");
        let _listener = UnixListener::bind(&socket).unwrap();
        assert!(holds_listening_socket(std::process::id(), &socket));
        assert!(!holds_listening_socket(std::process::id(), &tmp.path().join("other.sock")));
    }

    #[test]
    fn an_older_client_is_told_to_update() {
        let error = older_client_error(PROTOCOL_VERSION + 1);
        assert_eq!(error.code, CODE_PROTOCOL_MISMATCH);
        assert!(error.message.contains("is older than the running cerboid"), "{}", error.message);
        assert!(error.message.contains("update Cerbo"), "{}", error.message);
    }
}
