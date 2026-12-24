//! Temporary objects in the window (spec `temporary-objects`): objects an
//! agent made outside the vault to show a detailed answer. Listing, saving
//! and discarding go through the daemon, which tells every window; reading
//! and editing use the same commands as vault objects, which find a
//! temporary one through [`ctx_for`].

use crate::agent::{call, CommandError, DaemonLink};
use crate::{get_context, get_vault_ctx};
use cerbo_core::rpc::Call;
use cerbo_core::CerboContext;
use serde_json::Value;
use tauri::{AppHandle, State};

/// The context to read or change object `uuid` of the open vault with: the
/// vault's temporary store when it holds the object, else the vault.
pub fn ctx_for(app: &AppHandle, uuid: &str) -> Result<CerboContext, String> {
    let vault = get_vault_ctx(app)?;
    Ok(temporary_ctx(&vault, uuid).unwrap_or(vault))
}

/// The open vault's temporary store, when it holds `uuid`.
fn temporary_ctx(vault: &CerboContext, uuid: &str) -> Option<CerboContext> {
    let id = cerbo_core::vault_identity::read(&vault.config_dir).ok().flatten()?;
    let root = cerbo_core::temporary::root(&vault.cache_dir, &id);
    let temp = CerboContext { config_dir: root, cache_dir: vault.cache_dir.clone() };
    cerbo_core::temporary::holds(&temp, uuid).then_some(temp)
}

/// Delete every vault's temporary objects: when the app starts (what a crash
/// or a killed process left) and when it quits.
pub fn clear(app: &AppHandle) {
    match get_context(app).and_then(|ctx| cerbo_core::temporary::clear(&ctx.cache_dir)) {
        Ok(()) => {}
        Err(e) => eprintln!("Warning: could not delete the temporary objects: {e}"),
    }
}

/// The temporary objects of vault `vaultId`, oldest first.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn temporary_list(link: State<'_, DaemonLink>, vaultId: String) -> Result<Value, CommandError> {
    call(link, Call::TemporaryList { vault: vaultId }).await
}

/// Make temporary object `uuid` an object of the vault, with the same uuid.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn temporary_save(link: State<'_, DaemonLink>, vaultId: String, uuid: String) -> Result<Value, CommandError> {
    call(link, Call::TemporarySave { vault: vaultId, object: uuid }).await
}

/// Delete temporary object `uuid` at once.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn temporary_discard(link: State<'_, DaemonLink>, vaultId: String, uuid: String) -> Result<Value, CommandError> {
    call(link, Call::TemporaryDiscard { vault: vaultId, object: uuid }).await
}

/// Whether `uuid` was a temporary object that is deleted now: a link to it
/// says so instead of "nothing has this id".
#[tauri::command]
pub fn temporary_gone(app: AppHandle, uuid: String) -> bool {
    get_context(&app).is_ok_and(|ctx| cerbo_core::temporary::was_temporary(&ctx.cache_dir, &uuid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_is_chosen_only_for_an_object_it_holds() {
        let dir = tempfile::tempdir().unwrap();
        let global = CerboContext { config_dir: dir.path().join("config"), cache_dir: dir.path().join("cache") };
        let path = dir.path().join("notes.cerbo");
        let (made, _) = cerbo_core::vault::vault_create(&global, &path, "notes".to_string(), false).unwrap();
        let vault = CerboContext { config_dir: made.path.clone(), cache_dir: global.cache_dir.clone() };
        let kept = cerbo_core::page::page_create(&vault, "Kept".into()).unwrap();
        // The daemon names the store by the vault's id; so must the window.
        let store = cerbo_core::temporary::ctx(&global.cache_dir, &made.id).unwrap();
        let report = cerbo_core::page::page_create(&store, "Q4 report".into()).unwrap();

        assert_eq!(temporary_ctx(&vault, &report).unwrap().config_dir, store.config_dir);
        assert!(temporary_ctx(&vault, &kept).is_none());
        assert!(temporary_ctx(&vault, "not-a-uuid").is_none());
    }
}
