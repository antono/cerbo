//! What happens before the first vault opens, and when the app quits.
#![allow(clippy::disallowed_methods)] // The tests write as another program would.

mod common;

use std::process::{Child, Command};
use std::time::Duration;

use cerbo_core::app_lock::{AppLock, lock_path};
use cerbo_core::{layout, page, storage, temporary, vault};
use cerbruno_backend::Backend;
use cerbruno_testkit::{TestHome, TestVault, covers};
use common::until;

fn started(home: &TestHome) -> Backend {
    let backend = home.backend();
    assert!(backend.finish_files(Duration::from_secs(20)));
    backend
}

fn temporary_page(home: &TestHome, vault: &TestVault) -> String {
    let store = temporary::ctx(&home.dirs().cache_dir, &vault.entry().id).unwrap();
    page::page_create(&store, "Report".into()).unwrap()
}

fn temporaries(home: &TestHome, vault: &TestVault) -> usize {
    let store = temporary::ctx(&home.dirs().cache_dir, &vault.entry().id).unwrap();
    temporary::list(&store).unwrap().len()
}

/// Another app: a process with the shared app lock.
struct OtherApp(Child);

impl OtherApp {
    fn start(home: &TestHome) -> OtherApp {
        let cache = &home.dirs().cache_dir;
        let mut flock = Command::new("flock");
        flock.args(["--shared", "--no-fork"]).arg(lock_path(cache));
        let app = OtherApp(flock.args(["sleep", "137"]).spawn().unwrap());
        until("the other app runs", || {
            AppLock::try_exclusive(cache).unwrap().is_none()
        });
        app
    }
}

impl Drop for OtherApp {
    fn drop(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

#[test]
fn temporary_objects_of_a_killed_app_go_at_start_and_ours_at_the_end() {
    covers!("shell-183");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let left = temporary_page(&home, &vault);
    let backend = started(&home);
    assert_eq!(temporaries(&home, &vault), 0);
    // A link to it can say that it is gone, not just unknown.
    assert!(temporary::was_temporary(&home.dirs().cache_dir, &left));

    temporary_page(&home, &vault);
    backend.quit().unwrap();
    assert_eq!(temporaries(&home, &vault), 0);
}

/// The daemon holds the app lock like an app and outlives them all.
#[test]
fn a_running_daemon_does_not_keep_temporary_objects() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    home.daemon();
    temporary_page(&home, &vault);
    let backend = started(&home);
    assert_eq!(temporaries(&home, &vault), 0);
    temporary_page(&home, &vault);
    backend.quit().unwrap();
    assert_eq!(temporaries(&home, &vault), 0);
}

#[test]
fn temporary_objects_stay_while_another_app_shows_them() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    temporary_page(&home, &vault);
    let other = OtherApp::start(&home);
    let backend = started(&home);
    assert_eq!(temporaries(&home, &vault), 1);
    backend.quit().unwrap();
    assert_eq!(temporaries(&home, &vault), 1);
    drop(other);
    backend.quit().unwrap();
    assert_eq!(temporaries(&home, &vault), 0);
}

#[test]
fn the_app_keeps_rewrites_of_vaults_away_while_it_runs() {
    covers!("shell-183");
    let home = TestHome::new();
    let cache = home.dirs().cache_dir.clone();
    let backend = started(&home);
    assert!(AppLock::try_exclusive(&cache).unwrap().is_none());
    drop(backend);
    until("the lock is free", || {
        AppLock::try_exclusive(&cache).unwrap().is_some()
    });
}

#[test]
fn a_vault_folder_named_by_its_id_gets_the_name_of_the_vault() {
    covers!("shell-183");
    let home = TestHome::new();
    let mut entry = home.vault("notes").entry().clone();
    let stored = storage::storage_dir(home.dirs()).unwrap();
    let by_id = stored.join(&entry.id);
    std::fs::rename(&entry.path, &by_id).unwrap();
    entry.path = by_id;
    let id = entry.id.clone();
    let mut list = vault::load_vaults(home.dirs()).unwrap();
    list.vaults = vec![entry];
    vault::save_vaults(home.dirs(), &list).unwrap();

    started(&home);
    let path = vault::get_vault_path(home.dirs(), &id).unwrap();
    assert_eq!(path.file_name().unwrap(), "notes.cerbo");
    assert!(layout::is_vault(&path));
}
