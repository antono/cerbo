//! The agent registry (design D11): which agent CLIs this machine has, where,
//! at which version, and whether each is signed in.
//!
//! OpenCode runs as `opencode acp`; Claude Code through the ACP adapter
//! `claude-agent-acp`; Agilo, the built-in agent, is `cerbo-agilo`, installed
//! beside the daemon; Codex through `codex-acp`; Antigravity through
//! `agy acp`. Each is looked up once when the daemon starts, on `PATH` or at
//! the absolute path of `agents.toml` (`[agent] opencode = ...`), and resolved
//! to its real path, which is what the sandbox binds.

use cerbo_core::agent::AgentSection;
use cerbo_core::rpc::{AgentInfo, AgentKind};
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long `--version` may take before the agent counts as broken.
pub const VERSION_TIMEOUT: Duration = Duration::from_secs(5);

/// The parts of the process environment the registry looks at, so tests can
/// give their own.
#[derive(Debug, Clone, Default)]
pub struct HostEnv {
    pub path: Option<OsString>,
    pub home: Option<PathBuf>,
    pub xdg_data_home: Option<PathBuf>,
    pub claude_config_dir: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    pub xdg_runtime_dir: Option<PathBuf>,
    pub ssh_auth_sock: Option<PathBuf>,
    /// `$CODEX_HOME`, else `~/.codex`.
    pub codex_home: Option<PathBuf>,
    /// Whether the OS credential store may be consulted for Antigravity's
    /// login during detection. Off in tests so they never touch a real keyring.
    pub antigravity_keyring: bool,
}

impl HostEnv {
    pub fn from_process() -> Self {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        Self {
            path: var("PATH"),
            home: var("HOME").map(PathBuf::from),
            xdg_data_home: var("XDG_DATA_HOME").map(PathBuf::from),
            claude_config_dir: var("CLAUDE_CONFIG_DIR").map(PathBuf::from),
            xdg_config_home: var("XDG_CONFIG_HOME").map(PathBuf::from),
            xdg_runtime_dir: var("XDG_RUNTIME_DIR").map(PathBuf::from),
            ssh_auth_sock: var("SSH_AUTH_SOCK").map(PathBuf::from),
            codex_home: var("CODEX_HOME").map(PathBuf::from),
            antigravity_keyring: true,
        }
    }

    /// The user's data directory (`$XDG_DATA_HOME`, else `~/.local/share`).
    pub fn data_home(&self) -> Option<PathBuf> {
        self.xdg_data_home.clone().or_else(|| self.home.as_ref().map(|h| h.join(".local/share")))
    }

    /// The user's config directory (`$XDG_CONFIG_HOME`, else `~/.config`).
    pub fn config_home(&self) -> Option<PathBuf> {
        self.xdg_config_home.clone().or_else(|| self.home.as_ref().map(|h| h.join(".config")))
    }

    /// Claude Code's own directory (`$CLAUDE_CONFIG_DIR`, else `~/.claude`).
    pub fn claude_dir(&self) -> Option<PathBuf> {
        self.claude_config_dir.clone().or_else(|| self.home.as_ref().map(|h| h.join(".claude")))
    }

    /// Codex's own directory (`$CODEX_HOME`, else `~/.codex`).
    pub fn codex_dir(&self) -> Option<PathBuf> {
        self.codex_home.clone().or_else(|| self.home.as_ref().map(|h| h.join(".codex")))
    }

    /// The files of this host's setup that hold MCP servers (change `agent-mcp-switches`).
    pub fn mcp_paths(&self) -> cerbo_core::agent_mcp::McpHostPaths {
        cerbo_core::agent_mcp::McpHostPaths::from_vars(self.home.clone(), self.claude_config_dir.clone(), self.xdg_config_home.clone())
    }

    /// Claude Code's state file with the user-scope `mcpServers`:
    /// `$CLAUDE_CONFIG_DIR/.claude.json`, else `~/.claude.json`.
    pub fn claude_state_file(&self) -> Option<PathBuf> {
        match &self.claude_config_dir {
            Some(dir) => Some(dir.join(".claude.json")),
            None => self.home.as_ref().map(|h| h.join(".claude.json")),
        }
    }
}

/// What the registry knows about one agent.
#[derive(Debug, Clone)]
pub struct AgentEntry {
    pub kind: AgentKind,
    /// The real path of the binary, when found.
    pub binary: Option<PathBuf>,
    pub version: Option<String>,
    /// Why it cannot run, when it cannot.
    pub problem: Option<String>,
    /// The login file of the agent on the real home (`auth.json` for OpenCode,
    /// `.credentials.json` for Claude Code), whether or not it exists: also
    /// where OpenCode's credential database (`opencode.db`) lives, beside it.
    pub login_file: Option<PathBuf>,
    /// Whether Antigravity's login was found in the OS credential store.
    pub keyring_login: bool,
    /// OpenCode's global `opencode.json` configures a model provider, which can
    /// carry its own login (`providers.<id>.settings.apiKey`). Only OpenCode
    /// has this source.
    pub provider_config: bool,
}

impl AgentEntry {
    pub fn info(&self) -> AgentInfo {
        AgentInfo {
            agent: self.kind,
            available: self.binary.is_some() && self.problem.is_none(),
            reason: self.problem.clone(),
            path: self.binary.as_ref().map(|p| p.display().to_string()),
            version: self.version.clone(),
            logged_in: self.logged_in(),
        }
    }

    /// Whether a login is stored on the host, by a cheap file check (no CLI
    /// call, so scripted test agents are never run here and `agent_list` stays
    /// fast). OpenCode 2 keeps credentials in SQLite `opencode.db` beside
    /// `auth.json`; an empty (0-byte) database file counts as no login. The
    /// actual model credentials are verified at session start.
    pub fn logged_in(&self) -> Option<bool> {
        let login = self.login_file.as_ref()?;
        if login.is_file() {
            return Some(true);
        }
        if self.kind == AgentKind::Opencode
            && (self.provider_config || is_nonempty_file(&login.with_file_name("opencode.db")))
        {
            return Some(true);
        }
        if self.kind == AgentKind::Antigravity && self.keyring_login {
            return Some(true);
        }
        Some(false)
    }
}

fn is_nonempty_file(path: &Path) -> bool {
    std::fs::metadata(path).map(|m| m.is_file() && m.len() > 0).unwrap_or(false)
}

/// The binary name looked up on `PATH`, and the arguments that start ACP.
pub fn command_of(kind: AgentKind) -> (&'static str, &'static [&'static str]) {
    match kind {
        AgentKind::Opencode => ("opencode", &["acp"]),
        AgentKind::Claude => ("claude-agent-acp", &[]),
        AgentKind::Agilo => (AGILO_BIN, &[]),
        AgentKind::Codex => ("codex-acp", &[]),
        AgentKind::Antigravity => ("agy", &["acp"]),
    }
}

/// The stable name used in directory names and messages.
pub fn name_of(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Opencode => "opencode",
        AgentKind::Claude => "claude",
        AgentKind::Agilo => "agilo",
        AgentKind::Codex => "codex",
        AgentKind::Antigravity => "antigravity",
    }
}

/// Where the agent keeps its login on the real home.
pub fn login_file(kind: AgentKind, env: &HostEnv) -> Option<PathBuf> {
    match kind {
        AgentKind::Opencode => env.data_home().map(|d| d.join("opencode/auth.json")),
        AgentKind::Claude => env
            .claude_config_dir
            .clone()
            .or_else(|| env.home.as_ref().map(|h| h.join(".claude")))
            .map(|d| d.join(".credentials.json")),
        // Agilo's settings file is in Cerbo's own config directory, which the
        // registry is told about (see [`Places`]); this is its usual place.
        AgentKind::Agilo => env.config_home().map(|c| c.join("cerbo").join(cerbo_core::agilo::FILE_NAME)),
        AgentKind::Codex => env.codex_dir().map(|d| d.join("auth.json")),
        AgentKind::Antigravity => env.home.as_ref().map(|h| h.join(ANTIGRAVITY_TOKEN_REL)),
    }
}

/// The binary name of Agilo, the built-in agent.
pub const AGILO_BIN: &str = "cerbo-agilo";

/// Antigravity's file token store, relative to the user's home (and to the
/// agent home inside the sandbox).
pub const ANTIGRAVITY_TOKEN_REL: &str = ".gemini/antigravity-cli/antigravity-oauth-token";

/// Where the daemon itself lives: what the built-in agent is looked up by.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// Cerbo's config directory: Agilo's settings are `agilo.toml` in it.
    pub config_dir: Option<PathBuf>,
    /// The directory of the daemon's own executable: `cerbo-agilo` is
    /// installed beside it.
    pub beside: Option<PathBuf>,
}

impl Places {
    /// From the daemon's config directory and its own executable.
    pub fn new(config_dir: &Path, current_exe: Option<&Path>) -> Self {
        let beside = current_exe.and_then(|exe| std::fs::canonicalize(exe).ok()).and_then(|exe| exe.parent().map(Path::to_path_buf));
        Self { config_dir: Some(config_dir.to_path_buf()), beside }
    }
}

/// Find `name` in the directories of `path`: the first regular executable.
pub fn which(name: &str, path: Option<&OsString>) -> Option<PathBuf> {
    let path = path?;
    std::env::split_paths(path).filter(|d| d.is_absolute()).map(|d| d.join(name)).find(|c| is_executable(c))
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// Start `command`, trying again for a moment while its program is "busy":
/// a file just written may still be open for writing in a child that
/// another thread forked and that has not run its own program yet, and
/// the kernel refuses to run it until then (`ETXTBSY`).
pub(crate) fn spawn_when_free(command: &mut Command) -> std::io::Result<std::process::Child> {
    const ETXTBSY: i32 = 26;
    let mut tries = 0;
    loop {
        match command.spawn() {
            Err(e) if e.raw_os_error() == Some(ETXTBSY) && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            other => return other,
        }
    }
}

/// Run `binary --version` with a scratch `home`, a minimal environment and a
/// time limit; the first line of the output.
pub fn probe_version(binary: &Path, home: &Path, path_env: Option<&OsString>, timeout: Duration) -> Result<String, String> {
    let _ = std::fs::create_dir_all(home);
    let mut command = Command::new(binary);
    command
        .arg("--version")
        .env_clear()
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
        .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
        .env("DISABLE_AUTOUPDATER", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(path) = path_env {
        command.env("PATH", path);
    }
    let mut child = spawn_when_free(&mut command).map_err(|e| format!("cannot run {}: {e}", binary.display()))?;
    let mut stdout = child.stdout.take().ok_or("no output pipe")?;
    // Read on a thread so a program that never exits cannot block the wait.
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = (&mut stdout).take(4096).read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{} --version did not answer within {} s", binary.display(), timeout.as_secs()));
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let text = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(format!("{} --version failed ({status})", binary.display()));
    }
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("{} --version printed nothing", binary.display()))
}

/// Look one agent up. `configured` is the absolute path from `agents.toml`.
pub fn detect(kind: AgentKind, configured: Option<&str>, env: &HostEnv, probe_home: &Path, timeout: Duration) -> AgentEntry {
    detect_in(kind, configured, env, &Places::default(), probe_home, timeout)
}

/// [`detect`], knowing where the daemon lives: Agilo is looked up beside the
/// daemon before `PATH`, and its login file is in the daemon's config
/// directory.
pub fn detect_in(kind: AgentKind, configured: Option<&str>, env: &HostEnv, places: &Places, probe_home: &Path, timeout: Duration) -> AgentEntry {
    let (bin_name, _) = command_of(kind);
    let login_file = match (kind, &places.config_dir) {
        (AgentKind::Agilo, Some(dir)) => Some(cerbo_core::agilo::path(dir)),
        _ => login_file(kind, env),
    };
    let keyring_login = kind == AgentKind::Antigravity
        && env.antigravity_keyring
        && crate::antigravity_auth::keyring_login_available();
    let provider_config = kind == AgentKind::Opencode && crate::opencode_auth::has_provider_config(env);
    let mut entry = AgentEntry { kind, binary: None, version: None, problem: None, login_file, keyring_login, provider_config };
    let beside = (kind == AgentKind::Agilo && configured.is_none())
        .then(|| places.beside.as_ref().map(|d| d.join(bin_name)).filter(|p| is_executable(p)))
        .flatten();

    let found = match configured {
        Some(path) => {
            let path = Path::new(path);
            if !path.is_absolute() {
                entry.problem = Some(format!("agents.toml: [agent] {} must be an absolute path, not {}", name_of(kind), path.display()));
                return entry;
            }
            if !is_executable(path) {
                entry.problem = Some(format!("{} (set in agents.toml) is not an executable file", path.display()));
                return entry;
            }
            path.to_path_buf()
        }
        None => match beside.or_else(|| which(bin_name, env.path.as_ref())) {
            Some(path) => path,
            None => {
                entry.problem = Some(format!("{bin_name} was not found on PATH; install it or set [agent] {} in agents.toml", name_of(kind)));
                return entry;
            }
        },
    };
    let real = match std::fs::canonicalize(&found) {
        Ok(real) => real,
        Err(e) => {
            entry.problem = Some(format!("{}: {e}", found.display()));
            return entry;
        }
    };
    entry.binary = Some(real.clone());
    match probe_version(&real, probe_home, env.path.as_ref(), timeout) {
        Ok(version) => entry.version = Some(version),
        Err(e) => entry.problem = Some(e),
    }
    entry
}

/// The registry: both agents, looked up at daemon start.
#[derive(Debug, Clone)]
pub struct AgentRegistry {
    entries: Vec<AgentEntry>,
}

impl AgentRegistry {
    pub fn detect(section: &AgentSection, env: &HostEnv, places: &Places, probe_home: &Path) -> Self {
        let entries = [
            (AgentKind::Opencode, section.opencode.as_deref()),
            (AgentKind::Claude, section.claude.as_deref()),
            (AgentKind::Agilo, section.agilo.as_deref()),
            (AgentKind::Codex, section.codex.as_deref()),
            (AgentKind::Antigravity, section.antigravity.as_deref()),
        ]
        .into_iter()
        .map(|(kind, configured)| detect_in(kind, configured, env, places, &probe_home.join(name_of(kind)), VERSION_TIMEOUT))
        .collect();
        Self { entries }
    }

    /// Agilo alone, running in this process (Android): always available,
    /// signed in once `agilo.toml` is in `config_dir`.
    pub fn agilo_in_process(config_dir: &Path) -> Self {
        let entry = AgentEntry {
            kind: AgentKind::Agilo,
            binary: Some(PathBuf::from(crate::agilo::mcp::IN_PROCESS_CERBO)),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            problem: None,
            login_file: Some(cerbo_core::agilo::path(config_dir)),
            keyring_login: false,
            provider_config: false,
        };
        Self { entries: vec![entry] }
    }

    pub fn get(&self, kind: AgentKind) -> Option<&AgentEntry> {
        self.entries.iter().find(|e| e.kind == kind)
    }

    /// The answer of `agent_list`.
    pub fn infos(&self) -> Vec<AgentInfo> {
        self.entries.iter().map(AgentEntry::info).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn env_with(path_dir: &Path, home: &Path) -> HostEnv {
        HostEnv {
            path: Some(path_dir.as_os_str().to_owned()),
            home: Some(home.to_path_buf()),
            xdg_data_home: None,
            claude_config_dir: None,
            ..Default::default()
        }
    }

    #[test]
    fn a_missing_agent_says_what_to_do() {
        let tmp = tempfile::tempdir().unwrap();
        let env = env_with(tmp.path(), tmp.path());
        let entry = detect(AgentKind::Opencode, None, &env, &tmp.path().join("p"), Duration::from_secs(2));
        let info = entry.info();
        assert!(!info.available);
        assert!(info.reason.unwrap().contains("not found on PATH"));
        assert_eq!(info.path, None);
    }

    #[test]
    fn a_found_agent_is_resolved_and_probed() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let real = script(tmp.path(), "real-opencode", "echo 'v1.37.0'");
        std::os::unix::fs::symlink(&real, bin.join("opencode")).unwrap();
        let env = env_with(&bin, tmp.path());
        let info = detect(AgentKind::Opencode, None, &env, &tmp.path().join("p"), Duration::from_secs(5)).info();
        assert!(info.available, "{:?}", info.reason);
        assert_eq!(info.version.as_deref(), Some("v1.37.0"));
        assert_eq!(info.path.as_deref(), Some(std::fs::canonicalize(&real).unwrap().to_str().unwrap()));
        assert_eq!(info.logged_in, Some(false));
    }

    #[test]
    fn a_hanging_version_probe_is_cut_off() {
        let tmp = tempfile::tempdir().unwrap();
        let slow = script(tmp.path(), "slow", "while :; do :; done");
        let started = Instant::now();
        let err = probe_version(&slow, &tmp.path().join("h"), None, Duration::from_millis(200)).unwrap_err();
        assert!(err.contains("did not answer"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_configured_path_must_be_absolute_and_executable() {
        let tmp = tempfile::tempdir().unwrap();
        let env = env_with(tmp.path(), tmp.path());
        let rel = detect(AgentKind::Claude, Some("claude-agent-acp"), &env, tmp.path(), Duration::from_secs(1)).info();
        assert!(rel.reason.unwrap().contains("absolute"));
        let missing = detect(AgentKind::Claude, Some("/nonexistent/x"), &env, tmp.path(), Duration::from_secs(1)).info();
        assert!(missing.reason.unwrap().contains("not an executable"));
        let ok = script(tmp.path(), "adapter", "echo 0.108.0");
        let found = detect(AgentKind::Claude, Some(ok.to_str().unwrap()), &env, tmp.path(), Duration::from_secs(5)).info();
        assert!(found.available);
    }

    #[test]
    fn the_login_files_follow_the_xdg_and_claude_variables() {
        let mut env = HostEnv { home: Some("/home/u137".into()), ..Default::default() };
        assert_eq!(login_file(AgentKind::Opencode, &env), Some("/home/u137/.local/share/opencode/auth.json".into()));
        assert_eq!(login_file(AgentKind::Claude, &env), Some("/home/u137/.claude/.credentials.json".into()));
        env.xdg_data_home = Some("/xdg".into());
        env.claude_config_dir = Some("/cc".into());
        assert_eq!(login_file(AgentKind::Opencode, &env), Some("/xdg/opencode/auth.json".into()));
        assert_eq!(login_file(AgentKind::Claude, &env), Some("/cc/.credentials.json".into()));
    }

    #[test]
    fn agilo_is_found_beside_the_daemon_and_logs_in_with_its_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let own = tmp.path().join("own");
        std::fs::create_dir_all(&own).unwrap();
        script(&own, AGILO_BIN, "echo 'cerbo-agilo 0.1.0'");
        let config = tmp.path().join("config");
        let env = env_with(&tmp.path().join("empty"), tmp.path());
        let places = Places { config_dir: Some(config.clone()), beside: Some(own.clone()) };
        let info = detect_in(AgentKind::Agilo, None, &env, &places, &tmp.path().join("p"), Duration::from_secs(5)).info();
        assert!(info.available, "{:?}", info.reason);
        assert_eq!(info.version.as_deref(), Some("cerbo-agilo 0.1.0"));
        assert_eq!(info.logged_in, Some(false));
        cerbo_core::agilo::save(&config, "https://example.org/v1", "m137", Some("k"), false).unwrap();
        let info = detect_in(AgentKind::Agilo, None, &env, &places, &tmp.path().join("p"), Duration::from_secs(5)).info();
        assert_eq!(info.logged_in, Some(true));
        let missing = detect_in(AgentKind::Agilo, None, &env, &Places::default(), &tmp.path().join("p"), Duration::from_secs(5)).info();
        assert!(!missing.available);
    }

    #[test]
    fn codex_and_antigravity_are_detected_with_their_own_commands_and_logins() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        script(&bin, "codex-acp", "echo '@agentclientprotocol/codex-acp 2.18.0'");
        script(&bin, "agy", "echo 1.5.29");
        let home = tmp.path().join("home");
        let env = env_with(&bin, &home);
        let places = Places::default();
        let codex = detect_in(AgentKind::Codex, None, &env, &places, &tmp.path().join("p/codex"), Duration::from_secs(5));
        let codex_info = codex.info();
        assert!(codex_info.available, "{:?}", codex_info.reason);
        assert_eq!(codex_info.version.as_deref(), Some("@agentclientprotocol/codex-acp 2.18.0"));
        assert_eq!(codex_info.logged_in, Some(false));
        assert_eq!(command_of(AgentKind::Codex), ("codex-acp", &[][..]));
        assert_eq!(name_of(AgentKind::Codex), "codex");

        let anti = detect_in(AgentKind::Antigravity, None, &env, &places, &tmp.path().join("p/antigravity"), Duration::from_secs(5));
        let anti_info = anti.info();
        assert!(anti_info.available, "{:?}", anti_info.reason);
        assert_eq!(anti_info.version.as_deref(), Some("1.5.29"));
        assert_eq!(anti_info.logged_in, Some(false));
        assert_eq!(command_of(AgentKind::Antigravity), ("agy", &["acp"][..]));
        assert_eq!(name_of(AgentKind::Antigravity), "antigravity");

        std::fs::create_dir_all(home.join(".codex")).unwrap();
        std::fs::write(home.join(".codex/auth.json"), "{}").unwrap();
        let codex = detect_in(AgentKind::Codex, None, &env, &places, &tmp.path().join("p/codex"), Duration::from_secs(5));
        assert_eq!(codex.info().logged_in, Some(true));

        let token = home.join(ANTIGRAVITY_TOKEN_REL);
        std::fs::create_dir_all(token.parent().unwrap()).unwrap();
        std::fs::write(&token, "{}").unwrap();
        let anti = detect_in(AgentKind::Antigravity, None, &env, &places, &tmp.path().join("p/antigravity"), Duration::from_secs(5));
        assert_eq!(anti.info().logged_in, Some(true));
    }

    #[test]
    fn codex_login_follows_codex_home_and_registry_knows_both_new_agents() {
        let mut env = HostEnv { home: Some("/home/u137".into()), ..Default::default() };
        assert_eq!(login_file(AgentKind::Codex, &env), Some("/home/u137/.codex/auth.json".into()));
        assert_eq!(login_file(AgentKind::Antigravity, &env), Some("/home/u137/.gemini/antigravity-cli/antigravity-oauth-token".into()));
        env.codex_home = Some("/codex".into());
        assert_eq!(login_file(AgentKind::Codex, &env), Some("/codex/auth.json".into()));

        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        script(&bin, "codex-acp", "echo 2.18.0");
        script(&bin, "agy", "echo 1.5.29");
        let env = env_with(&bin, tmp.path());
        let registry = AgentRegistry::detect(&AgentSection::default(), &env, &Places::default(), &tmp.path().join("p"));
        assert!(registry.get(AgentKind::Codex).is_some());
        assert!(registry.get(AgentKind::Antigravity).is_some());
        assert_eq!(registry.infos().len(), 5);
    }

    #[test]
    fn logged_in_follows_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let mut env = env_with(tmp.path(), tmp.path());
        env.xdg_data_home = Some(tmp.path().join("data"));
        let bin = script(tmp.path(), "oc", "echo 1");
        let probe = |env: &HostEnv| detect(AgentKind::Opencode, Some(bin.to_str().unwrap()), env, tmp.path(), Duration::from_secs(5)).info();
        assert_eq!(probe(&env).logged_in, Some(false));
        std::fs::create_dir_all(tmp.path().join("data/opencode")).unwrap();
        std::fs::write(tmp.path().join("data/opencode/auth.json"), "{}").unwrap();
        assert_eq!(probe(&env).logged_in, Some(true));
    }

    #[test]
    fn opencode_logged_in_accepts_an_opencode2_database() {
        let tmp = tempfile::tempdir().unwrap();
        let mut env = env_with(tmp.path(), tmp.path());
        env.xdg_data_home = Some(tmp.path().join("data"));
        let bin = script(tmp.path(), "oc", "echo 1");
        let probe = |env: &HostEnv| detect(AgentKind::Opencode, Some(bin.to_str().unwrap()), env, tmp.path(), Duration::from_secs(5)).info();

        let dir = tmp.path().join("data/opencode");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(probe(&env).logged_in, Some(false));

        // An empty file (not an initialised SQLite database) is not a login.
        let db = dir.join("opencode.db");
        std::fs::write(&db, b"").unwrap();
        assert_eq!(probe(&env).logged_in, Some(false));

        // OpenCode 2 login without auth.json.
        std::fs::write(&db, b"SQLite format 3\0").unwrap();
        assert_eq!(probe(&env).logged_in, Some(true));

        // Legacy auth.json still works without a database.
        std::fs::remove_file(&db).unwrap();
        assert_eq!(probe(&env).logged_in, Some(false));
        std::fs::write(dir.join("auth.json"), "{}").unwrap();
        assert_eq!(probe(&env).logged_in, Some(true));

        // Claude ignores opencode.db.
        let claude_db = tmp.path().join("cc");
        std::fs::create_dir_all(&claude_db).unwrap();
        std::fs::write(claude_db.join("opencode.db"), b"SQLite format 3\0").unwrap();
        env.claude_config_dir = Some(claude_db);
        let claude = detect(AgentKind::Claude, Some(bin.to_str().unwrap()), &env, tmp.path(), Duration::from_secs(5)).info();
        assert_eq!(claude.logged_in, Some(false));
    }

    #[test]
    fn opencode_logged_in_accepts_provider_config() {
        let tmp = tempfile::tempdir().unwrap();
        let mut env = env_with(tmp.path(), tmp.path());
        env.xdg_data_home = Some(tmp.path().join("data"));
        env.xdg_config_home = Some(tmp.path().join("config"));
        let bin = script(tmp.path(), "oc", "echo 1");
        let probe = |env: &HostEnv| detect(AgentKind::Opencode, Some(bin.to_str().unwrap()), env, tmp.path(), Duration::from_secs(5)).info();

        let dir = tmp.path().join("config/opencode");
        std::fs::create_dir_all(&dir).unwrap();
        // Other config sections alone are not a login.
        std::fs::write(dir.join("opencode.json"), r#"{"mcp":{"x":{"type":"local"}}}"#).unwrap();
        assert_eq!(probe(&env).logged_in, Some(false));
        // Provider configuration (with a file-backed API key) counts as signed in.
        std::fs::write(
            dir.join("opencode.json"),
            r#"{"providers":{"opencode-go":{"settings":{"apiKey":"{file:/run/key}"}}}}"#,
        )
        .unwrap();
        assert_eq!(probe(&env).logged_in, Some(true));
        // Claude never uses OpenCode's provider config.
        let claude = detect(AgentKind::Claude, Some(bin.to_str().unwrap()), &env, tmp.path(), Duration::from_secs(5)).info();
        assert_eq!(claude.logged_in, Some(false));
    }
}
