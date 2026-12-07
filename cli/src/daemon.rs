//! The CLI's side of the daemon: `cerbo daemon`, `cerbo approvals`, and the
//! daemon-first path of the existing commands (design D12).
//!
//! A command first tries the daemon and, when none runs, does its work in
//! this process as before. `CERBO_NO_DAEMON=1` skips the daemon altogether.

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::{self, AdminError, Client, ConnectError};
use cerbo_core::rpc::{self, AdminAction, ApprovalInfo, Call, ClientKind, StatusInfo, CODE_UNKNOWN_VAULT};
use cerbo_core::CerboContext;
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

/// Set to anything non-empty to make commands skip the daemon.
pub const NO_DAEMON_ENV: &str = "CERBO_NO_DAEMON";

pub fn paths(ctx: &CerboContext) -> DaemonPaths {
    DaemonPaths::for_user(&ctx.cache_dir)
}

fn skip_daemon() -> bool {
    std::env::var_os(NO_DAEMON_ENV).is_some_and(|v| !v.is_empty())
}

/// How long a command waits for a daemon that runs (it holds the lock) but
/// does not take connections yet or any more, such as one that is starting
/// or stopping, before it gives up.
const BUSY_WAIT: Duration = Duration::from_secs(3);

/// A connection to the running daemon; `Ok(None)` only when no daemon runs
/// (nobody holds its lock), so the command may work on the files. A daemon
/// that runs but speaks another protocol version, or does not answer, is an
/// error: writing the files behind its back would break its write queue.
fn connect(ctx: &CerboContext) -> Result<Option<Client>, String> {
    if skip_daemon() {
        return Ok(None);
    }
    let paths = paths(ctx);
    let deadline = Instant::now() + BUSY_WAIT;
    loop {
        match Client::connect(&paths.socket, ClientKind::Cli, Some("cerbo")) {
            Ok(client) => return Ok(Some(client)),
            Err(ConnectError::Unavailable(why)) => {
                if !paths.daemon_alive() {
                    return Ok(None);
                }
                if Instant::now() >= deadline {
                    return Err(format!(
                        "the daemon is running but does not answer ({why}); try again, or restart it with \
                         `cerbo daemon stop` and `cerbo daemon start` (CERBO_NO_DAEMON=1 skips it)"
                    ));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            // An older daemon is replaced by a new one (spec
            // `daemon-version-handover`); a newer one is never touched.
            Err(ConnectError::VersionMismatch(_)) => {
                let connected = rpc::launch::connect_or_replace(&paths, ClientKind::Cli, Some("cerbo"), None)
                    .map_err(|e| format!("cannot use the running daemon: {}", e.message))?;
                if let Some(handover) = &connected.handover {
                    eprintln!("{}", handover_text(handover));
                }
                return Ok(Some(connected.client));
            }
            Err(e) => return Err(format!("cannot use the running daemon: {e}")),
        }
    }
}

/// What a command says after it replaced a daemon of an older protocol.
fn handover_text(handover: &rpc::launch::Handover) -> String {
    let pid = handover.old_pid.map_or_else(String::new, |pid| format!(" (pid {pid})"));
    let protocol = handover.old_protocol.map_or_else(String::new, |p| format!(" of protocol {p}"));
    format!("Replaced the old cerboid{pid}{protocol} with one of protocol {} after an update", rpc::PROTOCOL_VERSION)
}

/// Run the call built for the vault at `vault_root` on the daemon.
///
/// `None` means "do it yourself": no daemon runs, or it does not serve this
/// vault (not registered). `Some(Err)` is the daemon's own answer, a failure of
/// the operation, or the reason the daemon that runs cannot be used (another
/// protocol version, not answering): never a fallback to the files.
pub fn vault_call(
    ctx: &CerboContext,
    vault_root: &Path,
    build: impl FnOnce(String) -> Call,
) -> Option<Result<Value, String>> {
    let mut client = match connect(ctx) {
        Ok(client) => client?,
        Err(message) => return Some(Err(message)),
    };
    let selector = std::fs::canonicalize(vault_root).unwrap_or_else(|_| vault_root.to_path_buf());
    match client.call(build(selector.to_string_lossy().into_owned())) {
        Ok(value) => {
            // A write the daemon made may not have updated a guide file
            // (`README.md`, `AGENTS.md`); say so, as a direct write would.
            for warning in value.get("warnings").and_then(Value::as_array).into_iter().flatten() {
                if let Some(warning) = warning.as_str() {
                    eprintln!("Warning: {warning}");
                }
            }
            Some(Ok(value))
        }
        Err(e) if e.code == CODE_UNKNOWN_VAULT => None,
        Err(e) => Some(Err(e.message)),
    }
}

// ── cerbo daemon ─────────────────────────────────────────────────────────────

/// The running daemon, `Ok(None)` when none answers. A daemon of another
/// protocol version is [`ConnectError::VersionMismatch`], which `stop` and
/// `status` handle through the version-independent administration line.
fn try_running(ctx: &CerboContext) -> Result<Option<Client>, ConnectError> {
    match Client::connect(&paths(ctx).socket, ClientKind::Cli, Some("cerbo")) {
        Ok(client) => Ok(Some(client)),
        Err(ConnectError::Unavailable(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn running(ctx: &CerboContext) -> Result<Option<Client>, String> {
    try_running(ctx).map_err(|e| e.to_string())
}

/// The process id of a daemon whose protocol this program cannot speak and
/// that does not know administration lines either (it is older than they
/// are): the number the daemon wrote into its lock file, else, on Linux, the
/// process behind the socket when it is a `cerboid` (under systemd socket
/// activation that is systemd's, which is never signalled).
fn foreign_pid(paths: &DaemonPaths) -> Option<u32> {
    paths.lock_pid().or_else(|| rpc::launch::socket_daemon_pid(&paths.socket))
}

/// Wait until the daemon's lock is free, then (where `/proc` tells) until its
/// process is gone, so `stop` then `start` never meets the old daemon's lock.
fn wait_gone(paths: &DaemonPaths, pid: u32, deadline: Instant) -> Result<(), String> {
    while paths.daemon_alive() {
        if Instant::now() >= deadline {
            return Err("cerboid was told to stop but is still running".to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let proc = std::path::PathBuf::from(format!("/proc/{pid}"));
    while Path::new("/proc/self").exists() && proc.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// Stop a daemon of another protocol version: ask it with the
/// version-independent administration line, and when it is too old to know
/// that, end it with SIGTERM, which it handles like a stop.
fn stop_foreign(ctx: &CerboContext, json: bool) -> Result<(), String> {
    let paths = paths(ctx);
    let (pid, signalled) = match client::admin(&paths.socket, AdminAction::Stop) {
        Ok(info) => (info.pid, false),
        Err(AdminError::Unsupported) => {
            let pid = foreign_pid(&paths).ok_or_else(|| {
                "cerboid runs with another protocol version and is too old to be asked to stop, and its process id \
                 is unknown: end the `cerboid` process yourself (for example `pkill cerboid`)"
                    .to_string()
            })?;
            // SAFETY: plain `kill(2)` on a process id; no memory is involved.
            if unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) } != 0 {
                return Err(format!("cannot stop cerboid (pid {pid}): {}", std::io::Error::last_os_error()));
            }
            (pid, true)
        }
        Err(e) => return Err(e.to_string()),
    };
    wait_gone(&paths, pid, Instant::now() + Duration::from_secs(40))?;
    if json {
        println!("{}", json!({ "running": false, "stopped": true, "pid": pid, "signalled": signalled }));
    } else {
        println!("Stopped cerboid (pid {pid}), which spoke another protocol version");
    }
    Ok(())
}

/// `status` of a daemon of another protocol version: what its administration
/// line says, or only its process id when it is too old for that.
fn status_foreign(ctx: &CerboContext, json: bool) -> Result<(), String> {
    let paths = paths(ctx);
    let (info, pid) = match client::admin(&paths.socket, AdminAction::Status) {
        Ok(info) => {
            let pid = info.pid;
            (Some(info), Some(pid))
        }
        Err(AdminError::Unsupported) => (None, foreign_pid(&paths)),
        Err(e) => return Err(e.to_string()),
    };
    if json {
        println!(
            "{}",
            json!({
                "running": true, "protocol_mismatch": true, "protocol": info.as_ref().map(|i| i.protocol),
                "expected_protocol": rpc::PROTOCOL_VERSION, "version": info.as_ref().map(|i| i.version.clone()),
                "pid": pid, "uptime_secs": info.as_ref().map(|i| i.uptime_secs), "socket": paths.socket,
            })
        );
        return Ok(());
    }
    let pid_text = pid.map_or_else(|| "pid unknown".to_string(), |p| format!("pid {p}"));
    match &info {
        Some(i) => println!(
            "cerboid {} running ({pid_text}, up {}) but speaks protocol {}, this cerbo speaks {}",
            i.version,
            duration_text(i.uptime_secs),
            i.protocol,
            rpc::PROTOCOL_VERSION
        ),
        None => println!(
            "cerboid running ({pid_text}) but speaks an older protocol version than this cerbo ({})",
            rpc::PROTOCOL_VERSION
        ),
    }
    println!("{}", foreign_advice(info.as_ref().map(|i| i.protocol)));
    Ok(())
}

/// What `cerbo daemon status` advises about a daemon of another protocol
/// version (`None`: too old to tell its version, so older than this cerbo).
fn foreign_advice(daemon_protocol: Option<u32>) -> String {
    match daemon_protocol {
        Some(p) if p > rpc::PROTOCOL_VERSION => rpc::launch::older_client_error(p).message,
        _ => "The next cerbo command or the desktop app replaces it with a new one; `cerbo daemon start` does it now."
            .to_string(),
    }
}

pub fn start(ctx: &CerboContext, json: bool) -> Result<(), String> {
    let paths = paths(ctx);
    // A daemon of an older protocol is replaced; a newer one is never touched.
    let connected =
        rpc::launch::connect_or_replace(&paths, ClientKind::Cli, Some("cerbo"), None).map_err(|e| e.message)?;
    let (client, started) = (connected.client, connected.started);
    let pid = client.welcome().pid;
    if json {
        let replaced = connected.handover.as_ref().map(|h| json!({ "pid": h.old_pid, "protocol": h.old_protocol, "signalled": h.signalled }));
        println!("{}", json!({ "running": true, "started": started, "pid": pid, "socket": paths.socket, "replaced": replaced }));
    } else if let Some(handover) = &connected.handover {
        println!("{} (pid {pid})", handover_text(handover));
    } else if started {
        println!("Started cerboid (pid {pid})");
    } else {
        println!("cerboid is already running (pid {pid})");
    }
    Ok(())
}

pub fn stop(ctx: &CerboContext, json: bool) -> Result<(), String> {
    let client = match try_running(ctx) {
        Ok(client) => client,
        Err(ConnectError::VersionMismatch(_)) => return stop_foreign(ctx, json),
        Err(e) => return Err(e.to_string()),
    };
    let Some(mut client) = client else {
        if json {
            println!("{}", json!({ "running": false, "stopped": false }));
        } else {
            println!("cerboid is not running");
        }
        return Ok(());
    };
    let pid = client.welcome().pid;
    client.call(Call::Stop).map_err(|e| e.message)?;
    drop(client);
    // The daemon finishes queued writes first; wait until it is really gone.
    let socket = paths(ctx).socket;
    let deadline = Instant::now() + Duration::from_secs(40);
    while Client::connect(&socket, ClientKind::Cli, Some("cerbo")).is_ok() {
        if Instant::now() >= deadline {
            return Err("cerboid was told to stop but is still running".to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // The socket goes before the process does; where /proc tells, wait for the
    // process too, so `stop` then `start` never meets the old daemon's lock.
    let proc = std::path::PathBuf::from(format!("/proc/{pid}"));
    while Path::new("/proc/self").exists() && proc.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    if json {
        println!("{}", json!({ "running": false, "stopped": true, "pid": pid }));
    } else {
        println!("Stopped cerboid (pid {pid})");
    }
    Ok(())
}

fn duration_text(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs}s"),
        60..=3599 => format!("{}m {}s", secs / 60, secs % 60),
        _ => format!("{}h {}m", secs / 3600, secs % 3600 / 60),
    }
}

pub fn status(ctx: &CerboContext, json: bool) -> Result<(), String> {
    let paths = paths(ctx);
    let client = match try_running(ctx) {
        Ok(client) => client,
        Err(ConnectError::VersionMismatch(_)) => return status_foreign(ctx, json),
        Err(e) => return Err(e.to_string()),
    };
    let Some(mut client) = client else {
        if json {
            println!("{}", json!({ "running": false, "socket": paths.socket }));
        } else {
            println!("cerboid is not running");
        }
        // Like `systemctl status`: scripts can tell by the exit code.
        std::process::exit(1);
    };
    let info: StatusInfo =
        serde_json::from_value(client.call(Call::Status).map_err(|e| e.message)?).map_err(|e| e.to_string())?;
    let pending = client
        .call(Call::ApprovalList { vault: None })
        .ok()
        .and_then(|v| serde_json::from_value::<Vec<ApprovalInfo>>(v).ok())
        .map_or(0, |list| list.len());
    if json {
        let vaults: Vec<Value> = info
            .vaults
            .iter()
            .map(|v| {
                json!({
                    "id": v.id, "name": v.name, "path": v.path,
                    "agent": agent::get_permission(ctx, &v.id).as_str(),
                })
            })
            .collect();
        println!(
            "{}",
            json!({
                "running": true, "version": info.version, "protocol": info.protocol, "pid": info.pid,
                "uptime_secs": info.uptime_secs, "memory_kb": info.memory_kb, "socket": paths.socket,
                "pending_approvals": pending, "vaults": vaults,
            })
        );
        return Ok(());
    }
    let memory = info.memory_kb.map(|kb| format!(", {} MiB", kb / 1024)).unwrap_or_default();
    println!("cerboid {} running (pid {}, up {}{memory})", info.version, info.pid, duration_text(info.uptime_secs));
    println!("Socket: {}", paths.socket.display());
    if pending > 0 {
        println!("Pending approvals: {pending} (see `cerbo approvals list`)");
    }
    println!("Vaults ({}):", info.vaults.len());
    for v in &info.vaults {
        println!("  {}: {}  [agent: {}]", v.id, v.name, agent::get_permission(ctx, &v.id));
    }
    Ok(())
}

// ── cerbo approvals ──────────────────────────────────────────────────────────

/// The running daemon, `Ok(None)` when none runs.
pub fn running_client(ctx: &CerboContext) -> Result<Option<Client>, String> {
    running(ctx)
}

fn need_daemon(ctx: &CerboContext) -> Result<Client, String> {
    running(ctx)?.ok_or_else(|| "cerboid is not running, so there are no pending approvals".to_string())
}

/// `HH:MM:SS` UTC of a Unix time; enough to tell requests apart.
fn time_text(unix: u64) -> String {
    let day = unix % 86_400;
    format!("{:02}:{:02}:{:02}Z", day / 3600, day % 3600 / 60, day % 60)
}

pub fn approvals_list(ctx: &CerboContext, vault: Option<String>, json: bool) -> Result<(), String> {
    let mut client = need_daemon(ctx)?;
    let value = client.call(Call::ApprovalList { vault }).map_err(|e| e.message)?;
    if json {
        println!("{value}");
        return Ok(());
    }
    let list: Vec<ApprovalInfo> = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if list.is_empty() {
        println!("No pending approvals");
    }
    for a in list {
        println!(
            "{}: {} wants to {} in \"{}\" (asked {}, expires {})",
            a.id,
            a.agent,
            a.action,
            a.vault_name,
            time_text(a.requested),
            time_text(a.deadline)
        );
        println!("  {}", a.summary);
        if let Some(diff) = &a.diff {
            for line in diff.lines() {
                println!("    {line}");
            }
        }
    }
    Ok(())
}

pub fn approvals_answer(ctx: &CerboContext, id: u64, approve: bool, json: bool) -> Result<(), String> {
    let mut client = need_daemon(ctx)?;
    client.call(Call::ApprovalAnswer { approval: id, approve }).map_err(|e| e.message)?;
    let word = if approve { "Approved" } else { "Rejected" };
    if json {
        println!("{}", json!({ "success": true, "approval": id, "approved": approve }));
    } else {
        println!("{word} request {id}");
    }
    Ok(())
}

pub fn changes_log(ctx: &CerboContext, vault: &str, limit: usize, json: bool) -> Result<(), String> {
    let vault = find_vault(ctx, vault)?;
    let entries = agent::read_changes(ctx, &vault.id, limit)?;
    if json {
        println!("{}", serde_json::to_string(&entries).map_err(|e| e.to_string())?);
        return Ok(());
    }
    if entries.is_empty() {
        println!("No agent changes recorded for \"{}\"", vault.name);
    }
    for e in entries {
        let how = if e.approved { "approved" } else { "auto" };
        println!("{}  {}  {} {} ({how})", time_text(e.time), e.agent, e.action, e.page);
    }
    Ok(())
}

// ── cerbo vault agent ────────────────────────────────────────────────────────

/// Why a vault could not be looked up.
#[derive(Debug)]
pub enum FindVaultError {
    /// The registry was read, and no vault matches the selector.
    NotRegistered(String),
    /// The registry could not be read (corrupt or unreadable `vaults.toml`).
    Registry(String),
    /// Two or more registered vaults have the selector as their name.
    Ambiguous(String),
}

impl std::fmt::Display for FindVaultError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotRegistered(m) | Self::Registry(m) | Self::Ambiguous(m) => f.write_str(m),
        }
    }
}

impl From<FindVaultError> for String {
    fn from(e: FindVaultError) -> String {
        e.to_string()
    }
}

/// Exit status of `cerbo vault agent` when the vault is not registered; every
/// other failure is 1.
pub const EXIT_VAULT_NOT_REGISTERED: i32 = 2;

/// A failed `cerbo vault agent`; main exits with [`VaultAgentError::exit_code`].
#[derive(Debug)]
pub struct VaultAgentError {
    pub message: String,
    pub not_registered: bool,
}

impl VaultAgentError {
    pub fn exit_code(&self) -> i32 {
        if self.not_registered { EXIT_VAULT_NOT_REGISTERED } else { 1 }
    }
}

impl From<String> for VaultAgentError {
    fn from(message: String) -> Self {
        Self { message, not_registered: false }
    }
}

impl From<FindVaultError> for VaultAgentError {
    fn from(e: FindVaultError) -> Self {
        Self { not_registered: matches!(e, FindVaultError::NotRegistered(_)), message: e.to_string() }
    }
}

/// A registered vault by id, name or path.
pub fn find_vault(ctx: &CerboContext, selector: &str) -> Result<cerbo_core::vault::Vault, FindVaultError> {
    let vaults = cerbo_core::vault::vault_list(ctx).map_err(FindVaultError::Registry)?.vaults;
    let wanted = std::fs::canonicalize(selector).ok();
    vaults
        .iter()
        .find(|v| v.id == selector)
        .or_else(|| vaults.iter().find(|v| v.name == selector))
        .or_else(|| vaults.iter().find(|v| wanted.is_some() && std::fs::canonicalize(&v.path).ok() == wanted))
        .cloned()
        .ok_or_else(|| FindVaultError::NotRegistered(format!("vault not found: {selector} (see `cerbo vault list`)")))
}

/// Like [`find_vault`], but a name that two or more registered vaults share
/// (spec `vault-storage`, "Two vaults with one name") is refused with the
/// matching `<id>: <name>  <path>` entries, unless the selector is also an
/// exact id or a registered path. Used by commands that act on one vault and
/// must never pick one by registry order (`cerbo vault move`, `cerbo vault path`).
pub fn find_vault_unique(ctx: &CerboContext, selector: &str) -> Result<cerbo_core::vault::Vault, FindVaultError> {
    let vaults = cerbo_core::vault::vault_list(ctx).map_err(FindVaultError::Registry)?.vaults;
    if let Some(vault) = vaults.iter().find(|v| v.id == selector) {
        return Ok(vault.clone());
    }
    let named: Vec<_> = vaults.iter().filter(|v| v.name == selector).collect();
    if named.len() > 1 {
        let wanted = std::fs::canonicalize(selector).ok();
        if let Some(vault) = vaults.iter().find(|v| wanted.is_some() && std::fs::canonicalize(&v.path).ok() == wanted) {
            return Ok(vault.clone());
        }
        let list = named.iter().map(|v| format!("  {}: {}  {}", v.id, v.name, v.path.display())).collect::<Vec<_>>().join("\n");
        return Err(FindVaultError::Ambiguous(format!(
            "{} vaults are named {selector}; give the id or path of one:\n{list}",
            named.len()
        )));
    }
    find_vault(ctx, selector)
}

/// The level named on the command line: none, or one of read, auto, approve.
pub fn parse_level(rest: &[String]) -> Result<Option<AgentPermission>, VaultAgentError> {
    match rest {
        [] => Ok(None),
        [level] => level.parse().map(Some).map_err(VaultAgentError::from),
        _ => Err(VaultAgentError::from("too many arguments: give one of read, auto, approve, or `host …`".to_string())),
    }
}

fn host_json(vault: &cerbo_core::vault::Vault, host: &cerbo_core::host_access::HostSettings) -> serde_json::Value {
    json!({
        "vault": vault.id,
        "name": vault.name,
        "host": {
            "enabled": host.enabled,
            "paths": host.paths.iter().map(|p| json!({"path": p.path, "write": p.write})).collect::<Vec<_>>(),
        },
    })
}

fn print_host(vault: &cerbo_core::vault::Vault, host: &cerbo_core::host_access::HostSettings, json: bool) {
    if json {
        println!("{}", host_json(vault, host));
        return;
    }
    println!("{}", if host.enabled { "on" } else { "off" });
    for p in &host.paths {
        println!("{}\t{}", if p.write { "write" } else { "read" }, p.path.display());
    }
}

/// `cerbo vault agent <vault> host [on|off]`.
pub fn vault_agent_host(ctx: &CerboContext, vault: &str, rest: &[String], json: bool) -> Result<(), VaultAgentError> {
    let vault = find_vault(ctx, vault)?;
    match rest {
        [] => {}
        [s] if s == "on" || s == "off" => agent::set_host_enabled(ctx, &vault.id, s == "on")?,
        _ => return Err(VaultAgentError::from("use `host`, `host on` or `host off`".to_string())),
    }
    print_host(&vault, &agent::get_host(ctx, &vault.id), json);
    Ok(())
}

/// `cerbo vault agent <vault> host-path add|remove <path> [--write]`.
pub fn vault_agent_host_path(
    ctx: &CerboContext,
    vault: &str,
    rest: &[String],
    write: bool,
    json: bool,
) -> Result<(), VaultAgentError> {
    let vault = find_vault(ctx, vault)?;
    let (verb, path) = match rest {
        [verb, path] if verb == "add" || verb == "remove" => (verb.as_str(), path.as_str()),
        _ => return Err(VaultAgentError::from("use `host-path add <path> [--write]` or `host-path remove <path>`".to_string())),
    };
    let absolute = std::path::absolute(path).map_err(|e| format!("{path}: {e}"))?;
    let absolute = absolute.to_string_lossy().into_owned();
    if verb == "add" {
        let accepted = agent::add_host_path_checked(ctx, &vault.id, &absolute, write)?;
        if let Some(warning) = &accepted.warning {
            eprintln!("Warning: {warning}");
        }
    } else {
        let real = std::fs::canonicalize(&absolute).unwrap_or_else(|_| std::path::PathBuf::from(&absolute));
        if !agent::remove_host_path(ctx, &vault.id, &real)? {
            return Err(VaultAgentError::from(format!("{} is not on the list", real.display())));
        }
    }
    print_host(&vault, &agent::get_host(ctx, &vault.id), json);
    Ok(())
}

pub fn vault_agent(
    ctx: &CerboContext,
    vault: &str,
    level: Option<AgentPermission>,
    json: bool,
) -> Result<(), VaultAgentError> {
    // Works on agents.toml directly and never contacts the daemon, which
    // picks the level up on its next write; so it is safe in the daemon's own
    // ExecStartPre. Only a vault that is not registered is told apart (exit 2,
    // chosen by main from the error); an unreadable registry is a plain failure.
    let vault = find_vault(ctx, vault)?;
    if let Some(level) = level {
        agent::set_permission(ctx, &vault.id, level)?;
    }
    let current = agent::get_permission(ctx, &vault.id);
    if json {
        println!("{}", json!({ "vault": vault.id, "name": vault.name, "agent": current.as_str() }));
    } else if level.is_some() {
        println!("Agent permission of \"{}\" is now {current}", vault.name);
    } else {
        println!("{current}");
    }
    Ok(())
}
