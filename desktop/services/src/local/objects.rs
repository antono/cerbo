//! Objects of every type, folders and the trash.

use crate::{ServiceResult, Services};
use cerbo_core::object::{self, ObjectEntry, ObjectType, ObjectTypeInfo};
use cerbo_core::page::{self, FolderRenameReport};
use cerbo_core::tree::{self, TreeLayout};
use cerbo_core::vault::VaultObject;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TrashEntry {
    pub uuid: String,
    /// The type as git names it: `page`, `database`, ...
    pub kind: String,
    pub title: String,
    /// `YYYYMMDDTHHMMSS.ffffffZ`.
    pub deleted: String,
    /// The entry's folder name, unique in the trash.
    pub entry: String,
}

/// Core's table of object types (label, icon, what each can do).
pub fn object_types() -> Vec<ObjectTypeInfo> {
    cerbo_core::object::ObjectType::table()
}

impl Services {
    /// Every object of the vault that the tree can show: all but the views.
    pub fn object_list(&self, vault: &str) -> ServiceResult<Vec<ObjectEntry>> {
        Ok(object::tree_objects(&self.vault_ctx(vault)?)?)
    }

    /// What pages link to: every object with its type, the file of an
    /// attachment and whether it was downloaded (`cerbo_ui_markdown::Context`).
    pub fn vault_objects(&self, vault: &str) -> ServiceResult<Vec<VaultObject>> {
        Ok(cerbo_core::vault::list_vault_objects(self.context(), &self.vault_root(vault)?)?)
    }

    /// A new object of any type the New menu offers; answers its uuid.
    pub fn object_create(
        &self,
        vault: &str,
        object_type: ObjectType,
        title: &str,
        folder: Option<&str>,
    ) -> ServiceResult<String> {
        let ctx = self.vault_ctx(vault)?;
        let index = self.index_ctx(vault)?;
        let _turn = self.local.gate.hold();
        self.changing(|| {
            let run = super::views::queries(&index);
            object::object_create_typed(&ctx, object_type, title, folder.map(str::to_string), &run)
        })
    }

    /// Change the title; a vault or a temporary object.
    pub fn object_rename(&self, vault: &str, uuid: &str, title: &str) -> ServiceResult<()> {
        let ctx = self.object_ctx(vault, uuid)?;
        self.changing(|| object::object_rename(&ctx, uuid, title))
    }

    /// Move to a folder; `None` is the top.
    pub fn object_move(&self, vault: &str, uuid: &str, folder: Option<&str>) -> ServiceResult<()> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| object::object_move(&ctx, uuid, folder.map(str::to_string)))
    }

    /// Move to the trash.
    pub fn object_delete(&self, vault: &str, uuid: &str) -> ServiceResult<()> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| object::object_delete(&ctx, uuid))
    }

    /// Folders and the order of their entries.
    pub fn tree_layout(&self, vault: &str) -> ServiceResult<TreeLayout> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| tree::tree_layout(&ctx))
    }

    /// Add an empty folder.
    pub fn folder_create(&self, vault: &str, path: &str) -> ServiceResult<()> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| tree::folder_create(&ctx, path))
    }

    /// Remove an empty folder.
    pub fn folder_delete(&self, vault: &str, path: &str) -> ServiceResult<()> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| tree::folder_delete(&ctx, path))
    }

    /// Rename or move a folder with everything in it.
    pub fn folder_rename(&self, vault: &str, from: &str, to: &str) -> ServiceResult<FolderRenameReport> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| page::folder_rename(&ctx, from, to))
    }

    /// Set the order of a folder's entries; answers the order kept.
    pub fn folder_set_order(&self, vault: &str, parent: &str, entries: Vec<String>) -> ServiceResult<Vec<String>> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| tree::folder_set_order(&ctx, parent, entries))
    }

    /// The trash, newest first.
    pub fn trash_list(&self, vault: &str) -> ServiceResult<Vec<TrashEntry>> {
        let list = cerbo_core::trash::list(&self.vault_ctx(vault)?)?;
        Ok(serde_json::from_value(list).map_err(|e| format!("trash_list: {e}"))?)
    }

    /// Bring the newest trash entry of an object back; answers its title.
    pub fn trash_restore(&self, vault: &str, uuid: &str) -> ServiceResult<String> {
        let ctx = self.vault_ctx(vault)?;
        let restored = self.changing(|| cerbo_core::trash::restore(&ctx, uuid))?;
        Ok(restored["title"].as_str().unwrap_or_default().to_string())
    }
}
