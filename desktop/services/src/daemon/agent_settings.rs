//! What agents may do in a vault, Agilo, host folders and MCP servers.

use crate::{ServiceResult, Services};
use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::agent_mcp::{self, McpHostPaths, McpServerInfo};
use cerbo_core::agilo::{self, AgiloSettingsView};
use cerbo_core::host_access::HostSettings;
use cerbo_core::rpc::AgentKind;
use std::path::Path;
use std::time::Duration;

/// How long saving a new key waits for the API to accept it.
const AGILO_KEY_CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// New settings for Agilo. `Debug` never shows the key.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct AgiloChange {
    pub base_url: String,
    pub model: String,
    /// `None` keeps the stored key.
    pub api_key: Option<String>,
    pub clear_key: bool,
}

impl std::fmt::Debug for AgiloChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgiloChange")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &self.api_key.as_ref().map(|_| "<redacted>"))
            .field("clear_key", &self.clear_key)
            .finish()
    }
}

/// A folder was allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostPathAdded {
    pub host: HostSettings,
    /// Set when the folder is very wide: it covers the home folder or more.
    pub warning: Option<String>,
}

// The settings are files the daemon reads at its next use, so there is no call
// for them.
impl Services {
    /// What agents may do in the vault.
    pub fn agent_permission(&self, vault: &str) -> ServiceResult<AgentPermission> {
        self.vault_root(vault)?;
        Ok(agent::get_permission(self.context(), vault))
    }

    /// Set it.
    pub fn agent_permission_set(&self, vault: &str, level: AgentPermission) -> ServiceResult<()> {
        self.vault_root(vault)?;
        Ok(agent::set_permission(self.context(), vault, level)?)
    }

    /// Agilo's address, model and whether it has a key (never the key).
    pub fn agilo_settings(&self) -> ServiceResult<AgiloSettingsView> {
        Ok(agilo::view(&self.context().config_dir)?)
    }

    /// Check and save Agilo's settings. A new key is first tried on the API,
    /// with a request that runs no model; a refused one is not saved.
    pub fn agilo_settings_set(&self, change: &AgiloChange) -> ServiceResult<AgiloSettingsView> {
        let AgiloChange { base_url, model, api_key, clear_key } = change;
        let dir = &self.context().config_dir;
        let new_key = api_key.as_deref().map(str::trim).filter(|k| !k.is_empty() && !clear_key);
        if let Some(key) = new_key {
            agilo::normalize(base_url, model)?;
            agilo::check_key(base_url, key, AGILO_KEY_CHECK_TIMEOUT)?;
        }
        agilo::save(dir, base_url, model, api_key.as_deref(), *clear_key)?;
        Ok(agilo::view(dir)?)
    }

    /// Folders of this computer agents may use.
    pub fn host_access(&self, vault: &str) -> ServiceResult<HostSettings> {
        self.vault_root(vault)?;
        Ok(agent::get_host(self.context(), vault))
    }

    /// Turn host access on or off; the folders stay on the list.
    pub fn host_access_enable(&self, vault: &str, enabled: bool) -> ServiceResult<HostSettings> {
        self.vault_root(vault)?;
        agent::set_host_enabled(self.context(), vault, enabled)?;
        self.host_access(vault)
    }

    /// Allow a folder; refused for Cerbo's own, other vaults' data and
    /// credential stores. The same folder again changes whether agents may
    /// write there.
    pub fn host_path_allow(&self, vault: &str, path: &Path, write: bool) -> ServiceResult<HostPathAdded> {
        self.vault_root(vault)?;
        let path = path.to_str().ok_or("the folder's name is not valid text")?;
        let accepted = agent::add_host_path_checked(self.context(), vault, path.trim(), write)?;
        Ok(HostPathAdded { host: self.host_access(vault)?, warning: accepted.warning })
    }

    /// Take a folder back.
    pub fn host_path_remove(&self, vault: &str, path: &Path) -> ServiceResult<HostSettings> {
        self.vault_root(vault)?;
        // The list holds resolved paths; a folder that is gone has none.
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
        agent::remove_host_path(self.context(), vault, &real)?;
        self.host_access(vault)
    }

    /// This computer's MCP servers for an agent, with the vault's switches.
    pub fn mcp_servers(&self, vault: &str, agent: AgentKind) -> ServiceResult<Vec<McpServerInfo>> {
        Ok(agent_mcp::list(agent, &McpHostPaths::from_env(), &self.vault_root(vault)?)?)
    }

    /// Switch one on or off for the vault, for sessions started after it.
    pub fn mcp_server_set(
        &self,
        vault: &str,
        agent: AgentKind,
        name: &str,
        enabled: bool,
    ) -> ServiceResult<Vec<McpServerInfo>> {
        agent_mcp::set_switch(&self.vault_root(vault)?, name, enabled)?;
        self.mcp_servers(vault, agent)
    }
}
