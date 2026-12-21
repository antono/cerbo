use crate::get_context;
use cerbo_core::vault::{self, Vault, VaultsFile, VaultObject};
use std::path::PathBuf;
use tauri::AppHandle;

#[tauri::command]
pub fn vault_add(app: AppHandle, name: String, path: String) -> Result<Vault, String> {
    vault::vault_add(&get_context(&app)?, name, path)
}

#[tauri::command]
pub fn vault_remove(app: AppHandle, id: String) -> Result<(), String> {
    vault::vault_remove(&get_context(&app)?, id)
}

/// Ids of the registered vaults whose folder is gone, for the vault selector.
#[tauri::command]
pub fn vault_missing(app: AppHandle) -> Result<Vec<String>, String> {
    Ok(vault::missing_vaults(&get_context(&app)?)?.into_iter().map(|v| v.id).collect())
}

/// Remove every registered vault whose folder is gone; files are untouched.
#[tauri::command]
pub fn vault_remove_missing(app: AppHandle) -> Result<Vec<Vault>, String> {
    vault::vault_remove_missing(&get_context(&app)?)
}

#[tauri::command]
pub fn vault_list(app: AppHandle) -> Result<VaultsFile, String> {
    vault::vault_list(&get_context(&app)?)
}

#[tauri::command]
pub fn vault_set_active(app: AppHandle, id: String) -> Result<(), String> {
    vault::vault_set_active(&get_context(&app)?, id)
}

#[tauri::command]
#[allow(non_snake_case)]
pub fn vault_update_last_page(
    app: AppHandle,
    vaultId: String,
    uuid: Option<String>,
) -> Result<(), String> {
    vault::vault_update_last_page(&get_context(&app)?, vaultId, uuid)
}

#[tauri::command]
#[allow(non_snake_case)]
pub fn vault_relocate(app: AppHandle, id: String, newPath: String) -> Result<(), String> {
    vault::vault_relocate(&get_context(&app)?, id, newPath)
}

#[tauri::command]
#[allow(non_snake_case)]
pub fn vault_objects_list(app: AppHandle, vaultId: String) -> Result<Vec<VaultObject>, String> {
    let ctx = get_context(&app)?;
    let vault_path = vault::get_vault_path(&ctx, &vaultId)
        .ok_or_else(|| format!("vault not found: {}", vaultId))?;
    vault::list_vault_objects(&ctx, &vault_path)
}

// ── A vault that is an uninitialised submodule ───────────────────────────────

/// A registered vault whose data is not fetched: an uninitialised submodule
/// of a code project (spec `vault-git`, "Uninitialised submodule").
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotFetched {
    /// The vault folder, empty.
    pub path: String,
    /// The code project it is a submodule of.
    pub project: String,
}

/// Whether the registered vault `vaultId` is an uninitialised submodule, so
/// the window offers to fetch it instead of opening it. Asked before
/// `vault_open`, like the migration check. Reads only.
#[tauri::command]
#[allow(non_snake_case)]
pub fn vault_fetch_check(app: AppHandle, vaultId: String) -> Result<Option<NotFetched>, String> {
    fetch_check(&get_context(&app)?, &vaultId)
}

fn fetch_check(ctx: &CerboContext, vault_id: &str) -> Result<Option<NotFetched>, String> {
    let path = vault::get_vault_path(ctx, vault_id).ok_or_else(|| format!("vault not found: {vault_id}"))?;
    // A folder with a vault in it is opened as one, whatever git says.
    if cerbo_core::layout::detect(&path) != cerbo_core::layout::Layout::None {
        return Ok(None);
    }
    Ok(match cerbo_core::git::detect(&path) {
        Ok(cerbo_core::git::GitState::UninitialisedSubmodule { outer, .. }) => Some(NotFetched {
            path: path.to_string_lossy().into_owned(),
            project: outer.to_string_lossy().into_owned(),
        }),
        _ => None,
    })
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod fetch_check_tests {
    use super::*;
    use cerbo_core::git::git2::{self, IndexAddOption, Repository, Signature};
    use tempfile::TempDir;

    fn commit_all(repo: &Repository, message: &str) {
        let sig = Signature::now("T", "t@example.com").unwrap();
        let mut index = repo.index().unwrap();
        index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = repo.head().ok().map(|h| h.peel_to_commit().unwrap());
        let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents).unwrap();
    }

    #[test]
    fn an_empty_submodule_vault_is_offered_the_fetch_and_a_fetched_one_opens() {
        let tmp = TempDir::new().unwrap();
        let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        let src = tmp.path().join("src.cerbo");
        vault::vault_create(&ctx, &src, "src".into(), false).unwrap();
        let sig = Signature::now("T", "t@example.com").unwrap();
        cerbo_core::git::init(&src, None, &sig).unwrap();
        let bare = tmp.path().join("vault.git");
        git2::build::RepoBuilder::new().bare(true).clone(src.to_str().unwrap(), &bare).unwrap();
        let project = tmp.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("main.rs"), "fn main() {}\n").unwrap();
        let repo = Repository::init(&project).unwrap();
        commit_all(&repo, "start");
        let mut sub = repo.submodule(bare.to_str().unwrap(), std::path::Path::new("notes"), true).unwrap();
        sub.clone(None).unwrap();
        sub.add_finalize().unwrap();
        commit_all(&repo, "notes");
        let clone = tmp.path().join("clone");
        Repository::clone(project.to_str().unwrap(), &clone).unwrap();
        let root = clone.join("notes");
        std::fs::create_dir_all(&root).unwrap();
        let id = vault::vault_add(&ctx, "notes".into(), root.to_string_lossy().into_owned()).unwrap().id;

        let check = fetch_check(&ctx, &id).unwrap().expect("not fetched");
        assert_eq!(check.path, root.to_string_lossy());
        assert_eq!(std::fs::canonicalize(&check.project).unwrap(), std::fs::canonicalize(&clone).unwrap());
        let json = serde_json::to_value(&check).unwrap();
        assert!(json.get("project").is_some(), "{json}");
        // Opening refuses it as not fetched, and writes nothing into it.
        assert!(cerbo_core::layout::require_vault(&root).unwrap_err().contains("not fetched"));
        assert!(std::fs::read_dir(&root).unwrap().next().is_none());

        cerbo_core::git::init_submodule(&root, None).unwrap();
        assert!(fetch_check(&ctx, &id).unwrap().is_none());
        // The source vault, a plain one, opens directly.
        let src_id = vault::vault_list(&ctx).unwrap().vaults.into_iter().find(|v| v.path == src).unwrap().id;
        assert!(fetch_check(&ctx, &src_id).unwrap().is_none());
    }
}

// ── Migration from the old `.cerbo/` layout ──────────────────────────────────

use cerbo_core::git::migrate::{self as git_migration, GitMigration, GitMigrationOutcome};
use cerbo_core::layout_migration::{self, MigrationCheck, Outcome};

/// What the migration dialog shows for a registered vault, or `None` when it
/// already has the flat layout (or is gone). The frontend asks this before
/// `vault_open`, so an old vault shows the dialog before any page.
#[tauri::command]
#[allow(non_snake_case)]
pub fn vault_migration_check(app: AppHandle, vaultId: String) -> Result<Option<MigrationCheck>, String> {
    migration_check(&get_context(&app)?, &vaultId)
}

fn migration_check(ctx: &CerboContext, vault_id: &str) -> Result<Option<MigrationCheck>, String> {
    let path = vault::get_vault_path(ctx, vault_id).ok_or_else(|| format!("vault not found: {vault_id}"))?;
    Ok(layout_migration::check(&path))
}

/// The result of the dialog's Migrate.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationDone {
    pub objects: usize,
    pub trash: usize,
    /// Guide files whose Cerbo block could not be written.
    pub guide_warnings: Vec<String>,
    /// The repository and commits of a migration with `git`; `None` without.
    pub git: Option<GitMigration>,
}

/// Migrate a registered vault to the flat layout, as `cerbo migrate` does.
/// The vault keeps its registry entry and id. With `git` (the dialog's
/// "Create repository and migrate", and Migrate in a vault that is its own
/// repository) it runs as `cerbo migrate --git`: repository created when
/// missing, the old layout committed, then the migration.
#[tauri::command]
#[allow(non_snake_case)]
pub async fn vault_migrate(app: AppHandle, vaultId: String, git: Option<bool>) -> Result<MigrationDone, String> {
    let ctx = get_context(&app)?;
    let git = git.unwrap_or(false);
    blocking(move || migrate_registered(&ctx, &vaultId, git)).await
}

fn migrate_registered(ctx: &CerboContext, vault_id: &str, git: bool) -> Result<MigrationDone, String> {
    let path = vault::get_vault_path(ctx, vault_id).ok_or_else(|| format!("vault not found: {vault_id}"))?;
    // A vault from before vault ids keeps the id it is registered under.
    let registered = vault_id.to_string();
    // A README block first written by the migration is headed by the registry name.
    let name = vault::registered_with_id(ctx, vault_id).ok().flatten().map(|v| v.name);
    if git {
        let fallback = cerbo_core::git::cerbo_identity(&ctx.config_dir);
        let identity = fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
        return match git_migration::migrate_named(&ctx.cache_dir, &path, name.as_deref(), move || registered, identity)? {
            GitMigrationOutcome::NothingToMigrate => {
                Ok(MigrationDone { objects: 0, trash: 0, guide_warnings: Vec::new(), git: None })
            }
            GitMigrationOutcome::Migrated { report, git } => Ok(MigrationDone {
                objects: report.objects,
                trash: report.trash,
                guide_warnings: report.guide_warnings,
                git: Some(git),
            }),
            GitMigrationOutcome::Committed(git) => {
                Ok(MigrationDone { objects: 0, trash: 0, guide_warnings: Vec::new(), git: Some(git) })
            }
        };
    }
    match layout_migration::migrate_named(&ctx.cache_dir, &path, name.as_deref(), move || registered)? {
        Outcome::NothingToMigrate => Ok(MigrationDone { objects: 0, trash: 0, guide_warnings: Vec::new(), git: None }),
        Outcome::Migrated(report) => Ok(MigrationDone {
            objects: report.objects,
            trash: report.trash,
            guide_warnings: report.guide_warnings,
            git: None,
        }),
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod migration_tests {
    use super::*;
    use cerbo_core::layout::{self, old};
    use tempfile::TempDir;

    const ID: &str = "00000000-0000-4000-8000-000000000137";

    /// A registry holding one old-layout vault without `.cerbo/vault.toml`.
    fn registered_old_vault(tmp: &TempDir) -> (CerboContext, PathBuf) {
        let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        let root = tmp.path().join("v");
        let page = old::objects_dir(&root).join("00000000-0000-4000-8000-000000000001");
        std::fs::create_dir_all(&page).unwrap();
        std::fs::write(page.join("page.md"), "# Index\n").unwrap();
        let registry = VaultsFile {
            vaults: vec![Vault { id: ID.into(), name: "Old".into(), path: root.clone(), is_auto: false }],
        };
        vault::save_vaults(&ctx, &registry).unwrap();
        (ctx, root)
    }

    #[test]
    fn check_then_migrate_keeps_the_registry_id() {
        let tmp = TempDir::new().unwrap();
        let (ctx, root) = registered_old_vault(&tmp);
        let check = migration_check(&ctx, ID).unwrap().expect("an old vault needs the dialog");
        assert_eq!(check.path, root);
        assert!(check.extra_files.is_empty());

        let done = migrate_registered(&ctx, ID, false).unwrap();
        assert_eq!(done.objects, 1);
        assert_eq!(cerbo_core::vault_identity::read(&root).unwrap().as_deref(), Some(ID));
        assert_eq!(layout::detect(&root), layout::Layout::Flat);
        assert!(migration_check(&ctx, ID).unwrap().is_none(), "a flat vault opens directly");
        assert_eq!(vault::get_vault_path(&ctx, ID), Some(root));
    }

    #[test]
    fn migrate_with_git_creates_the_repository_and_two_commits() {
        let tmp = TempDir::new().unwrap();
        let (ctx, root) = registered_old_vault(&tmp);
        std::fs::create_dir_all(&ctx.config_dir).unwrap();
        std::fs::write(
            cerbo_core::git::settings_path(&ctx.config_dir),
            "[user]\nname = \"Test User\"\nemail = \"test@example.com\"\n",
        )
        .unwrap();
        let check = migration_check(&ctx, ID).unwrap().unwrap();
        assert!(!check.own_repo && !check.shared(), "the dialog offers Create repository and migrate");

        let done = migrate_registered(&ctx, ID, true).unwrap();
        let git = done.git.expect("a git migration reports its commits");
        assert!(git.repository_created);
        assert!(git.safety_commit.is_some() && git.migration_commit.is_some());
        let repo = cerbo_core::git::git2::Repository::open(&root).unwrap();
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.summary().unwrap(), Some(git_migration::MIGRATION_SUBJECT));
        assert_eq!(head.parent(0).unwrap().summary().unwrap(), Some(git_migration::SAFETY_SUBJECT));
        assert_eq!(layout::detect(&root), layout::Layout::Flat);
    }

    #[test]
    fn a_failed_migration_changes_nothing() {
        let tmp = TempDir::new().unwrap();
        let (ctx, root) = registered_old_vault(&tmp);
        std::fs::create_dir_all(root.join("vault/mine")).unwrap();
        let err = migrate_registered(&ctx, ID, false).unwrap_err();
        assert!(err.contains("vault/"), "{err}");
        assert_eq!(layout::detect(&root), layout::Layout::Old);
        assert!(!old::migrate_file(&root).exists());
    }
}

// ── Import of an Obsidian or Tolaria vault ───────────────────────────────────

use cerbo_core::vault_import::{
    self, Detection, Format, ImportOptions, ImportReport, ReportVault,
};
use cerbo_core::CerboContext;
use serde::Deserialize;

/// Where an import writes: a registered vault, or one to create and register.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportTarget {
    Existing { id: String },
    New { path: String, name: String },
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// Which format the folder looks like, so the dialog can warn on a mismatch.
/// `None` when it is neither (or a Cerbo vault, which is an error).
#[tauri::command]
pub async fn vault_import_detect(source: String) -> Result<Option<Detection>, String> {
    blocking(move || import_detect(&source)).await
}

/// The dry run: reads the source, writes nothing.
#[tauri::command]
pub async fn vault_import_plan(source: String, format: Format) -> Result<ImportReport, String> {
    blocking(move || Ok(vault_import::plan_import(&PathBuf::from(source), Some(format))?.report())).await
}

/// Import for real. Every failure that can be known up front comes before the
/// first write, in the same order as `cerbo import-vault`: plan, target checks,
/// then (for a new vault) create + register, then the import itself.
fn import_run(
    ctx: &CerboContext,
    source: &str,
    format: Format,
    target: ImportTarget,
    force: bool,
    on_progress: &mut dyn FnMut(vault_import::Progress),
) -> Result<ImportReport, String> {
    let plan = vault_import::plan_import(&PathBuf::from(source), Some(format))?;
    let vault = match target {
        ImportTarget::Existing { id } => {
            let v = vault::vault_list(ctx)?
                .vaults
                .into_iter()
                .find(|v| v.id == id)
                .ok_or_else(|| format!("Vault not found: {id}"))?;
            vault_import::check_target_outside_source(&plan.source, &v.path)?;
            cerbo_core::layout::require_vault(&v.path)?;
            if !force {
                let vault_ctx = cerbo_core::VaultContext { vault_path: v.path.clone(), global: ctx.clone() };
                vault_import::check_repeat(&vault_ctx, &plan)?;
            }
            v
        }
        ImportTarget::New { path, name } => {
            let path = PathBuf::from(path);
            vault::check_new_vault_dir(&path)?;
            vault_import::check_target_outside_source(&plan.source, &path)?;
            vault::vault_create(ctx, &path, name, true)?.0
        }
    };
    let vault_ctx = cerbo_core::VaultContext { vault_path: vault.path.clone(), global: ctx.clone() };
    let mut report = vault_import::run_import_with_progress(&vault_ctx, &plan, ImportOptions { force }, on_progress)?;
    let path = report.vault.as_ref().map(|v| v.path.clone()).unwrap_or_else(|| vault.path.display().to_string());
    report.vault = Some(ReportVault { id: Some(vault.id), name: Some(vault.name), path });
    Ok(report)
}

#[tauri::command]
pub async fn vault_import_run(
    app: AppHandle,
    source: String,
    format: Format,
    target: ImportTarget,
    force: bool,
) -> Result<ImportReport, String> {
    use tauri::Emitter;
    let ctx = get_context(&app)?;
    blocking(move || {
        let mut emit = |p: vault_import::Progress| {
            let _ = app.emit("vault-import-progress", p);
        };
        import_run(&ctx, &source, format, target, force, &mut emit)
    })
    .await
}

/// Detection as the command reports it: `None` for a folder that is neither format.
fn import_detect(source: &str) -> Result<Option<Detection>, String> {
    match vault_import::detect(&PathBuf::from(source), None) {
        Ok(d) => Ok(Some(d)),
        Err(e) if e == vault_import::UNDETECTABLE => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use cerbo_core::CerboContext;
    use tempfile::TempDir;

    fn fixture(name: &str) -> String {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../core/tests/fixtures/import")
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    fn ctx(tmp: &TempDir) -> CerboContext {
        CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") }
    }

    fn new_target(tmp: &TempDir, dir: &str) -> ImportTarget {
        ImportTarget::New { path: tmp.path().join(format!("{dir}.cerbo")).to_string_lossy().into_owned(), name: dir.into() }
    }

    #[test]
    fn detects_each_format_and_reports_none_for_a_plain_folder() {
        assert_eq!(import_detect(&fixture("obsidian")).unwrap().unwrap().format, Format::Obsidian);
        assert_eq!(import_detect(&fixture("tolaria")).unwrap().unwrap().format, Format::Tolaria);
        let plain = TempDir::new().unwrap();
        assert!(import_detect(plain.path().to_str().unwrap()).unwrap().is_none());
    }

    #[test]
    fn plan_is_a_dry_run_that_writes_nothing() {
        let report = vault_import::plan_import(&PathBuf::from(fixture("obsidian")), Some(Format::Obsidian))
            .unwrap()
            .report();
        assert!(report.dry_run);
        assert!(report.vault.is_none());
        assert!(report.pages > 0);
    }

    #[test]
    fn imports_into_a_new_vault_and_registers_it() {
        let tmp = TempDir::new().unwrap();
        let ctx = ctx(&tmp);
        let report = import_run(&ctx, &fixture("obsidian"), Format::Obsidian, new_target(&tmp, "v"), false, &mut |_| {}).unwrap();
        assert!(!report.dry_run);
        let v = report.vault.unwrap();
        assert_eq!(v.name.as_deref(), Some("v"));
        assert!(vault::vault_list(&ctx).unwrap().vaults.iter().any(|x| Some(&x.id) == v.id.as_ref()));
    }

    #[test]
    fn progress_runs_through_staging_committing_and_indexing() {
        let tmp = TempDir::new().unwrap();
        let mut seen: Vec<vault_import::Progress> = Vec::new();
        import_run(&ctx(&tmp), &fixture("obsidian"), Format::Obsidian, new_target(&tmp, "v"), false, &mut |p| seen.push(p)).unwrap();
        let phases: Vec<&str> = seen.iter().map(|p| p.phase).collect();
        let first = |name| phases.iter().position(|p| *p == name).unwrap();
        assert!(first("staging") < first("committing") && first("committing") < first("indexing"));
        let last_stage = seen.iter().rfind(|p| p.phase == "staging").unwrap();
        assert_eq!(last_stage.done, last_stage.total);
        let last_commit = seen.iter().rfind(|p| p.phase == "committing").unwrap();
        assert_eq!(last_commit.done, last_commit.total);
        assert_eq!(phases.last(), Some(&"indexing"));
    }

    #[test]
    fn repeat_import_is_refused_unless_forced() {
        let tmp = TempDir::new().unwrap();
        let ctx = ctx(&tmp);
        let first = import_run(&ctx, &fixture("obsidian"), Format::Obsidian, new_target(&tmp, "v"), false, &mut |_| {}).unwrap();
        let id = first.vault.unwrap().id.unwrap();
        let again = |force| {
            import_run(&ctx, &fixture("obsidian"), Format::Obsidian, ImportTarget::Existing { id: id.clone() }, force, &mut |_| {})
        };
        assert!(again(false).is_err());
        assert!(again(true).is_ok());
    }

    #[test]
    fn target_inside_the_source_is_refused_before_any_write() {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(src.join(".obsidian")).unwrap();
        std::fs::write(src.join("a.md"), "hi").unwrap();
        let inside = src.join("vault");
        let target = ImportTarget::New { path: inside.to_string_lossy().into_owned(), name: "x".into() };
        let err = import_run(&ctx(&tmp), src.to_str().unwrap(), Format::Obsidian, target, false, &mut |_| {}).unwrap_err();
        assert!(err.contains("inside the source"), "{err}");
        assert!(!inside.exists());
    }

    #[test]
    fn unknown_vault_id_and_non_empty_new_folder_fail() {
        let tmp = TempDir::new().unwrap();
        let ctx = ctx(&tmp);
        let err = import_run(&ctx, &fixture("obsidian"), Format::Obsidian, ImportTarget::Existing { id: "nope".into() }, false, &mut |_| {})
            .unwrap_err();
        assert!(err.contains("Vault not found"), "{err}");
        let full = tmp.path().join("full.cerbo");
        std::fs::create_dir_all(&full).unwrap();
        std::fs::write(full.join("x"), "").unwrap();
        let err = import_run(&ctx, &fixture("obsidian"), Format::Obsidian, new_target(&tmp, "full"), false, &mut |_| {}).unwrap_err();
        assert!(err.contains("not empty"), "{err}");
    }
}
