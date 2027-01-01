//! Changes that somebody else makes in an open vault.
#![allow(clippy::disallowed_methods)] // The tests write as another program would.

mod common;

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use cerbo_core::object::{object_delete, object_move};
use cerbo_core::page;
use cerbruno_backend::{Backend, Notice, Saved, VaultSession};
use cerbruno_testkit::{TestHome, TestVault};
use common::{all_notices, notice};

fn open(home: &TestHome, vault: &TestVault) -> (Backend, VaultSession) {
    let backend = home.backend();
    let session = backend.open(vault.entry()).unwrap();
    (backend, session)
}

fn lists(vault: &TestVault) -> Notice {
    let vault = vault.entry().id.clone();
    Notice::ObjectsChanged { vault }
}

fn files(vault: &TestVault, uuids: &[&str]) -> Notice {
    Notice::FilesChanged {
        vault: vault.entry().id.clone(),
        uuids: uuids.iter().map(|u| u.to_string()).collect(),
    }
}

#[test]
fn a_page_written_by_another_program_is_told_once() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Plans", "one");
    let (backend, _session) = open(&home, &vault);
    for n in 0..5 {
        vault.write(&id, &format!("{n} of 137"));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(all_notices(&backend), [files(&vault, &[&id])]);
}

#[test]
fn a_save_of_ours_leaves_the_lists_alone() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Plans", "one");
    let (backend, session) = open(&home, &vault);
    assert_eq!(session.save(&id, "two", "one"), Ok(Saved::Yes));
    assert_eq!(all_notices(&backend), [files(&vault, &[&id])]);
}

#[test]
fn reading_the_vault_is_no_change() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Plans", "one");
    let (backend, session) = open(&home, &vault);
    session.read(&id).unwrap();
    session.objects().unwrap();
    assert_eq!(all_notices(&backend), []);
}

#[test]
fn new_renamed_moved_and_deleted_objects_change_the_lists() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let (backend, session) = open(&home, &vault);
    let ctx = session.ctx();

    let id = vault.page("Plans", "one");
    assert_eq!(
        all_notices(&backend),
        [lists(&vault), files(&vault, &[&id])]
    );
    page::page_update_title(&ctx, id.clone(), "Trips".into()).unwrap();
    assert!(all_notices(&backend).contains(&lists(&vault)));
    object_move(&ctx, &id, Some("travel".into())).unwrap();
    assert!(all_notices(&backend).contains(&lists(&vault)));
    object_delete(&ctx, &id).unwrap();
    // Nobody is sent to read the text of a page that is gone.
    assert_eq!(all_notices(&backend), [lists(&vault)]);
}

#[test]
fn a_page_without_its_text_file_is_not_read_again() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Plans", "one");
    let (backend, _session) = open(&home, &vault);
    std::fs::remove_file(vault.path().join("vault").join(&id).join("page.md")).unwrap();
    assert_eq!(all_notices(&backend), [lists(&vault)]);
}

fn git(folder: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {errors}");
}

#[test]
fn a_git_checkout_is_noticed() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let plans = vault.page("Plans", "one");
    let commit = |message| {
        git(vault.path(), &["add", "--all"]);
        git(vault.path(), &["commit", "--quiet", "--message", message]);
    };
    git(vault.path(), &["init", "--quiet"]);
    commit("first");
    vault.write(&plans, "two");
    let later = vault.page("Later", "137");
    commit("second");

    let (backend, session) = open(&home, &vault);
    git(vault.path(), &["checkout", "--quiet", "HEAD~1"]);
    let told = all_notices(&backend);
    assert!(told.contains(&lists(&vault)), "{told:?}");
    assert!(told.contains(&files(&vault, &[&plans])), "{told:?}");
    assert_eq!(session.read(&plans).unwrap(), "one");
    assert!(session.read(&later).is_err());

    git(vault.path(), &["checkout", "--quiet", "-"]);
    let told = all_notices(&backend);
    let Some(Notice::FilesChanged { uuids, .. }) = told.last() else {
        panic!("{told:?}");
    };
    assert!(uuids.contains(&plans) && uuids.contains(&later));
}

#[test]
fn a_closed_vault_is_not_watched() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Plans", "one");
    let (backend, session) = open(&home, &vault);
    drop(session);
    vault.write(&id, "two");
    assert_eq!(all_notices(&backend), []);
}

/// The waker, not the next frame, brings a change to the window.
#[test]
fn a_change_wakes_the_window() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Plans", "one");
    let (backend, _session) = open(&home, &vault);
    assert!(backend.finish_files(Duration::from_secs(5)));
    let (woke, wakes) = std::sync::mpsc::channel();
    backend.set_waker(std::sync::Arc::new(move || {
        woke.send(()).ok();
    }));
    // What was ready before the window.
    while wakes.recv_timeout(Duration::from_millis(500)).is_ok() {}
    let start = Instant::now();
    vault.write(&id, "two");
    wakes.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(start.elapsed() >= Duration::from_millis(200));
    notice(&backend, "the change", |n| *n == files(&vault, &[&id]));
}
