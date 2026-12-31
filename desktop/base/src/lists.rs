use crate::state::{Change, StateHandle};
use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::tree::TreeLayout;
use cerbo_core::view::ViewMeta;
use cerbo_services::daemon::ConnectionState;
use cerbo_services::{ServiceError, ServiceResult, Services};
use std::collections::BTreeMap;

/// What [`Change::Lists`] covers, read in one go.
pub struct Lists {
    pub objects: Vec<ObjectEntry>,
    /// `None` without a daemon: the ones known before stay.
    pub temporary: Option<Vec<ObjectEntry>>,
    pub views: Vec<ViewMeta>,
    pub layout: TreeLayout,
    pub prefixes: BTreeMap<String, String>,
    /// Why the order of the tree could not be read; the vault is usable without.
    pub problem: Option<ServiceError>,
}

impl Lists {
    /// Blocks, but never waits for a daemon to start. A vault whose prefixes
    /// cannot be read is still usable.
    pub fn read(services: &Services, vault: &str) -> ServiceResult<Self> {
        let connected = services.daemon_status().state == ConnectionState::Connected;
        let (layout, problem) = match services.tree_layout(vault) {
            Ok(layout) => (layout, None),
            Err(e) => (TreeLayout::default(), Some(e)),
        };
        Ok(Self {
            temporary: connected.then(|| services.temporary_list(vault).ok()).flatten(),
            objects: services.object_list(vault).or_else(|e| pages(services, vault).map_err(|_| e))?,
            views: services.view_list(vault)?,
            layout,
            problem,
            prefixes: services.prefixes(vault).unwrap_or_default(),
        })
    }

    pub fn apply(self, state: &StateHandle) {
        state.update(Change::Lists, |s| {
            s.objects = self.objects;
            s.objects.sort_by_key(|o| o.title.to_lowercase());
            if let Some(temporary) = self.temporary {
                s.temporary = temporary;
            }
            s.views = self.views;
            s.layout = self.layout;
            s.prefixes = self.prefixes;
            s.lists_loaded = true;
        });
    }
}

/// The pages alone, for when the whole list cannot be read.
fn pages(services: &Services, vault: &str) -> ServiceResult<Vec<ObjectEntry>> {
    let entry = |page: cerbo_core::page::PageMeta| ObjectEntry {
        uuid: page.uuid,
        title: page.title,
        object_type: ObjectType::Note,
        virtual_path: page.virtual_path,
        has_page: true,
        file: None,
    };
    Ok(services.page_list(vault)?.into_iter().map(entry).collect())
}
