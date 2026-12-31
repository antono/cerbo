//! Vaults for tests: copies in the test's own directory, changed with
//! `cerbo-core` before the app starts or while it runs (as another program
//! would change them).

use cerbo_core::CerboContext;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";
pub const VAULT_NAME: &str = "E2E Vault";
pub const VAULT_DIR: &str = "vault.cerbo";
/// The one page of `test-vault.cerbo`.
pub const TEST_PAGE: &str = "ba079793-b2ff-4ca6-ba88-8764ce6668c3";

/// The repository's root.
pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("the repository")
}

/// Copy a folder with everything in it.
pub fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// What `cerbo-core` needs to read or change the objects of a vault folder.
/// `root` is the test's root.
pub fn vault_ctx(root: &Path, vault: &Path) -> CerboContext {
    CerboContext { config_dir: vault.into(), cache_dir: root.join("cache").join("cerbo") }
}

/// Add a page and answer its uuid. `folder` is its virtual path.
pub fn add_page(root: &Path, vault: &Path, title: &str, folder: Option<&str>, text: &str) -> String {
    let ctx = vault_ctx(root, vault);
    let uuid = cerbo_core::page::page_create_with_metadata(&ctx, title.into(), None, folder.map(Into::into)).unwrap();
    cerbo_core::page::page_write(&ctx, uuid.clone(), text.into()).unwrap();
    uuid
}

/// Run git on a folder without the person's own git config.
pub fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=E2E", "-c", "user.email=e2e@example.com", "-c", "protocol.file.allow=always"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .status()
        .expect("git");
    assert!(status.success(), "git {args:?} in {}", dir.display());
}

/// Make a folder a repository on `main` with everything committed.
pub fn commit_all(dir: &Path) {
    git(dir, &["init", "--quiet", "--initial-branch=main"]);
    git(dir, &["add", "--all"]);
    git(dir, &["commit", "--quiet", "--message=vault"]);
}
