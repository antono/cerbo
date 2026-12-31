use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fs;

fn three() -> Setup {
    let setup = Setup::new().vault();
    setup.other_vault(OTHER_ID, "Second");
    setup.other_vault(THIRD_ID, "Gone");
    setup
}

/// The name on the row with the focus.
fn focused(app: &App) -> String {
    let row = app.tree().into_iter().find(|n| n.name() == "vault-row" && n.0["focus"] == json!(true));
    row.map(|n| n.0["tooltip"].as_str().unwrap_or_default().rsplit('/').next().unwrap().to_owned()).unwrap_or_default()
}

fn wait_focus(app: &App, folder: &str) {
    app.wait(&format!("the focus on {folder}, not {}", focused(app)), || (focused(app) == folder).then_some(()));
}

#[test]
fn keys_move_wrap_and_open() {
    let app = start(three());
    assert_eq!(app.get("toolbar-vault-name").text(), VAULT_NAME);
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    wait_focus(&app, "vault.cerbo");
    assert_eq!(texts(&app, "vault-row").len(), 3);
    assert_eq!(app.tree().iter().filter(|n| n.name() == "vault-open").count(), 1);
    shot(&app, "vaults-selector.png");
    for (key, folder) in [
        ("Down", "Second.cerbo"),
        ("j", "Gone.cerbo"),
        ("j", "vault.cerbo"),
        ("k", "Gone.cerbo"),
        ("Up", "Second.cerbo"),
        ("End", "Gone.cerbo"),
        ("Home", "vault.cerbo"),
    ] {
        app.key(key);
        wait_focus(&app, folder);
    }
    app.key("Escape");
    wait_no_dialog(&app);
    // The same keys close it.
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.key("ctrl+o");
    wait_no_dialog(&app);

    app.click("toolbar-vault");
    wait_dialog(&app, "vault-selector-dialog");
    app.key("Down");
    wait_focus(&app, "Second.cerbo");
    app.key("Return");
    wait_open(&app, OTHER_ID);
    wait_no_dialog(&app);
    app.wait("the new name on the button", || (app.get("toolbar-vault-name").text() == "Second").then_some(()));
    app.get_text("Elsewhere");
}

#[test]
fn a_click_opens_and_a_click_beside_closes() {
    let app = start(three());
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.move_to(20.0, 400.0);
    app.press_at(1, (20.0, 400.0));
    wait_no_dialog(&app);
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.click_text("Second");
    wait_open(&app, OTHER_ID);
    wait_no_dialog(&app);
}

#[test]
fn a_missing_vault_is_marked_and_removed() {
    let setup = three();
    fs::remove_dir_all(setup.root().join("Gone.cerbo")).unwrap();
    let app = start(setup);
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.get("vault-missing");
    wait_words(&app, "Remove Missing (1)");
    shot(&app, "vaults-selector-missing.png");
    // Picking it asks to remove it.
    app.key("End");
    wait_focus(&app, "Gone.cerbo");
    app.key("Return");
    wait_dialog(&app, "vault-remove-dialog");
    wait_words(&app, "no longer exists");
    app.key("Escape");
    wait_dialog(&app, "vault-selector-dialog");
    assert!(registry(&app).contains("Gone"));
    app.click("vault-selector-remove-missing");
    wait_dialog(&app, "vault-remove-dialog");
    shot(&app, "vaults-remove-missing.png");
    app.click_text("Remove");
    wait_dialog(&app, "vault-selector-dialog");
    app.gone("vault-missing");
    app.gone("vault-selector-remove-missing");
    assert!(!registry(&app).contains("Gone"));
    assert_eq!(texts(&app, "vault-row").len(), 2);
}

#[test]
fn removing_the_open_vault_opens_the_next_and_then_none() {
    let setup = Setup::new().vault();
    setup.other_vault(OTHER_ID, "Second");
    let app = start(setup);
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.key("Delete");
    wait_dialog(&app, "vault-remove-dialog");
    wait_words(&app, "Add Vault brings it back");
    // The harmless answer has the focus.
    app.key("Return");
    wait_dialog(&app, "vault-selector-dialog");
    assert!(registry(&app).contains(VAULT_ID));
    app.key("Delete");
    wait_dialog(&app, "vault-remove-dialog");
    app.click_text("Remove");
    wait_open(&app, OTHER_ID);
    assert!(app.root().join(VAULT_DIR).join("cerbo.toml").exists());
    assert!(!registry(&app).contains(VAULT_ID));

    if app.probe("dialog", json!(null)).is_null() {
        app.key("ctrl+o");
    }
    wait_dialog(&app, "vault-selector-dialog");
    app.click("vault-remove");
    wait_dialog(&app, "vault-remove-dialog");
    app.click_text("Remove");
    app.wait_state("vault", &json!(null));
    app.get("empty-new-vault");
    wait_no_dialog(&app);
    assert_eq!(app.get("toolbar-vault-name").text(), "Add Vault");
    shot(&app, "vaults-none.png");
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.get("vault-selector-empty");
    shot(&app, "vaults-selector-empty.png");
}

#[test]
fn a_long_path_keeps_its_end() {
    let setup = Setup::new().vault();
    let deep = setup.root().join("a-very-long-folder-name-for-a-test/another-long-folder-name/and-one-more-of-them");
    let path = deep.join("vault.cerbo");
    vault_at(&path, OTHER_ID);
    setup.register(OTHER_ID, VAULT_NAME, &path);
    let app = start(setup);
    app.as_phone();
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    shot(&app, "vaults-selector-long-path.png");
    let row = app.tree().into_iter().rfind(|n| n.name() == "vault-row").unwrap();
    assert_eq!(row.0["tooltip"], json!(path.to_str().unwrap()));
    let ends: Vec<Node> = app.tree().into_iter().filter(|n| n.text() == "/vault.cerbo" && n.visible()).collect();
    assert_eq!(ends.len(), 2);
    let widths: Vec<f64> = ends.iter().map(|n| n.bounds()[2]).collect();
    assert!((widths[0] - widths[1]).abs() < 1.0, "{widths:?}");
}

#[test]
fn fits_a_phone_and_the_drawer_has_the_button() {
    let app = start(three());
    app.as_phone();
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.expect_on_screen("vault-row");
    app.expect_on_screen("vault-selector-new");
    shot(&app, "vaults-selector-phone.png");
    app.key("Escape");
    wait_no_dialog(&app);
    app.click("header-sidebar");
    app.expect_on_screen("toolbar-vault");
    shot(&app, "vaults-drawer-phone.png");
}

#[test]
fn looks_right_in_the_dark() {
    let setup = three();
    dark(&setup);
    let app = start(setup);
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    shot(&app, "vaults-selector-dark.png");
}

#[test]
fn several_missing_vaults_go_at_once() {
    let setup = three();
    for folder in ["Second.cerbo", "Gone.cerbo"] {
        fs::remove_dir_all(setup.root().join(folder)).unwrap();
    }
    let app = start(setup);
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    wait_words(&app, "Remove Missing (2)");
    app.click("vault-selector-remove-missing");
    wait_dialog(&app, "vault-remove-dialog");
    wait_words(&app, "Remove 2 Vaults From List?");
    wait_words(&app, "“Second”, “Gone”");
    app.click_text("Remove");
    wait_dialog(&app, "vault-selector-dialog");
    app.gone("vault-selector-remove-missing");
    assert_eq!(texts(&app, "vault-row").len(), 1);
    assert_eq!(registry(&app).matches("[[vaults]]").count(), 1);
}

#[test]
fn arrows_choose_the_answer() {
    let app = start(three());
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.key("End");
    wait_focus(&app, "Gone.cerbo");
    app.key("Delete");
    wait_dialog(&app, "vault-remove-dialog");
    // There and back again: Cancel.
    app.key("Right");
    app.key("Left");
    app.key("Return");
    wait_dialog(&app, "vault-selector-dialog");
    wait_focus(&app, "Gone.cerbo");
    assert!(registry(&app).contains(THIRD_ID));
    app.key("Delete");
    wait_dialog(&app, "vault-remove-dialog");
    app.key("x");
    app.key("Right");
    app.key("Return");
    app.wait("the vault to go", || (!registry(&app).contains(THIRD_ID)).then_some(()));
}

#[test]
fn the_folder_is_shown_in_the_file_manager() {
    let app = start(with_file_manager(Setup::new().vault()));
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.click("vault-selector-show-folder");
    wait_shown(&app, 1, &app.vault());
    wait_no_dialog(&app);
    command(&app, "vault.showFolder", "Show Folder");
    wait_shown(&app, 2, &app.vault());
    command(&app, "vault.info", "Vault Info");
    wait_dialog(&app, "vault-info-dialog");
    app.click("vault-info-show-folder");
    wait_shown(&app, 3, &app.vault());
}

#[test]
fn enter_adds_the_first_vault() {
    let setup = Setup::new();
    let path = setup.root().join("notes.cerbo");
    vault_at(&path, OTHER_ID);
    let app = setup.picks(&[path.to_str().unwrap()]).start();
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.get("vault-selector-empty");
    assert!(app.find("vault-selector-show-folder").is_none(), "no vault is open");
    app.key("Return");
    wait_open(&app, OTHER_ID);
    wait_no_dialog(&app);
}

#[test]
fn the_footer_adds_a_vault() {
    let setup = Setup::new().vault();
    let path = setup.root().join("notes.cerbo");
    vault_at(&path, OTHER_ID);
    let app = start(setup.picks(&[path.to_str().unwrap()]));
    app.key("ctrl+o");
    wait_dialog(&app, "vault-selector-dialog");
    app.click("vault-selector-add");
    wait_open(&app, OTHER_ID);
    wait_no_dialog(&app);
    assert_eq!(registry(&app).matches("[[vaults]]").count(), 2);
}
