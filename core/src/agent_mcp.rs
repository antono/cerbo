//! The agent's MCP servers and their switches (change `agent-mcp-switches`).
//!
//! The servers are the person's own, found on this host: Claude Code's
//! user-scope `mcpServers`, the `.mcp.json` of each personal plugin in
//! `<claude dir>/skills`, and OpenCode's `mcp` table. Whether a vault's
//! agents get one is kept in the vault, in `mcp.toml` at its root, by server
//! name; a server the file does not name is off. Commands and URLs never go
//! into the vault: they differ from host to host.

use crate::rpc::AgentKind;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The switches file at the vault root.
pub const MCP_FILE: &str = "mcp.toml";

const HEADER: &str = "# Which of this host's MCP servers the vault's agents get.\n\
# A server not named here is off. Cerbo writes this file; commands and URLs\n\
# stay in each host's own setup.\n\n";

/// Where a server was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum McpSource {
    /// Claude Code's user scope (`~/.claude.json`).
    ClaudeUser,
    /// A personal Claude Code plugin; `plugin` is the name in its manifest.
    ClaudePlugin { plugin: String },
    /// OpenCode's `mcp` table.
    Opencode,
}

/// A server of this host's setup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpServerInfo {
    /// The name the switch is kept under.
    pub name: String,
    pub source: McpSource,
    /// `stdio`, `http` or `sse`.
    pub transport: String,
    /// The name Claude Code knows it by (`plugin:<plugin>:<name>` for a
    /// plugin's server): what its `deniedMcpServers` takes.
    pub claude_name: String,
    pub enabled: bool,
}

/// The files of this host's setup that hold MCP servers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct McpHostPaths {
    /// Claude Code's state file (`$CLAUDE_CONFIG_DIR/.claude.json`, else `~/.claude.json`).
    pub claude_state: Option<PathBuf>,
    /// Claude Code's personal plugins (`<claude dir>/skills`).
    pub claude_plugins: Option<PathBuf>,
    /// OpenCode's configuration (`$XDG_CONFIG_HOME/opencode/opencode.json`).
    pub opencode_config: Option<PathBuf>,
}

impl McpHostPaths {
    /// From this process's environment, as Claude Code and OpenCode find them.
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        Self::from_vars(var("HOME"), var("CLAUDE_CONFIG_DIR"), var("XDG_CONFIG_HOME"))
    }

    pub fn from_vars(home: Option<PathBuf>, claude_config_dir: Option<PathBuf>, xdg_config_home: Option<PathBuf>) -> Self {
        let claude_dir = claude_config_dir.clone().or_else(|| home.as_ref().map(|h| h.join(".claude")));
        let claude_state = match &claude_config_dir {
            Some(dir) => Some(dir.join(".claude.json")),
            None => home.as_ref().map(|h| h.join(".claude.json")),
        };
        let config_home = xdg_config_home.or_else(|| home.as_ref().map(|h| h.join(".config")));
        Self {
            claude_state,
            claude_plugins: claude_dir.map(|d| d.join("skills")),
            opencode_config: config_home.map(|c| c.join("opencode/opencode.json")),
        }
    }
}

/// The daemon's own server and anything named like it: never the person's to switch.
pub fn looks_like_cerbo(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("cerbo")
}

fn read_json(path: &Path) -> Option<serde_json::Map<String, Value>> {
    let text = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str::<Value>(&text).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn transport(entry: &Value) -> String {
    match entry.get("type").and_then(Value::as_str) {
        Some("http") | Some("streamable-http") => "http".into(),
        Some("sse") => "sse".into(),
        Some("remote") => "http".into(),
        _ if entry.get("url").is_some() => "http".into(),
        _ => "stdio".into(),
    }
}

/// The servers of `kind`'s setup on this host, without their switches (all off).
pub fn discover(kind: AgentKind, paths: &McpHostPaths) -> Vec<McpServerInfo> {
    let mut out: Vec<McpServerInfo> = Vec::new();
    let mut push = |name: &str, entry: &Value, source: McpSource| {
        if looks_like_cerbo(name) || out.iter().any(|s| s.name == name) {
            return;
        }
        let claude_name = match &source {
            McpSource::ClaudePlugin { plugin } => format!("plugin:{plugin}:{name}"),
            _ => name.to_string(),
        };
        out.push(McpServerInfo { name: name.into(), source, transport: transport(entry), claude_name, enabled: false });
    };
    match kind {
        AgentKind::Claude => {
            // The user scope first: it wins over a plugin's server of the same name.
            if let Some(Value::Object(servers)) = paths.claude_state.as_deref().and_then(read_json).and_then(|mut m| m.remove("mcpServers")) {
                for (name, entry) in &servers {
                    push(name, entry, McpSource::ClaudeUser);
                }
            }
            for (plugin, servers) in plugin_servers(paths.claude_plugins.as_deref()) {
                for (name, entry) in &servers {
                    push(name, entry, McpSource::ClaudePlugin { plugin: plugin.clone() });
                }
            }
        }
        AgentKind::Opencode => {
            if let Some(Value::Object(servers)) = paths.opencode_config.as_deref().and_then(read_json).and_then(|mut m| m.remove("mcp")) {
                for (name, entry) in &servers {
                    push(name, entry, McpSource::Opencode);
                }
            }
        }
        // Agilo has no setup of its own: only the session's `cerbo`.
        AgentKind::Agilo => {}
        // Codex and Antigravity sessions get only the session's `cerbo`.
        AgentKind::Codex | AgentKind::Antigravity => {}
    }
    out
}

/// Each plugin directory directly under `dir` that has a manifest: its name
/// and the servers of its `.mcp.json` (and of the manifest's own
/// `mcpServers`, when it holds them inline), in name order.
fn plugin_servers(dir: Option<&Path>) -> Vec<(String, serde_json::Map<String, Value>)> {
    let Some(entries) = dir.and_then(|d| std::fs::read_dir(d).ok()) else { return Vec::new() };
    let mut dirs: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    let mut out = Vec::new();
    for dir in dirs {
        let Some(manifest) = read_json(&dir.join(".claude-plugin/plugin.json")) else { continue };
        let Some(plugin) = manifest.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).map(str::to_string) else { continue };
        let mut servers = serde_json::Map::new();
        if let Some(Value::Object(inline)) = manifest.get("mcpServers") {
            servers.extend(inline.clone());
        }
        if let Some(mut file) = read_json(&dir.join(".mcp.json")) {
            match file.remove("mcpServers") {
                Some(Value::Object(table)) => servers.extend(table),
                _ => servers.extend(file),
            }
        }
        if !servers.is_empty() {
            out.push((plugin, servers));
        }
    }
    out
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct McpFile {
    #[serde(default)]
    servers: BTreeMap<String, Switch>,
}

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
struct Switch {
    #[serde(default)]
    enabled: bool,
}

/// The switches of the vault at `vault_root`, by server name. No file means
/// none (all off); a file that does not parse is an error.
pub fn read_switches(vault_root: &Path) -> Result<BTreeMap<String, bool>, String> {
    let path = vault_root.join(MCP_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let file: McpFile = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(file.servers.into_iter().map(|(name, s)| (name, s.enabled)).collect())
}

/// Switch the server `name` on or off in the vault at `vault_root`. Other
/// names, even ones this host does not have, are kept.
pub fn set_switch(vault_root: &Path, name: &str, enabled: bool) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("an MCP server needs a name".into());
    }
    if looks_like_cerbo(name) {
        return Err(format!("{name}: Cerbo's own server is always on"));
    }
    let mut file = McpFile {
        servers: read_switches(vault_root)?.into_iter().map(|(n, enabled)| (n, Switch { enabled })).collect(),
    };
    file.servers.insert(name.to_string(), Switch { enabled });
    let body = toml::to_string(&file).map_err(|e| e.to_string())?;
    let path = vault_root.join(MCP_FILE);
    crate::fsio::write_atomic_str(&path, &format!("{HEADER}{body}")).map_err(|e| format!("{}: {e}", path.display()))
}

/// The servers of `kind`'s setup with the vault's switches. A broken
/// `mcp.toml` is an error, so the settings can say so.
pub fn list(kind: AgentKind, paths: &McpHostPaths, vault_root: &Path) -> Result<Vec<McpServerInfo>, String> {
    let switches = read_switches(vault_root)?;
    Ok(discover(kind, paths)
        .into_iter()
        .map(|mut s| {
            s.enabled = switches.get(&s.name).copied().unwrap_or(false);
            s
        })
        .collect())
}

/// What a session of `kind` gets: the servers that are on, and the ones that
/// are off. A broken `mcp.toml` leaves every server off.
pub fn split(kind: AgentKind, paths: &McpHostPaths, vault_root: &Path) -> (Vec<McpServerInfo>, Vec<McpServerInfo>) {
    let all = list(kind, paths, vault_root).unwrap_or_else(|_| discover(kind, paths));
    all.into_iter().partition(|s| s.enabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Host {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        paths: McpHostPaths,
    }

    fn host() -> Host {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let home = root.join("home");
        let paths = McpHostPaths::from_vars(Some(home.clone()), None, None);
        std::fs::create_dir_all(home.join(".claude/skills")).unwrap();
        std::fs::write(
            home.join(".claude.json"),
            json!({"mcpServers": {"notes": {"command": "/bin/notes"}, "cerbo": {"command": "/bin/cerbo"}}}).to_string(),
        )
        .unwrap();
        let plugin = home.join(".claude/skills/claude-code-home-manager");
        std::fs::create_dir_all(plugin.join(".claude-plugin")).unwrap();
        std::fs::write(plugin.join(".claude-plugin/plugin.json"), json!({"name": "hm"}).to_string()).unwrap();
        std::fs::write(
            plugin.join(".mcp.json"),
            json!({"mcpServers": {"mcphub": {"type": "http", "url": "http://127.0.0.1:8008/mcp", "headersHelper": "x"}, "notes": {"command": "/x"}}})
                .to_string(),
        )
        .unwrap();
        // A plugin without servers, and a directory that is not a plugin.
        let skills = home.join(".claude/skills/hyperframes/.claude-plugin");
        std::fs::create_dir_all(&skills).unwrap();
        std::fs::write(skills.join("plugin.json"), json!({"name": "hyperframes"}).to_string()).unwrap();
        std::fs::create_dir_all(home.join(".claude/skills/devenv")).unwrap();
        std::fs::create_dir_all(home.join(".config/opencode")).unwrap();
        std::fs::write(
            home.join(".config/opencode/opencode.json"),
            json!({"mcp": {"browse": {"type": "local", "command": ["b"]}, "mcphub": {"type": "remote", "url": "http://h"}}}).to_string(),
        )
        .unwrap();
        std::fs::create_dir_all(root.join("vault")).unwrap();
        Host { _tmp: tmp, root, paths }
    }

    #[test]
    fn claude_servers_come_from_the_user_scope_and_the_plugins() {
        let h = host();
        let found = discover(AgentKind::Claude, &h.paths);
        let names: Vec<(&str, &str, &str)> = found.iter().map(|s| (s.name.as_str(), s.claude_name.as_str(), s.transport.as_str())).collect();
        // `cerbo` is never listed; the user scope wins over the plugin's `notes`.
        assert_eq!(names, vec![("notes", "notes", "stdio"), ("mcphub", "plugin:hm:mcphub", "http")]);
        assert_eq!(found[0].source, McpSource::ClaudeUser);
        assert_eq!(found[1].source, McpSource::ClaudePlugin { plugin: "hm".into() });
        assert!(found.iter().all(|s| !s.enabled));
    }

    #[test]
    fn opencode_servers_come_from_its_mcp_table() {
        let h = host();
        let found = discover(AgentKind::Opencode, &h.paths);
        let names: Vec<(&str, &str)> = found.iter().map(|s| (s.name.as_str(), s.transport.as_str())).collect();
        assert_eq!(names, vec![("browse", "stdio"), ("mcphub", "http")]);
        assert!(discover(AgentKind::Agilo, &h.paths).is_empty());
        assert!(discover(AgentKind::Codex, &h.paths).is_empty());
        assert!(discover(AgentKind::Antigravity, &h.paths).is_empty());
    }

    #[test]
    fn a_server_not_in_mcp_toml_is_off_and_a_switch_is_kept_by_name() {
        let h = host();
        let vault = h.root.join("vault");
        assert!(list(AgentKind::Claude, &h.paths, &vault).unwrap().iter().all(|s| !s.enabled));
        set_switch(&vault, "mcphub", true).unwrap();
        // A server this host does not have keeps its switch.
        set_switch(&vault, "blender", true).unwrap();
        let listed = list(AgentKind::Claude, &h.paths, &vault).unwrap();
        assert!(listed.iter().find(|s| s.name == "mcphub").unwrap().enabled);
        assert!(!listed.iter().find(|s| s.name == "notes").unwrap().enabled);
        let (on, off) = split(AgentKind::Claude, &h.paths, &vault);
        assert_eq!(on.iter().map(|s| s.claude_name.as_str()).collect::<Vec<_>>(), vec!["plugin:hm:mcphub"]);
        assert_eq!(off.iter().map(|s| s.claude_name.as_str()).collect::<Vec<_>>(), vec!["notes"]);
        let text = std::fs::read_to_string(vault.join(MCP_FILE)).unwrap();
        assert!(text.starts_with("# Which of this host's MCP servers"), "{text}");
        assert!(text.contains("[servers.mcphub]\nenabled = true"), "{text}");
        assert!(text.contains("[servers.blender]"), "{text}");
        set_switch(&vault, "mcphub", false).unwrap();
        assert_eq!(read_switches(&vault).unwrap().get("mcphub"), Some(&false));
    }

    #[test]
    fn a_broken_file_is_an_error_for_the_list_and_off_for_sessions() {
        let h = host();
        let vault = h.root.join("vault");
        std::fs::write(vault.join(MCP_FILE), "[servers.mcphub\nenabled = true").unwrap();
        assert!(list(AgentKind::Claude, &h.paths, &vault).is_err());
        let (on, off) = split(AgentKind::Claude, &h.paths, &vault);
        assert!(on.is_empty());
        assert_eq!(off.len(), 2);
        assert!(set_switch(&vault, "mcphub", true).is_err(), "a broken file is not overwritten");
    }

    #[test]
    fn cerbo_cannot_be_switched_and_names_are_trimmed() {
        let h = host();
        let vault = h.root.join("vault");
        assert!(set_switch(&vault, "Cerbo", false).is_err());
        assert!(set_switch(&vault, "  ", true).is_err());
        set_switch(&vault, " mcphub ", true).unwrap();
        assert_eq!(read_switches(&vault).unwrap().get("mcphub"), Some(&true));
    }

    #[test]
    fn paths_follow_claude_config_dir_and_xdg() {
        let p = McpHostPaths::from_vars(Some("/h".into()), Some("/cc".into()), Some("/x".into()));
        assert_eq!(p.claude_state, Some("/cc/.claude.json".into()));
        assert_eq!(p.claude_plugins, Some("/cc/skills".into()));
        assert_eq!(p.opencode_config, Some("/x/opencode/opencode.json".into()));
        let d = McpHostPaths::from_vars(Some("/h".into()), None, None);
        assert_eq!(d.claude_state, Some("/h/.claude.json".into()));
        assert_eq!(d.claude_plugins, Some("/h/.claude/skills".into()));
    }
}
