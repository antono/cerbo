//! What stands between a vault and opening it.

use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

/// A vault with everything in `.cerbo/`, as before the flat layout.
fn old_vault(path: &Path, id: &str) {
    fs::create_dir_all(path.join(".cerbo")).unwrap();
    copy_dir(&repo().join("test-vault.cerbo/vault"), &path.join(".cerbo/objects"));
    fs::write(path.join(".cerbo/vault.toml"), format!("id = \"{id}\"\n")).unwrap();
    fs::write(path.join(".gitignore"), ".cerbo/index.sqlite\n").unwrap();
}

fn with_old_vault(folder: &str) -> (Setup, PathBuf) {
    let setup = Setup::new();
    let path = setup.root().join(folder);
    old_vault(&path, OTHER_ID);
    setup.register(OTHER_ID, "Old Vault", &path);
    (setup, path)
}

fn turn_off(app: &App, name: &str) {
    app.click(name);
    app.settle();
}

#[test]
fn migrates_an_old_vault_without_git() {
    let (setup, path) = with_old_vault("old.cerbo");
    let app = setup.start();
    wait_dialog(&app, "migration-dialog");
    wait_words(&app, "uses the old layout");
    assert_eq!(app.state("vault"), json!(null));
    shot(&app, "vaults-migration.png");
    on_phone(&app, "vaults-migration-phone.png", &["migration-submit", "migration-cancel"]);
    // Cancel changes nothing, and the next try asks again.
    app.key("Escape");
    wait_no_dialog(&app);
    assert!(path.join(".cerbo/objects").exists() && !path.join("cerbo.toml").exists());
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.key("Return");
    wait_dialog(&app, "migration-dialog");
    turn_off(&app, "migration-git");
    app.click("migration-submit");
    wait_open(&app, OTHER_ID);
    wait_no_dialog(&app);
    app.get_text("Index");
    assert!(path.join("cerbo.toml").exists() && !path.join(".cerbo/objects").exists());
    assert!(!path.join(".git").exists());
}

#[test]
fn migrates_into_a_new_repository() {
    let (setup, path) = with_old_vault("old.cerbo");
    let app = setup.start();
    wait_dialog(&app, "migration-dialog");
    app.key("Return");
    // Nobody has said who makes the commits.
    app.get("git-identity-name");
    shot(&app, "vaults-migration-identity.png");
    app.key("Escape");
    app.get("migration-message");
    assert!(!path.join("cerbo.toml").exists() && !path.join(".git").exists());
    app.click("migration-submit");
    fill(&app, "git-identity-name", "E2E User");
    fill(&app, "git-identity-email", "e2e@example.com");
    app.key("Return");
    wait_open(&app, OTHER_ID);
    let log = git_says(&path, &["log", "--reverse", "--format=%s"]);
    assert!(log.starts_with("Save vault before layout migration\nMigrate vault to flat layout"), "{log}");
}

#[test]
fn a_detached_repository_is_migrated_without_a_commit() {
    let (setup, path) = with_old_vault("old.cerbo");
    with_identity(&setup);
    commit_all(&path);
    // Two branches, neither the usual one: nothing says which to go back to.
    git(&path, &["branch", "--move", "one"]);
    git(&path, &["branch", "two"]);
    git(&path, &["checkout", "--quiet", "--detach"]);
    let app = setup.start();
    wait_dialog(&app, "migration-dialog");
    app.get_text("Commit Before and After");
    app.click("migration-submit");
    app.get("migration-message");
    shot(&app, "vaults-migration-failed.png");
    assert!(!path.join("cerbo.toml").exists());
    turn_off(&app, "migration-git");
    app.click("migration-submit");
    wait_open(&app, OTHER_ID);
    assert_eq!(git_says(&path, &["log", "--format=%s"]).lines().count(), 1);
}

#[test]
fn a_shared_folder_wants_a_confirmation() {
    let (setup, path) = with_old_vault("old.cerbo");
    fs::write(path.join("notes.txt"), "137").unwrap();
    dark(&setup);
    let app = setup.start();
    wait_dialog(&app, "migration-dialog");
    app.get("migration-extra-files");
    wait_words(&app, "notes.txt");
    assert!(app.find("migration-git").is_none());
    wait_enabled(&app, "migration-submit", false);
    shot(&app, "vaults-migration-shared-dark.png");
    app.click("migration-confirm");
    wait_enabled(&app, "migration-submit", true);
    app.click("migration-submit");
    wait_open(&app, OTHER_ID);
    assert!(path.join("notes.txt").exists());
}

#[test]
fn a_vault_that_is_too_old_stays_closed() {
    let (setup, path) = with_old_vault("old.cerbo");
    fs::write(path.join(".cerbo/ontology-map.json"), r#"{"version": 2, "prefixes": {}}"#).unwrap();
    let app = setup.start();
    wait_dialog(&app, "migration-dialog");
    wait_words(&app, "cannot be migrated");
    assert!(app.find("migration-submit").is_none());
    shot(&app, "vaults-too-old.png");
    app.key("Escape");
    wait_no_dialog(&app);
    assert_eq!(app.state("vault"), json!(null));
    assert!(!path.join("cerbo.toml").exists());
}

#[test]
fn renames_a_folder_without_its_ending() {
    let setup = Setup::new().vault();
    let old = setup.root().join("elsewhere/Old Notes");
    vault_at(&old, OTHER_ID);
    setup.register(OTHER_ID, "Old Notes", &old);
    let app = start(setup);
    let open = || {
        app.key("ctrl+o");
        wait_dialog(&app, "vault-selector-dialog");
        app.key("End");
        app.key("Return");
        wait_dialog(&app, "folder-rename-dialog");
    };
    open();
    shot(&app, "vaults-folder-rename.png");
    on_phone(&app, "vaults-folder-rename-phone.png", &["folder-rename-to", "folder-rename-submit"]);
    app.key("Escape");
    wait_no_dialog(&app);
    assert_eq!(app.state("vault"), json!(VAULT_ID));
    assert!(old.exists());
    open();
    app.key("Return");
    wait_open(&app, OTHER_ID);
    let new = app.root().join("elsewhere/old-notes.cerbo");
    assert!(new.join("cerbo.toml").exists() && !old.exists());
    assert!(registry(&app).contains(new.to_str().unwrap()));
}

#[test]
fn a_folder_that_cannot_be_renamed_says_why() {
    let setup = Setup::new().vault();
    let old = setup.root().join("elsewhere/Old Notes");
    vault_at(&old, OTHER_ID);
    setup.register(OTHER_ID, "Old Notes", &old);
    let app = start(setup);
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.click_text("Old Notes");
    wait_dialog(&app, "folder-rename-dialog");
    let taken = app.root().join("elsewhere/old-notes.cerbo");
    fs::create_dir(&taken).unwrap();
    fs::write(taken.join("letter.txt"), "137").unwrap();
    app.key("Return");
    app.get("folder-rename-message");
    assert!(old.exists());
    app.key("Escape");
    wait_no_dialog(&app);
    assert_eq!(app.state("vault"), json!(VAULT_ID));
}

/// A project with an empty submodule folder `notes`, registered as a vault.
fn with_submodule(setup: &Setup) -> PathBuf {
    let root = setup.root();
    let bare = remote_vault(root, "notes.git", OTHER_ID);
    let file = ["-c", "protocol.file.allow=always"];
    let project = root.join("project");
    fs::create_dir(&project).unwrap();
    git(&project, &["init", "--quiet", "--initial-branch=main"]);
    git(&project, &[&file[..], &["submodule", "--quiet", "add", bare.to_str().unwrap(), "notes"]].concat());
    commit_all(&project);
    git(root, &["clone", "--quiet", project.to_str().unwrap(), "checkout"]);
    let notes = root.join("checkout/notes");
    assert_eq!(fs::read_dir(&notes).unwrap().count(), 0);
    setup.register(THIRD_ID, "Project Notes", &notes);
    notes
}

#[test]
fn fetches_an_empty_submodule() {
    let setup = Setup::new().vault();
    let notes = with_submodule(&setup);
    let app = start(setup);
    let open = || {
        app.key("ctrl+o");
        wait_dialog(&app, "vault-selector-dialog");
        app.key("End");
        app.key("Return");
        wait_dialog(&app, "not-fetched-dialog");
    };
    open();
    shot(&app, "vaults-not-fetched.png");
    on_phone(&app, "vaults-not-fetched-phone.png", &["not-fetched-submit"]);
    app.key("Escape");
    wait_no_dialog(&app);
    assert_eq!(fs::read_dir(&notes).unwrap().count(), 0);
    assert_eq!(app.state("vault"), json!(VAULT_ID));
    open();
    app.key("Return");
    wait_open(&app, OTHER_ID);
    app.get_text("Index");
    assert!(notes.join("cerbo.toml").exists());
    assert_eq!(git_says(&notes, &["branch", "--show-current"]), "main");
    assert_eq!(git_says(&app.root().join("checkout"), &["status", "--porcelain"]), "");
}

/// A move of the second vault that was cut short before anything moved.
fn cut_short(setup: &Setup) -> PathBuf {
    setup.other_vault(OTHER_ID, "Second");
    let (from, to) = (setup.root().join("Second.cerbo"), setup.root().join("moved/second.cerbo"));
    fs::create_dir(setup.root().join("moved")).unwrap();
    let text = format!("id = \"{OTHER_ID}\"\nfrom = {from:?}\nto = {to:?}\nstate = \"renaming\"\n");
    setup.config("move.toml", &text);
    to
}

#[test]
fn finishes_a_move_that_was_cut_short() {
    let setup = Setup::new().vault();
    let to = cut_short(&setup);
    let app = start(setup);
    app.get("move-pending");
    wait_words(&app, "“Second”");
    shot(&app, "vaults-move-pending.png");
    app.as_phone();
    app.expect_on_screen("move-pending");
    shot(&app, "vaults-move-pending-phone.png");
    app.click_text("Finish Move");
    app.wait("the moved folder", || to.join("cerbo.toml").exists().then_some(()));
    app.wait("the bar to go", || (app.get("move-pending").bounds()[3] == 0.0).then_some(()));
    assert!(registry(&app).contains(to.to_str().unwrap()));
    assert_eq!(app.state("vault"), json!(VAULT_ID));
}

#[test]
fn a_move_that_fails_again_says_why() {
    let setup = Setup::new().vault();
    let to = cut_short(&setup);
    fs::create_dir(&to).unwrap();
    fs::write(to.join("letter.txt"), "137").unwrap();
    let app = start(setup);
    app.get("move-pending");
    app.click_text("Finish Move");
    wait_words(&app, "It failed: ");
    shot(&app, "vaults-move-failed.png");
    assert!(app.root().join("Second.cerbo/cerbo.toml").exists());
}
