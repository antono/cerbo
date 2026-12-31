//! The vault list, the open vault, vault info and the vault folder.

use super::opener::open_path;
use crate::{ServiceError, ServiceResult, Services};
use cerbo_core::git::GitState;
use cerbo_core::layout::{self, Layout};
use cerbo_core::rpc::CODE_UNKNOWN_VAULT;
use cerbo_core::vault::{self, Vault, VaultsFile};
use cerbo_core::vault_stats::VaultStats;
use cerbo_core::{page, state};
use std::path::{Path, PathBuf};

/// A registered vault whose data is not fetched: an uninitialised submodule
/// of a code project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotFetched {
    /// The vault folder, empty.
    pub path: PathBuf,
    /// The code project it is a submodule of.
    pub project: PathBuf,
}

impl Services {
    /// Every vault of the list.
    pub fn vault_list(&self) -> ServiceResult<VaultsFile> {
        Ok(vault::vault_list(self.context())?)
    }

    /// The vault to open at start: the one that was open last, if it is still
    /// on the list, else the first whose folder exists.
    pub fn vault_active(&self) -> ServiceResult<Option<String>> {
        let vaults = self.vault_list()?.vaults;
        let last = state::load_state(self.context())?.active_vault_id;
        Ok(last.filter(|id| vaults.iter().any(|v| v.id == *id)).or_else(|| {
            let found = vaults.into_iter().find(|v| !vault::is_missing(v));
            found.map(|v| v.id)
        }))
    }

    /// The ids of the vaults whose folder is gone.
    pub fn vault_missing(&self) -> ServiceResult<Vec<String>> {
        Ok(vault::missing_vaults(self.context())?.into_iter().map(|v| v.id).collect())
    }

    /// Register an existing vault folder.
    pub fn vault_add(&self, name: &str, path: &Path) -> ServiceResult<Vault> {
        let path = path.to_str().ok_or("the folder's path is not valid UTF-8")?;
        self.changing(|| vault::vault_add(self.context(), name.into(), path.into()))
    }

    /// Take a vault off the list; its files stay. The open one is closed.
    pub fn vault_remove(&self, vault: &str) -> ServiceResult<()> {
        vault::vault_remove(self.context(), vault.into())?;
        self.release_vault(vault);
        Ok(())
    }

    /// Take every vault off the list whose folder is gone.
    pub fn vault_remove_missing(&self) -> ServiceResult<Vec<Vault>> {
        Ok(vault::vault_remove_missing(self.context())?)
    }

    /// Point the list at the folder a vault was moved to.
    pub fn vault_relocate(&self, vault: &str, path: &Path) -> ServiceResult<()> {
        let path = path.to_str().ok_or("the folder's path is not valid UTF-8")?;
        vault::vault_relocate(self.context(), vault.into(), path.into())?;
        self.release_vault(vault);
        Ok(())
    }

    /// Open a vault: remember it as active, start its watcher and its index.
    /// The one before is closed. `IndexReady` or `IndexFailed` follows. A vault
    /// that cannot open leaves the one before open.
    pub fn vault_open(&self, vault: &str) -> ServiceResult<()> {
        let vault_ctx = self
            .index_ctx(vault)
            .map_err(|_| ServiceError::new(CODE_UNKNOWN_VAULT, format!("vault_open: vault not found: {vault}")))?;
        let root = vault_ctx.vault_path.clone();
        // A vault of the old layout stays as it is until it is migrated:
        // watching it would create `vault/` in it and hide its objects.
        layout::require_vault(&root)?;

        // What an earlier Cerbo or an interrupted import left. None of it
        // keeps the vault from opening.
        let page_ctx = vault_ctx.page_ctx();
        let mut warnings: Vec<String> = cerbo_core::guide::refresh_on_open(&root).into_iter().collect();
        match cerbo_core::layout_migration::move_flat_tree_file(&page_ctx) {
            Ok(warning) => warnings.extend(warning),
            Err(e) => warnings.push(e),
        }
        warnings.extend(cerbo_core::ontology::migrate_storage(&page_ctx));
        match cerbo_core::vault_import::finish_interrupted_import(&vault_ctx) {
            Ok(0) => {}
            Ok(n) => eprintln!("Took back {n} objects left by an interrupted import into {}", root.display()),
            Err(e) => {
                warnings.push(format!("could not clean up an interrupted import into {}: {e}", root.display()));
            }
        }
        for warning in warnings {
            eprintln!("Warning: {warning}");
        }

        self.watch(vault)?;
        // Not core's `vault_set_active`, which refuses a vault that was found
        // by itself (`is_auto`) and so forgets it at the next start.
        let id = vault.to_string();
        Ok(state::update(self.context(), |st| {
            let changed = st.active_vault_id.as_ref() != Some(&id);
            st.active_vault_id = Some(id);
            Ok(((), changed))
        })?)
    }

    /// Remember the object that is open, for the next start.
    pub fn vault_set_last_object(&self, vault: &str, uuid: Option<&str>) -> ServiceResult<()> {
        self.vault_root(vault)?;
        Ok(state::update(self.context(), |st| {
            st.vault_states.entry(vault.into()).or_default().last_open_page = uuid.map(str::to_string);
            Ok(((), true))
        })?)
    }

    /// The object that was open last, if it still exists.
    pub fn vault_last_object(&self, vault: &str) -> ServiceResult<Option<String>> {
        let objects = layout::objects_dir(&self.vault_root(vault)?);
        let last = state::load_state(self.context())?.vault_states.remove(vault).and_then(|s| s.last_open_page);
        Ok(last.filter(|uuid| uuid::Uuid::try_parse(uuid).is_ok() && objects.join(uuid).is_dir()))
    }

    /// The object to show when the vault opens: the one that was open last,
    /// else the page titled "Index", else the first page. An empty vault gets
    /// its "Index" page.
    pub fn vault_start_object(&self, vault: &str) -> ServiceResult<String> {
        if let Some(last) = self.vault_last_object(vault)? {
            return Ok(last);
        }
        let pages = self.page_list(vault)?;
        match pages.iter().find(|p| p.title == "Index").or_else(|| pages.first()) {
            Some(page) => Ok(page.uuid.clone()),
            None => {
                let ctx = self.vault_ctx(vault)?;
                self.changing(|| page::page_create(&ctx, "Index".into()))
            }
        }
    }

    /// Sizes, object counts and git facts (Vault info). Walks the whole folder.
    pub fn vault_info(&self, vault: &str) -> ServiceResult<VaultStats> {
        Ok(cerbo_core::vault_stats::vault_stats(self.context(), &self.vault_root(vault)?)?)
    }

    /// Show the vault's folder in the file manager.
    pub fn vault_show_folder(&self, vault: &str) -> ServiceResult<()> {
        Ok(open_path(&self.vault_root(vault)?)?)
    }

    /// Whether the vault's data is not fetched yet (an uninitialised
    /// submodule). Ask before `vault_open`.
    pub fn vault_fetch_check(&self, vault: &str) -> ServiceResult<Option<NotFetched>> {
        Ok(fetch_check(&self.vault_root(vault)?))
    }
}

fn fetch_check(root: &Path) -> Option<NotFetched> {
    // A folder with a vault in it is opened as one, whatever git says.
    if layout::detect(root) != Layout::None {
        return None;
    }
    match cerbo_core::git::detect(root) {
        Ok(GitState::UninitialisedSubmodule { outer, .. }) => {
            Some(NotFetched { path: root.to_path_buf(), project: outer })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::CerboContext;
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
        cerbo_core::git::init(&src, None, &Signature::now("T", "t@example.com").unwrap()).unwrap();
        let bare = tmp.path().join("vault.git");
        git2::build::RepoBuilder::new().bare(true).clone(src.to_str().unwrap(), &bare).unwrap();
        let project = tmp.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("main.rs"), "fn main() {}\n").unwrap();
        let repo = Repository::init(&project).unwrap();
        commit_all(&repo, "start");
        let mut sub = repo.submodule(bare.to_str().unwrap(), Path::new("notes"), true).unwrap();
        sub.clone(None).unwrap();
        sub.add_finalize().unwrap();
        commit_all(&repo, "notes");
        let clone = tmp.path().join("clone");
        Repository::clone(project.to_str().unwrap(), &clone).unwrap();
        let root = clone.join("notes");
        std::fs::create_dir_all(&root).unwrap();

        let check = fetch_check(&root).expect("not fetched");
        assert_eq!(check.path, root);
        assert_eq!(check.project.canonicalize().unwrap(), clone.canonicalize().unwrap());
        assert!(layout::require_vault(&root).unwrap_err().contains("not fetched"));
        assert!(std::fs::read_dir(&root).unwrap().next().is_none(), "nothing is written into it");

        cerbo_core::git::init_submodule(&root, None).unwrap();
        assert_eq!(fetch_check(&root), None);
        assert_eq!(fetch_check(&src), None, "a plain vault opens directly");
    }
}
