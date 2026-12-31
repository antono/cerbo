//! Creating vaults, and where they are stored.

use crate::{ServiceResult, Services};
use cerbo_core::CerboContext;
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::layout::{self, Layout};
use cerbo_core::rpc::client::Client;
use cerbo_core::vault::{self, Vault};
use cerbo_core::vault_folder;
use cerbo_core::vault_move::{self, MoveReport, Progress, RenameReport};
use std::path::{Path, PathBuf};

/// The folder a vault has, and the one it would get.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRename {
    pub vault: String,
    pub from: PathBuf,
    pub to: PathBuf,
}

/// How a move asks a running daemon to close the vault first. The daemon keeps
/// it closed while the returned connection lives.
fn closer(paths: &DaemonPaths) -> impl FnMut(&str, &Path) -> Result<Option<Client>, String> + '_ {
    move |id: &str, _from: &Path| vault_move::close_in_daemon(paths, id)
}

impl Services {
    /// Cerbo's vault storage folder, made on first use.
    pub fn storage_dir(&self) -> ServiceResult<PathBuf> {
        Ok(cerbo_core::storage::storage_dir(self.context())?)
    }

    /// Create and register a vault in `path`, or in the storage folder. A given
    /// folder is missing or empty and ends in `.cerbo`.
    pub fn vault_create(&self, name: &str, path: Option<&Path>) -> ServiceResult<Vault> {
        self.changing(|| create(self.context(), name, path, true))
    }

    /// Whether the vault's folder lacks its `.cerbo` ending. Ask before
    /// `vault_open`.
    pub fn vault_folder_check(&self, vault: &str) -> ServiceResult<Option<FolderRename>> {
        Ok(folder_check(self.context(), vault)?)
    }

    /// Give the vault's folder its `.cerbo` ending. The vault is closed for it;
    /// open it again afterwards, whatever the outcome. The same goes for
    /// `vault_rename` and `vault_move`.
    pub fn vault_folder_rename(&self, vault: &str) -> ServiceResult<MoveReport> {
        let check = folder_check(self.context(), vault)?.ok_or("the vault folder needs no rename")?;
        self.release_vault(vault);
        self.changing(|| vault_move::move_vault(self.context(), vault, Some(&check.to), closer(self.daemon_paths())))
    }

    /// Change the vault's name and its folder's.
    pub fn vault_rename(&self, vault: &str, name: &str) -> ServiceResult<RenameReport> {
        self.release_vault(vault);
        self.changing(|| vault_move::rename_vault(self.context(), vault, name, closer(self.daemon_paths())))
    }

    /// Move the vault into the storage folder, or finish an interrupted move.
    pub fn vault_move(&self, vault: &str) -> ServiceResult<MoveReport> {
        self.release_vault(vault);
        self.changing(|| vault_move::move_vault(self.context(), vault, None, closer(self.daemon_paths())))
    }

    /// The move that was interrupted, if any.
    pub fn vault_move_pending(&self) -> ServiceResult<Option<Progress>> {
        Ok(vault_move::pending(self.context())?)
    }

    /// Vault folders that an earlier build named by their id become
    /// `<slug>.cerbo`, before a vault opens.
    pub(super) fn rename_id_folders(&self) {
        let (renamed, warnings) = vault_move::rename_id_folders(self.context(), closer(self.daemon_paths()));
        for line in renamed {
            eprintln!("Renamed the vault folder {line}");
        }
        for warning in warnings {
            eprintln!("Warning: {warning}");
        }
    }
}

fn create(ctx: &CerboContext, name: &str, path: Option<&Path>, bundle_ontologies: bool) -> Result<Vault, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("enter a name for the vault".into());
    }
    let path = path.filter(|p| !p.to_string_lossy().trim().is_empty());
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

fn folder_check(ctx: &CerboContext, id: &str) -> Result<Option<FolderRename>, String> {
    let Some(vault) = vault::registered_with_id(ctx, id)? else { return Ok(None) };
    // A folder that is gone or of the old layout is the business of other checks.
    if layout::detect(&vault.path) != Layout::Flat || vault_folder::require(&vault.path, Some(&vault.name)).is_ok() {
        return Ok(None);
    }
    let to = vault_folder::suggested_path(&vault.path, Some(&vault.name))?;
    Ok(Some(FolderRename { vault: id.to_string(), from: vault.path, to }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// A machine whose vault storage is `<tmp>/storage`.
    fn machine(tmp: &Path) -> (CerboContext, PathBuf) {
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

    fn no_daemon(tmp: &Path) -> DaemonPaths {
        DaemonPaths::in_dir(tmp.join("run"))
    }

    #[test]
    fn a_new_vault_without_a_folder_goes_into_storage() {
        let tmp = TempDir::new().unwrap();
        let (ctx, storage) = machine(tmp.path());
        let vault = create(&ctx, " Braindump ", Some(Path::new("  ")), false).unwrap();
        assert_eq!(vault.name, "Braindump");
        assert_eq!(vault.path, storage.canonicalize().unwrap().join("braindump.cerbo"));
        assert!(layout::is_vault(&vault.path));
        assert!(folder_check(&ctx, &vault.id).unwrap().is_none(), "a .cerbo folder needs no rename");
    }

    #[test]
    fn a_new_vault_with_a_folder_must_end_in_cerbo() {
        let tmp = TempDir::new().unwrap();
        let (ctx, _) = machine(tmp.path());
        let err = create(&ctx, "Notes", Some(&tmp.path().join("Documents/Notes")), false).unwrap_err();
        assert!(err.contains("must end in .cerbo"), "{err}");
        let folder = tmp.path().join("Documents/notes.cerbo");
        let vault = create(&ctx, "Notes", Some(&folder), false).unwrap();
        assert_eq!(vault.path, folder.canonicalize().unwrap());
    }

    #[test]
    fn a_folder_without_the_suffix_is_renamed_next_to_it() {
        let tmp = TempDir::new().unwrap();
        let (ctx, _) = machine(tmp.path());
        let made = tmp.path().join("Sync/notes.cerbo");
        let vault = create(&ctx, "Notes", Some(&made), false).unwrap();
        // As an earlier build left it: registered in a folder without the suffix.
        let old = tmp.path().join("Sync/Notes");
        std::fs::rename(&made, &old).unwrap();
        vault::vault_relocate(&ctx, vault.id.clone(), old.to_string_lossy().into_owned()).unwrap();

        let check = folder_check(&ctx, &vault.id).unwrap().expect("a rename is asked for");
        assert_eq!((&check.from, &check.to), (&old, &made));
        let paths = no_daemon(tmp.path());
        let report = vault_move::move_vault(&ctx, &vault.id, Some(&check.to), closer(&paths)).unwrap();
        assert_eq!(vault::get_vault_path(&ctx, &vault.id), Some(report.to));
        assert!(folder_check(&ctx, &vault.id).unwrap().is_none());
    }

    /// Cut off after the rename and before the list was updated: the list names
    /// the old folder, which is gone, and moving again finishes it.
    #[test]
    fn a_move_cut_short_after_the_rename_is_reported_and_finished() {
        let tmp = TempDir::new().unwrap();
        let (ctx, storage) = machine(tmp.path());
        let vault = create(&ctx, "Notes", Some(&tmp.path().join("Documents/notes.cerbo")), false).unwrap();
        std::fs::create_dir_all(&storage).unwrap();
        let to = storage.canonicalize().unwrap().join("notes.cerbo");
        std::fs::rename(&vault.path, &to).unwrap();
        let record = Progress {
            id: vault.id.clone(),
            from: vault.path.clone(),
            to: to.clone(),
            state: vault_move::State::Placed,
        };
        let text = toml::to_string(&record).unwrap();
        std::fs::write(vault_move::progress_path(&ctx.config_dir), text).unwrap();

        assert!(folder_check(&ctx, &vault.id).unwrap().is_none(), "a missing folder asks for no rename");
        assert_eq!(vault_move::pending(&ctx).unwrap(), Some(record));

        let paths = no_daemon(tmp.path());
        let report = vault_move::move_vault(&ctx, &vault.id, None, closer(&paths)).unwrap();
        assert!(report.resumed);
        assert_eq!(report.to, to);
        assert_eq!(vault::get_vault_path(&ctx, &vault.id), Some(to));
        assert_eq!(vault_move::pending(&ctx).unwrap(), None);
    }

    #[test]
    fn a_new_vault_needs_a_name() {
        let tmp = TempDir::new().unwrap();
        let (ctx, storage) = machine(tmp.path());
        assert!(create(&ctx, "  ", None, false).unwrap_err().contains("name"));
        assert!(!storage.exists() || std::fs::read_dir(&storage).unwrap().next().is_none());
    }
}
