//! Vaults of the old `.cerbo/` layout.

use crate::{ServiceResult, Services};
use cerbo_core::CerboContext;
use cerbo_core::git::migrate::{self as git_migration, GitMigration, GitMigrationOutcome};
use cerbo_core::layout_migration::{self, MigrationCheck, Outcome};
use cerbo_core::vault;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct MigrationDone {
    pub objects: usize,
    pub trash: usize,
    /// Guide files whose Cerbo block could not be written.
    pub guide_warnings: Vec<String>,
    /// The repository and commits of a migration with git.
    pub git: Option<GitMigration>,
}

impl Services {
    /// What a migration would do; `None` for a vault of the current layout.
    /// Ask before `vault_open`.
    pub fn vault_migration_check(&self, vault: &str) -> ServiceResult<Option<MigrationCheck>> {
        Ok(layout_migration::check(&self.vault_root(vault)?))
    }

    /// Migrate; with `git` the old layout is committed first, in a repository
    /// made for it if there is none. The vault keeps its id and its entry.
    pub fn vault_migrate(&self, vault: &str, git: bool) -> ServiceResult<MigrationDone> {
        let root = self.vault_root(vault)?;
        self.release_vault(vault);
        Ok(migrate(self.context(), vault, &root, git)?)
    }
}

fn migrate(ctx: &CerboContext, vault_id: &str, root: &Path, git: bool) -> Result<MigrationDone, String> {
    // A vault from before vault ids keeps the id it is registered under.
    let id = || vault_id.to_string();
    // Heads the README block the migration writes.
    let name = vault::registered_with_id(ctx, vault_id).ok().flatten().map(|v| v.name);
    let (report, git) = if git {
        let fallback = cerbo_core::git::cerbo_identity(&ctx.config_dir);
        let identity = fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
        match git_migration::migrate_named(&ctx.cache_dir, root, name.as_deref(), id, identity)? {
            GitMigrationOutcome::NothingToMigrate => (None, None),
            GitMigrationOutcome::Migrated { report, git } => (Some(report), Some(git)),
            GitMigrationOutcome::Committed(git) => (None, Some(git)),
        }
    } else {
        match layout_migration::migrate_named(&ctx.cache_dir, root, name.as_deref(), id)? {
            Outcome::NothingToMigrate => (None, None),
            Outcome::Migrated(report) => (Some(report), None),
        }
    };
    Ok(match report {
        Some(r) => MigrationDone { objects: r.objects, trash: r.trash, guide_warnings: r.guide_warnings, git },
        None => MigrationDone { git, ..MigrationDone::default() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::layout::{self, Layout, old};
    use cerbo_core::vault::{Vault, VaultsFile};
    use std::path::PathBuf;
    use tempfile::TempDir;

    const ID: &str = "00000000-0000-4000-8000-000000000137";

    /// A list holding one old-layout vault without `.cerbo/vault.toml`.
    fn registered_old_vault(tmp: &TempDir) -> (CerboContext, PathBuf) {
        let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        let root = tmp.path().join("v");
        let page = old::objects_dir(&root).join("00000000-0000-4000-8000-000000000001");
        std::fs::create_dir_all(&page).unwrap();
        std::fs::write(page.join("page.md"), "# Index\n").unwrap();
        let vaults = vec![Vault { id: ID.into(), name: "Old".into(), path: root.clone(), is_auto: false }];
        vault::save_vaults(&ctx, &VaultsFile { vaults }).unwrap();
        (ctx, root)
    }

    #[test]
    fn check_then_migrate_keeps_the_id() {
        let tmp = TempDir::new().unwrap();
        let (ctx, root) = registered_old_vault(&tmp);
        let check = layout_migration::check(&root).expect("an old vault needs the dialog");
        assert_eq!(check.path, root);
        assert!(check.extra_files.is_empty());

        assert_eq!(migrate(&ctx, ID, &root, false).unwrap().objects, 1);
        assert_eq!(cerbo_core::vault_identity::read(&root).unwrap().as_deref(), Some(ID));
        assert_eq!(layout::detect(&root), Layout::Flat);
        assert!(layout_migration::check(&root).is_none(), "a flat vault opens directly");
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
        let check = layout_migration::check(&root).unwrap();
        assert!(!check.own_repo && !check.shared(), "the dialog offers to create a repository");

        let git = migrate(&ctx, ID, &root, true).unwrap().git.expect("a git migration reports its commits");
        assert!(git.repository_created);
        assert!(git.safety_commit.is_some() && git.migration_commit.is_some());
        let repo = cerbo_core::git::git2::Repository::open(&root).unwrap();
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.summary().unwrap(), Some(git_migration::MIGRATION_SUBJECT));
        assert_eq!(head.parent(0).unwrap().summary().unwrap(), Some(git_migration::SAFETY_SUBJECT));
        assert_eq!(layout::detect(&root), Layout::Flat);
    }

    #[test]
    fn a_failed_migration_changes_nothing() {
        let tmp = TempDir::new().unwrap();
        let (ctx, root) = registered_old_vault(&tmp);
        std::fs::create_dir_all(root.join("vault/mine")).unwrap();
        let err = migrate(&ctx, ID, &root, false).unwrap_err();
        assert!(err.contains("vault/"), "{err}");
        assert_eq!(layout::detect(&root), Layout::Old);
        assert!(!old::migrate_file(&root).exists());
    }
}
