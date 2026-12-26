use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct CerboContext {
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
}

/// Vault-scoped context for operations within a specific vault
/// Similar to how Git operates within a repository
#[derive(Debug, Clone)]
pub struct VaultContext {
    pub vault_path: PathBuf,  // The vault root: the directory holding cerbo.toml
    pub global: CerboContext,  // Global config/cache access
}

impl VaultContext {
    /// Create a VaultContext from an explicit vault path. A folder with the
    /// old `.cerbo/` layout is refused with a pointer to `cerbo migrate`.
    pub fn from_path(vault_path: PathBuf) -> Result<Self, String> {
        layout::require_vault(&vault_path)?;
        let global = context::CoreContext::new()?.into();
        Ok(Self { vault_path, global })
    }

    /// Discover vault from current working directory (walks up like Git)
    pub fn from_cwd() -> Result<Self, String> {
        let cwd = std::env::current_dir()
            .map_err(|e| format!("Failed to get current directory: {}", e))?;

        Self::discover_from(&cwd)
    }

    /// Walk up from the given directory to the first folder holding
    /// `cerbo.toml`. A folder with the old layout on the way stops the walk
    /// with a pointer to `cerbo migrate`.
    fn discover_from(start: &std::path::Path) -> Result<Self, String> {
        let mut current = start;

        loop {
            match layout::detect(current) {
                layout::Layout::Flat => return Self::from_path(current.to_path_buf()),
                layout::Layout::Old => return Err(layout::needs_migration_message(current)),
                layout::Layout::None => {}
            }

            match current.parent() {
                Some(parent) => current = parent,
                None => return Err("Not inside a Cerbo vault (no cerbo.toml found). \
                    Run 'cerbo init' or use --vault <path>".to_string()),
            }
        }
    }

    /// The vault's `cerbo.toml`.
    pub fn config_file(&self) -> PathBuf {
        layout::config_file(&self.vault_path)
    }

    /// Get the objects directory path
    pub fn objects_dir(&self) -> PathBuf {
        layout::objects_dir(&self.vault_path)
    }

    /// The vault's trash.
    pub fn trash_dir(&self) -> PathBuf {
        layout::trash_dir(&self.vault_path)
    }

    /// Get path to a specific object
    pub fn object_path(&self, uuid: &str) -> PathBuf {
        layout::object_dir(&self.vault_path, uuid)
    }

    /// The context object calls take for this vault: its `config_dir` is the
    /// vault root, so objects live in `config_dir/vault/`.
    pub fn page_ctx(&self) -> CerboContext {
        CerboContext { config_dir: self.vault_path.clone(), cache_dir: self.global.cache_dir.clone() }
    }
}

impl From<context::CoreContext> for CerboContext {
    fn from(core: context::CoreContext) -> Self {
        Self {
            config_dir: core.config_dir,
            cache_dir: core.cache_dir,
        }
    }
}

pub mod agent;
pub mod agent_mcp;
pub mod agilo;
pub mod canvas;
pub mod canvas_edit;
pub mod canvas_merge;
pub mod cerbo_toml;
pub mod class_pages;
pub mod git;
pub mod layout;
pub mod layout_migration;
pub mod guide;
pub mod host_access;
pub mod http;
pub mod ontology;
pub mod trash;
pub mod temporary;
pub mod storage;
pub mod config;
pub mod context;
pub mod cursor_positions;
pub mod database;
pub mod database_edit;
pub mod daemon_paths;
pub mod fsio;
pub mod annotations;
pub mod app_lock;
pub mod metadata_index;
pub mod links;
pub mod search_history;
pub mod migration;
pub mod memory;
pub mod object;
pub mod page;
pub mod paths;
pub mod prefix_map;
pub mod rdf;
pub mod rpc;
pub mod semantic;
pub mod slug;
pub mod state;
pub mod tree;
pub mod ui_settings;
pub mod vault;
pub mod vault_stats;
pub mod vault_identity;
pub mod view;
pub mod vocabulary;
pub mod vault_import;
pub mod vault_move;
pub mod vault_folder;
pub mod vault_symlink;
pub mod uri;


#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    #[test]
    fn context_paths_come_from_the_layout() {
        let tmp = tempfile::tempdir().unwrap();
        layout::make_test_vault(tmp.path());
        let ctx = VaultContext::from_path(tmp.path().to_path_buf()).unwrap();
        assert_eq!(ctx.config_file(), tmp.path().join("cerbo.toml"));
        assert_eq!(ctx.objects_dir(), tmp.path().join("vault"));
        assert_eq!(ctx.trash_dir(), tmp.path().join("trash"));
        assert_eq!(ctx.object_path("137"), tmp.path().join("vault").join("137"));
        assert_eq!(ctx.page_ctx().config_dir, tmp.path());
    }

    #[test]
    fn discovery_walks_up_to_cerbo_toml() {
        let tmp = tempfile::tempdir().unwrap();
        layout::make_test_vault(tmp.path());
        let deep = tmp.path().join("notes").join("projects");
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(VaultContext::discover_from(&deep).unwrap().vault_path, tmp.path());
    }

    #[test]
    fn old_layout_is_refused_with_a_pointer_to_migrate() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(layout::old::objects_dir(tmp.path())).unwrap();
        std::fs::write(layout::old::vault_file(tmp.path()), "id = \"x\"\n").unwrap();
        let err = VaultContext::from_path(tmp.path().to_path_buf()).unwrap_err();
        assert!(err.contains("cerbo migrate"), "{err}");
        let inside = tmp.path().join("sub");
        std::fs::create_dir_all(&inside).unwrap();
        let err = VaultContext::discover_from(&inside).unwrap_err();
        assert!(err.contains("cerbo migrate"), "{err}");
    }

    #[test]
    fn a_plain_folder_is_not_a_vault() {
        let tmp = tempfile::tempdir().unwrap();
        let err = VaultContext::from_path(tmp.path().to_path_buf()).unwrap_err();
        assert!(err.contains("cerbo.toml"), "{err}");
    }
}
