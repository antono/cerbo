//! Opening a vault and saving pages (spec `native-desktop-ui`).
#![allow(clippy::disallowed_methods)] // Tests write files as another program would.

mod common;

use cerbo_core::tree::TreeNode;
use cerbruno::vault::{Saved, Vault};
use common::TestVault;

#[test]
fn a_folder_that_is_not_a_vault_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    assert!(Vault::open(Some(dir.path().into())).is_err());
}

#[test]
fn the_tree_keeps_the_stored_order() {
    let test = TestVault::new();
    let first = test.page("Alpha", "a");
    let second = test.page("Beta", "b");
    let order = |t: &TestVault| -> Vec<String> {
        let nodes = Vault::open(Some(t.path())).unwrap().tree().unwrap();
        let pages = nodes.into_iter().filter_map(|n| match n {
            TreeNode::Page { uuid, .. } => Some(uuid),
            _ => None,
        });
        pages.filter(|u| *u == first || *u == second).collect()
    };
    assert_eq!(order(&test), [first.clone(), second.clone()]);
    test.store_order(&[&second, &first]);
    assert_eq!(order(&test), [second.clone(), first.clone()]);
}

#[test]
fn a_save_changes_only_what_was_typed() {
    let test = TestVault::new();
    let text = "* one\r\n- two  \n\n\n**x**\tno newline";
    let id = test.page("Odd", text);
    let mut vault = Vault::open(Some(test.path())).unwrap();
    let edited = vault.read(&id).unwrap().replace("two", "twos");
    assert_eq!(vault.save(&id, &edited), Ok(Saved::Yes));
    assert_eq!(test.read(&id), text.replace("two", "twos"));
}

#[test]
fn an_unedited_page_is_not_written() {
    let test = TestVault::new();
    let id = test.page("Same", "text");
    let mut vault = Vault::open(Some(test.path())).unwrap();
    let text = vault.read(&id).unwrap();
    let before = test.modified(&id);
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!(vault.save(&id, &text), Ok(Saved::Yes));
    assert_eq!(test.modified(&id), before);
}

#[test]
fn a_page_changed_elsewhere_is_kept() {
    let test = TestVault::new();
    let id = test.page("Shared", "old");
    let mut vault = Vault::open(Some(test.path())).unwrap();
    vault.read(&id).unwrap();
    test.write(&id, "theirs");
    assert_eq!(vault.save(&id, "mine"), Ok(Saved::ChangedElsewhere));
    assert_eq!(test.read(&id), "theirs");
    // Asking again does not wear the check down.
    assert_eq!(vault.save(&id, "mine"), Ok(Saved::ChangedElsewhere));
    assert_eq!(vault.overwrite(&id, "mine"), Ok(Saved::Yes));
    assert_eq!(vault.save(&id, "mine, again"), Ok(Saved::Yes));
    assert_eq!(test.read(&id), "mine, again");
}
