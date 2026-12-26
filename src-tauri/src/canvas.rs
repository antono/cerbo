//! Commands for canvases: objects of type `Canvas` that hold a board of cards
//! and edges (`canvas.json`, JSON Canvas 1.0). The logic is
//! `cerbo_core::canvas` and `cerbo_core::canvas_edit`.

use crate::get_vault_ctx;
use cerbo_core::canvas::{self, CanvasObject};
use cerbo_core::canvas_edit::{self, CanvasEditResult, CanvasOp};
use tauri::AppHandle;

/// Read canvas `uuid` of the open vault for its viewer: title, `version` and
/// board. Reads only.
#[tauri::command]
pub async fn canvas_read(app: AppHandle, uuid: String) -> Result<CanvasObject, String> {
    let ctx = crate::temporary::ctx_for(&app, &uuid)?;
    tauri::async_runtime::spawn_blocking(move || canvas::canvas_read(&ctx, &uuid))
        .await
        .map_err(|e| e.to_string())?
}

/// Create an empty canvas titled `title` in folder `virtualPath` (the root
/// when absent). Returns its uuid.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn canvas_create(app: AppHandle, title: String, virtualPath: Option<String>) -> Result<String, String> {
    let ctx = get_vault_ctx(&app)?;
    crate::off_main_reporting(app, move || canvas::canvas_create(&ctx, &title, virtualPath)).await
}

/// Apply the editor's `ops` to canvas `uuid`, all or none (spec
/// `canvas-editor`, "Saving"). With `baseVersion`, the version the editor
/// read, a canvas changed since is refused with an error starting with
/// `cerbo_core::canvas::STALE_VERSION`. Returns the canvas after the edit.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn canvas_edit(
    app: AppHandle,
    uuid: String,
    ops: Vec<CanvasOp>,
    baseVersion: Option<String>,
) -> Result<CanvasEditResult, String> {
    let ctx = crate::temporary::ctx_for(&app, &uuid)?;
    crate::off_main_reporting(app, move || canvas_edit::canvas_edit(&ctx, &uuid, ops, baseVersion.as_deref())).await
}
