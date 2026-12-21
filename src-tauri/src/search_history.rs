//! The search box's history on this device (spec `search-history`): the
//! objects opened from search, ranked by frecency. The file sits in the open
//! vault's cache folder, the same on the desktop and on Android.

use crate::{get_context, get_vault_ctx};
use cerbo_core::search_history::{self, Ranked};
use std::path::PathBuf;
use tauri::AppHandle;

/// `<cache>/<vault id>/search-history.toml` of the open vault.
fn history_path(app: &AppHandle) -> Result<PathBuf, String> {
    let vault = get_vault_ctx(app)?;
    let id = cerbo_core::vault_identity::read(&vault.config_dir)?
        .ok_or_else(|| format!("not a vault (no cerbo.toml): {}", vault.config_dir.display()))?;
    Ok(search_history::history_path(&get_context(app)?.cache_dir, &id))
}

/// The open vault's search history, best first.
#[tauri::command]
pub fn search_history_read(app: AppHandle) -> Result<Vec<Ranked>, String> {
    Ok(search_history::ranked(&history_path(&app)?, search_history::now()))
}

/// Note that `uuid` was opened from the search box now.
#[tauri::command]
pub fn search_history_record(app: AppHandle, uuid: String) -> Result<(), String> {
    search_history::record(&history_path(&app)?, &uuid, search_history::now())
}

/// Forget the open vault's search history on this device.
#[tauri::command]
pub fn search_history_clear(app: AppHandle) -> Result<(), String> {
    search_history::clear(&history_path(&app)?)
}
