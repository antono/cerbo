//! A vault seen from outside the app, as another program sees it.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use cerbo_core::vault::Vault;
use cerbo_core::{CerboContext, layout, page, tree};

pub struct TestVault {
    vault: Vault,
    ctx: CerboContext,
}

impl TestVault {
    pub(crate) fn new(vault: Vault, cache_dir: PathBuf) -> TestVault {
        let ctx = CerboContext {
            config_dir: vault.path.clone(),
            cache_dir,
        };
        TestVault { vault, ctx }
    }

    pub fn entry(&self) -> &Vault {
        &self.vault
    }

    pub fn path(&self) -> &Path {
        &self.vault.path
    }

    /// For calls into `core` the kit has no word for.
    pub fn ctx(&self) -> &CerboContext {
        &self.ctx
    }

    /// A new page; returns its uuid.
    pub fn page(&self, title: &str, text: &str) -> String {
        let uuid = page::page_create(&self.ctx, title.into()).expect("a new page");
        self.write(&uuid, text);
        uuid
    }

    /// The folder of the object `uuid`.
    pub fn object(&self, uuid: &str) -> PathBuf {
        layout::object_dir(self.path(), uuid)
    }

    fn file(&self, uuid: &str) -> PathBuf {
        self.object(uuid).join(layout::PAGE_FILE)
    }

    pub fn write(&self, uuid: &str, text: &str) {
        std::fs::write(self.file(uuid), text).expect("a written page");
    }

    pub fn read(&self, uuid: &str) -> String {
        std::fs::read_to_string(self.file(uuid)).expect("a page")
    }

    pub fn modified(&self, uuid: &str) -> SystemTime {
        std::fs::metadata(self.file(uuid))
            .and_then(|m| m.modified())
            .expect("a page")
    }

    /// Store the order of the children of the root.
    pub fn store_order(&self, order: &[&str]) {
        let order = order.iter().map(|s| s.to_string()).collect();
        tree::folder_set_order(&self.ctx, "", order).expect("a stored order");
    }
}
