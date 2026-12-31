//! Tokens and the name commits carry. A token itself never leaves the
//! credential store: only host names and whether one is stored do.

use crate::{ServiceError, ServiceResult, Services};
use cerbo_core::git;
use cerbo_core::git::credentials::{self, CredentialsOverview};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogoutReport {
    pub host: String,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitIdentity {
    pub name: String,
    pub email: String,
}

impl Services {
    /// The hosts of the vaults' remotes and whether a token is stored. The
    /// credential store may ask the person to unlock it.
    pub fn credentials_overview(&self) -> ServiceResult<CredentialsOverview> {
        let vaults: Vec<_> =
            cerbo_core::vault::list_all_vaults(self.context())?.into_iter().map(|v| (v.name, v.path)).collect();
        Ok(credentials::overview(&vaults, credentials::os_store()))
    }

    /// Forget a host's token (`forge.example` or a URL).
    pub fn git_logout(&self, host: &str) -> ServiceResult<LogoutReport> {
        let store = credentials::os_store().map_err(|why| format!("no credential store is available: {why}"))?;
        let (host, removed) =
            credentials::forget(store.as_ref(), host).map_err(|e| ServiceError::failed(e.to_string()))?;
        Ok(LogoutReport { host, removed })
    }

    /// The name and email of commits: git's config, else Cerbo's own. `None`
    /// when a commit would fail for want of them.
    pub fn git_identity(&self) -> ServiceResult<Option<GitIdentity>> {
        Ok(git::current_identity(&self.context().config_dir).map(|(name, email)| GitIdentity { name, email }))
    }

    /// Set Cerbo's own; git's config wins over it.
    pub fn git_identity_set(&self, identity: &GitIdentity) -> ServiceResult<()> {
        git::set_cerbo_identity(&self.context().config_dir, &identity.name, &identity.email)
            .map_err(|e| ServiceError::failed(e.to_string()))
    }
}
