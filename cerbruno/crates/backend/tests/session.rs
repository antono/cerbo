//! Opening a vault and saving pages (spec `native-desktop-ui`).

use std::path::PathBuf;
use std::time::Duration;

use cerbo_core::page;
use cerbo_core::tree::{TreeNode, folder_tree};
use cerbo_core::vault::Vault;
use cerbruno_backend::{Gate, Lane, Notice, Saved, VaultSession, no_panic};
use cerbruno_testkit::{TestHome, TestVault, covers};

fn open(home: &TestHome, vault: &TestVault) -> VaultSession {
    home.backend().open(vault.entry()).unwrap()
}

#[test]
fn a_folder_that_is_not_a_vault_is_refused() {
    let home = TestHome::new();
    let backend = home.backend();
    assert!(backend.vault_at(home.path()).is_err());
    let vault = Vault {
        id: "137".into(),
        name: "nothing".into(),
        path: home.path().into(),
        is_auto: false,
    };
    assert!(matches!(backend.gate(&vault), Gate::Refused(_)));
    assert!(backend.open(&vault).is_err());
}

#[test]
fn a_vault_is_found_by_its_folder_and_as_the_last_one() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let backend = home.backend();
    let found = backend.vault_at(vault.path()).unwrap();
    assert_eq!((&found.id, &*found.name), (&vault.entry().id, "notes"));
    assert_eq!(backend.last_vault().unwrap().id, found.id);
    assert_eq!(backend.gate(&found), Gate::Ready);
}

#[test]
fn a_vault_in_the_old_layout_is_found_by_its_folder_too() {
    let home = TestHome::new();
    let old = home.old_layout_vault("archive");
    let backend = home.backend();
    let found = backend.vault_at(old.path()).unwrap();
    assert_eq!((&found.id, &*found.name), (&old.entry().id, "archive"));
    assert!(matches!(backend.gate(&found), Gate::Migrate(_)));

    home.unregister(&old);
    let found = backend.vault_at(old.path()).unwrap();
    assert_eq!((&*found.name, &*found.path), ("archive", old.path()));
    assert!(matches!(backend.gate(&found), Gate::Migrate(_)));
}

#[test]
fn a_registered_vault_without_the_suffix_asks_for_a_new_name() {
    let home = TestHome::new();
    let mut vault = home.vault("notes").entry().clone();
    let old = home.path().join("notes");
    std::fs::rename(&vault.path, &old).unwrap();
    let dirs = home.dirs();
    let list = dirs.config_dir.join("vaults.toml");
    let text = std::fs::read_to_string(&list).unwrap();
    std::fs::write(&list, text.replace("notes.cerbo", "notes")).unwrap();
    vault.path = old.clone();
    let Gate::RenameFolder(rename) = home.backend().gate(&vault) else {
        panic!("{:?}", home.backend().gate(&vault));
    };
    assert_eq!(rename.from, old);
    assert_eq!(rename.to, home.path().join("notes.cerbo"));
}

#[test]
fn the_tree_keeps_the_stored_order() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let first = vault.page("Alpha", "a");
    let second = vault.page("Beta", "b");
    let order = || -> Vec<String> {
        let nodes = folder_tree(&open(&home, &vault).ctx()).unwrap();
        let pages = nodes.into_iter().filter_map(|n| match n {
            TreeNode::Page { uuid, .. } => Some(uuid),
            _ => None,
        });
        pages.filter(|u| *u == first || *u == second).collect()
    };
    assert_eq!(order(), [first.clone(), second.clone()]);
    vault.store_order(&[&second, &first]);
    assert_eq!(order(), [second.clone(), first.clone()]);
}

#[test]
fn a_save_changes_only_what_was_typed() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = "* one\r\n- two  \n\n\n**x**\tno newline";
    let id = vault.page("Odd", text);
    let session = open(&home, &vault);
    let read = session.read(&id).unwrap();
    let edited = read.replace("two", "twos");
    assert_eq!(session.save(&id, &edited, &read), Ok(Saved::Yes));
    assert_eq!(vault.read(&id), text.replace("two", "twos"));
}

#[test]
fn an_unedited_page_is_not_written() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Same", "text");
    let session = open(&home, &vault);
    let text = session.read(&id).unwrap();
    let before = vault.modified(&id);
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(session.save(&id, &text, &text), Ok(Saved::Yes));
    assert_eq!(vault.modified(&id), before);
}

#[test]
fn a_page_changed_elsewhere_is_kept() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Shared", "old");
    let session = open(&home, &vault);
    vault.write(&id, "theirs");
    let changed = Ok(Saved::ChangedElsewhere);
    assert_eq!(session.save(&id, "mine", "old"), changed);
    assert_eq!(vault.read(&id), "theirs");
    // Asking again does not wear the check down.
    assert_eq!(session.save(&id, "mine", "old"), changed);
    assert_eq!(session.overwrite(&id, "mine"), Ok(Saved::Yes));
    assert_eq!(session.save(&id, "mine, again", "mine"), Ok(Saved::Yes));
    assert_eq!(vault.read(&id), "mine, again");
}

#[test]
fn a_save_that_stopped_half_way_goes_on() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Half", "old");
    let session = open(&home, &vault);
    let in_the_way = vault.path().join("vault").join(&id).join("annotations.ttl");
    std::fs::remove_file(&in_the_way).ok();
    std::fs::create_dir_all(in_the_way.join("137")).unwrap();
    assert!(session.save(&id, "mine", "old").is_err());
    assert_eq!(vault.read(&id), "mine", "only the page is written");
    std::fs::remove_dir_all(&in_the_way).unwrap();
    // Our own half is no change of another program.
    assert_eq!(session.save(&id, "mine, more", "old"), Ok(Saved::Yes));
    assert!(in_the_way.is_file());
}

#[test]
fn what_a_job_warns_about_is_told() {
    covers!("tree-112");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let session = open(&home, &vault);
    let readme = vault.path().join("README.md");
    std::fs::remove_file(&readme).ok();
    std::fs::create_dir_all(readme.join("137")).unwrap();
    let backend = home.backend();
    backend.run(Lane::Files, move |_| {
        page::page_create(&session.ctx(), "New".to_owned()).unwrap();
    });
    assert!(backend.finish_files(Duration::from_secs(5)));
    let Some(Notice::Warnings(warnings)) = backend.next_notice() else {
        panic!("nothing is told");
    };
    assert!(warnings[0].contains("README.md"), "{warnings:?}");
}

#[test]
fn a_panic_costs_one_job_and_is_told() {
    let home = TestHome::new();
    let backend = home.backend();
    backend.run(Lane::Files, |_| panic!("137"));
    assert!(backend.finish_files(Duration::from_secs(5)));
    assert_eq!(backend.next_notice(), Some(Notice::JobFailed("137".into())));
}

#[test]
fn work_that_somebody_waits_for_answers_when_it_panics() {
    assert_eq!(no_panic(|| Ok(137)), Ok(137));
    let failed = no_panic::<()>(|| panic!("no luck"));
    assert_eq!(failed, Err("Internal error: no luck".to_owned()));
}

#[test]
fn a_relative_folder_is_made_absolute() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    std::env::set_current_dir(home.path()).unwrap();
    let found = home.backend().vault_at(&PathBuf::from("notes.cerbo"));
    assert_eq!(found.unwrap().path, vault.path());
}
