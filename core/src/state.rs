use crate::CerboContext;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub active_vault_id: Option<String>,
    pub vault_states: HashMap<String, VaultState>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultState {
    pub last_open_page: Option<String>,
    /// The remote head last announced as new commits on the remote (spec
    /// `vault-git` "Notify about remote changes"): the same head is never
    /// announced twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_announced_head: Option<String>,
    /// When the vault's remote was last fetched successfully (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_last_fetch: Option<String>,
}

fn state_path(ctx: &CerboContext) -> Result<PathBuf, String> {
    std::fs::create_dir_all(&ctx.cache_dir).map_err(|e| format!("state_dir mkdir: {e}"))?;
    Ok(ctx.cache_dir.join("state.toml"))
}

pub fn load_state(ctx: &CerboContext) -> Result<State, String> {
    let p = state_path(ctx)?;
    if !p.exists() {
        return Ok(State::default());
    }
    let raw = std::fs::read_to_string(&p).map_err(|e| format!("load_state read: {e}"))?;
    toml::from_str(&raw).map_err(|e| format!("load_state parse: {e}"))
}

/// Change `state.toml` under a lock: `change` gets the state as it is on disk
/// now and says whether it changed it; only then is the file written.
///
/// Several writers share the file (cerboid's fetch timers, one per vault, and
/// the desktop app and the CLI switching vaults), so a plain load-change-save
/// could write back a stale copy over another writer's change. The lock is a
/// process-wide mutex (threads) plus an exclusive lock on
/// `<cache>/state.toml.lock` (other processes). Readers need no lock: the file
/// is replaced atomically. Use this instead of [`load_state`] + [`save_state`]
/// whenever the new state is built from the old one.
pub fn update<R>(
    ctx: &CerboContext,
    change: impl FnOnce(&mut State) -> Result<(R, bool), String>,
) -> Result<R, String> {
    static IN_PROCESS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = IN_PROCESS.lock().unwrap_or_else(|e| e.into_inner());
    let p = state_path(ctx)?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(p.with_extension("toml.lock"))
        .map_err(|e| format!("state lock open: {e}"))?;
    lock.lock().map_err(|e| format!("state lock: {e}"))?;
    let mut st = load_state(ctx)?;
    let (out, changed) = change(&mut st)?;
    if changed {
        save_state(ctx, &st)?;
    }
    Ok(out)
    // The file lock is released when `lock` is dropped.
}

pub fn save_state(ctx: &CerboContext, state: &State) -> Result<(), String> {
    let p = state_path(ctx)?;
    let raw = toml::to_string_pretty(state).map_err(|e| format!("save_state serialize: {e}"))?;
    crate::fsio::write_atomic_str(&p, &raw).map_err(|e| format!("save_state write: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn save_state_writes_state_toml_in_cache_dir() {
        let tmp = TempDir::new().unwrap();
        let ctx = CerboContext {
            config_dir: tmp.path().join("config"),
            cache_dir: tmp.path().join("cache"),
        };

        save_state(&ctx, &State::default()).unwrap();

        assert!(ctx.cache_dir.join("state.toml").exists());
    }

    #[test]
    fn concurrent_updates_are_not_lost() {
        let tmp = TempDir::new().unwrap();
        let ctx = CerboContext {
            config_dir: tmp.path().join("config"),
            cache_dir: tmp.path().join("cache"),
        };
        let threads: Vec<_> = (0..16)
            .map(|i| {
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    update(&ctx, |st| {
                        st.vault_states.entry(format!("v{i}")).or_default().last_open_page = Some(format!("p{i}"));
                        Ok(((), true))
                    })
                    .unwrap();
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let st = load_state(&ctx).unwrap();
        assert_eq!(st.vault_states.len(), 16, "{st:?}");
    }
}
