//! Objects opened from search, best first.

use crate::{ServiceResult, Services};
use cerbo_core::search_history::{self, Ranked};
use std::path::PathBuf;

impl Services {
    fn search_history_path(&self, vault: &str) -> ServiceResult<PathBuf> {
        let root = self.vault_root(vault)?;
        let id = cerbo_core::vault_identity::read(&root)?
            .ok_or_else(|| format!("not a vault (no cerbo.toml): {}", root.display()))?;
        Ok(search_history::history_path(&self.context().cache_dir, &id))
    }

    /// The history, ranked by use.
    pub fn search_history(&self, vault: &str) -> ServiceResult<Vec<Ranked>> {
        Ok(search_history::ranked(&self.search_history_path(vault)?, search_history::now()))
    }

    /// Count one visit.
    pub fn search_history_record(&self, vault: &str, uuid: &str) -> ServiceResult<()> {
        Ok(search_history::record(&self.search_history_path(vault)?, uuid, search_history::now())?)
    }

    /// Forget it all.
    pub fn search_history_clear(&self, vault: &str) -> ServiceResult<()> {
        Ok(search_history::clear(&self.search_history_path(vault)?)?)
    }
}
