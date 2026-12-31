use crate::Services;
use crate::daemon::ConnectionStatus;
use std::path::PathBuf;

/// What the About dialog and its debug information show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutInfo {
    /// With build metadata between releases (`0.1.0+137.g03f65c3`).
    pub version: &'static str,
    /// The commit, `-dirty` appended for uncommitted changes.
    pub git_rev: Option<&'static str>,
    /// RFC 3339.
    pub git_date: Option<&'static str>,
    /// `debug` or `release`.
    pub profile: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
    /// The version of the protocol spoken with `cerboid`.
    pub protocol: u32,
    pub daemon: ConnectionStatus,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    /// `None` when `storage.toml` cannot be read.
    pub storage_dir: Option<PathBuf>,
}

pub const VERSION: &str = env!("CERBO_VERSION");

impl Services {
    /// Reads `storage.toml`, so it blocks for a moment.
    pub fn about(&self) -> AboutInfo {
        let ctx = self.context();
        AboutInfo {
            version: VERSION,
            git_rev: option_env!("CERBO_GIT_REV").filter(|s| !s.is_empty()),
            git_date: option_env!("CERBO_GIT_DATE").filter(|s| !s.is_empty()),
            profile: if cfg!(debug_assertions) { "debug" } else { "release" },
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            protocol: cerbo_core::rpc::PROTOCOL_VERSION,
            daemon: self.daemon_status(),
            config_dir: ctx.config_dir.clone(),
            cache_dir: ctx.cache_dir.clone(),
            storage_dir: cerbo_core::storage::storage_dir(ctx).ok(),
        }
    }
}
