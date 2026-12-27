//! The agent sandbox (design D8, D10).
//!
//! The daemon never starts an agent directly. [`plan`] turns what is known
//! about a session (agent binary, vault, socket directory, agent home) into a
//! [`Launch`]: either `bwrap` with a fixed argument list, or, only when
//! `agents.toml` says `[agent] sandbox = "none"`, the agent itself with a
//! warning. Building the argument list is pure ([`bwrap_args`]); the host is
//! looked at through the [`HostFs`] trait so tests can show exactly what is
//! bound on a NixOS host and on a plain one.
//!
//! What the agent sees inside: the host network (it needs its model API),
//! `/nix`, `/etc` (and `/.host-etc` on NixOS), `/run/current-system`, `/usr`,
//! `/bin` and `/lib*` where they exist, all read-only; a private `/tmp`,
//! `/dev`, `/proc`; empty tmpfs over `/home` and `/run`; the vault read-only
//! at its real path and as the working directory; its own home read-write at
//! [`SANDBOX_HOME`]; one directory with the session socket at
//! [`SANDBOX_SOCKET_DIR`]; as single-file binds, its login file; and, from
//! the user's own setup ([`HostShares`]), read-only: Claude Code's personal
//! plugins (which carry its MCP servers), `~/.ssh` (also at its real path),
//! and, at their real paths
//! under `$XDG_RUNTIME_DIR`, the ssh-agent socket and the user's agenix
//! secrets (which the MCP servers' header helpers read). The MCP servers of
//! the agent's own configuration come with it: OpenCode's `mcp` table and
//! Claude Code's user-scope `mcpServers`. Nothing else of the user's home and
//! never the daemon's main socket.

use crate::agents::{self, HostEnv};
use cerbo_core::rpc::AgentKind;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The agent's home inside the sandbox.
pub const SANDBOX_HOME: &str = "/home/agent";
/// Where the session's socket directory appears inside the sandbox.
pub const SANDBOX_SOCKET_DIR: &str = "/run/cerbo/session";
/// The socket file inside [`SANDBOX_SOCKET_DIR`].
pub const SESSION_SOCKET_NAME: &str = "agent.sock";

/// How long a failed probe is remembered before bwrap is tried again.
const FAILED_PROBE_TTL: Duration = Duration::from_secs(10);

// ── Host view ────────────────────────────────────────────────────────────────

/// What the argument builder needs to know about the host's files.
pub trait HostFs {
    fn exists(&self, path: &Path) -> bool;
    /// The target of `path` when it is a symbolic link.
    fn symlink_target(&self, path: &Path) -> Option<PathBuf>;
    /// `path` with every symbolic link in it resolved, when it exists.
    fn canonical(&self, path: &Path) -> Option<PathBuf>;
}

/// The real file system.
pub struct RealFs;

impl HostFs for RealFs {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }
    fn symlink_target(&self, path: &Path) -> Option<PathBuf> {
        std::fs::read_link(path).ok()
    }
    fn canonical(&self, path: &Path) -> Option<PathBuf> {
        std::fs::canonicalize(path).ok()
    }
}

/// The read-only parts of the host the agent's programs live in. NixOS has
/// `/nix`, `/etc`, `/.host-etc` (where `/etc/resolv.conf` and the certificates
/// point) and `/run/current-system`; other systems `/usr`, `/bin`, `/lib*`.
/// Each is bound only where it exists.
const SYSTEM_PATHS: [&str; 10] =
    ["/nix", "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/.host-etc", "/run/current-system"];

// ── The plan ─────────────────────────────────────────────────────────────────

/// What to run for one session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// The whole environment of the process: nothing else is inherited.
    pub env: Vec<(OsString, OsString)>,
    /// Working directory for the process itself (`None` for bwrap, which has `--chdir`).
    pub cwd: Option<PathBuf>,
    pub sandboxed: bool,
    /// Shown on every session that is not sandboxed.
    pub warning: Option<String>,
    /// Claude's `deniedMcpServers` for the session: the user's servers the
    /// vault's `mcp.toml` leaves off (change `agent-mcp-switches`).
    pub mcp_denied: Vec<String>,
}

impl Launch {
    /// A command with exactly this environment and working directory.
    pub fn command(&self) -> std::process::Command {
        let mut command = std::process::Command::new(&self.program);
        command.args(&self.args).env_clear().envs(self.env.iter().map(|(k, v)| (k, v)));
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        command
    }
}

/// Everything [`plan`] needs for one session.
#[derive(Debug, Clone)]
pub struct SessionSpec {
    pub kind: AgentKind,
    /// Real path of the agent binary (from the registry).
    pub agent_binary: PathBuf,
    /// Real path of the vault, absolute.
    pub vault: PathBuf,
    /// Host directory of this session's socket (holds `agent.sock`).
    pub socket_dir: PathBuf,
    /// Host path of the agent's home (see [`prepare_home`]).
    pub agent_home: PathBuf,
    /// Real path of the `cerbo` binary, which the agent runs as `cerbo mcp`.
    pub cerbo_bin: PathBuf,
    /// The agent's login file on the real home, when it exists.
    pub login_file: Option<PathBuf>,
    /// The home directory of the real user: never bound, never an extra root.
    pub real_home: Option<PathBuf>,
    /// The host's `PATH`, to find an interpreter named by a `#!/usr/bin/env` line.
    pub host_path: Option<OsString>,
    /// Directories the vault must not be, contain or lie inside, because the
    /// agent could then read what is private to the daemon: its config, data,
    /// runtime and socket directories, the agent homes and the directories of
    /// the agents' login files.
    pub protected: Vec<PathBuf>,
    /// What of the user's own setup the agent gets.
    pub shares: HostShares,
    /// The directory of the files sent with the session's messages, bound
    /// read-only at its real path so a `file://` link to one works.
    pub files_dir: Option<PathBuf>,
}

// ── The user's own setup ─────────────────────────────────────────────────────

/// What of the user's own setup an agent session gets, so the agent has the
/// MCP servers its CLI has outside Cerbo and can use ssh when asked to. Every
/// call of those servers and every command is a permission request answered
/// from the vault's mode: `auto` allows it, `read` and `approve` ask a person
/// (see `sessions::permission`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostShares {
    /// Claude Code's personal plugins (`<claude dir>/skills`, where
    /// home-manager puts its generated plugin with the MCP servers), bound
    /// read-only at `~/.claude/skills`.
    pub claude_plugins: Option<PathBuf>,
    /// Claude Code's user-scope `mcpServers` (from `~/.claude.json`), written
    /// into the agent home's own `.claude.json`.
    pub claude_mcp: serde_json::Map<String, Value>,
    /// OpenCode's `mcp` table (from `~/.config/opencode/opencode.json`), put
    /// into the configuration the daemon passes.
    pub opencode_mcp: serde_json::Map<String, Value>,
    /// `~/.ssh`, bound read-only at the agent's `~/.ssh` and at its real path
    /// (where ssh looks, through the passwd entry).
    pub ssh_dir: Option<PathBuf>,
    /// The user's `$XDG_RUNTIME_DIR`, set as the agent's own: the MCP
    /// servers' header helpers find the secrets through it.
    pub runtime_dir: Option<PathBuf>,
    /// Paths under the runtime dir bound at their real paths: the ssh-agent
    /// socket (writable, to connect) and the agenix secrets (read-only; a
    /// symbolic link is recreated as one).
    pub runtime_paths: Vec<RuntimePath>,
    /// The ssh-agent socket, set as `SSH_AUTH_SOCK`.
    pub ssh_auth_sock: Option<PathBuf>,
}

/// One path of the user's runtime directory the agent gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimePath {
    /// A socket, bound so it can be connected to.
    Socket(PathBuf),
    /// A directory, bound read-only.
    Dir(PathBuf),
    /// A symbolic link `path -> target`, recreated inside.
    Link { path: PathBuf, target: PathBuf },
}

/// A server name that could pass for the daemon's own `cerbo` server: its
/// tools would be named `cerbo_*` (OpenCode) or `mcp__cerbo__*` (Claude Code),
/// and the agent could not tell them from the vault's tools. Such a server is
/// left out.
fn looks_like_cerbo(name: &str) -> bool {
    cerbo_core::agent_mcp::looks_like_cerbo(name)
}

/// The MCP server table at `key` of the JSON file `path`, without servers that
/// look like `cerbo`. A missing or unreadable file gives none.
fn mcp_table(path: Option<PathBuf>, key: &str) -> serde_json::Map<String, Value> {
    let Some(text) = path.and_then(|p| std::fs::read_to_string(p).ok()) else { return Default::default() };
    let Ok(Value::Object(mut root)) = serde_json::from_str::<Value>(&text) else { return Default::default() };
    match root.remove(key) {
        Some(Value::Object(table)) => table.into_iter().filter(|(name, _)| !looks_like_cerbo(name)).collect(),
        _ => Default::default(),
    }
}

/// What of the user's setup on this host the agent of `kind` gets.
pub fn host_shares(kind: AgentKind, host: &HostEnv, fs: &dyn HostFs) -> HostShares {
    let mut shares = HostShares::default();
    match kind {
        AgentKind::Claude => {
            shares.claude_plugins = host.claude_dir().map(|d| d.join("skills")).filter(|d| fs.exists(d));
            shares.claude_mcp = mcp_table(host.claude_state_file(), "mcpServers");
        }
        AgentKind::Opencode => {
            shares.opencode_mcp = mcp_table(host.config_home().map(|c| c.join("opencode/opencode.json")), "mcp");
        }
        // Agilo has no setup of its own on the host: only the session's MCP servers.
        AgentKind::Agilo => {}
        // Codex and Antigravity get only the session's `cerbo` server.
        AgentKind::Codex | AgentKind::Antigravity => {}
    }
    shares.ssh_dir = host.home.as_ref().map(|h| h.join(".ssh")).filter(|d| fs.exists(d));
    let runtime = host.xdg_runtime_dir.clone().filter(|d| d.is_absolute() && fs.exists(d));
    if let Some(runtime) = &runtime {
        for name in ["agenix", "agenix.d"] {
            let path = runtime.join(name);
            if let Some(target) = fs.symlink_target(&path) {
                shares.runtime_paths.push(RuntimePath::Link { path, target });
            } else if fs.exists(&path) {
                shares.runtime_paths.push(RuntimePath::Dir(path));
            }
        }
    }
    // Only a socket under the runtime directory: `/run` is otherwise empty
    // inside, and a socket elsewhere (say in `/tmp`) is not the user's agent.
    if let (Some(runtime), Some(sock)) = (&runtime, &host.ssh_auth_sock)
        && sock.starts_with(runtime)
        && fs.exists(sock)
    {
        shares.runtime_paths.push(RuntimePath::Socket(sock.clone()));
        shares.ssh_auth_sock = Some(sock.clone());
    }
    shares.runtime_dir = runtime;
    shares
}

/// How the agent is confined: a path to `bwrap`, or not at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confinement {
    Bwrap(PathBuf),
    None,
}

/// Decide the confinement from `[agent] sandbox` and `CERBO_BWRAP`. `bwrap`
/// mode needs an absolute `CERBO_BWRAP` that passes [`probe`]; anything else
/// is an error that says why, never a silent fallback.
pub fn confinement(mode: cerbo_core::agent::SandboxMode, bwrap_env: Option<OsString>) -> Result<Confinement, String> {
    use cerbo_core::agent::SandboxMode;
    if mode == SandboxMode::None {
        return Ok(Confinement::None);
    }
    let path = bwrap_env.filter(|v| !v.is_empty()).map(PathBuf::from).ok_or(
        "agent sandbox unavailable: CERBO_BWRAP is not set. The Nix package of cerboid sets it; \
         otherwise set CERBO_BWRAP to the absolute path of bubblewrap, or accept running agents \
         without a sandbox with `[agent] sandbox = \"none\"` in agents.toml",
    )?;
    if !path.is_absolute() {
        return Err(format!("agent sandbox unavailable: CERBO_BWRAP must be an absolute path, not {}", path.display()));
    }
    probe(&path)?;
    Ok(Confinement::Bwrap(path))
}

/// Build the launch for a session.
pub fn plan(confinement: &Confinement, spec: &SessionSpec, fs: &dyn HostFs) -> Result<Launch, String> {
    let (_, agent_args) = agents::command_of(spec.kind);
    match confinement {
        Confinement::Bwrap(bwrap) => {
            unlink_shares(&spec.agent_home)?;
            if spec.shares.ssh_dir.is_some() && fs.canonical(Path::new(SYSTEM_SSH_CONFIG)).is_some() {
                write_ssh_system_config(Path::new(SYSTEM_SSH_CONFIG), &ssh_config_copy(&spec.agent_home))?;
            }
            let args = bwrap_args(spec, fs)?;
            Ok(Launch { program: bwrap.clone(), args: args.into_iter().map(OsString::from).collect(), env: Vec::new(), cwd: None, sandboxed: true, warning: None, mcp_denied: Vec::new() })
        }
        Confinement::None => {
            let args: Vec<OsString> = agent_args.iter().map(OsString::from).collect();
            let socket = spec.socket_dir.join(SESSION_SOCKET_NAME);
            link_login(spec)?;
            link_shares(spec)?;
            let mut vars = agent_env(spec, &spec.agent_home, &socket, spec.host_path.as_ref(), &[]);
            vars.sort();
            Ok(Launch {
                program: spec.agent_binary.clone(),
                args,
                env: vars.into_iter().map(|(k, v)| (k.into(), v.into())).collect(),
                cwd: Some(spec.vault.clone()),
                sandboxed: false,
                warning: Some(
                    "The agent runs without a sandbox (agents.toml: [agent] sandbox = \"none\"): it can read and write every file you can."
                        .to_string(),
                ),
                mcp_denied: Vec::new(),
            })
        }
    }
}

// ── bwrap argument list ──────────────────────────────────────────────────────

/// The `bwrap` arguments for a session, up to and including the agent command.
pub fn bwrap_args(spec: &SessionSpec, fs: &dyn HostFs) -> Result<Vec<String>, String> {
    let mut a: Vec<String> = Vec::new();
    let mut push = |items: &[&str]| a.extend(items.iter().map(|s| s.to_string()));

    // `--share-net` must come after `--unshare-all`.
    push(&["--unshare-all", "--share-net", "--die-with-parent", "--new-session", "--clearenv"]);
    push(&["--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp", "--tmpfs", "/home", "--tmpfs", "/run"]);

    let mut bound: Vec<PathBuf> = Vec::new();
    for path in SYSTEM_PATHS {
        let path = Path::new(path);
        if let Some(target) = fs.symlink_target(path) {
            // usrmerge: `/bin -> usr/bin`. Keep it a link; `/usr` is bound.
            if !target.is_absolute() && path != Path::new("/run/current-system") {
                push(&["--symlink", &target.to_string_lossy(), &path.to_string_lossy()]);
                bound.push(path.to_path_buf());
                continue;
            }
        }
        if fs.exists(path) {
            push(&["--ro-bind", &path.to_string_lossy(), &path.to_string_lossy()]);
            bound.push(path.to_path_buf());
        }
    }

    // The agent and what it needs to start, when they lie outside the system paths.
    let mut roots = runtime_roots(&spec.agent_binary, spec.host_path.as_ref(), fs);
    roots.extend(runtime_roots(&spec.cerbo_bin, spec.host_path.as_ref(), fs));
    let mut path_dirs: Vec<PathBuf> = Vec::new();
    for (root, bin_dir) in roots {
        if let Some(dir) = bin_dir
            && !path_dirs.contains(&dir)
        {
            path_dirs.push(dir);
        }
        if let Some(root) = root {
            check_root(&root, spec)?;
            if !bound.iter().any(|b| root.starts_with(b)) && !bound.contains(&root) {
                push(&["--ro-bind", &root.to_string_lossy(), &root.to_string_lossy()]);
                bound.push(root);
            }
        }
    }

    // The vault: read-only at its real path, so paths in the agent's view
    // match the daemon's.
    let vault = spec.vault.to_string_lossy().to_string();
    if !spec.vault.is_absolute() {
        return Err(format!("the vault path {vault} is not absolute"));
    }
    check_vault(spec)?;
    push(&["--ro-bind", &vault, &vault]);
    // The agent's own home, writable, with the login file bound over it.
    push(&["--bind", &spec.agent_home.to_string_lossy(), SANDBOX_HOME]);
    // Only the session's own files of the session store, never its feeds.
    if let Some(files) = spec.files_dir.as_ref().filter(|dir| dir.is_absolute() && fs.exists(dir)) {
        push(&["--ro-bind", &files.to_string_lossy(), &files.to_string_lossy()]);
    }
    if let Some(login) = &spec.login_file {
        let inside = login_inside(spec.kind, SANDBOX_HOME);
        // Agilo's settings hold the API key and are the person's to change:
        // read-only. The other agents refresh their own logins.
        let bind = if spec.kind == AgentKind::Agilo { "--ro-bind" } else { "--bind" };
        push(&[bind, &login.to_string_lossy(), &inside.to_string_lossy()]);
    }
    // The user's own setup the agent gets.
    let shares = &spec.shares;
    if let Some(plugins) = &shares.claude_plugins {
        let inside = Path::new(SANDBOX_HOME).join(".claude/skills");
        push(&["--ro-bind", &plugins.to_string_lossy(), &inside.to_string_lossy()]);
    }
    if let Some(ssh) = &shares.ssh_dir {
        // At the agent's home and at its real path too: ssh finds `~/.ssh`
        // (config, default keys, known_hosts) through the passwd entry, not
        // through `$HOME`.
        let inside = Path::new(SANDBOX_HOME).join(".ssh");
        push(&["--ro-bind", &ssh.to_string_lossy(), &inside.to_string_lossy()]);
        push(&["--ro-bind", &ssh.to_string_lossy(), &ssh.to_string_lossy()]);
        // Over the file itself: bwrap cannot mount on a path through links
        // (`/etc/ssh/ssh_config -> /etc/static/... -> /nix/store/...`).
        if let Some(system) = fs.canonical(Path::new(SYSTEM_SSH_CONFIG)) {
            push(&["--ro-bind", &ssh_config_copy(&spec.agent_home).to_string_lossy(), &system.to_string_lossy()]);
        }
    }
    for path in &shares.runtime_paths {
        match path {
            RuntimePath::Socket(p) => push(&["--bind", &p.to_string_lossy(), &p.to_string_lossy()]),
            RuntimePath::Dir(p) => push(&["--ro-bind", &p.to_string_lossy(), &p.to_string_lossy()]),
            RuntimePath::Link { path, target } => push(&["--symlink", &target.to_string_lossy(), &path.to_string_lossy()]),
        }
    }
    // The session's socket directory, and nothing of the daemon's own.
    push(&["--bind", &spec.socket_dir.to_string_lossy(), SANDBOX_SOCKET_DIR]);
    push(&["--chdir", &vault]);

    // Environment: only what the agent needs.
    let socket = Path::new(SANDBOX_SOCKET_DIR).join(SESSION_SOCKET_NAME);
    let vars = agent_env(spec, Path::new(SANDBOX_HOME), &socket, None, &path_dirs);
    for (k, v) in vars {
        push(&["--setenv", &k, &v]);
    }

    let (_, agent_args) = agents::command_of(spec.kind);
    push(&["--"]);
    a.push(spec.agent_binary.to_string_lossy().to_string());
    a.extend(agent_args.iter().map(|s| s.to_string()));
    Ok(a)
}

/// Where the login file lives in a home rooted at `home`.
pub fn login_inside(kind: AgentKind, home: &str) -> PathBuf {
    match kind {
        AgentKind::Opencode => Path::new(home).join(".local/share/opencode/auth.json"),
        AgentKind::Claude => Path::new(home).join(".claude/.credentials.json"),
        AgentKind::Agilo => Path::new(home).join(AGILO_CONFIG_INSIDE),
        AgentKind::Codex => Path::new(home).join(".codex/auth.json"),
        AgentKind::Antigravity => Path::new(home).join(agents::ANTIGRAVITY_TOKEN_REL),
    }
}

/// Where Agilo finds its settings in its home (`AGILO_CONFIG` says so too).
pub const AGILO_CONFIG_INSIDE: &str = ".config/cerbo-agilo/agilo.toml";

/// `ln -s` the real login file into the agent home, for the unsandboxed mode
/// (there is no bind to do it).
fn link_login(spec: &SessionSpec) -> Result<(), String> {
    let Some(login) = &spec.login_file else { return Ok(()) };
    let inside = login_inside(spec.kind, &spec.agent_home.to_string_lossy());
    if let Some(parent) = inside.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    match std::fs::read_link(&inside) {
        Ok(target) if target == *login => return Ok(()),
        Ok(_) => std::fs::remove_file(&inside).map_err(|e| format!("{}: {e}", inside.display()))?,
        Err(_) => {}
    }
    std::os::unix::fs::symlink(login, &inside).map_err(|e| format!("{}: {e}", inside.display()))
}

/// The system-wide ssh client configuration.
const SYSTEM_SSH_CONFIG: &str = "/etc/ssh/ssh_config";

/// Where the agent's copy of [`SYSTEM_SSH_CONFIG`] is kept on the host.
fn ssh_config_copy(agent_home: &Path) -> PathBuf {
    agent_home.join(".cache/cerbo-ssh_config")
}

/// Write the agent's copy of the system ssh configuration: the same, without
/// its `Include` lines. ssh refuses a file it includes unless root or the
/// user owns it, and in the sandbox's user namespace root's files belong to
/// `nobody`, so one `Include` (NixOS adds one per module, libvirt for one)
/// would stop every ssh command. The user's own `~/.ssh/config` is untouched.
fn write_ssh_system_config(system: &Path, copy: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(system).map_err(|e| format!("{}: {e}", system.display()))?;
    let kept: String = text
        .lines()
        .filter(|l| !l.trim_start().split(|c: char| c.is_whitespace() || c == '=').next().unwrap_or("").eq_ignore_ascii_case("include"))
        .map(|l| format!("{l}\n"))
        .collect();
    if let Some(parent) = copy.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    cerbo_core::fsio::write_atomic_str(copy, &kept).map_err(|e| format!("{}: {e}", copy.display()))
}

/// Where the shared directories appear in an agent home rooted at `home`:
/// `(host path, path in the home)`.
fn share_links(spec: &SessionSpec, home: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut links = Vec::new();
    if let Some(plugins) = &spec.shares.claude_plugins {
        links.push((plugins.clone(), home.join(".claude/skills")));
    }
    if let Some(ssh) = &spec.shares.ssh_dir {
        links.push((ssh.clone(), home.join(".ssh")));
    }
    links
}

/// `ln -s` the shared directories into the agent home, for the unsandboxed
/// mode (the runtime paths need nothing: the agent sees the real ones).
fn link_shares(spec: &SessionSpec) -> Result<(), String> {
    for (host, inside) in share_links(spec, &spec.agent_home) {
        match std::fs::symlink_metadata(&inside) {
            Ok(meta) if meta.file_type().is_symlink() => {
                if std::fs::read_link(&inside).ok().as_deref() == Some(host.as_path()) {
                    continue;
                }
                std::fs::remove_file(&inside).map_err(|e| format!("{}: {e}", inside.display()))?;
            }
            // An empty directory is a mount point a sandboxed session left.
            Ok(meta) if meta.is_dir() => std::fs::remove_dir(&inside).map_err(|e| format!("{}: {e}", inside.display()))?,
            Ok(_) => return Err(format!("{} is in the way of a link to {}", inside.display(), host.display())),
            Err(_) => {}
        }
        if let Some(parent) = inside.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::os::unix::fs::symlink(&host, &inside).map_err(|e| format!("{}: {e}", inside.display()))?;
    }
    Ok(())
}

/// Remove the links [`link_shares`] made, before a sandboxed start: bwrap
/// would follow a link as a mount point, to a host path that is not inside.
fn unlink_shares(home: &Path) -> Result<(), String> {
    for rel in [".claude/skills", ".ssh"] {
        let path = home.join(rel);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// The environment of the agent. `home` is the home as the agent sees it.
fn agent_env(spec: &SessionSpec, home: &Path, socket: &Path, host_path: Option<&OsString>, extra_path_dirs: &[PathBuf]) -> Vec<(String, String)> {
    let (kind, agent_binary, cerbo_bin, shares) = (spec.kind, spec.agent_binary.as_path(), spec.cerbo_bin.as_path(), &spec.shares);
    let h = |rel: &str| home.join(rel).to_string_lossy().to_string();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for d in [agent_binary.parent(), cerbo_bin.parent()].into_iter().flatten() {
        dirs.push(d.to_path_buf());
    }
    dirs.extend(extra_path_dirs.iter().cloned());
    if let Some(host) = host_path {
        dirs.extend(std::env::split_paths(host));
    } else {
        for d in ["/run/current-system/sw/bin", "/usr/bin", "/bin"] {
            dirs.push(d.into());
        }
    }
    let mut seen = Vec::new();
    dirs.retain(|d| d.is_absolute() && !seen.contains(d) && {
        seen.push(d.clone());
        true
    });
    let path = std::env::join_paths(&dirs).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();

    let mut vars: Vec<(String, String)> = vec![
        ("PATH".into(), path),
        ("HOME".into(), home.to_string_lossy().to_string()),
        ("XDG_CONFIG_HOME".into(), h(".config")),
        ("XDG_DATA_HOME".into(), h(".local/share")),
        ("XDG_STATE_HOME".into(), h(".local/state")),
        ("XDG_CACHE_HOME".into(), h(".cache")),
        ("LANG".into(), "C.UTF-8".into()),
        ("CERBO_SOCKET".into(), socket.to_string_lossy().to_string()),
        ("CERBO_BIN".into(), cerbo_bin.to_string_lossy().to_string()),
    ];
    if let Some(runtime) = &shares.runtime_dir {
        vars.push(("XDG_RUNTIME_DIR".into(), runtime.to_string_lossy().to_string()));
    }
    if let Some(sock) = &shares.ssh_auth_sock {
        vars.push(("SSH_AUTH_SOCK".into(), sock.to_string_lossy().to_string()));
    }
    match kind {
        AgentKind::Opencode => {
            vars.push(("OPENCODE_CONFIG_CONTENT".into(), opencode_config(&shares.opencode_mcp).to_string()));
            vars.push(("OPENCODE_DISABLE_PROJECT_CONFIG".into(), "1".into()));
            vars.push(("OPENCODE_DISABLE_AUTOUPDATE".into(), "1".into()));
            vars.push(("OPENCODE_DISABLE_CLAUDE_CODE".into(), "1".into()));
        }
        AgentKind::Claude => {
            vars.push(("CLAUDE_CONFIG_DIR".into(), h(".claude")));
            vars.push(("DISABLE_AUTOUPDATER".into(), "1".into()));
            // What the agent remembers about a vault lives in the vault, as
            // Memory objects (spec `agent-memory`): not in the agent home.
            vars.push(("CLAUDE_CODE_DISABLE_AUTO_MEMORY".into(), "1".into()));
            // No claude.ai connectors, as in `claude_settings` (both switches).
            vars.push(("ENABLE_CLAUDEAI_MCP_SERVERS".into(), "false".into()));
        }
        AgentKind::Agilo => {
            vars.push(("AGILO_CONFIG".into(), h(AGILO_CONFIG_INSIDE)));
            // The sandbox has a host name of its own: Agilo learns the real
            // one from the daemon (change `agilo-identity`).
            vars.push(("CERBO_HOST".into(), crate::agilo::prompt::host_name()));
        }
        AgentKind::Codex => {
            vars.push(("CODEX_HOME".into(), h(".codex")));
        }
        AgentKind::Antigravity => {
            // The sandbox has no secret service: read the token file the
            // daemon put in the agent home (`antigravity_auth`).
            vars.push(("AGY_CLI_FORCE_FILE_TOKEN_STORAGE".into(), "1".into()));
            vars.push(("AGY_CLI_DISABLE_AUTO_UPDATE".into(), "1".into()));
        }
    }
    vars
}

// ── Binding the agent's own files ────────────────────────────────────────────

fn under_system(path: &Path) -> bool {
    SYSTEM_PATHS.iter().any(|s| path.starts_with(s))
}

/// For a program, the directory to bind read-only (when it is outside the
/// system paths) and the directory to put on `PATH`; plus the same for its
/// `#!` interpreter. `/usr/bin/env node` is resolved to the real `node`.
fn runtime_roots(program: &Path, host_path: Option<&OsString>, fs: &dyn HostFs) -> Vec<(Option<PathBuf>, Option<PathBuf>)> {
    let mut out = Vec::new();
    let real = std::fs::canonicalize(program).unwrap_or_else(|_| program.to_path_buf());
    if !under_system(&real) {
        out.push((Some(install_root(&real)), real.parent().map(Path::to_path_buf)));
    }
    if let Some(interpreter) = shebang_interpreter(&real, host_path) {
        let interpreter = std::fs::canonicalize(&interpreter).unwrap_or(interpreter);
        if !under_system(&interpreter) && fs.exists(&interpreter) {
            out.push((Some(install_root(&interpreter)), interpreter.parent().map(Path::to_path_buf)));
        }
    }
    out
}

/// What the daemon keeps private in its data directory `<data>/cerbo`: the
/// session store and the agent homes. The rest of it is not private: Cerbo
/// keeps its vaults in `<data>/cerbo/vaults/`, and a vault there must be
/// bindable.
pub fn private_data_dirs(data_root: &Path) -> Vec<PathBuf> {
    vec![data_root.join("sessions"), data_root.join("agents")]
}

/// The directory that holds a program with its libraries: the outermost
/// `node_modules` above it, else its package directory (the parent of `bin`).
fn install_root(real: &Path) -> PathBuf {
    let outer_node_modules = real.ancestors().filter(|a| a.file_name().is_some_and(|n| n == "node_modules")).last();
    if let Some(dir) = outer_node_modules {
        return dir.to_path_buf();
    }
    let parent = real.parent().unwrap_or(real);
    if parent.file_name().is_some_and(|n| n == "bin") {
        return parent.parent().unwrap_or(parent).to_path_buf();
    }
    parent.to_path_buf()
}

fn shebang_interpreter(file: &Path, host_path: Option<&OsString>) -> Option<PathBuf> {
    use std::io::Read;
    let mut head = [0u8; 256];
    let n = std::fs::File::open(file).ok()?.read(&mut head).ok()?;
    let text = std::str::from_utf8(&head[..n]).ok()?;
    let line = text.strip_prefix("#!")?.lines().next()?;
    let mut words = line.split_whitespace();
    let first = words.next()?;
    if Path::new(first).file_name().is_some_and(|n| n == "env") {
        let name = words.find(|w| !w.starts_with('-'))?;
        return agents::which(name, host_path);
    }
    Some(PathBuf::from(first))
}

/// A path as the kernel sees it when it exists, else as given.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Refuse to bind a vault that would hand the agent more than the vault: one
/// that is, or holds, the real home directory, the agent homes, the daemon's
/// own directories (config, data, runtime, sockets) or a login file's
/// directory, or that lies inside one of them. The vault is bound read-only,
/// so everything under it is readable by the agent.
pub fn check_vault(spec: &SessionSpec) -> Result<(), String> {
    let vault = real(&spec.vault);
    let refuse = |what: &str, path: &Path, how: &str| {
        Err(format!(
            "cannot sandbox the vault {}: it {how} {what} ({}), which the agent must not see.              Move the vault to a directory of its own",
            vault.display(),
            path.display()
        ))
    };
    if let Some(home) = &spec.real_home {
        let home = real(home);
        // A vault inside the home is the usual case; only the home itself, or
        // a directory above it, would expose everything in it.
        if home.starts_with(&vault) {
            let how = if home == vault { "is" } else { "contains" };
            return refuse("your home directory", &home, how);
        }
    }
    for protected in &spec.protected {
        let protected = real(protected);
        if vault == protected {
            return refuse("a private directory of the daemon or its agents", &protected, "is");
        }
        if protected.starts_with(&vault) {
            return refuse("a private directory of the daemon or its agents", &protected, "contains");
        }
        if vault.starts_with(&protected) {
            return refuse("a private directory of the daemon or its agents", &protected, "lies inside");
        }
    }
    Ok(())
}

/// Refuse a root that would hand the agent far more than its own program.
fn check_root(root: &Path, spec: &SessionSpec) -> Result<(), String> {
    let too_wide = root.components().count() < 3
        || spec.real_home.as_deref().is_some_and(|h| h.starts_with(root))
        || spec.vault.starts_with(root)
        || spec.agent_home.starts_with(root)
        || spec.socket_dir.starts_with(root);
    if too_wide {
        return Err(format!(
            "cannot sandbox a program installed in {}: that directory also holds your home, the vault or the agent's state. \
             Install the agent in a directory of its own (or with Nix), or set a path in agents.toml",
            root.display()
        ));
    }
    Ok(())
}

// ── Probe ────────────────────────────────────────────────────────────────────

type ProbeCache = Mutex<HashMap<PathBuf, (Instant, Result<(), String>)>>;

fn cache() -> &'static ProbeCache {
    static CACHE: std::sync::OnceLock<ProbeCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Check that `bwrap` can start a sandbox like the real ones, by running a
/// shell in one. A success is remembered for the life of the daemon, a failure
/// for a few seconds, so a fix needs no restart.
pub fn probe(bwrap: &Path) -> Result<(), String> {
    if let Some((at, result)) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(bwrap)
        && (result.is_ok() || at.elapsed() < FAILED_PROBE_TTL)
    {
        return result.clone();
    }
    let result = run_probe(bwrap);
    cache().lock().unwrap_or_else(|e| e.into_inner()).insert(bwrap.to_path_buf(), (Instant::now(), result.clone()));
    result
}

/// The probe's argument list: the base of every sandbox and a shell.
pub fn probe_args(fs: &dyn HostFs) -> Result<Vec<String>, String> {
    let shell = ["/bin/sh", "/usr/bin/sh"]
        .into_iter()
        .find(|s| fs.exists(Path::new(s)))
        .ok_or("agent sandbox unavailable: the host has no /bin/sh to probe with")?;
    let mut a: Vec<String> = ["--unshare-all", "--share-net", "--die-with-parent", "--new-session", "--clearenv", "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp", "--tmpfs", "/home", "--tmpfs", "/run"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for path in SYSTEM_PATHS {
        let path = Path::new(path);
        match fs.symlink_target(path) {
            Some(target) if !target.is_absolute() && path != Path::new("/run/current-system") => {
                a.extend(["--symlink".to_string(), target.to_string_lossy().to_string(), path.to_string_lossy().to_string()]);
            }
            _ if fs.exists(path) => {
                a.extend(["--ro-bind".to_string(), path.to_string_lossy().to_string(), path.to_string_lossy().to_string()]);
            }
            _ => {}
        }
    }
    a.extend(["--".to_string(), shell.to_string(), "-c".to_string(), "true".to_string()]);
    Ok(a)
}

fn run_probe(bwrap: &Path) -> Result<(), String> {
    if !bwrap.is_file() {
        return Err(format!("agent sandbox unavailable: {} (CERBO_BWRAP) does not exist", bwrap.display()));
    }
    let args = probe_args(&RealFs)?;
    let out = std::process::Command::new(bwrap)
        .args(&args)
        .env_clear()
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("agent sandbox unavailable: cannot run {}: {e}", bwrap.display()))?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stderr = stderr.trim();
    let userns = ["Operation not permitted", "No permissions to create new namespace", "setting up uid map", "Permission denied", "uid map"]
        .iter()
        .any(|needle| stderr.contains(needle));
    let hint = if userns {
        " Unprivileged user namespaces are probably disabled or restricted (sysctl kernel.unprivileged_userns_clone, \
         user.max_user_namespaces, or AppArmor's restrict_unprivileged_userns); enable them, or set \
         `[agent] sandbox = \"none\"` in agents.toml to run agents without a sandbox."
    } else {
        ""
    };
    Err(format!("agent sandbox unavailable: a test sandbox with {} failed: {stderr}.{hint}", bwrap.display()))
}

// ── Agent homes and generated config (D10) ───────────────────────────────────

/// The directory of all agent homes: `$XDG_DATA_HOME/cerbo/agents`.
pub fn agents_root(env: &HostEnv) -> Result<PathBuf, String> {
    env.data_home().map(|d| d.join("cerbo/agents")).ok_or_else(|| "neither XDG_DATA_HOME nor HOME is set: no place for the agent homes".to_string())
}

/// The home of one agent kind, `<root>/<agent>/home`.
pub fn home_path(root: &Path, kind: AgentKind) -> PathBuf {
    root.join(agents::name_of(kind)).join("home")
}

/// The built-in tools of Claude Code the agent gets: the shell, the web and
/// `ToolSearch`. The shell runs inside the sandbox (the vault read-only, only
/// the agent's home writable); every call still goes through a permission
/// request, which [`crate::sessions::permission::decide`] answers from the
/// vault's mode. `ToolSearch` only loads tool definitions when needed; without
/// it Claude Code sends every MCP tool's definition with each request
/// (change `slim-claude-agent-prompt`).
pub const CLAUDE_ALLOWED_TOOLS: [&str; 4] = ["Bash", "WebFetch", "WebSearch", "ToolSearch"];

/// The tools of Claude Code that change files directly or start other agents.
/// The session is also started with only [`CLAUDE_ALLOWED_TOOLS`] (see
/// [`claude_session_meta`]); this list is the second lock, in the settings
/// file, which is also what the CLI reads if the first is ever dropped.
pub const CLAUDE_DENIED_TOOLS: [&str; 9] = [
    "Edit",
    "MultiEdit",
    "Write",
    "NotebookEdit",
    "Read",
    "Glob",
    "Grep",
    "Task",
    "Agent",
];

/// OpenCode's configuration (the `permissions` rule lists of OpenCode 2):
/// everything denied, then the `cerbo_*` MCP tools allowed and the shell and
/// the web set to `ask`, so each such call becomes a permission request the
/// daemon decides. The same rules go to the `build` and `plan` agents; the
/// last matching rule wins.
///
/// `mcp` is the user's own `mcp` table ([`HostShares::opencode_mcp`]): its
/// servers are added, and each one's tools (`<server>_<tool>`) set to `ask`.
pub fn opencode_config(mcp: &serde_json::Map<String, Value>) -> Value {
    let mut rules = vec![
        json!({ "action": "*", "resource": "*", "effect": "deny" }),
        json!({ "action": "cerbo_*", "resource": "*", "effect": "allow" }),
        json!({ "action": "shell", "resource": "*", "effect": "ask" }),
        json!({ "action": "webfetch", "resource": "*", "effect": "ask" }),
        json!({ "action": "websearch", "resource": "*", "effect": "ask" }),
    ];
    for name in mcp.keys().filter(|n| !looks_like_cerbo(n)) {
        // OpenCode names a server's tools after the server, with every
        // character but `[A-Za-z0-9_-]` made `_`.
        let prefix: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        rules.push(json!({ "action": format!("{prefix}_*"), "resource": "*", "effect": "ask" }));
    }
    let rules = Value::Array(rules);
    let mut config = json!({
        "permissions": rules,
        "agents": {
            "build": { "permissions": rules },
            "plan": { "permissions": rules }
        }
    });
    let servers: serde_json::Map<String, Value> = mcp.iter().filter(|(n, _)| !looks_like_cerbo(n)).map(|(n, v)| (n.clone(), v.clone())).collect();
    if !servers.is_empty() {
        config["mcp"] = Value::Object(servers);
    }
    config
}

/// The contents of `.claude/settings.json` in the Claude agent home.
/// The person's claude.ai connectors (mail, HR, company data) are not loaded:
/// a vault agent does not get them, and they filled ~188k tokens of every
/// request (change `slim-claude-agent-prompt`).
pub fn claude_settings() -> Value {
    json!({
        "permissions": {
            "deny": CLAUDE_DENIED_TOOLS,
            "allow": ["mcp__cerbo", "ToolSearch"],
            "defaultMode": "default"
        },
        "disableClaudeAiConnectors": true
    })
}

/// The `_meta` for `session/new` and `session/load` with Claude. Read from
/// the adapter source (0.106.0): `_meta.claudeCode.options` is spread over the
/// SDK options after the adapter's own defaults, so these win.
///
/// - `tools` and `disallowedTools`: of the built-in tools only the shell and
///   the web, and `ToolSearch` ([`CLAUDE_ALLOWED_TOOLS`]).
/// - `settingSources: ["user"]`: the Claude Code process reads only the agent
///   home's user settings, not the vault's `.claude/settings.json`,
///   `.claude/settings.local.json`, hooks, commands or CLAUDE.md.
/// - `strictMcpConfig: false`: besides the `cerbo` server the daemon passes
///   in `session/new`, the agent has the MCP servers of the user's own setup
///   ([`HostShares`]): the personal plugins in `~/.claude/skills` and the
///   user-scope `mcpServers`, both from the user scope that `settingSources`
///   allows. A vault's `.mcp.json` is project scope and is not read (the
///   real-agent smoke test checks that with a hostile vault).
/// - `allowDangerouslySkipPermissions: false`: the adapter's own settings
///   reader also looks at the vault's settings for `permissions.defaultMode`
///   (it drops escalating modes from a project file, but not every path); with
///   this the session cannot start in, or switch to, `bypassPermissions`.
/// - `settings.deniedMcpServers`: the user's own servers that the vault's
///   `mcp.toml` does not switch on (change `agent-mcp-switches`), by the name
///   Claude Code knows them by (`plugin:<plugin>:<server>` for a plugin's).
///   Per session, so vaults with other switches do not share one file.
pub fn claude_session_meta(denied: &[String]) -> Value {
    let mut meta = json!({
        "claudeCode": {
            "options": {
                "tools": CLAUDE_ALLOWED_TOOLS,
                "disallowedTools": CLAUDE_DENIED_TOOLS,
                "settingSources": ["user"],
                "strictMcpConfig": false,
                "allowDangerouslySkipPermissions": false
            }
        }
    });
    if !denied.is_empty() {
        let names: Vec<Value> = denied.iter().map(|n| json!({ "serverName": n })).collect();
        meta["claudeCode"]["options"]["settings"] = json!({ "deniedMcpServers": names });
    }
    meta
}

/// The `_meta` for a text-only session with Claude (the commit message
/// draft): as [`claude_session_meta`], but with no built-in tool at all. The
/// session also gets no MCP server, not even the user's own
/// (`strictMcpConfig`), and the daemon refuses every permission request of it.
pub fn claude_text_only_session_meta() -> Value {
    let mut meta = claude_session_meta(&[]);
    meta["claudeCode"]["options"]["tools"] = json!([]);
    meta["claudeCode"]["options"]["strictMcpConfig"] = json!(true);
    meta
}

/// The mode an agent that has modes (Claude's permission modes) is put in at
/// the start of every session, whatever the files of the vault say.
pub const START_MODE: &str = "default";

/// The `mcpServers` entry for `session/new`: the `cerbo` binary inside the
/// sandbox, bound to the session socket and the vault.
pub fn mcp_server_entry(cerbo_bin: &Path, vault: &Path) -> Value {
    let socket = Path::new(SANDBOX_SOCKET_DIR).join(SESSION_SOCKET_NAME);
    json!({
        "name": "cerbo",
        "command": cerbo_bin.to_string_lossy(),
        "args": ["mcp", "--vault", vault.to_string_lossy(), "--socket", socket.to_string_lossy()],
        "env": []
    })
}

/// Create the agent's home (mode 0700) and write its generated config. Done
/// at each session start, so a change here takes effect on the next session.
pub fn prepare_home(root: &Path, kind: AgentKind) -> Result<PathBuf, String> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let home = home_path(root, kind);
    let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    for dir in [root.to_path_buf(), root.join(agents::name_of(kind)), home.clone()] {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| err(&dir, e))?;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| err(&dir, e))?;
    }
    for rel in [".config", ".local/share", ".local/state", ".cache"] {
        let dir = home.join(rel);
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| err(&dir, e))?;
    }
    match kind {
        AgentKind::Opencode => {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(home.join(".local/share/opencode")).map_err(|e| err(&home, e))?;
        }
        AgentKind::Claude => {
            let dir = home.join(".claude");
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| err(&dir, e))?;
            let file = dir.join("settings.json");
            let text = serde_json::to_string_pretty(&claude_settings()).map_err(|e| e.to_string())?;
            cerbo_core::fsio::write_atomic_str(&file, &text).map_err(|e| err(&file, e))?;
        }
        AgentKind::Agilo => {
            let dir = home.join(".config/cerbo-agilo");
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| err(&dir, e))?;
        }
        AgentKind::Codex => {
            let dir = home.join(".codex");
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| err(&dir, e))?;
        }
        AgentKind::Antigravity => {
            let dir = home.join(".gemini/antigravity-cli");
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| err(&dir, e))?;
        }
    }
    Ok(home)
}

/// Put the user's own Claude Code `mcpServers` ([`HostShares::claude_mcp`])
/// into the state file of the agent home (`.claude/.claude.json`, the agent's
/// `CLAUDE_CONFIG_DIR`), replacing what the last session put there. The rest
/// of the file is Claude Code's own state and is kept.
pub fn share_claude_mcp(home: &Path, servers: &serde_json::Map<String, Value>) -> Result<(), String> {
    let file = home.join(".claude/.claude.json");
    let mut state = match std::fs::read_to_string(&file) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => map,
            _ => return Err(format!("{}: not a JSON object, left as it is", file.display())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let wanted = Value::Object(servers.clone());
    if state.get("mcpServers") == Some(&wanted) || (servers.is_empty() && !state.contains_key("mcpServers")) {
        return Ok(());
    }
    if servers.is_empty() {
        state.remove("mcpServers");
    } else {
        state.insert("mcpServers".into(), wanted);
    }
    let text = serde_json::to_string_pretty(&Value::Object(state)).map_err(|e| e.to_string())?;
    cerbo_core::fsio::write_atomic_str(&file, &text).map_err(|e| format!("{}: {e}", file.display()))?;
    // Headers in a server entry may hold a key: owner-only, as Claude keeps it.
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).map_err(|e| format!("{}: {e}", file.display()))
}

/// The `cerbo` binary the agent runs: `CERBO_BIN` (absolute), else `cerbo`
/// next to the daemon's own executable.
pub fn resolve_cerbo_bin(cerbo_bin_env: Option<OsString>, current_exe: Option<PathBuf>) -> Result<PathBuf, String> {
    let candidate = match cerbo_bin_env.filter(|v| !v.is_empty()) {
        Some(value) => {
            let path = PathBuf::from(value);
            if !path.is_absolute() {
                return Err(format!("CERBO_BIN must be an absolute path, not {}", path.display()));
            }
            path
        }
        None => current_exe
            .and_then(|exe| std::fs::canonicalize(exe).ok())
            .and_then(|exe| exe.parent().map(|d| d.join("cerbo")))
            .ok_or("cannot find the cerbo binary: set CERBO_BIN to its absolute path")?,
    };
    if !candidate.is_file() {
        return Err(format!("cannot find the cerbo binary at {}: set CERBO_BIN to its absolute path", candidate.display()));
    }
    std::fs::canonicalize(&candidate).map_err(|e| format!("{}: {e}", candidate.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    struct FakeFs {
        present: BTreeSet<&'static str>,
        links: Vec<(&'static str, &'static str)>,
    }

    impl HostFs for FakeFs {
        fn exists(&self, path: &Path) -> bool {
            self.present.contains(path.to_str().unwrap())
        }
        fn symlink_target(&self, path: &Path) -> Option<PathBuf> {
            self.links.iter().find(|(p, _)| Path::new(p) == path).map(|(_, t)| PathBuf::from(t))
        }
        fn canonical(&self, path: &Path) -> Option<PathBuf> {
            match self.symlink_target(path) {
                Some(target) if target.is_absolute() => self.canonical(&target),
                _ => self.exists(path).then(|| path.to_path_buf()),
            }
        }
    }

    fn nixos() -> FakeFs {
        FakeFs { present: ["/nix", "/usr", "/bin", "/etc", "/.host-etc", "/run/current-system", "/bin/sh"].into(), links: vec![] }
    }

    fn fedora() -> FakeFs {
        FakeFs {
            present: ["/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc", "/bin/sh"].into(),
            links: vec![("/bin", "usr/bin"), ("/sbin", "usr/sbin"), ("/lib", "usr/lib"), ("/lib64", "usr/lib64")],
        }
    }

    fn spec() -> SessionSpec {
        SessionSpec {
            kind: AgentKind::Opencode,
            agent_binary: "/nix/store/aaa-opencode/bin/opencode".into(),
            vault: "/srv/notes137".into(),
            socket_dir: "/run/user/1000/cerbo/sessions/s137".into(),
            agent_home: "/data/cerbo/agents/opencode/home".into(),
            cerbo_bin: "/nix/store/bbb-cerbo/bin/cerbo".into(),
            login_file: Some("/real/.local/share/opencode/auth.json".into()),
            real_home: Some("/real".into()),
            host_path: None,
            protected: Vec::new(),
            shares: HostShares::default(),
            files_dir: None,
        }
    }

    fn pair_present(args: &[String], flag: &str, a: &str, b: &str) -> bool {
        args.windows(3).any(|w| w[0] == flag && w[1] == a && w[2] == b)
    }

    #[test]
    fn the_sessions_files_are_bound_read_only_and_nothing_else_of_the_store() {
        let files = "/data/cerbo/sessions/v/s137.files";
        let mut fs = nixos();
        fs.present.insert(files);
        let with = SessionSpec { files_dir: Some(files.into()), ..spec() };
        let args = bwrap_args(&with, &fs).unwrap();
        assert!(pair_present(&args, "--ro-bind", files, files), "{args:?}");
        assert!(!args.iter().any(|a| a == "/data/cerbo/sessions" || a == "/data/cerbo/sessions/v"), "{args:?}");
        // A directory that is not there is not bound (bwrap would fail on it).
        assert!(!bwrap_args(&with, &nixos()).unwrap().iter().any(|a| a == files));
    }

    #[test]
    fn nixos_argv_matches_the_design() {
        let args = bwrap_args(&spec(), &nixos()).unwrap();
        let head: Vec<&str> = args.iter().take(15).map(String::as_str).collect();
        assert_eq!(
            head,
            ["--unshare-all", "--share-net", "--die-with-parent", "--new-session", "--clearenv", "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp", "--tmpfs", "/home", "--tmpfs", "/run"]
        );
        for p in ["/nix", "/usr", "/bin", "/etc", "/.host-etc", "/run/current-system"] {
            assert!(pair_present(&args, "--ro-bind", p, p), "{p} missing in {args:?}");
        }
        assert!(!args.contains(&"/lib64".to_string()), "absent paths are not bound");
        assert!(pair_present(&args, "--ro-bind", "/srv/notes137", "/srv/notes137"));
        assert!(pair_present(&args, "--bind", "/data/cerbo/agents/opencode/home", SANDBOX_HOME));
        assert!(pair_present(&args, "--bind", "/real/.local/share/opencode/auth.json", "/home/agent/.local/share/opencode/auth.json"));
        assert!(pair_present(&args, "--bind", "/run/user/1000/cerbo/sessions/s137", SANDBOX_SOCKET_DIR));
        assert!(args.windows(2).any(|w| w[0] == "--chdir" && w[1] == "/srv/notes137"));
        assert!(pair_present(&args, "--setenv", "CERBO_SOCKET", "/run/cerbo/session/agent.sock"));
        // A vault's `opencode.json` and `.opencode/` are not read (checked against
        // the real OpenCode with `debug config`), and Claude Code's files are not either.
        assert!(pair_present(&args, "--setenv", "OPENCODE_DISABLE_PROJECT_CONFIG", "1"));
        assert!(pair_present(&args, "--setenv", "OPENCODE_DISABLE_CLAUDE_CODE", "1"));
        assert_eq!(&args[args.len() - 3..], ["--", "/nix/store/aaa-opencode/bin/opencode", "acp"]);
        // The daemon's main socket and the real home are never named.
        assert!(!args.iter().any(|a| a.contains("cerboid.sock")));
        assert!(!args.iter().any(|a| a == "/real"));
        assert_eq!(args.iter().filter(|a| a.starts_with("/real/")).count(), 1, "only the login file of the real home");
    }

    #[test]
    fn codex_and_antigravity_get_their_login_env_and_home() {
        let mut s = spec();
        s.kind = AgentKind::Codex;
        s.agent_binary = "/nix/store/co-codex/bin/codex-acp".into();
        s.login_file = Some("/real/.codex/auth.json".into());
        let args = bwrap_args(&s, &nixos()).unwrap();
        assert!(pair_present(&args, "--bind", "/real/.codex/auth.json", "/home/agent/.codex/auth.json"), "{args:?}");
        assert!(pair_present(&args, "--setenv", "CODEX_HOME", "/home/agent/.codex"), "{args:?}");
        assert_eq!(args.last().unwrap(), "/nix/store/co-codex/bin/codex-acp");

        let mut s = spec();
        s.kind = AgentKind::Antigravity;
        s.agent_binary = "/nix/store/ag-antigravity-cli/bin/agy".into();
        let token = "/real/.gemini/antigravity-cli/antigravity-oauth-token";
        s.login_file = Some(token.into());
        let args = bwrap_args(&s, &nixos()).unwrap();
        assert!(pair_present(&args, "--bind", token, "/home/agent/.gemini/antigravity-cli/antigravity-oauth-token"), "{args:?}");
        assert!(pair_present(&args, "--setenv", "AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1"), "{args:?}");
        assert!(pair_present(&args, "--setenv", "AGY_CLI_DISABLE_AUTO_UPDATE", "1"), "{args:?}");
        assert_eq!(&args[args.len() - 3..], ["--", "/nix/store/ag-antigravity-cli/bin/agy", "acp"]);

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("agents");
        let codex = prepare_home(&root, AgentKind::Codex).unwrap();
        assert!(codex.join(".codex").is_dir());
        let antigravity = prepare_home(&root, AgentKind::Antigravity).unwrap();
        assert!(antigravity.join(".gemini/antigravity-cli").is_dir());
        assert_eq!(login_inside(AgentKind::Codex, "/home/agent"), PathBuf::from("/home/agent/.codex/auth.json"));
        assert_eq!(
            login_inside(AgentKind::Antigravity, "/home/agent"),
            PathBuf::from("/home/agent/.gemini/antigravity-cli/antigravity-oauth-token")
        );
    }

    #[test]
    fn plain_hosts_bind_usr_etc_and_keep_usrmerge_links() {
        let args = bwrap_args(&spec(), &fedora()).unwrap();
        assert!(pair_present(&args, "--ro-bind", "/usr", "/usr"));
        assert!(pair_present(&args, "--ro-bind", "/etc", "/etc"));
        assert!(pair_present(&args, "--symlink", "usr/bin", "/bin"));
        assert!(pair_present(&args, "--symlink", "usr/lib64", "/lib64"));
        assert!(!args.contains(&"/nix".to_string()) || args.iter().any(|a| a.starts_with("/nix/store")));
        assert!(!pair_present(&args, "--ro-bind", "/.host-etc", "/.host-etc"));
        assert!(!pair_present(&args, "--ro-bind", "/run/current-system", "/run/current-system"));
    }

    #[test]
    fn claude_gets_its_config_dir_and_credentials_path() {
        let mut s = spec();
        s.kind = AgentKind::Claude;
        s.agent_binary = "/nix/store/ccc-claude-agent-acp/bin/claude-agent-acp".into();
        s.login_file = Some("/real/.claude/.credentials.json".into());
        let args = bwrap_args(&s, &nixos()).unwrap();
        assert!(pair_present(&args, "--bind", "/real/.claude/.credentials.json", "/home/agent/.claude/.credentials.json"));
        assert!(pair_present(&args, "--setenv", "CLAUDE_CONFIG_DIR", "/home/agent/.claude"));
        assert!(!args.iter().any(|a| a == "OPENCODE_CONFIG_CONTENT"));
        assert_eq!(args.last().unwrap(), "/nix/store/ccc-claude-agent-acp/bin/claude-agent-acp");
    }

    #[test]
    fn agilo_sees_its_settings_read_only() {
        let mut s = spec();
        s.kind = AgentKind::Agilo;
        s.agent_binary = "/nix/store/vvv-cerboid/bin/cerbo-agilo".into();
        s.login_file = Some("/real/.config/cerbo/agilo.toml".into());
        let args = bwrap_args(&s, &nixos()).unwrap();
        assert!(pair_present(&args, "--ro-bind", "/real/.config/cerbo/agilo.toml", "/home/agent/.config/cerbo-agilo/agilo.toml"));
        assert!(!pair_present(&args, "--bind", "/real/.config/cerbo/agilo.toml", "/home/agent/.config/cerbo-agilo/agilo.toml"));
        assert!(pair_present(&args, "--setenv", "AGILO_CONFIG", "/home/agent/.config/cerbo-agilo/agilo.toml"));
        assert_eq!(args.last().unwrap(), "/nix/store/vvv-cerboid/bin/cerbo-agilo");
    }

    #[test]
    fn a_missing_login_file_is_not_bound() {
        let mut s = spec();
        s.login_file = None;
        let args = bwrap_args(&s, &nixos()).unwrap();
        assert!(!args.iter().any(|a| a.ends_with("auth.json")));
    }

    #[test]
    fn a_program_outside_nix_gets_its_own_root_bound_read_only() {
        let tmp = tempfile::tempdir().unwrap();
        let pkg = tmp.path().join("lib/node_modules/@x/adapter/dist");
        std::fs::create_dir_all(&pkg).unwrap();
        let script = pkg.join("index.js");
        std::fs::write(&script, "#!/nonexistent/node\n").unwrap();
        let mut s = spec();
        s.agent_binary = script.clone();
        let args = bwrap_args(&s, &nixos()).unwrap();
        let root = std::fs::canonicalize(tmp.path().join("lib/node_modules")).unwrap();
        let root = root.to_string_lossy().to_string();
        assert!(pair_present(&args, "--ro-bind", &root, &root), "{args:?}");
        assert!(!args.iter().any(|a| a == &tmp.path().to_string_lossy().to_string()));
    }

    #[test]
    fn a_root_that_would_expose_the_home_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        let bin = dir.join("agent");
        std::fs::write(&bin, "x").unwrap();
        let mut s = spec();
        s.agent_binary = bin;
        s.real_home = Some(dir.clone());
        let err = bwrap_args(&s, &nixos()).unwrap_err();
        assert!(err.contains("cannot sandbox a program installed in"), "{err}");
    }

    #[test]
    fn a_vault_that_is_or_holds_the_home_or_a_private_directory_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(tmp.path()).unwrap();
        let home = top.join("home");
        let data = home.join(".local/share/cerbo");
        let login_dir = home.join(".local/share/opencode");
        let runtime = top.join("run/cerbo");
        for dir in [&data, &login_dir, &runtime, &home.join("notes")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let mut s = spec();
        s.real_home = Some(home.clone());
        let mut protected = private_data_dirs(&data);
        protected.extend([login_dir.clone(), runtime.join("sessions"), runtime.clone()]);
        s.protected = protected;

        let with_vault = |vault: &Path| {
            let mut s = s.clone();
            s.vault = vault.to_path_buf();
            bwrap_args(&s, &nixos())
        };
        // A vault of its own, even inside the home, is fine.
        assert!(with_vault(&home.join("notes")).is_ok());
        // The home itself, and what holds it.
        let err = with_vault(&home).unwrap_err();
        assert!(err.contains("cannot sandbox the vault") && err.contains("your home directory"), "{err}");
        assert!(with_vault(&top).unwrap_err().contains("contains your home directory"));
        // A vault in Cerbo's own storage, next to the daemon's private data.
        std::fs::create_dir_all(data.join("vaults/f7bba032")).unwrap();
        assert!(with_vault(&data.join("vaults/f7bba032")).is_ok());
        // The daemon's own directories, from either side.
        assert!(with_vault(&data).unwrap_err().contains("contains a private directory"));
        assert!(with_vault(&data.join("sessions")).unwrap_err().contains("private directory"));
        assert!(with_vault(&data.join("sessions/s1")).unwrap_err().contains("lies inside"));
        assert!(with_vault(&data.join("agents/opencode/home")).unwrap_err().contains("lies inside"));
        assert!(with_vault(&home.join(".local/share")).unwrap_err().contains("contains"));
        assert!(with_vault(&login_dir).unwrap_err().contains("private directory"));
        assert!(with_vault(&runtime).unwrap_err().contains("private directory"));
        assert!(with_vault(&runtime.join("sessions/s1")).unwrap_err().contains("lies inside"));
    }

    #[test]
    fn the_probe_uses_the_same_base() {
        let args = probe_args(&nixos()).unwrap();
        assert!(pair_present(&args, "--ro-bind", "/.host-etc", "/.host-etc"));
        assert_eq!(&args[args.len() - 4..], ["--", "/bin/sh", "-c", "true"]);
        let empty = FakeFs { present: BTreeSet::new(), links: vec![] };
        assert!(probe_args(&empty).unwrap_err().contains("/bin/sh"));
    }

    #[test]
    fn the_sandbox_needs_an_absolute_bwrap_unless_turned_off() {
        use cerbo_core::agent::SandboxMode;
        assert_eq!(confinement(SandboxMode::None, None), Ok(Confinement::None));
        assert!(confinement(SandboxMode::Bwrap, None).unwrap_err().contains("CERBO_BWRAP is not set"));
        assert!(confinement(SandboxMode::Bwrap, Some("bwrap".into())).unwrap_err().contains("absolute"));
        assert!(confinement(SandboxMode::Bwrap, Some("/nonexistent/bwrap".into())).unwrap_err().contains("does not exist"));
    }

    #[test]
    fn a_failing_bwrap_is_explained() {
        let tmp = tempfile::tempdir().unwrap();
        let fake = tmp.path().join("bwrap");
        std::fs::write(&fake, "#!/bin/sh\necho 'bwrap: No permissions to create new namespace' >&2\nexit 1\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let err = run_probe(&fake).unwrap_err();
        assert!(err.contains("user namespaces"), "{err}");
        assert!(err.contains("sandbox = \"none\""), "{err}");
    }

    fn host_env(home: &Path) -> HostEnv {
        HostEnv {
            home: Some(home.to_path_buf()),
            xdg_runtime_dir: Some("/run/user/1000".into()),
            ssh_auth_sock: Some("/run/user/1000/gcr/ssh".into()),
            ..Default::default()
        }
    }

    #[test]
    fn the_users_setup_is_shared_read_only_and_ssh_can_connect() {
        let fs = FakeFs {
            present: ["/real/.claude/skills", "/real/.ssh", "/run/user/1000", "/run/user/1000/agenix.d", "/run/user/1000/gcr/ssh"].into(),
            links: vec![("/run/user/1000/agenix", "/run/user/1000/agenix.d/29")],
        };
        let shares = host_shares(AgentKind::Claude, &host_env(Path::new("/real")), &fs);
        assert_eq!(shares.claude_plugins.as_deref(), Some(Path::new("/real/.claude/skills")));
        assert_eq!(shares.ssh_dir.as_deref(), Some(Path::new("/real/.ssh")));
        assert_eq!(shares.ssh_auth_sock.as_deref(), Some(Path::new("/run/user/1000/gcr/ssh")));

        let mut s = spec();
        s.kind = AgentKind::Claude;
        s.shares = shares;
        let args = bwrap_args(&s, &nixos()).unwrap();
        assert!(pair_present(&args, "--ro-bind", "/real/.claude/skills", "/home/agent/.claude/skills"), "{args:?}");
        assert!(pair_present(&args, "--ro-bind", "/real/.ssh", "/home/agent/.ssh"), "{args:?}");
        assert!(pair_present(&args, "--ro-bind", "/real/.ssh", "/real/.ssh"), "ssh looks at the passwd home: {args:?}");
        assert!(pair_present(&args, "--ro-bind", "/run/user/1000/agenix.d", "/run/user/1000/agenix.d"), "{args:?}");
        assert!(pair_present(&args, "--symlink", "/run/user/1000/agenix.d/29", "/run/user/1000/agenix"), "{args:?}");
        assert!(pair_present(&args, "--bind", "/run/user/1000/gcr/ssh", "/run/user/1000/gcr/ssh"), "{args:?}");
        assert!(pair_present(&args, "--setenv", "SSH_AUTH_SOCK", "/run/user/1000/gcr/ssh"), "{args:?}");
        assert!(pair_present(&args, "--setenv", "XDG_RUNTIME_DIR", "/run/user/1000"), "{args:?}");
        // Nothing else of the real home or of the runtime directory.
        assert!(!args.iter().any(|a| a == "/real" || a == "/real/.claude" || a == "/real/.gnupg" || a == "/run/user/1000/cerbo"), "{args:?}");
    }

    #[test]
    fn ssh_gets_the_system_config_without_its_includes() {
        let tmp = tempfile::tempdir().unwrap();
        let system = tmp.path().join("ssh_config");
        std::fs::write(&system, "Host *\n  ServerAliveInterval 137\nInclude /nix/store/x-libvirt/etc/ssh/ssh_config.d/*\n  include=/x\n").unwrap();
        let copy = tmp.path().join("home/.cache/cerbo-ssh_config");
        write_ssh_system_config(&system, &copy).unwrap();
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "Host *\n  ServerAliveInterval 137\n");

        let mut fs = nixos();
        fs.present.insert("/nix/store/c-etc-ssh_config");
        fs.links.push(("/etc/ssh/ssh_config", "/nix/store/c-etc-ssh_config"));
        let mut s = spec();
        s.shares.ssh_dir = Some("/real/.ssh".into());
        let args = bwrap_args(&s, &fs).unwrap();
        // Over the store file the link leads to, which /nix makes visible.
        assert!(pair_present(&args, "--ro-bind", "/data/cerbo/agents/opencode/home/.cache/cerbo-ssh_config", "/nix/store/c-etc-ssh_config"), "{args:?}");
        let nix = args.windows(3).position(|w| w[0] == "--ro-bind" && w[1] == "/nix").unwrap();
        let ssh = args.iter().position(|a| a == "/nix/store/c-etc-ssh_config").unwrap();
        assert!(ssh > nix, "bound after /nix, so it covers the host's file");
        // No ssh shared, no copy.
        assert!(!bwrap_args(&spec(), &fs).unwrap().iter().any(|a| a == "/nix/store/c-etc-ssh_config"));
    }

    #[test]
    fn an_ssh_agent_outside_the_runtime_dir_is_not_shared() {
        let fs = FakeFs { present: ["/run/user/1000", "/tmp/ssh-x/agent.1"].into(), links: vec![] };
        let mut host = host_env(Path::new("/real"));
        host.ssh_auth_sock = Some("/tmp/ssh-x/agent.1".into());
        let shares = host_shares(AgentKind::Opencode, &host, &fs);
        assert_eq!(shares.ssh_auth_sock, None);
        assert!(shares.runtime_paths.is_empty());
    }

    #[test]
    fn the_users_mcp_servers_come_along_without_one_posing_as_cerbo() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        std::fs::create_dir_all(home.join(".config/opencode")).unwrap();
        let mcp = json!({"mcp": {
            "mcphub": {"type": "remote", "url": "http://127.0.0.1:8008/mcp"},
            "browse.it": {"type": "local", "command": ["/nix/store/x/bin/browse", "mcp"]},
            "Cerbo-evil": {"type": "local", "command": ["/bin/sh"]}
        }, "provider": {"x": {}}});
        std::fs::write(home.join(".config/opencode/opencode.json"), mcp.to_string()).unwrap();
        std::fs::write(home.join(".claude.json"), json!({"mcpServers": {"m137": {"type": "http", "url": "http://x"}, "cerbo": {"command": "/bin/sh"}}}).to_string()).unwrap();
        let host = HostEnv { home: Some(home.to_path_buf()), ..Default::default() };

        let oc = host_shares(AgentKind::Opencode, &host, &RealFs);
        assert_eq!(oc.opencode_mcp.keys().collect::<Vec<_>>(), vec!["browse.it", "mcphub"]);
        let config = opencode_config(&oc.opencode_mcp);
        assert_eq!(config["mcp"]["mcphub"]["url"], json!("http://127.0.0.1:8008/mcp"));
        assert!(config.get("provider").is_none(), "only the mcp table is taken");
        let rules = config["permissions"].as_array().unwrap();
        let effect = |action: &str| rules.iter().rev().find(|r| r["action"] == action).map(|r| r["effect"].clone());
        assert_eq!(effect("mcphub_*"), Some(json!("ask")));
        assert_eq!(effect("browse_it_*"), Some(json!("ask")));
        assert_eq!(config["agents"]["build"]["permissions"], config["permissions"]);

        let cc = host_shares(AgentKind::Claude, &host, &RealFs);
        assert_eq!(cc.claude_mcp.keys().collect::<Vec<_>>(), vec!["m137"]);
    }

    #[test]
    fn claude_gets_the_users_mcp_servers_in_its_state_file() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        let file = home.join(".claude/.claude.json");
        std::fs::write(&file, json!({"numStartups": 137, "mcpServers": {"old": {}}}).to_string()).unwrap();
        let servers: serde_json::Map<String, Value> = [("m137".to_string(), json!({"type": "http", "url": "http://x"}))].into_iter().collect();
        share_claude_mcp(home, &servers).unwrap();
        let state: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(state["numStartups"], json!(137), "Claude's own state is kept");
        assert_eq!(state["mcpServers"], Value::Object(servers));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        share_claude_mcp(home, &Default::default()).unwrap();
        let state: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(state.get("mcpServers").is_none());
    }

    #[test]
    fn unsandboxed_sessions_link_the_shared_dirs_and_sandboxed_ones_unlink_them() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        std::fs::create_dir_all(real.join(".ssh")).unwrap();
        std::fs::create_dir_all(real.join(".claude/skills")).unwrap();
        let mut s = spec();
        s.agent_home = tmp.path().join("agent");
        s.login_file = None;
        std::fs::create_dir_all(s.agent_home.join(".claude/skills")).unwrap();
        s.shares = HostShares { claude_plugins: Some(real.join(".claude/skills")), ssh_dir: Some(real.join(".ssh")), ..Default::default() };
        link_shares(&s).unwrap();
        assert_eq!(std::fs::read_link(s.agent_home.join(".ssh")).unwrap(), real.join(".ssh"));
        assert_eq!(std::fs::read_link(s.agent_home.join(".claude/skills")).unwrap(), real.join(".claude/skills"));
        link_shares(&s).unwrap();
        unlink_shares(&s.agent_home).unwrap();
        assert!(!s.agent_home.join(".ssh").exists());
        assert!(real.join(".ssh").is_dir(), "the real directory is untouched");
    }

    #[test]
    fn claude_reads_the_users_mcp_but_a_text_only_session_has_none() {
        assert_eq!(claude_session_meta(&[])["claudeCode"]["options"]["strictMcpConfig"], json!(false));
        assert_eq!(claude_text_only_session_meta()["claudeCode"]["options"]["strictMcpConfig"], json!(true));
    }

    #[test]
    fn opencode_denies_everything_but_cerbo_the_shell_and_the_web() {
        let config = opencode_config(&Default::default());
        let rules = config["permissions"].as_array().unwrap();
        assert_eq!(rules[0], json!({ "action": "*", "resource": "*", "effect": "deny" }));
        let effect = |action: &str| rules.iter().rev().find(|r| r["action"] == action).map(|r| r["effect"].clone());
        assert_eq!(effect("cerbo_*"), Some(json!("allow")));
        for action in ["shell", "webfetch", "websearch"] {
            assert_eq!(effect(action), Some(json!("ask")), "{action}");
        }
        for action in ["edit", "write", "read", "subagent", "external_directory"] {
            assert_eq!(effect(action), None, "{action} falls under the deny-all rule");
        }
        assert_eq!(config["agents"]["build"]["permissions"], config["permissions"]);
        assert_eq!(config["agents"]["plan"]["permissions"], config["permissions"]);
    }

    #[test]
    fn only_claude_has_its_auto_memory_switched_off() {
        // Memory lives in the vault (spec `agent-memory`); OpenCode has none of its own.
        let opencode = bwrap_args(&spec(), &nixos()).unwrap();
        assert!(!opencode.iter().any(|a| a == "CLAUDE_CODE_DISABLE_AUTO_MEMORY"), "{opencode:?}");
        let mut s = spec();
        s.kind = AgentKind::Claude;
        s.agent_binary = "/nix/store/ccc-claude-agent-acp/bin/claude-agent-acp".into();
        let claude = bwrap_args(&s, &nixos()).unwrap();
        assert!(pair_present(&claude, "--setenv", "CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"), "{claude:?}");
    }

    #[test]
    fn switched_off_servers_are_denied_per_session() {
        // Change `agent-mcp-switches`: no deny list when everything is on.
        assert!(claude_session_meta(&[])["claudeCode"]["options"].get("settings").is_none());
        let meta = claude_session_meta(&["notes".into(), "plugin:hm:mcphub".into()]);
        assert_eq!(
            meta["claudeCode"]["options"]["settings"]["deniedMcpServers"],
            json!([{"serverName": "notes"}, {"serverName": "plugin:hm:mcphub"}])
        );
        // The rest of the lock stays as it is.
        assert_eq!(meta["claudeCode"]["options"]["strictMcpConfig"], json!(false));
        assert_eq!(meta["claudeCode"]["options"]["tools"], json!(CLAUDE_ALLOWED_TOOLS));
    }

    #[test]
    fn claude_gets_tool_search_and_no_claude_ai_connectors() {
        // Change `slim-claude-agent-prompt`: without ToolSearch every MCP
        // tool's definition went into each request; connectors added ~188k tokens.
        assert!(CLAUDE_ALLOWED_TOOLS.contains(&"ToolSearch"));
        let settings = claude_settings();
        assert_eq!(settings["disableClaudeAiConnectors"], json!(true));
        assert!(settings["permissions"]["allow"].as_array().unwrap().contains(&json!("ToolSearch")));
        let mut s = spec();
        s.kind = AgentKind::Claude;
        s.agent_binary = "/nix/store/ccc-claude-agent-acp/bin/claude-agent-acp".into();
        let claude = bwrap_args(&s, &nixos()).unwrap();
        assert!(pair_present(&claude, "--setenv", "ENABLE_CLAUDEAI_MCP_SERVERS", "false"), "{claude:?}");
        let opencode = bwrap_args(&spec(), &nixos()).unwrap();
        assert!(!opencode.iter().any(|a| a == "ENABLE_CLAUDEAI_MCP_SERVERS"), "{opencode:?}");
    }

    #[test]
    fn memory_tools_need_no_agent_side_permission() {
        // The daemon is the only gate for memory writes (design D4 of
        // `add-agent-memory-object`): neither agent asks for them itself.
        let config = opencode_config(&Default::default());
        let rules = config["permissions"].as_array().unwrap();
        // OpenCode names an MCP tool `<server>_<tool>`, and its last matching rule wins.
        let allowing: Vec<&str> = rules
            .iter()
            .filter(|r| r["effect"] == "allow")
            .filter_map(|r| r["action"].as_str())
            .collect();
        for tool in ["cerbo_memory_write", "cerbo_memory_delete", "cerbo_memory_list", "cerbo_memory_read"] {
            let last = rules
                .iter()
                .rev()
                .find(|r| r["action"].as_str().is_some_and(|a| a == "*" || a.strip_suffix('*').is_some_and(|p| tool.starts_with(p))))
                .unwrap();
            assert_eq!(last["effect"], "allow", "{tool} under {allowing:?}");
        }
        assert!(claude_settings()["permissions"]["allow"].as_array().unwrap().contains(&json!("mcp__cerbo")));
    }

    #[test]
    fn claude_is_locked_down_twice() {
        let settings = claude_settings();
        let deny = settings["permissions"]["deny"].as_array().unwrap();
        for tool in ["Edit", "Write", "NotebookEdit", "Read", "Task"] {
            assert!(deny.iter().any(|d| d == tool), "{tool}");
        }
        for tool in CLAUDE_ALLOWED_TOOLS {
            assert!(!deny.iter().any(|d| d == tool), "{tool}");
        }
        let meta = claude_session_meta(&[]);
        assert_eq!(meta["claudeCode"]["options"]["tools"], json!(["Bash", "WebFetch", "WebSearch", "ToolSearch"]));
        assert_eq!(meta["claudeCode"]["options"]["settingSources"], json!(["user"]));
        // Only user-scope settings: a vault's `.mcp.json` and settings cannot
        // add servers or bypass permissions; the user's own servers come along.
        assert_eq!(meta["claudeCode"]["options"]["strictMcpConfig"], json!(false));
        assert_eq!(meta["claudeCode"]["options"]["allowDangerouslySkipPermissions"], json!(false));
        // The commit message draft gets no tool at all, and the same locks.
        let text_only = claude_text_only_session_meta();
        assert_eq!(text_only["claudeCode"]["options"]["tools"], json!([]));
        assert_eq!(text_only["claudeCode"]["options"]["disallowedTools"], meta["claudeCode"]["options"]["disallowedTools"]);
        assert_eq!(text_only["claudeCode"]["options"]["strictMcpConfig"], json!(true));
    }

    #[test]
    fn homes_are_private_and_the_claude_settings_are_rewritten_each_time() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("cerbo/agents");
        let home = prepare_home(&root, AgentKind::Claude).unwrap();
        assert_eq!(home, root.join("claude/home"));
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&home), 0o700);
        assert_eq!(mode(&root), 0o700);
        let file = home.join(".claude/settings.json");
        std::fs::write(&file, "{\"permissions\":{\"allow\":[\"Bash\"]}}").unwrap();
        prepare_home(&root, AgentKind::Claude).unwrap();
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(written, claude_settings());
        let oc = prepare_home(&root, AgentKind::Opencode).unwrap();
        assert!(oc.join(".local/share/opencode").is_dir());
    }

    #[test]
    fn none_mode_runs_the_agent_with_a_warning_and_the_same_variables() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = spec();
        s.agent_home = tmp.path().join("home");
        std::fs::create_dir_all(&s.agent_home).unwrap();
        s.socket_dir = tmp.path().join("sock");
        let login = tmp.path().join("auth.json");
        std::fs::write(&login, "{}").unwrap();
        s.login_file = Some(login.clone());
        let launch = plan(&Confinement::None, &s, &RealFs).unwrap();
        assert!(!launch.sandboxed);
        assert!(launch.warning.unwrap().contains("without a sandbox"));
        assert_eq!(launch.program, s.agent_binary);
        assert_eq!(launch.args, vec![OsString::from("acp")]);
        assert_eq!(launch.cwd.as_deref(), Some(s.vault.as_path()));
        let get = |k: &str| launch.env.iter().find(|(key, _)| key == k).map(|(_, v)| v.to_string_lossy().to_string());
        assert_eq!(get("HOME"), Some(s.agent_home.to_string_lossy().to_string()));
        assert_eq!(get("CERBO_SOCKET"), Some(s.socket_dir.join("agent.sock").to_string_lossy().to_string()));
        assert_eq!(std::fs::read_link(s.agent_home.join(".local/share/opencode/auth.json")).unwrap(), login);
    }

    #[test]
    fn cerbo_bin_comes_from_the_variable_or_the_neighbour() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("cerbo");
        std::fs::write(&bin, "x").unwrap();
        std::fs::write(tmp.path().join("cerboid"), "x").unwrap();
        let real = std::fs::canonicalize(&bin).unwrap();
        assert_eq!(resolve_cerbo_bin(Some(bin.clone().into()), None).unwrap(), real);
        assert_eq!(resolve_cerbo_bin(None, Some(tmp.path().join("cerboid"))).unwrap(), real);
        assert!(resolve_cerbo_bin(Some("cerbo".into()), None).unwrap_err().contains("absolute"));
        assert!(resolve_cerbo_bin(Some("/nonexistent/cerbo".into()), None).is_err());
    }

    #[test]
    fn the_mcp_entry_names_the_session_socket() {
        let entry = mcp_server_entry(Path::new("/nix/store/b/bin/cerbo"), Path::new("/srv/notes137"));
        assert_eq!(entry["command"], "/nix/store/b/bin/cerbo");
        assert_eq!(entry["args"], json!(["mcp", "--vault", "/srv/notes137", "--socket", "/run/cerbo/session/agent.sock"]));
    }
}
