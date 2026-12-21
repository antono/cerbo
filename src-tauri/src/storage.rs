//! The vault storage in the desktop app (spec `vault-storage`; change
//! `add-vault-storage`, group 3):
//!
//! - [`vault_storage_dir`]: the storage folder, for the New vault and clone
//!   dialogs and the About dialog.
//! - [`vault_create`]: "New vault", into storage unless a folder is given.
//! - [`vault_folder_check`] / [`vault_folder_rename`]: the required rename of
//!   a vault folder that lacks `.cerbo` (spec `vault-folder-name`, "Required
//!   rename in the desktop app"), asked before the vault opens.
//! - [`vault_rename`]: Rename in Vault info, the vault with its folder.
//! - [`vault_move`]: finishes a move cut short (design D4).
//! - [`rename_id_folders`]: on start, vault folders in storage named by their
//!   id become `<slug>.cerbo`.
//! - [`vault_move_pending`]: a move cut short (recorded in `move.toml`), so
//!   the window can offer to finish it: the registry may still name the old,
//!   now missing folder, and the vault then cannot open nor be offered the
//!   move.
//! - [`vault_show_folder`]: "Show folder" in the vault menu (design D6).

use crate::get_context;
use crate::index::WatcherState;
use crate::ActiveVaultState;
use cerbo_core::vault::{self, Vault};
use cerbo_core::vault_move::{self, MoveReport, Progress, RenameReport};
use cerbo_core::CerboContext;
use std::path::Path;
use tauri::{AppHandle, Manager};

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// The vault storage folder, created on first use.
#[tauri::command]
pub fn vault_storage_dir(app: AppHandle) -> Result<String, String> {
    let ctx = get_context(&app)?;
    Ok(cerbo_core::storage::storage_dir(&ctx)?.to_string_lossy().into_owned())
}

/// "New vault": a new flat vault named `name`, in `<storage>/<slug>.cerbo` or
/// in `path` (missing or empty, ending in `.cerbo`) when one is given, registered (spec
/// `vault-storage`, "Create a vault in storage").
#[tauri::command]
pub async fn vault_create(app: AppHandle, name: String, path: Option<String>) -> Result<Vault, String> {
    let ctx = get_context(&app)?;
    // The bundled ontologies, as `cerbo vault create` adds them.
    blocking(move || create(&ctx, &name, path.as_deref(), true)).await
}

fn create(ctx: &CerboContext, name: &str, path: Option<&str>, bundle_ontologies: bool) -> Result<Vault, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("enter a name for the vault".to_string());
    }
    let path = path.map(str::trim).filter(|p| !p.is_empty()).map(Path::new);
    let (vault, init) = vault::vault_create_named(ctx, name.to_string(), path, bundle_ontologies)?;
    for warning in &init.guide_warnings {
        eprintln!("Warning: {warning}");
    }
    for (bundle, result) in &init.bundled {
        if let Err(e) = result {
            eprintln!("Warning: Failed to bundle {bundle}: {e}");
        }
    }
    Ok(vault)
}

/// A registered vault whose folder lacks `.cerbo` (spec `vault-folder-name`):
/// the folder now and the one it gets.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderRename {
    pub id: String,
    pub from: String,
    pub to: String,
}

/// Whether the vault `vaultId` must have its folder renamed before it opens
/// (no `.cerbo` suffix, and not inside another repository). Asked before
/// `vault_open`, like the migration check. Reads only.
#[tauri::command]
#[allow(non_snake_case)]
pub fn vault_folder_check(app: AppHandle, vaultId: String) -> Result<Option<FolderRename>, String> {
    folder_check(&get_context(&app)?, &vaultId)
}

fn folder_check(ctx: &CerboContext, id: &str) -> Result<Option<FolderRename>, String> {
    let Some(vault) = vault::registered_with_id(ctx, id)? else { return Ok(None) };
    // A folder that is gone, or not a flat vault, is the business of the
    // other checks (missing folder, migration, fetch).
    if cerbo_core::layout::detect(&vault.path) != cerbo_core::layout::Layout::Flat
        || cerbo_core::vault_folder::require(&vault.path, Some(&vault.name)).is_ok()
    {
        return Ok(None);
    }
    let to = cerbo_core::vault_folder::suggested_path(&vault.path, Some(&vault.name))?;
    Ok(Some(FolderRename {
        id: id.to_string(),
        from: vault.path.to_string_lossy().into_owned(),
        to: to.to_string_lossy().into_owned(),
    }))
}

/// "Rename folder" in the required rename: move the vault to the folder
/// [`vault_folder_check`] named, as `cerbo vault move` does.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn vault_folder_rename(app: AppHandle, vaultId: String) -> Result<MoveReport, String> {
    let ctx = get_context(&app)?;
    let check = folder_check(&ctx, &vaultId)?.ok_or_else(|| "the vault folder needs no rename".to_string())?;
    release_vault(&app, &ctx, &vaultId)?;
    let paths = cerbo_core::daemon_paths::DaemonPaths::for_user(&ctx.cache_dir);
    blocking(move || {
        let to = std::path::PathBuf::from(&check.to);
        vault_move::move_vault(&ctx, &vaultId, Some(&to), closer(&paths))
    })
    .await
}

/// Rename in Vault info: the vault's name, README heading and folder (spec
/// `vault-folder-name`, "Rename a vault with its folder"). The window lets go
/// of the vault first; the frontend opens it again afterwards.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn vault_rename(app: AppHandle, vaultId: String, name: String) -> Result<RenameReport, String> {
    let ctx = get_context(&app)?;
    release_vault(&app, &ctx, &vaultId)?;
    let paths = cerbo_core::daemon_paths::DaemonPaths::for_user(&ctx.cache_dir);
    blocking(move || vault_move::rename_vault(&ctx, &vaultId, &name, closer(&paths))).await
}

/// On start: vault folders in storage named by their id (as earlier builds
/// placed them) become `<slug>.cerbo` (spec `vault-storage`, "Vault folder in
/// storage"). Reported on stderr; nothing fails the start.
pub fn rename_id_folders(ctx: &CerboContext) {
    let paths = cerbo_core::daemon_paths::DaemonPaths::for_user(&ctx.cache_dir);
    let (renamed, warnings) = vault_move::rename_id_folders(ctx, closer(&paths));
    for line in renamed {
        eprintln!("Renamed the vault folder {line}");
    }
    for warning in warnings {
        eprintln!("Warning: {warning}");
    }
}

/// How a move asks a running daemon to close the vault first.
#[cfg(unix)]
fn closer(
    paths: &cerbo_core::daemon_paths::DaemonPaths,
) -> impl FnMut(&str, &Path) -> Result<Option<cerbo_core::rpc::client::Client>, String> + '_ {
    move |id: &str, _from: &Path| vault_move::close_in_daemon(paths, id)
}

#[cfg(not(unix))]
fn closer(_paths: &cerbo_core::daemon_paths::DaemonPaths) -> impl FnMut(&str, &Path) -> Result<(), String> + '_ {
    |_: &str, _: &Path| Ok(())
}

/// Rerun the move of `vaultId` recorded in `move.toml` ("Finish move"), or
/// move it into storage, as `cerbo vault move` does. The window lets go of
/// the vault first (its file watcher stops); a running daemon closes it for
/// the move. The frontend opens the vault again afterwards, whatever the
/// outcome.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn vault_move(app: AppHandle, vaultId: String) -> Result<MoveReport, String> {
    let ctx = get_context(&app)?;
    release_vault(&app, &ctx, &vaultId)?;
    let paths = cerbo_core::daemon_paths::DaemonPaths::for_user(&ctx.cache_dir);
    blocking(move || move_to_storage(&ctx, &paths, &vaultId)).await
}

/// The move that was cut short, if any (`move.toml`): "Finish move" reruns
/// [`vault_move`] for its vault, which finishes it (spec `vault-storage`,
/// "Move a vault": rerunning an interrupted move finishes it).
#[tauri::command]
pub fn vault_move_pending(app: AppHandle) -> Result<Option<Progress>, String> {
    vault_move::pending(&get_context(&app)?)
}

/// Stop watching the vault `id` when it is the open one, so nothing in this
/// process touches its folder while it moves.
fn release_vault(app: &AppHandle, ctx: &CerboContext, id: &str) -> Result<(), String> {
    let Some(path) = vault::get_vault_path(ctx, id) else { return Ok(()) };
    let active = app.state::<ActiveVaultState>();
    let mut active = active.0.lock().map_err(|_| "vault state lock poisoned")?;
    if active.as_deref() != Some(path.as_path()) {
        return Ok(());
    }
    *active = None;
    let watcher = app.state::<WatcherState>();
    watcher.watcher.lock().map_err(|_| "watcher state lock poisoned")?.take();
    Ok(())
}

/// Move `id` into storage, asking the daemon at `paths` to close it first
/// when one runs (it keeps it closed until the move ends).
fn move_to_storage(
    ctx: &CerboContext,
    paths: &cerbo_core::daemon_paths::DaemonPaths,
    id: &str,
) -> Result<MoveReport, String> {
    #[cfg(unix)]
    {
        vault_move::move_vault(ctx, id, None, |id: &str, _from: &Path| vault_move::close_in_daemon(paths, id))
    }
    #[cfg(not(unix))]
    {
        let _ = paths;
        vault_move::move_vault(ctx, id, None, |_: &str, _: &Path| Ok::<(), String>(()))
    }
}

/// "Show folder": open the vault's folder in the file manager.
#[tauri::command]
#[allow(non_snake_case)]
pub fn vault_show_folder(app: AppHandle, vaultId: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let ctx = get_context(&app)?;
    let path = vault::get_vault_path(&ctx, &vaultId).ok_or_else(|| format!("vault not found: {vaultId}"))?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("Could not open {}: {e}", path.display()))
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// A machine whose vault storage is `<tmp>/storage`.
    fn machine(tmp: &Path) -> (CerboContext, std::path::PathBuf) {
        let ctx = CerboContext { config_dir: tmp.join("config"), cache_dir: tmp.join("cache") };
        std::fs::create_dir_all(&ctx.config_dir).unwrap();
        let storage = tmp.join("storage");
        std::fs::write(
            cerbo_core::storage::settings_path(&ctx.config_dir),
            format!("vaults_dir = {:?}\n", storage.display().to_string()),
        )
        .unwrap();
        (ctx, storage)
    }

    #[test]
    fn new_vault_without_a_folder_goes_into_storage() {
        let tmp = TempDir::new().unwrap();
        let (ctx, storage) = machine(tmp.path());
        let vault = create(&ctx, " Braindump ", Some("  "), false).unwrap();
        assert_eq!(vault.name, "Braindump");
        assert_eq!(vault.path, storage.canonicalize().unwrap().join("braindump.cerbo"));
        assert!(cerbo_core::layout::is_vault(&vault.path));
        assert!(folder_check(&ctx, &vault.id).unwrap().is_none(), "a .cerbo folder needs no rename");
    }

    #[test]
    fn new_vault_with_a_folder_must_end_in_cerbo() {
        let tmp = TempDir::new().unwrap();
        let (ctx, _) = machine(tmp.path());
        let folder = tmp.path().join("Documents/Notes");
        let err = create(&ctx, "Notes", Some(&folder.to_string_lossy()), false).unwrap_err();
        assert!(err.contains("must end in .cerbo"), "{err}");
        let folder = tmp.path().join("Documents/notes.cerbo");
        let vault = create(&ctx, "Notes", Some(&folder.to_string_lossy()), false).unwrap();
        assert_eq!(vault.path, folder.canonicalize().unwrap());
    }

    /// Scenario "Rename from the dialog" (spec `vault-folder-name`, "Required
    /// rename in the desktop app"): a registered vault in `~/Sync/Notes` gets
    /// `~/Sync/notes.cerbo`.
    #[test]
    fn a_folder_without_the_suffix_is_renamed_next_to_it() {
        let tmp = TempDir::new().unwrap();
        let (ctx, _) = machine(tmp.path());
        let made = tmp.path().join("Sync/notes.cerbo");
        let vault = create(&ctx, "Notes", Some(&made.to_string_lossy()), false).unwrap();
        // As an earlier build left it: registered in a folder without the suffix.
        let old = tmp.path().join("Sync/Notes");
        std::fs::rename(&made, &old).unwrap();
        vault::vault_relocate(&ctx, vault.id.clone(), old.to_string_lossy().into_owned()).unwrap();

        let check = folder_check(&ctx, &vault.id).unwrap().expect("a rename is asked for");
        assert_eq!(check.from, old.to_string_lossy());
        assert_eq!(check.to, tmp.path().join("Sync/notes.cerbo").to_string_lossy());
        let paths = cerbo_core::daemon_paths::DaemonPaths::in_dir(tmp.path().join("run"));
        let to = std::path::PathBuf::from(&check.to);
        let report = vault_move::move_vault(&ctx, &vault.id, Some(&to), closer(&paths)).unwrap();
        assert_eq!(vault::get_vault_path(&ctx, &vault.id), Some(report.to));
        assert!(folder_check(&ctx, &vault.id).unwrap().is_none());
    }

    /// A move cut off after the rename and before the registry update: the
    /// registry names the old, now missing folder; the pending record names
    /// it, and rerunning the move ("Finish move") finishes it.
    #[test]
    fn a_move_cut_short_after_the_rename_is_reported_and_finished() {
        let tmp = TempDir::new().unwrap();
        let (ctx, storage) = machine(tmp.path());
        let folder = tmp.path().join("Documents/notes.cerbo");
        let vault = create(&ctx, "Notes", Some(&folder.to_string_lossy()), false).unwrap();
        let to = storage.canonicalize().unwrap_or_else(|_| {
            std::fs::create_dir_all(&storage).unwrap();
            storage.canonicalize().unwrap()
        });
        let to = to.join("notes.cerbo");
        std::fs::rename(&vault.path, &to).unwrap();
        let record = Progress { id: vault.id.clone(), from: vault.path.clone(), to: to.clone(), state: vault_move::State::Placed };
        std::fs::write(
            vault_move::progress_path(&ctx.config_dir),
            format!(
                "id = {:?}\nfrom = {:?}\nto = {:?}\nstate = \"placed\"\n",
                record.id,
                record.from.display().to_string(),
                record.to.display().to_string()
            ),
        )
        .unwrap();

        assert!(folder_check(&ctx, &vault.id).unwrap().is_none(), "a missing folder asks for no rename");
        assert_eq!(vault_move::pending(&ctx).unwrap(), Some(record));

        let paths = cerbo_core::daemon_paths::DaemonPaths::in_dir(tmp.path().join("run"));
        let report = move_to_storage(&ctx, &paths, &vault.id).unwrap();
        assert!(report.resumed);
        assert_eq!(report.to, to);
        assert_eq!(vault::get_vault_path(&ctx, &vault.id), Some(to));
        assert_eq!(vault_move::pending(&ctx).unwrap(), None);
    }

    #[test]
    fn new_vault_needs_a_name() {
        let tmp = TempDir::new().unwrap();
        let (ctx, storage) = machine(tmp.path());
        assert!(create(&ctx, "  ", None, false).unwrap_err().contains("name"));
        assert!(!storage.exists() || std::fs::read_dir(&storage).unwrap().next().is_none());
    }
}
