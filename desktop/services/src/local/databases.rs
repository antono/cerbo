//! Database objects.

use crate::{ServiceResult, Services};
use cerbo_core::database::{self, Database};
use cerbo_core::database_edit::{self, DatabaseEdit, EditResult};

impl Services {
    /// The database with all its tables.
    pub fn database_read(&self, vault: &str, uuid: &str) -> ServiceResult<Database> {
        Ok(database::database_read(&self.object_ctx(vault, uuid)?, uuid)?)
    }

    /// Apply one edit.
    pub fn database_edit(&self, vault: &str, uuid: &str, edit: DatabaseEdit) -> ServiceResult<EditResult> {
        let ctx = self.object_ctx(vault, uuid)?;
        self.changing(|| database_edit::database_edit(&ctx, uuid, edit))
    }
}
