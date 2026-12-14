//! `cerbo migrate --git` and the migration dialog's "Create repository and
//! migrate" (spec `vault-layout-migration`, "Safety commit before migration";
//! design D6 of `flatten-vault-layout`).
//!
//! ```text
//! old vault, no repository ──► create the repository at the vault root (main)
//!                          ──► safety commit: the old layout as it was
//!                          ──► cerbo migrate
//!                          ──► migration commit: "Migrate vault to flat layout"
//! ```
//!
//! Both commits carry `Cerbo-Trigger: migrate`. A vault whose root is already
//! its own repository skips the first step. A vault that shares its folder or
//! a repository with other files (a code project) is refused: Cerbo creates no
//! repository and commits nothing there. A rerun on a flat vault whose own
//! repository still has `.cerbo/` paths at its tip (the migration commit
//! failed after the files moved) makes the missing migration commit.
//!
//! Attachments go to Git LFS in both commits (the safety commit's
//! `.gitattributes` carries the same rules for `.cerbo/objects/` that the flat
//! layout has for `vault/`), so an object folder's files are the same blobs
//! before and after, and git shows each move as a rename.

use super::{GitError, Message, Selection, Trigger, VaultRepo, DEFAULT_BRANCH};
use crate::layout::{self, old};
use crate::layout_migration::{self, MigrationCheck, Outcome};
use git2::{Repository, RepositoryInitOptions, Signature};
use std::path::Path;

/// The subject of the commit of the old layout, made before anything moves.
pub const SAFETY_SUBJECT: &str = "Save vault before layout migration";
/// The subject of the commit of the migration.
pub const MIGRATION_SUBJECT: &str = "Migrate vault to flat layout";

/// The old layout's object folders, relative to the vault root.
const OLD_DATA_DIRS: [&str; 2] = [".cerbo/objects", ".cerbo/trash"];

/// What the git part of a migration did.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitMigration {
    /// The branch the commits are on.
    pub branch: String,
    /// Whether the repository was created by this run.
    pub repository_created: bool,
    /// The commit of the old layout; `None` when it was already committed
    /// (or the run finished an interrupted migration).
    pub safety_commit: Option<String>,
    /// The commit of the migration; `None` when there was nothing to commit.
    pub migration_commit: Option<String>,
}

/// What `cerbo migrate --git` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitMigrationOutcome {
    /// The folder already has the flat layout; nothing changed.
    NothingToMigrate,
    Migrated { report: layout_migration::Report, git: GitMigration },
    /// The folder already had the flat layout, but its repository still held
    /// the old one (a migration commit that failed after the files moved):
    /// this run made the migration commit.
    Committed(GitMigration),
}

/// Whether the dialog may offer "Create repository and migrate" (or, with a
/// repository of the vault's own, commit around Migrate): the vault is in a
/// folder of its own, inside no repository Cerbo does not own.
pub fn can_commit(check: &MigrationCheck) -> bool {
    !check.shared()
}

/// The error for a vault that shares its folder or a repository.
fn shared_error(check: &MigrationCheck) -> String {
    let mut why = Vec::new();
    if let Some(outer) = &check.foreign_repo {
        why.push(format!("it is inside the git repository at {}", outer.display()));
    }
    if !check.extra_files.is_empty() {
        why.push(format!("its folder also holds files that are not vault files ({})", check.extra_files.join(", ")));
    }
    format!(
        "Cerbo does not create a repository or commit for {}: {}. Commit your own work first and run 'cerbo migrate' without --git; we recommend moving the vault into a folder of its own",
        check.path.display(),
        why.join(", and ")
    )
}

/// Migrate the vault at `root` with a git safety net: create a repository at
/// the vault root when it has none, commit the old layout, migrate
/// ([`layout_migration::migrate`]), then commit the migration. The author is
/// resolved before anything changes (git config, else `fallback_identity`,
/// Cerbo's settings).
///
/// A run that finishes an interrupted migration makes no safety commit: the
/// folder is half moved, and the first run (if it had `--git`) made it.
pub fn migrate(
    cache_dir: &Path,
    root: &Path,
    fallback_id: impl FnOnce() -> String,
    fallback_identity: Option<(&str, &str)>,
) -> Result<GitMigrationOutcome, String> {
    migrate_named(cache_dir, root, None, fallback_id, fallback_identity)
}

/// [`migrate`], with `name` (the vault's registry name, for a registered
/// vault) as the README heading when its block is first written
/// (see [`layout_migration::migrate_named`]).
pub fn migrate_named(
    cache_dir: &Path,
    root: &Path,
    name: Option<&str>,
    fallback_id: impl FnOnce() -> String,
    fallback_identity: Option<(&str, &str)>,
) -> Result<GitMigrationOutcome, String> {
    let Some(check) = layout_migration::check(root) else {
        // Flat or not a vault: the plain migration says which.
        return match layout_migration::migrate_named(cache_dir, root, name, fallback_id)? {
            Outcome::NothingToMigrate => finish_migration_commit(root, fallback_identity),
            Outcome::Migrated(_) => unreachable!("check found no old layout"),
        };
    };
    // Refused before a repository or a safety commit is made.
    if let Some(reason) = &check.too_old {
        return Err(format!("cannot migrate {}: {reason}; nothing was moved", root.display()));
    }
    if !can_commit(&check) {
        return Err(shared_error(&check));
    }
    let author = super::default_identity(root, fallback_identity)?;
    let repository_created = !check.own_repo;
    let created_git_dir = if check.own_repo {
        // The repository must be rooted here and on a branch before anything moves.
        super::open(root)?.require_on_branch()?;
        None
    } else {
        let mut opts = RepositoryInitOptions::new();
        opts.no_reinit(true).mkdir(false).mkpath(false).initial_head(DEFAULT_BRANCH);
        Some(Repository::init_opts(root, &opts).map_err(GitError::from)?.path().to_path_buf())
    };

    let safety_commit = if check.resuming {
        None
    } else {
        match safety_commit(root, &author) {
            Ok(commit) => commit,
            Err(e) => {
                if let Some(git_dir) = &created_git_dir {
                    // Nothing moved yet: leave no half-made repository behind.
                    let _ = std::fs::remove_dir_all(git_dir);
                }
                return Err(e.into());
            }
        }
    };

    let report = match layout_migration::migrate_named(cache_dir, root, name, fallback_id)? {
        Outcome::Migrated(report) => report,
        Outcome::NothingToMigrate => unreachable!("check found the old layout"),
    };
    let body = format!(
        "Moved {} objects from .cerbo/objects/ to {}/ and {} trash entries to {}/; vault.toml and ontology-map.toml became {}.",
        report.objects,
        layout::OBJECTS_DIR,
        report.trash,
        layout::TRASH_DIR,
        layout::CONFIG_FILE,
    );
    let (branch, migration_commit) = migration_commit(root, &author, &body)?;
    Ok(GitMigrationOutcome::Migrated {
        report,
        git: GitMigration { branch, repository_created, safety_commit: safety_commit.map(|c| c.to_string()), migration_commit },
    })
}

/// A flat vault whose own repository still holds the old layout at its tip:
/// a migration whose commit failed after the files moved (or a plain
/// `cerbo migrate` in a repository). Make the migration commit now, so the
/// `.cerbo/` paths leave the repository; nothing to do otherwise.
fn finish_migration_commit(
    root: &Path,
    fallback_identity: Option<(&str, &str)>,
) -> Result<GitMigrationOutcome, String> {
    if root.join(".git").symlink_metadata().is_err() || !head_has_old_layout(root)? {
        return Ok(GitMigrationOutcome::NothingToMigrate);
    }
    let author = super::default_identity(root, fallback_identity)?;
    let body = "Finished the move from .cerbo/ to the flat layout: the files had moved, the commit was still to make.";
    let (branch, migration_commit) = migration_commit(root, &author, body)?;
    Ok(GitMigrationOutcome::Committed(GitMigration {
        branch,
        repository_created: false,
        safety_commit: None,
        migration_commit,
    }))
}

/// Whether the tip of the vault's own repository has a `.cerbo/` path.
fn head_has_old_layout(root: &Path) -> Result<bool, GitError> {
    let repo = Repository::open(root)?;
    let head = match repo.head() {
        Ok(head) => head.peel_to_commit()?,
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    Ok(head.tree()?.get_path(Path::new(".cerbo")).is_ok())
}

/// A path of the old layout that the safety commit holds: everything under
/// `.cerbo/` but the migration's own progress file and an interrupted
/// import's staging folder, and the root's `.gitignore` and `.gitattributes`.
fn is_old_vault_file(rel: &str) -> bool {
    if rel == layout::GITIGNORE_FILE || rel == layout::GITATTRIBUTES_FILE {
        return true;
    }
    let Some(inside) = rel.strip_prefix(".cerbo/") else { return false };
    !(inside == "migrate.toml" || inside == "import-staging" || inside.starts_with("import-staging/"))
}

/// An old-layout file the safety commit takes even when `.gitignore`
/// ignores it: everything but the trash.
fn is_forced_old_file(rel: &str) -> bool {
    is_old_vault_file(rel) && !rel.starts_with(".cerbo/trash/")
}

/// The old layout's counterpart of [`layout::is_lfs_path`]: every file in an
/// object folder of `.cerbo/objects/` or `.cerbo/trash/` but Cerbo's text files.
fn is_old_lfs_path(rel: &str) -> bool {
    let parts: Vec<&str> = rel.trim_end_matches('/').split('/').collect();
    if parts.len() < 3 || parts[0] != ".cerbo" || !matches!(parts[1], "objects" | "trash") {
        return false;
    }
    let inside = &parts[2..];
    inside.len() >= 2 && !(inside.len() == 2 && layout::OBJECT_TEXT_FILES.contains(&inside[1]))
}

/// The `.gitattributes` the safety commit records: the user's file as it is
/// on disk, with Cerbo's LFS rules for the old object folders appended. Only
/// the commit holds it; the working tree gets the flat layout's rules after
/// the migration.
fn old_gitattributes(root: &Path) -> Result<Vec<u8>, GitError> {
    let path = layout::gitattributes_file(root);
    let mut content = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(GitError::Other(format!("cannot read {}: {e}", path.display()))),
    };
    if !content.is_empty() {
        if !content.ends_with(b"\n") {
            content.push(b'\n');
        }
        content.push(b'\n');
    }
    content.extend_from_slice(b"# Cerbo: attachments in Git LFS (old .cerbo/ layout)\n");
    for line in super::init::attribute_rules(&OLD_DATA_DIRS) {
        content.extend_from_slice(line.as_bytes());
        content.push(b'\n');
    }
    Ok(content)
}

/// Commit the old layout as it is (spec: "the old layout as it was").
/// `None` when the repository already holds exactly this state.
fn safety_commit(root: &Path, author: &Signature<'_>) -> Result<Option<git2::Oid>, GitError> {
    let vault = super::open(root)?;
    let attributes = old_gitattributes(root)?;
    let select = Selection {
        is_data: &is_old_vault_file,
        is_lfs: &is_old_lfs_path,
        lfs_dirs: vec![old::objects_dir(root), old::trash_dir(root)],
        drop: &|_| false,
        extra: Some((layout::GITATTRIBUTES_FILE, &attributes)),
        // An old vault may ignore all of `.cerbo/` (the old `cerbo init`
        // took that as its trash rule): its data is committed all the same.
        // The trash keeps following the ignore rules, as it did then.
        force: Some(&is_forced_old_file),
    };
    let body = "The vault in the old .cerbo/ layout, committed before 'cerbo migrate' moves it to the flat layout.";
    let message = subject_message(SAFETY_SUBJECT, &[], body);
    vault.commit_selected(&message, author, &select)
}

/// Commit the migrated vault: vault data as every Cerbo commit takes it, and
/// every `.cerbo/` path gone from the repository, so each object folder's
/// files show as renames from `.cerbo/objects/<uuid>/` to `vault/<uuid>/`.
fn migration_commit(root: &Path, author: &Signature<'_>, body: &str) -> Result<(String, Option<String>), String> {
    super::ensure_gitattributes(root)?;
    let vault: VaultRepo = super::open(root)?;
    let branch = vault.require_on_branch()?;
    let files = vault.status()?.files;
    let message = subject_message(MIGRATION_SUBJECT, &files, body);
    let mut select = Selection::vault_data(root);
    let drop = |rel: &str| rel.starts_with(".cerbo/");
    select.drop = &drop;
    let commit = vault.commit_selected(&message, author, &select)?;
    Ok((branch, commit.map(|c| c.to_string())))
}

/// A `Cerbo-Trigger: migrate` message with `subject`, `body` and a
/// `Cerbo-File` trailer for each of `files`.
fn subject_message(subject: &str, files: &[super::FileStatus], body: &str) -> String {
    let mut message = Message::commit(Trigger::Migrate, &[], files, &super::AgentJournal::new(), Some(body));
    message.subject = subject.to_string();
    message.render()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_vault_files() {
        assert!(is_old_vault_file(".cerbo/vault.toml"));
        assert!(is_old_vault_file(".cerbo/objects/u/page.md"));
        assert!(is_old_vault_file(".gitignore"));
        assert!(!is_old_vault_file(".cerbo/migrate.toml"));
        assert!(!is_old_vault_file(".cerbo/import-staging/x/page.md"));
        assert!(!is_old_vault_file("cerbo/Index.md"));
        assert!(!is_old_vault_file("notes.txt"));
    }

    #[test]
    fn old_lfs_paths() {
        assert!(is_old_lfs_path(".cerbo/objects/u/photo.png"));
        assert!(is_old_lfs_path(".cerbo/objects/u/sub/photo.png"));
        assert!(is_old_lfs_path(".cerbo/trash/t-u/photo.png"));
        assert!(!is_old_lfs_path(".cerbo/objects/u/page.md"));
        assert!(!is_old_lfs_path(".cerbo/objects/u/meta.ttl"));
        assert!(!is_old_lfs_path(".cerbo/vault.toml"));
        assert!(!is_old_lfs_path("vault/u/photo.png"));
    }
}
