//! What stands between a vault and opening it.

use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fs;
use std::path::PathBuf;

fn with_old_vault(folder: &str) -> (Setup, PathBuf) {
    let setup = Setup::new();
    let path = setup.root().join(folder);
    old_vault(&path, OTHER_ID);
    setup.register(OTHER_ID, "Old Vault", &path);
    (setup, path)
}

fn turn_off(app: &App, name: &str) {
    turn(app, name, false);
}

#[test]
fn migrates_an_old_vault_without_git() {
    let (setup, path) = with_old_vault("old.cerbo");
    let app = setup.start();
    wait_dialog(&app, "migration-dialog");
    wait_words(&app, "uses the old layout");
    assert_eq!(app.state("vault"), json!(null));
    expect_no_hotkeys(&app, "migration-dialog");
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
    app.get_text("Save and Migrate");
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
    app.get_text("Close");
    assert!(!has_words(&app, "cerbo import-vault"), "a command of the terminal");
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
    expect_no_hotkeys(&app, "folder-rename-dialog");
    shot(&app, "vaults-folder-rename.png");
    app.as_phone();
    app.expect_on_screen("folder-rename-submit");
    expect_last_row(&app, "folder-rename-to");
    shot(&app, "vaults-folder-rename-phone.png");
    app.key("Escape");
    wait_no_dialog(&app);
    // The same when it opens in a narrow window.
    open();
    expect_last_row(&app, "folder-rename-to");
    app.as_desktop();
    app.expect_on_screen("folder-rename-to");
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
/// `url` is where the project says that it comes from.
fn with_submodule(setup: &Setup, url: Option<&str>) -> PathBuf {
    let root = setup.root();
    let bare = remote_vault(root, "notes.git", OTHER_ID);
    let file = ["-c", "protocol.file.allow=always"];
    let project = root.join("project");
    fs::create_dir(&project).unwrap();
    git(&project, &["init", "--quiet", "--initial-branch=main"]);
    git(&project, &[&file[..], &["submodule", "--quiet", "add", bare.to_str().unwrap(), "notes"]].concat());
    if let Some(url) = url {
        git(&project, &["config", "--file", ".gitmodules", "submodule.notes.url", url]);
    }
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
    let notes = with_submodule(&setup, None);
    let app = start(setup);
    let open = || {
        app.key("ctrl+o");
        wait_dialog(&app, "vault-selector-dialog");
        app.key("End");
        app.key("Return");
        wait_dialog(&app, "not-fetched-dialog");
    };
    open();
    expect_no_hotkeys(&app, "not-fetched-dialog");
    shot(&app, "vaults-not-fetched.png");
    app.as_phone();
    app.expect_on_screen("not-fetched-submit");
    expect_last_row(&app, "not-fetched-project");
    shot(&app, "vaults-not-fetched-phone.png");
    app.as_desktop();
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

/// Open the last vault of the selector.
fn open_last(app: &App) {
    app.key("ctrl+o");
    wait_dialog(app, "vault-selector-dialog");
    app.key("End");
    app.key("Return");
}

#[test]
fn fetching_from_a_private_server_asks_for_a_token() {
    let setup = Setup::new().vault();
    let server = private_server(setup.root());
    let notes = with_submodule(&setup, Some(&server.url("notes.git")));
    let app = start(setup);
    open_last(&app);
    wait_dialog(&app, "not-fetched-dialog");
    app.key("Return");
    wait_sign_in(&app);
    wait_words(&app, "Sign In and Fetch");
    app.key("Escape");
    wait_dialog(&app, "not-fetched-dialog");
    app.get("not-fetched-message");
    assert_eq!(fs::read_dir(&notes).unwrap().count(), 0);
    app.click("not-fetched-submit");
    wait_sign_in(&app);
    fill(&app, "git-sign-in-username", "ann");
    fill(&app, "git-sign-in-token", "tok-137");
    app.key("Return");
    wait_open(&app, OTHER_ID);
    wait_no_dialog(&app);
    assert!(notes.join("cerbo.toml").exists());
}

#[test]
fn each_vault_opens_with_its_last_page() {
    let setup = Setup::new().vault();
    let page = add_page(setup.root(), &setup.vault_path(), "Second Page", None, "# Second Page\n");
    let elsewhere = setup.other_vault(OTHER_ID, "Second");
    let app = start(setup);
    app.wait_state("open", &json!(TEST_PAGE));
    app.click_text("Second Page");
    app.wait_state("open", &json!(page));
    open_last(&app);
    wait_open(&app, OTHER_ID);
    app.wait_state("open", &json!(elsewhere));
    wait_no_dialog(&app);
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.key("Home");
    app.key("Return");
    wait_open(&app, VAULT_ID);
    app.wait_state("open", &json!(page));
}

#[test]
fn a_vault_that_does_not_open_says_why() {
    let setup = Setup::new().vault();
    let plain = setup.root().join("plain.cerbo");
    fs::create_dir(&plain).unwrap();
    fs::write(plain.join("letter.txt"), "137").unwrap();
    setup.register(OTHER_ID, "Plain", &plain);
    let app = start(setup);
    app.wait_state("open", &json!(TEST_PAGE));
    open_last(&app);
    wait_words(&app, "Could not open the vault");
    shot(&app, "vaults-open-failed.png");
    assert_eq!((app.state("vault"), app.state("open")), (json!(VAULT_ID), json!(TEST_PAGE)));
    assert_eq!(fs::read_dir(&plain).unwrap().count(), 1);
}

#[test]
fn a_vault_found_by_itself_opens_like_the_others() {
    let setup = Setup::new().vault();
    let found = setup.root().join("found.cerbo");
    vault_at(&found, OTHER_ID);
    let place = found.display();
    let entry = format!("[[vaults]]\nid = \"{OTHER_ID}\"\nname = \"Found\"\npath = \"{place}\"\nisAuto = true\n");
    setup.config("vaults.auto.toml", &entry);
    let app = start(setup);
    open_last(&app);
    wait_open(&app, OTHER_ID);
    app.wait_state("open", &json!(TEST_PAGE));
    app.wait("the name on the button", || (app.get("toolbar-vault-name").text() == "Found").then_some(()));
}

#[test]
fn what_an_earlier_cerbo_left_is_put_right() {
    let setup = Setup::new().vault();
    let vault = setup.vault_path();
    fs::write(vault.join("AGENTS.md"), "Mine\n\n<!-- cerbo:begin -->\nOld guide 137\n<!-- cerbo:end -->\n").unwrap();
    fs::write(vault.join("tree.toml"), "pinned = [\"Plans\"]\n").unwrap();
    let staging = cerbo_core::layout::import_staging_dir(&vault);
    fs::create_dir_all(staging.join("half-done")).unwrap();
    let app = start(setup);
    app.get_text("Plans");
    assert!(!vault.join("tree.toml").exists());
    let guide = fs::read_to_string(vault.join("AGENTS.md")).unwrap();
    assert!(guide.starts_with("Mine\n") && !guide.contains("Old guide"), "{guide}");
    assert!(guide.contains(cerbo_core::guide::AGENTS_BLOCK.trim()), "{guide}");
    assert!(!staging.exists());
}

/// A guide file whose block has no end: Cerbo does not touch it.
const BROKEN_GUIDE: &str = "<!-- cerbo:begin -->\nMine 137\n";

#[test]
fn a_guide_that_cannot_be_updated_is_told_and_stops_nothing() {
    let setup = Setup::new().vault();
    for file in ["README.md", "AGENTS.md"] {
        fs::write(setup.vault_path().join(file), BROKEN_GUIDE).unwrap();
    }
    let app = start(setup);
    assert!(app.log().contains("Warning: AGENTS.md"), "{}", app.log());
    command(&app, "page.new", "New Note");
    app.wait_state("objects", &json!(2));
    wait_words(&app, "Warning: README.md");
    shot(&app, "vaults-guide-warning.png");
    assert_eq!(fs::read_to_string(app.vault().join("README.md")).unwrap(), BROKEN_GUIDE);
}

#[test]
fn a_guide_warning_after_a_migration_is_told() {
    let (setup, path) = with_old_vault("old.cerbo");
    fs::write(path.join("README.md"), BROKEN_GUIDE).unwrap();
    let app = setup.start();
    wait_dialog(&app, "migration-dialog");
    app.click("migration-confirm");
    wait_enabled(&app, "migration-submit", true);
    app.click("migration-submit");
    wait_words(&app, "Warning: README.md");
    wait_open(&app, OTHER_ID);
    assert_eq!(fs::read_to_string(path.join("README.md")).unwrap(), BROKEN_GUIDE);
}

#[test]
fn finishes_a_migration_that_was_interrupted() {
    let (setup, path) = with_old_vault("old.cerbo");
    fs::write(path.join(".cerbo/migrate.toml"), format!("state = \"started\"\nid = \"{OTHER_ID}\"\n")).unwrap();
    // One object had moved already.
    fs::create_dir(path.join("vault")).unwrap();
    fs::rename(path.join(".cerbo/objects").join(TEST_PAGE), path.join("vault").join(TEST_PAGE)).unwrap();
    let app = setup.start();
    wait_dialog(&app, "migration-dialog");
    wait_words(&app, "was interrupted; Migrate finishes it.");
    turn_off(&app, "migration-git");
    app.click("migration-submit");
    wait_open(&app, OTHER_ID);
    app.wait_state("open", &json!(TEST_PAGE));
    assert!(path.join("cerbo.toml").exists() && !path.join(".cerbo").exists());
}

#[test]
fn a_vault_in_a_code_project_is_migrated_without_a_commit() {
    let (setup, path) = with_old_vault("project/notes.cerbo");
    let project = setup.root().join("project");
    fs::write(project.join("main.txt"), "137").unwrap();
    commit_all(&project);
    let app = setup.start();
    wait_dialog(&app, "migration-dialog");
    let order = ["migration-foreign-repo", "migration-commit-first", "migration-move-advice"];
    let tops = order.map(|name| app.get(name).bounds()[1]);
    assert!(tops.is_sorted(), "{tops:?}");
    assert!(app.find("migration-git").is_none() && app.find("migration-extra-files").is_none());
    wait_words(&app, project.to_str().unwrap());
    wait_enabled(&app, "migration-submit", false);
    shot(&app, "vaults-migration-project.png");
    on_phone(&app, "vaults-migration-project-phone.png", &["migration-submit", "migration-cancel"]);
    app.click("migration-confirm");
    wait_enabled(&app, "migration-submit", true);
    app.click("migration-submit");
    wait_open(&app, OTHER_ID);
    assert!(path.join("cerbo.toml").exists() && !path.join(".git").exists());
    assert_eq!(git_says(&project, &["rev-list", "--count", "HEAD"]), "1");
}
