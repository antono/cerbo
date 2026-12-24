//! Commands for objects of every type (spec `object-creation`, `object-tree`):
//! listing, creating, moving and renaming. The logic is `cerbo_core::object`;
//! creating a view validates its (empty) tree with the SPARQL runner of
//! [`crate::view`], under the index gate.

use crate::get_vault_ctx;
use crate::semantic::IndexGate;
use cerbo_core::object::{self, ObjectEntry, ObjectType};
use tauri::{AppHandle, Manager};

/// Every object of the open vault, views included; the sidebar leaves views out.
#[tauri::command]
pub async fn object_list(app: AppHandle) -> Result<Vec<ObjectEntry>, String> {
    let ctx = get_vault_ctx(&app)?;
    crate::off_main_reporting(app, move || object::object_list(&ctx)).await
}

/// Create an object of a creatable type (a page or a view) titled `title`,
/// in `virtualPath` (pages only). Returns its UUID.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn object_create(
    app: AppHandle,
    objectType: ObjectType,
    title: String,
    virtualPath: Option<String>,
) -> Result<String, String> {
    let ctx = get_vault_ctx(&app)?;
    let index = crate::view::index_context(&app)?;
    crate::off_main_reporting(app.clone(), move || {
        let gate = app.state::<IndexGate>();
        let _turn = gate.hold();
        let run = crate::view::queries(index);
        object::object_create_typed(&ctx, objectType, &title, virtualPath, &run)
    })
    .await
}

/// Put an object in the folder `path`, or at the root with `None`.
#[tauri::command]
pub async fn object_move(app: AppHandle, uuid: String, path: Option<String>) -> Result<(), String> {
    let ctx = get_vault_ctx(&app)?;
    crate::off_main_reporting(app, move || object::object_move(&ctx, &uuid, path)).await
}

/// Give an object a new title; a page's first heading follows.
#[tauri::command]
pub async fn object_rename(app: AppHandle, uuid: String, title: String) -> Result<(), String> {
    let ctx = crate::temporary::ctx_for(&app, &uuid)?;
    crate::off_main_reporting(app, move || object::object_rename(&ctx, &uuid, &title)).await
}
