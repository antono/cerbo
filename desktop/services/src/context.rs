//! Where a call reads and writes.

use crate::{ServiceError, ServiceResult, Services};
use cerbo_core::{CerboContext, VaultContext};
use std::path::PathBuf;

/// What every start does before the first read: migrate old settings and
/// write the files that must exist.
pub(crate) fn prepare(ctx: &CerboContext) -> ServiceResult<()> {
    cerbo_core::migration::migrate_if_needed(ctx)?;
    if !ctx.config_dir.join("vaults.toml").exists() {
        cerbo_core::config::save_config(ctx, &cerbo_core::config::Config::default())?;
    }
    if !ctx.config_dir.join("ui.toml").exists() {
        cerbo_core::ui_settings::save_ui_settings(ctx, &Default::default())?;
    }
    if !ctx.cache_dir.join("state.toml").exists() {
        cerbo_core::state::save_state(ctx, &Default::default())?;
    }
    Ok(())
}

impl Services {
    /// Cerbo's own config and cache directories.
    pub fn context(&self) -> &CerboContext {
        &self.ctx
    }

    /// The root folder of a registered vault.
    pub fn vault_root(&self, vault: &str) -> ServiceResult<PathBuf> {
        cerbo_core::vault::get_vault_path(&self.ctx, vault)
            .ok_or_else(|| ServiceError::new(cerbo_core::rpc::CODE_UNKNOWN_VAULT, format!("vault not found: {vault}")))
    }

    /// The context core's object functions take for a vault.
    pub fn vault_ctx(&self, vault: &str) -> ServiceResult<CerboContext> {
        Ok(CerboContext { config_dir: self.vault_root(vault)?, cache_dir: self.ctx.cache_dir.clone() })
    }

    /// The context core's index functions take for a vault.
    pub fn index_ctx(&self, vault: &str) -> ServiceResult<VaultContext> {
        Ok(VaultContext { vault_path: self.vault_root(vault)?, global: self.ctx.clone() })
    }

    /// The context to read or change `uuid` with: the vault's temporary store
    /// when that holds the object, else the vault.
    pub fn object_ctx(&self, vault: &str, uuid: &str) -> ServiceResult<CerboContext> {
        let ctx = self.vault_ctx(vault)?;
        // The daemon names the store by the id in the vault's own cerbo.toml.
        let Some(id) = cerbo_core::vault_identity::read(&ctx.config_dir)? else { return Ok(ctx) };
        let temp = CerboContext {
            config_dir: cerbo_core::temporary::root(&ctx.cache_dir, &id),
            cache_dir: ctx.cache_dir.clone(),
        };
        Ok(if cerbo_core::temporary::holds(&temp, uuid) { temp } else { ctx })
    }
}
