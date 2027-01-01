//! What is asked before a vault opens, and what opening brings up to date.
#![allow(clippy::disallowed_methods)] // The tests write as another program would.

mod common;

use std::sync::mpsc::channel;
use std::time::Duration;

use cerbo_core::guide::{BEGIN, END};
use cerbo_core::vault;
use cerbruno_backend::{Backend, Gate, Lane, Notice};
use cerbruno_testkit::{TestHome, TestVault, covers};
use common::all_notices;

/// Open `vault`; returns the warnings that came with it.
fn open(backend: &Backend, vault: &TestVault) -> Vec<String> {
    backend.open(vault.entry()).unwrap();
    let warnings = all_notices(backend).into_iter().filter_map(|n| match n {
        Notice::Warnings(warnings) => Some(warnings),
        _ => None,
    });
    warnings.flatten().collect()
}

#[test]
fn an_old_vault_must_be_migrated_and_is_not_touched() {
    let home = TestHome::new();
    let vault = home.old_layout_vault("notes");
    let backend = home.backend();
    assert!(matches!(backend.gate(vault.entry()), Gate::Migrate(_)));
    assert!(backend.open(vault.entry()).is_err());
    assert!(vault.path().join(".cerbo/objects").is_dir());
    assert!(!vault.path().join("vault").exists());
}

#[test]
fn a_vault_with_a_damaged_file_is_refused_with_the_reason() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let backend = home.backend();
    assert_eq!(backend.gate(vault.entry()), Gate::Ready);
    let file = vault.path().join("cerbo.toml");
    std::fs::write(&file, "[prefixes\n<<<<<<< HEAD\n").unwrap();
    let Gate::Refused(why) = backend.gate(vault.entry()) else {
        panic!("{:?}", backend.gate(vault.entry()));
    };
    assert!(why.contains("cerbo.toml"), "{why}");
    let kept = std::fs::read_to_string(&file).unwrap();
    assert_eq!(kept, "[prefixes\n<<<<<<< HEAD\n");
}

#[test]
fn an_empty_submodule_must_be_fetched() {
    let home = TestHome::new();
    let vault = home.unfetched_vault("notes");
    let backend = home.backend();
    let Gate::NotFetched(missing) = backend.gate(vault.entry()) else {
        panic!("{:?}", backend.gate(vault.entry()));
    };
    assert_eq!(missing.path, vault.path());
    assert_eq!(missing.project, vault.path().parent().unwrap());
    assert!(backend.open(vault.entry()).is_err());
}

#[test]
fn an_up_to_date_vault_opens_without_a_word() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Plans", "137");
    vault.git_init();
    let backend = home.backend();
    assert_eq!(open(&backend, &vault), [""; 0]);
    // Looking at a vault is no reason for a commit.
    assert_eq!(vault.git(&["status", "--porcelain"]), "");
}

#[test]
fn the_guide_for_agents_is_refreshed_between_its_marks() {
    covers!("shell-182");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let guide = vault.path().join("AGENTS.md");
    std::fs::write(&guide, format!("Mine\n{BEGIN}\nold\n{END}\n")).unwrap();
    let backend = home.backend();
    assert_eq!(open(&backend, &vault), [""; 0]);
    let text = std::fs::read_to_string(&guide).unwrap();
    assert!(text.starts_with("Mine\n") && !text.contains("\nold\n"));

    std::fs::write(&guide, format!("Mine\n{BEGIN}\nold\n")).unwrap();
    let warnings = open(&backend, &vault);
    assert!(warnings.iter().any(|w| w.contains("AGENTS.md")));
    let text = std::fs::read_to_string(&guide).unwrap();
    assert_eq!(text, format!("Mine\n{BEGIN}\nold\n"));
}

#[test]
fn the_sidebar_file_of_older_versions_moves_into_the_view() {
    covers!("shell-182");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let file = vault.path().join("tree.toml");
    std::fs::write(&file, "pinned = [\"projects\"]\n").unwrap();
    let backend = home.backend();
    assert_eq!(open(&backend, &vault), [""; 0]);
    assert!(!file.exists());
    let session = backend.open(vault.entry()).unwrap();
    let layout = cerbo_core::tree::tree_layout(&session.ctx()).unwrap();
    assert_eq!(layout.pinned, ["projects"]);

    std::fs::write(&file, "pinned = 137\n").unwrap();
    let warnings = open(&backend, &vault);
    assert!(warnings.iter().any(|w| w.contains("tree.toml")));
}

#[test]
fn an_interrupted_import_is_undone_and_that_is_told() {
    covers!("shell-182");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let half = vault.page("Half of it", "137");
    let kept = vault.page("Plans", "137");
    let staging = vault.path().join(".cerbo-import-staging/run");
    std::fs::create_dir_all(&staging).unwrap();
    let manifest = serde_json::json!({
        "version": 1, "source": "a.ttl", "format": "turtle", "prefix": "x",
        "ontology": "a1b2c3d4-0000-4000-8000-000000000137",
        "namespace": "https://example.com/", "objects": [half],
    });
    std::fs::write(staging.join("manifest.json"), manifest.to_string()).unwrap();
    let backend = home.backend();
    let warnings = open(&backend, &vault);
    assert!(
        warnings.iter().any(|w| w.contains("objects: 1")),
        "{warnings:?}"
    );
    assert!(!vault.object(&half).exists());
    assert!(vault.object(&kept).exists());
}

#[test]
fn the_last_vault_and_page_are_remembered() {
    let home = TestHome::new();
    let (first, second) = (home.vault("first"), home.vault("second"));
    let backend = home.backend();
    let id = &second.entry().id;
    assert_eq!(&backend.last_vault().unwrap().id, &first.entry().id);
    backend.remember_vault(id).unwrap();
    assert_eq!(&backend.last_vault().unwrap().id, id);
    assert_eq!(backend.last_page(id), Ok(None));
    backend.remember_page(id, Some("137")).unwrap();
    assert_eq!(home.backend().last_page(id), Ok(Some("137".into())));
    backend.remember_page(id, None).unwrap();
    assert_eq!(backend.last_page(id), Ok(None));

    home.unregister(&first);
    backend.remember_vault(&first.entry().id).unwrap();
    assert_eq!(&backend.last_vault().unwrap().id, id);
}

/// A vault found by its folder, such as in a project, comes back too.
#[test]
fn a_vault_registered_by_itself_is_remembered() {
    let home = TestHome::new();
    home.vault("first");
    let found = home.unregistered_vault("found");
    vault::auto_vault_register(home.dirs(), found.path()).unwrap();
    let backend = home.backend();
    backend.remember_vault(&found.entry().id).unwrap();
    assert_eq!(backend.last_vault().unwrap().id, found.entry().id);
}

#[test]
fn file_jobs_run_one_by_one_in_their_order() {
    let home = TestHome::new();
    let backend = home.backend();
    let (done, order) = channel();
    for n in 0..137 {
        let done = done.clone();
        backend.run(Lane::Files, move |_| {
            // Later jobs would overtake if they could.
            std::thread::sleep(Duration::from_micros(500 - 3 * n));
            done.send(n).unwrap();
        });
    }
    assert!(backend.finish_files(Duration::from_secs(20)));
    assert_eq!(order.try_iter().collect::<Vec<_>>(), Vec::from_iter(0..137));
}
