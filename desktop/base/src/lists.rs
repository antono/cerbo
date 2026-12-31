use crate::state::{Change, StateHandle};
use cerbo_core::object::ObjectEntry;
use cerbo_core::tree::TreeLayout;
use cerbo_core::view::ViewMeta;
use cerbo_services::daemon::ConnectionState;
use cerbo_services::{ServiceResult, Services};
use std::collections::BTreeMap;

/// What [`Change::Lists`] covers, read in one go.
pub struct Lists {
    pub objects: Vec<ObjectEntry>,
    /// `None` without a daemon: the ones known before stay.
    pub temporary: Option<Vec<ObjectEntry>>,
    pub views: Vec<ViewMeta>,
    pub layout: TreeLayout,
    pub prefixes: BTreeMap<String, String>,
}

impl Lists {
    /// Blocks, but never waits for a daemon to start. A vault whose prefixes
    /// cannot be read is still usable.
    pub fn read(services: &Services, vault: &str) -> ServiceResult<Self> {
        let connected = services.daemon_status().state == ConnectionState::Connected;
        Ok(Self {
            temporary: connected.then(|| services.temporary_list(vault).ok()).flatten(),
            objects: services.object_list(vault)?,
            views: services.view_list(vault)?,
            layout: services.tree_layout(vault)?,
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
