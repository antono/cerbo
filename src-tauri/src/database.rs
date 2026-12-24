//! Commands for databases: objects of type `Database` that hold tables of rows
//! (`schema.toml` and `tables/*.csv`). The logic is `cerbo_core::database`.

use cerbo_core::database::{self, Database};
use cerbo_core::database_edit::{self, DatabaseEdit, EditResult};
use tauri::AppHandle;

/// Read database `uuid` of the open vault for its viewer: title, tables,
/// columns and rows. Reads only.
#[tauri::command]
pub async fn database_read(app: AppHandle, uuid: String) -> Result<Database, String> {
    let ctx = crate::temporary::ctx_for(&app, &uuid)?;
    tauri::async_runtime::spawn_blocking(move || database::database_read(&ctx, &uuid))
        .await
        .map_err(|e| e.to_string())?
}

/// Apply one edit to database `uuid` (spec `database-editing`): a table, a
/// column or a row. Core applies it to the files as they are now, under its
/// own lock, and returns the database after the edit.
#[tauri::command]
pub async fn database_edit(app: AppHandle, uuid: String, edit: DatabaseEdit) -> Result<EditResult, String> {
    let ctx = crate::temporary::ctx_for(&app, &uuid)?;
    crate::off_main_reporting(app, move || database_edit::database_edit(&ctx, &uuid, edit)).await
}
