//! An open vault: reading and saving its pages, through `cerbo-core`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use cerbo_core::cerbo_toml::CerboToml;
use cerbo_core::layout::{self, Layout};
use cerbo_core::layout_migration::{self, MigrationCheck};
use cerbo_core::object::{self, ObjectEntry, object_list};
use cerbo_core::vault::Vault;
use cerbo_core::vault_import::finish_interrupted_import;
use cerbo_core::{CerboContext, VaultContext, git, guide, ontology, page, temporary, vault_folder};
use notify::RecommendedWatcher;

use crate::{Backend, Notice, lock, watch};

pub struct VaultSession {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
    dirs: CerboContext,
    /// Texts of ours that are on disk although their save failed later on.
    half_saved: Mutex<HashMap<String, String>>,
    /// Watches as long as it is here.
    _watcher: Option<RecommendedWatcher>,
}

/// What became of a save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    /// The page on disk holds the text.
    Yes,
    /// Another program changed the page meanwhile; nothing was written.
    ChangedElsewhere,
}

/// What must be asked before a vault opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    Ready,
    /// The folder's name must end in `.cerbo`.
    RenameFolder(FolderRename),
    /// The vault has the old layout.
    Migrate(Box<MigrationCheck>),
    /// The vault is a submodule without its data.
    NotFetched(NotFetched),
    Refused(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRename {
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotFetched {
    pub path: PathBuf,
    /// The code project the vault is a submodule of.
    pub project: PathBuf,
}

/// The objects of a vault and the temporary ones beside it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectList {
    pub vault: Vec<ObjectEntry>,
    pub temporary: Vec<ObjectEntry>,
}

pub(crate) fn gate(dirs: &CerboContext, vault: &Vault) -> Gate {
    let root = &vault.path;
    let layout = layout::detect(root);
    // Everything that reads this file would fail, and the vault look empty.
    if layout == Layout::Flat
        && let Err(e) = CerboToml::read(root)
    {
        return Gate::Refused(e);
    }
    match layout {
        Layout::Old => match layout_migration::check(root) {
            Some(check) => Gate::Migrate(Box::new(check)),
            None => Gate::Refused(layout::needs_migration_message(root)),
        },
        Layout::None => match git::detect(root) {
            Ok(git::GitState::UninitialisedSubmodule { outer, .. }) => {
                Gate::NotFetched(NotFetched {
                    path: root.clone(),
                    project: outer,
                })
            }
            _ => Gate::Refused(match layout::require_vault(root) {
                Err(e) => e,
                Ok(()) => format!("{} is not a vault", root.display()),
            }),
        },
        // Only a registered vault is renamed: the registry holds its folder.
        Layout::Flat
            if vault_folder::require(root, Some(&vault.name)).is_err()
                && cerbo_core::vault::get_vault_path(dirs, &vault.id).as_ref() == Some(root) =>
        {
            match vault_folder::suggested_path(root, Some(&vault.name)) {
                Ok(to) => Gate::RenameFolder(FolderRename {
                    from: root.clone(),
                    to,
                }),
                Err(e) => Gate::Refused(e),
            }
        }
        Layout::Flat => Gate::Ready,
    }
}

/// Changes that older versions of Cerbo, or a run cut short, left to do.
/// Returns what could not be done; the vault opens all the same.
fn bring_up_to_date(vault: &VaultContext) -> Vec<String> {
    let ctx = vault.page_ctx();
    let mut warnings = Vec::from_iter(guide::refresh_on_open(&vault.vault_path));
    match layout_migration::move_flat_tree_file(&ctx) {
        Ok(warning) => warnings.extend(warning),
        Err(e) => warnings.push(e),
    }
    warnings.extend(ontology::migrate_storage(&ctx));
    match finish_interrupted_import(vault) {
        Ok(0) => {}
        Ok(n) => warnings.push(format!(
            "An import was interrupted. What it left was moved to the trash (objects: {n})."
        )),
        Err(e) => warnings.push(format!("An interrupted import could not be undone: {e}")),
    }
    warnings
}

impl VaultSession {
    pub(crate) fn open(backend: &Backend, vault: &Vault) -> Result<VaultSession, String> {
        Self::open_with(backend, vault, watch::Timing::default())
    }

    pub(crate) fn open_with(
        backend: &Backend,
        vault: &Vault,
        timing: watch::Timing,
    ) -> Result<VaultSession, String> {
        // First of all: the steps below would make a flat vault of an old one,
        // and its objects could not be found any more.
        layout::require_vault(&vault.path)?;
        let ctx = VaultContext {
            vault_path: vault.path.clone(),
            global: backend.dirs().clone(),
        };
        let mut warnings = bring_up_to_date(&ctx);
        let watcher = watch::start(backend, &vault.id, ctx, timing);
        let watcher = watcher.map_err(|e| {
            warnings.push(format!(
                "Changes that other programs make in {} will not show by themselves: {e}",
                vault.name
            ));
        });
        if !warnings.is_empty() {
            backend.notify(Notice::Warnings(warnings));
        }
        Ok(VaultSession {
            id: vault.id.clone(),
            name: vault.name.clone(),
            root: vault.path.clone(),
            dirs: backend.dirs().clone(),
            half_saved: Mutex::default(),
            _watcher: watcher.ok(),
        })
    }

    /// What the object functions of `core` take to work on this vault.
    pub fn ctx(&self) -> CerboContext {
        CerboContext {
            config_dir: self.root.clone(),
            cache_dir: self.dirs.cache_dir.clone(),
        }
    }

    fn temporary_ctx(&self) -> CerboContext {
        CerboContext {
            config_dir: temporary::root(&self.dirs.cache_dir, &self.id),
            cache_dir: self.dirs.cache_dir.clone(),
        }
    }

    /// [`Self::ctx`] for the object `uuid`: the vault's temporary store when
    /// that holds the object.
    pub fn ctx_for(&self, uuid: &str) -> CerboContext {
        let temporary = self.temporary_ctx();
        if temporary::holds(&temporary, uuid) {
            temporary
        } else {
            self.ctx()
        }
    }

    /// What the index functions of `core` take.
    pub fn index_ctx(&self) -> VaultContext {
        VaultContext {
            vault_path: self.root.clone(),
            global: self.dirs.clone(),
        }
    }

    pub fn objects(&self) -> Result<ObjectList, String> {
        Ok(ObjectList {
            vault: object_list(&self.ctx())?,
            temporary: temporary::list(&self.temporary_ctx())?,
        })
    }

    pub fn read(&self, uuid: &str) -> Result<String, String> {
        page::page_read(&self.ctx_for(uuid), uuid.to_owned())
    }

    /// The file of an attachment, or why it cannot be shown.
    pub fn attachment_file(&self, uuid: &str) -> Result<PathBuf, String> {
        let ctx = self.ctx_for(uuid);
        if let Some(why) = object::not_downloaded_error(&ctx, uuid) {
            return Err(why);
        }
        let file = object::attachment_file_path(&ctx, uuid)?;
        if file.is_file() {
            Ok(file)
        } else {
            let name = file.file_name().unwrap_or_default().display();
            Err(format!("{name} has no file."))
        }
    }

    /// Save `text`, unless the page on disk is no longer `base`, the text it
    /// had when it was last read or saved. An unchanged text is not written.
    pub fn save(&self, uuid: &str, text: &str, base: &str) -> Result<Saved, String> {
        let on_disk = self.read(uuid)?;
        if on_disk != text {
            let ours = lock(&self.half_saved).get(uuid) == Some(&on_disk);
            if on_disk != base && !ours {
                return Ok(Saved::ChangedElsewhere);
            }
            self.write(uuid, text)?;
        }
        lock(&self.half_saved).remove(uuid);
        Ok(Saved::Yes)
    }

    /// Save `text` over whatever is on disk: the person chose their own text.
    pub fn overwrite(&self, uuid: &str, text: &str) -> Result<Saved, String> {
        self.write(uuid, text)?;
        lock(&self.half_saved).remove(uuid);
        Ok(Saved::Yes)
    }

    fn write(&self, uuid: &str, text: &str) -> Result<(), String> {
        let result = page::page_write(&self.ctx_for(uuid), uuid.to_owned(), text.to_owned());
        if result.is_err() && self.read(uuid).is_ok_and(|now| now == text) {
            // page.md is written before the files derived from it, so the next
            // save must not take our own text for someone else's.
            lock(&self.half_saved).insert(uuid.to_owned(), text.to_owned());
        }
        result.map(|_| ())
    }
}
