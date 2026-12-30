//! A vault in a temporary folder.
#![allow(dead_code, clippy::disallowed_methods)]

use std::path::PathBuf;
use std::time::SystemTime;

use cerbo_core::{CerboContext, VaultContext, page};

pub struct TestVault {
    dir: tempfile::TempDir,
    ctx: CerboContext,
}

impl TestVault {
    pub fn new() -> TestVault {
        own_xdg_dirs();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("test.cerbo");
        cerbo_core::vault::vault_init(&dir.path().join("cache"), &root, false).unwrap();
        let ctx = VaultContext::from_path(root).unwrap().page_ctx();
        TestVault { dir, ctx }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.path().join("test.cerbo")
    }

    pub fn page(&self, title: &str, text: &str) -> String {
        let uuid = page::page_create(&self.ctx, title.into()).unwrap();
        self.write(&uuid, text);
        uuid
    }

    fn file(&self, uuid: &str) -> PathBuf {
        self.path().join("vault").join(uuid).join("page.md")
    }

    pub fn write(&self, uuid: &str, text: &str) {
        std::fs::write(self.file(uuid), text).unwrap();
    }

    pub fn read(&self, uuid: &str) -> String {
        std::fs::read_to_string(self.file(uuid)).unwrap()
    }

    pub fn modified(&self, uuid: &str) -> SystemTime {
        std::fs::metadata(self.file(uuid))
            .unwrap()
            .modified()
            .unwrap()
    }

    /// Store the order of the root's children.
    pub fn store_order(&self, order: &[&str]) {
        let order: Vec<String> = order.iter().map(|s| s.to_string()).collect();
        cerbo_core::tree::folder_set_order(&self.ctx, "", order).unwrap();
    }
}

/// Keep the tests out of the user's own Cerbo settings and index.
fn own_xdg_dirs() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let dir = std::env::temp_dir().join(format!("cerbruno-tests-{}", std::process::id()));
        // SAFETY: every test makes its vault first, and the others wait here
        // before they start a thread or read the environment.
        unsafe {
            std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
            std::env::set_var("XDG_CACHE_HOME", dir.join("cache"));
        }
    });
}
