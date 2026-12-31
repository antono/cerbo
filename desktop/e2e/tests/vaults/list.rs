//! Add, create and rename vaults.

use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fs;

#[test]
fn adds_a_vault_by_its_folder() {
    let setup = Setup::new();
    let path = setup.root().join("notes.cerbo");
    vault_at(&path, OTHER_ID);
    let setup = setup.picks(&["", path.to_str().unwrap()]);
    let app = setup.start();
    app.get("empty-add-vault");
    assert_eq!(app.get("toolbar-vault-name").text(), "Add Vault");
    shot(&app, "vaults-welcome.png");
    // The first answer is Cancel.
    app.click("empty-add-vault");
    app.settle();
    assert_eq!(app.state("vault"), json!(null));
    app.click("toolbar-vault");
    wait_open(&app, OTHER_ID);
    assert_eq!(app.get("toolbar-vault-name").text(), "notes.cerbo");
    app.get_text("Index");
}

#[test]
fn refuses_a_folder_that_is_no_vault() {
    let setup = Setup::new().vault();
    let plain = setup.root().join("plain");
    fs::create_dir(&plain).unwrap();
    let picks = [plain.to_str().unwrap().to_owned(), setup.vault_path().to_str().unwrap().to_owned()];
    let app = start(setup.picks(&[&picks[0], &picks[1]]));
    app.key("ctrl+shift+o");
    wait_words(&app, "Could not add the vault");
    shot(&app, "vaults-add-refused.png");
    app.click_text("Details");
    wait_dialog(&app, "message-dialog");
    wait_words(&app, "must end in .cerbo. Rename the folder, then add it again.");
    assert!(!has_words(&app, "cerbo vault move"), "a command of the terminal");
    shot(&app, "vaults-add-refused-details.png");
    app.key("Escape");
    wait_no_dialog(&app);
    assert_eq!(registry(&app).matches("[[vaults]]").count(), 1);
    assert_eq!(app.state("vault"), json!(VAULT_ID));
}

#[test]
fn makes_a_vault_in_the_storage() {
    let app = Setup::new().start();
    app.click("empty-new-vault");
    wait_dialog(&app, "new-vault-dialog");
    wait_enabled(&app, "new-vault-submit", false);
    app.type_text("???");
    wait_words(&app, "needs a letter or a digit");
    wait_enabled(&app, "new-vault-submit", false);
    fill(&app, "new-vault-name", "My Notes");
    wait_words(&app, "as my-notes.cerbo");
    shot(&app, "vaults-new.png");
    on_phone(&app, "vaults-new-phone.png", &["new-vault-name", "new-vault-path", "new-vault-submit"]);
    app.key("Return");
    app.wait("the new vault", || app.state("vault").as_str().map(|_| ()));
    app.wait_state("listsLoaded", &json!(true));
    wait_no_dialog(&app);
    let folder = app.root().join("data/cerbo/vaults/my-notes.cerbo");
    let readme = fs::read_to_string(folder.join("README.md")).unwrap();
    assert!(readme.contains("# My Notes\n"), "{readme}");
    app.wait("the name on the button", || (app.get("toolbar-vault-name").text() == "My Notes").then_some(()));
    app.get_text("Index");
    shot(&app, "vaults-new-open.png");
}

#[test]
fn makes_a_vault_in_a_chosen_folder() {
    let setup = Setup::new().vault();
    let root = setup.root().to_owned();
    let app = start(setup.picks(&[root.join("home").to_str().unwrap()]));
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.click("vault-selector-new");
    wait_dialog(&app, "new-vault-dialog");
    app.type_text("Work");
    fill(&app, "new-vault-path", root.join("home/work").to_str().unwrap());
    wait_words(&app, "must end in .cerbo");
    wait_enabled(&app, "new-vault-submit", false);
    app.click("new-vault-path-choose");
    let expected = root.join("home/work.cerbo");
    wait_words(&app, expected.to_str().unwrap());
    app.click("new-vault-submit");
    app.wait("the new vault", || (app.state("vault") != json!(VAULT_ID)).then_some(()));
    assert!(expected.join("cerbo.toml").exists());
    app.wait("the name on the button", || (app.get("toolbar-vault-name").text() == "Work").then_some(()));
}

#[test]
fn shows_a_new_vault_that_cannot_be_made() {
    let setup = Setup::new().vault();
    let taken = setup.root().join("taken.cerbo");
    fs::create_dir(&taken).unwrap();
    fs::write(taken.join("letter.txt"), "137").unwrap();
    let app = start(setup);
    command(&app, "vault.new", "New Vault");
    wait_dialog(&app, "new-vault-dialog");
    app.type_text("Taken");
    fill(&app, "new-vault-path", taken.to_str().unwrap());
    app.key("Return");
    app.get("new-vault-message");
    shot(&app, "vaults-new-failed.png");
    app.key("Escape");
    wait_no_dialog(&app);
    assert_eq!(fs::read_dir(&taken).unwrap().count(), 1);
}

#[test]
fn renames_a_vault_and_its_folder() {
    let app = start(Setup::new().vault());
    command(&app, "vault.info", "Vault Info");
    wait_dialog(&app, "vault-info-dialog");
    app.click("vault-info-rename");
    wait_dialog(&app, "vault-rename-dialog");
    wait_enabled(&app, "vault-rename-submit", false);
    fill(&app, "vault-rename-name", "Lab Book");
    wait_words(&app, "Its folder becomes lab-book.cerbo");
    shot(&app, "vaults-rename.png");
    on_phone(&app, "vaults-rename-phone.png", &["vault-rename-name", "vault-rename-submit"]);
    app.key("Return");
    let folder = app.root().join("lab-book.cerbo");
    app.wait("the new folder", || folder.join("cerbo.toml").exists().then_some(()));
    wait_open(&app, VAULT_ID);
    app.wait("the new name", || (app.get("toolbar-vault-name").text() == "Lab Book").then_some(()));
    assert!(!app.root().join(VAULT_DIR).exists());
    assert!(registry(&app).contains("lab-book.cerbo"));
    let readme = fs::read_to_string(folder.join("README.md")).unwrap();
    assert!(readme.contains("# Lab Book\n"), "{readme}");
    wait_dialog(&app, "vault-info-dialog");
    app.wait("the new folder in the dialog", || has_words(&app, folder.to_str().unwrap()).then_some(()));
    app.key("Escape");
    wait_no_dialog(&app);
    app.click_text("Index");
    app.wait_state("open", &json!(TEST_PAGE));
}

#[test]
fn a_rename_onto_another_folder_keeps_the_vault() {
    let setup = Setup::new().vault();
    fs::create_dir(setup.root().join("taken.cerbo")).unwrap();
    fs::write(setup.root().join("taken.cerbo/letter.txt"), "137").unwrap();
    let app = start(setup);
    command(&app, "vault.info", "Vault Info");
    wait_dialog(&app, "vault-info-dialog");
    app.click("vault-info-rename");
    wait_dialog(&app, "vault-rename-dialog");
    fill(&app, "vault-rename-name", "Taken");
    app.key("Return");
    app.get("vault-rename-message");
    shot(&app, "vaults-rename-failed.png");
    app.key("Escape");
    wait_dialog(&app, "vault-info-dialog");
    wait_open(&app, VAULT_ID);
    assert!(app.root().join(VAULT_DIR).join("cerbo.toml").exists());
}

#[test]
fn a_folder_named_by_an_id_gets_the_vaults_name() {
    let setup = Setup::new();
    let storage = setup.root().join("data/cerbo/vaults");
    let old = storage.join(OTHER_ID);
    vault_at(&old, OTHER_ID);
    setup.register(OTHER_ID, "Old Notes", &old);
    let app = setup.start();
    wait_open(&app, OTHER_ID);
    let new = storage.join("old-notes.cerbo");
    assert!(new.join("cerbo.toml").exists() && !old.exists());
    assert!(registry(&app).contains(new.to_str().unwrap()));
    assert_eq!(app.probe("dialog", json!(null)), json!(null));
}
