//! Commands for databases: objects of type `Database` that hold tables of rows
//! (`schema.toml` and `tables/*.csv`). The logic is `cerbo_core::database`.

use crate::get_vault_ctx;
use cerbo_core::database::{self, Database};
use tauri::AppHandle;

/// Read database `uuid` of the open vault for its viewer: title, tables,
/// columns and rows. Reads only.
#[tauri::command]
pub async fn database_read(app: AppHandle, uuid: String) -> Result<Database, String> {
    let ctx = get_vault_ctx(&app)?;
    tauri::async_runtime::spawn_blocking(move || database::database_read(&ctx, &uuid))
        .await
        .map_err(|e| e.to_string())?
}
