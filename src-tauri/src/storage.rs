//! The vault storage in the desktop app (spec `vault-storage`; change
//! `add-vault-storage`, group 3):
//!
//! - [`vault_storage_dir`]: the storage folder, for the New vault and clone
//!   dialogs and the About dialog.
//! - [`vault_create`]: "New vault", into storage unless a folder is given.
//! - [`vault_move_offer`] / [`vault_move_never`] / [`vault_move`]: the offer
//!   to move a vault that lives outside storage (design D5), its "Never",
//!   and the move itself (design D4).
//! - [`vault_move_pending`]: a move cut short (recorded in `move.toml`), so
//!   the window can offer to finish it: the registry may still name the old,
//!   now missing folder, and the vault then cannot open nor be offered the
//!   move.
//! - [`vault_show_folder`]: "Show folder" in the vault menu (design D6).

use crate::get_context;
use crate::index::WatcherState;
use crate::ActiveVaultState;
use cerbo_core::vault::{self, Vault};
use cerbo_core::vault_move::{self, MoveOffer, MoveReport, Progress};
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

/// "New vault": a new flat vault named `name`, in `<storage>/<id>` or in
/// `path` (missing or empty) when one is given, registered (spec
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

/// The offer to move `vaultId` into storage, or `null` when it is not made:
/// in storage already, inside another repository, or answered "Never".
#[tauri::command]
#[allow(non_snake_case)]
pub fn vault_move_offer(app: AppHandle, vaultId: String) -> Result<Option<MoveOffer>, String> {
    vault_move::move_offer(&get_context(&app)?, &vaultId)
}

/// "Never" in the move offer: remembered for the vault in `ui.toml`.
#[tauri::command]
#[allow(non_snake_case)]
pub fn vault_move_never(app: AppHandle, vaultId: String) -> Result<(), String> {
    cerbo_core::ui_settings::set_move_offer_never(&get_context(&app)?, &vaultId)
}

/// "Move" in the move offer: move the vault into `<storage>/<id>`, as `cerbo
/// vault move` does. The window lets go of the vault first (its file watcher
/// stops); a running daemon closes it for the move. The frontend opens the
/// vault again afterwards, whatever the outcome.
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
        assert_eq!(vault.path, storage.canonicalize().unwrap().join(&vault.id));
        assert!(cerbo_core::layout::is_vault(&vault.path));
        assert_eq!(vault_move::move_offer(&ctx, &vault.id).unwrap(), None, "a vault in storage is not offered the move");
    }

    #[test]
    fn new_vault_with_a_folder_goes_there_and_is_offered_the_move() {
        let tmp = TempDir::new().unwrap();
        let (ctx, storage) = machine(tmp.path());
        let folder = tmp.path().join("Documents/Notes");
        let vault = create(&ctx, "Notes", Some(&folder.to_string_lossy()), false).unwrap();
        assert_eq!(vault.path, folder.canonicalize().unwrap());
        assert!(std::fs::read_dir(&storage).map(|mut d| d.next().is_none()).unwrap_or(true));
        let offer = vault_move::move_offer(&ctx, &vault.id).unwrap().expect("offered");
        assert_eq!(offer.from, vault.path);

        // No daemon runs in this test's own run folder.
        let paths = cerbo_core::daemon_paths::DaemonPaths::in_dir(tmp.path().join("run"));
        let report = move_to_storage(&ctx, &paths, &vault.id).unwrap();
        assert_eq!(report.to, storage.canonicalize().unwrap().join(&vault.id));
        assert!(!folder.exists());
        assert_eq!(vault::get_vault_path(&ctx, &vault.id), Some(report.to));
    }

    /// A move cut off after the rename and before the registry update: the
    /// registry names the old, now missing folder, so the vault is not
    /// offered the move; the pending record names it, and rerunning the move
    /// ("Finish move") finishes it.
    #[test]
    fn a_move_cut_short_after_the_rename_is_reported_and_finished() {
        let tmp = TempDir::new().unwrap();
        let (ctx, storage) = machine(tmp.path());
        let folder = tmp.path().join("Documents/Notes");
        let vault = create(&ctx, "Notes", Some(&folder.to_string_lossy()), false).unwrap();
        let to = cerbo_core::storage::vault_dir(&cerbo_core::storage::storage_dir(&ctx).unwrap().canonicalize().unwrap(), &vault.id);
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

        assert_eq!(vault_move::move_offer(&ctx, &vault.id).unwrap(), None, "the missing folder gets no offer");
        assert_eq!(vault_move::pending(&ctx).unwrap(), Some(record));

        let paths = cerbo_core::daemon_paths::DaemonPaths::in_dir(tmp.path().join("run"));
        let report = move_to_storage(&ctx, &paths, &vault.id).unwrap();
        assert!(report.resumed);
        assert_eq!(report.to, storage.canonicalize().unwrap().join(&vault.id));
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
