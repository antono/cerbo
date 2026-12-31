//! Temporary objects an agent made outside the vault. The daemon owns the list,
//! so these calls go to it through `Services::call`.

use crate::{ServiceResult, Services};
use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::rpc::Call;
use serde::Deserialize;

/// [`ObjectEntry`] as the daemon sends it; core's own type is not read back.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SentEntry {
    uuid: String,
    title: String,
    object_type: ObjectType,
    virtual_path: Option<String>,
    has_page: bool,
    file: Option<String>,
}

impl From<SentEntry> for ObjectEntry {
    fn from(e: SentEntry) -> Self {
        let SentEntry { uuid, title, object_type, virtual_path, has_page, file } = e;
        Self { uuid, title, object_type, virtual_path, has_page, file }
    }
}

impl Services {
    /// A vault's temporary objects, oldest first.
    pub fn temporary_list(&self, vault: &str) -> ServiceResult<Vec<ObjectEntry>> {
        let list: Vec<SentEntry> = self.call_as(Call::TemporaryList { vault: vault.into() })?;
        Ok(list.into_iter().map(ObjectEntry::from).collect())
    }

    /// Make it an object of the vault, with the same uuid.
    pub fn temporary_save(&self, vault: &str, uuid: &str) -> ServiceResult<()> {
        self.call(Call::TemporarySave { vault: vault.into(), object: uuid.into() }).map(drop)
    }

    /// Delete it at once.
    pub fn temporary_discard(&self, vault: &str, uuid: &str) -> ServiceResult<()> {
        self.call(Call::TemporaryDiscard { vault: vault.into(), object: uuid.into() }).map(drop)
    }

    /// Whether `uuid` was a temporary object that is gone now.
    pub fn temporary_gone(&self, uuid: &str) -> ServiceResult<bool> {
        Ok(cerbo_core::temporary::was_temporary(&self.context().cache_dir, uuid))
    }

    /// Delete the temporary objects of every vault: at start and at quit.
    pub fn temporary_clear(&self) -> ServiceResult<()> {
        Ok(cerbo_core::temporary::clear(&self.context().cache_dir)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_daemons_entries_are_read_as_core_writes_them() {
        let entry = ObjectEntry {
            uuid: "00000000-0000-4000-8000-000000000137".into(),
            title: "Q4 report".into(),
            object_type: ObjectType::Database,
            virtual_path: Some("Work".into()),
            has_page: false,
            file: None,
        };
        let sent: SentEntry = serde_json::from_value(serde_json::to_value(&entry).unwrap()).unwrap();
        assert_eq!(ObjectEntry::from(sent), entry);
    }
}
