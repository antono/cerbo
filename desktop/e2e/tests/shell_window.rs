//! The window itself: its place, its end, and what goes wrong around it.
use cerbo_gtk_e2e::*;
use serde_json::json;

fn open() -> App {
    let app = Setup::new().vault().start();
    app.wait_state("open", &json!(TEST_PAGE));
    app
}

fn settings(app: &App) -> String {
    std::fs::read_to_string(app.root().join("config/cerbo/ui.toml")).unwrap_or_default()
}

#[test]
fn the_window_is_moved_by_its_bar_and_resized_at_its_edges() {
    let app = open();
    app.as_desktop();
    let place = |what: &str, wanted: [i32; 4]| {
        app.wait(what, || {
            let now = app.window_place();
            now.iter().zip(wanted).all(|(a, b)| (a - b).abs() <= 2).then_some(())
        });
        app.settle();
    };
    let [left, top, width, height] = app.window_place();
    // Free space in the bar; a button there is no handle.
    let bar = app.get("content-header").bounds();
    let title = app.get("window-title").bounds();
    let from = (title[0] - 60.0, bar[1] + bar[3] / 2.0);
    app.drag(from, (from.0 + 100.0, from.1 + 80.0));
    place("the window to move", [left + 100, top + 80, width, height]);
    app.drag((from.0 + 100.0, from.1 + 80.0), from);
    place("the window to come back", [left, top, width, height]);
    let (right, bottom) = (f64::from(left + width) - 3.0, f64::from(top + height) - 3.0);
    app.drag((right, 400.0), (right - 100.0, 400.0));
    place("a narrower window", [left, top, width - 100, height]);
    app.drag((600.0, bottom), (600.0, bottom - 60.0));
    place("a lower window", [left, top, width - 100, height - 60]);
    app.drag((right - 100.0, bottom - 60.0), (right - 50.0, bottom - 30.0));
    place("both at once", [left, top, width - 50, height - 30]);
}

#[test]
fn a_window_manager_that_closes_the_window_loses_nothing() {
    let mut app = open();
    app.key("ctrl+e");
    app.wait_state("mainView", &json!("editor"));
    app.key("ctrl+End");
    app.resize((1137, 700));
    app.type_text("Last words 137");
    app.close_window();
    assert!(app.wait_exit(), "it did not end well");
    let kept = settings(&app);
    assert!(kept.contains("width = 1137.0") && kept.contains("height = 700.0"), "{kept}");
    let page = app.vault().join("vault").join(TEST_PAGE).join("page.md");
    assert!(std::fs::read_to_string(page).unwrap().contains("Last words 137"));
}

/// The index is still built then, by a thread that does not know of the end.
#[test]
fn quitting_right_after_the_start_ends_well() {
    for _ in 0..5 {
        let setup = Setup::new().vault();
        for n in 0..40 {
            add_page(setup.root(), &setup.vault_path(), &format!("Page {n}"), None, "137 words.\n");
        }
        let mut app = setup.start();
        app.wait_state("open", &json!(TEST_PAGE));
        app.key("ctrl+q");
        assert!(app.wait_exit(), "it did not end well");
    }
}

#[test]
fn a_guide_file_that_cannot_follow_a_change_is_said() {
    let app = open();
    // A mark with no end: Cerbo does not know what of the file is its own.
    std::fs::write(app.vault().join("README.md"), "<!-- cerbo:begin -->\nMine, 137\n").unwrap();
    app.key("ctrl+n");
    app.wait("the warning", || {
        app.tree().into_iter().find(|n| n.visible() && n.text().starts_with("Warning: README.md was not updated"))
    });
    app.screenshot("guide-warning.png");
}

#[test]
fn the_app_goes_on_without_the_daemon_and_finds_the_next_one() {
    let setup = Setup::new().vault();
    let page = add_page(setup.root(), &setup.vault_path(), "Second", None, "# Second\n");
    let app = setup.start();
    app.wait_state("daemon", &json!("Connected"));
    let lock = app.root().join("run/cerbo/cerboid.lock");
    let pid = || std::fs::read_to_string(&lock).ok().and_then(|t| t.trim().parse::<u32>().ok());
    let first = pid().expect("the daemon's number");
    let ended = std::process::Command::new("kill").args(["-KILL", &first.to_string()]).status().unwrap();
    assert!(ended.success());
    app.wait("the loss", || (app.state("daemon") != json!("Connected")).then_some(()));
    app.click_text("Second");
    app.wait_state("open", &json!(page));
    app.key("ctrl+n");
    app.wait_state("objects", &json!(3));
    app.wait_state("daemon", &json!("Connected"));
    assert_ne!(pid(), Some(first));
}

#[test]
fn with_nothing_open_the_window_says_what_to_do() {
    let app = open();
    app.click("page-menu");
    app.click_text("Move to Trash");
    app.get("area-shell-empty");
    app.get_text("Nothing Open");
    app.wait("the vault's name", || (app.window_title() == VAULT_NAME).then_some(()));
    app.gone("header-right-panel");
    app.gone("page-menu");
    app.screenshot("nothing-open.png");
    app.as_phone();
    app.expect_on_screen("area-shell-empty");
    app.click("header-sidebar");
    app.click("new-menu");
    app.click_text("New Note");
    app.wait_state("mainView", &json!("editor"));
}

#[test]
fn the_first_window_has_room_for_three_panes() {
    let setup = Setup::new().vault();
    // Without a remembered size.
    setup.config("ui.toml", "");
    let app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    let [_, _, width, height] = app.window_place();
    assert_eq!((width, height), (1200, 760));
    app.wait_state("width", &json!("Wide"));
    app.key("ctrl+shift+\\");
    app.wait_state("rightShown", &json!(true));
    app.expect_on_screen("area-knowledge-links");
    app.expect_on_screen("area-tree-sidebar");
    // A long name may be cut there; the tooltip has it whole.
    let tooltip = app.get("toolbar-vault").0["tooltip"].as_str().unwrap_or_default().to_owned();
    assert_eq!(tooltip.lines().next(), Some(VAULT_NAME));
}

#[test]
fn a_window_is_never_smaller_than_the_least() {
    let setup = Setup::new().vault();
    setup.config("ui.toml", "[windowBounds]\nwidth = 330.0\nheight = 250.0\n");
    let app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    let [_, _, width, height] = app.window_place();
    assert_eq!((width, height), (360, 294));
}

#[test]
fn with_vaults_but_none_open_one_can_be_chosen() {
    let setup = Setup::new();
    setup.register("00000000-0000-4000-8000-000000000138", "Moved Away", &setup.root().join("gone.cerbo"));
    let app = setup.start();
    app.wait("the list of vaults", || (app.find_text("No Vault Open").is_some()).then_some(()));
    assert_eq!(app.state("vault"), json!(null));
    app.get_text("Choose a vault to see what is in it.");
    app.get_text("Choose one of your vaults, or add another one.");
    assert!(app.find("tree-add-vault").is_none());
    assert!(app.get("empty-choose-vault").has_class("suggested-action"));
    assert!(!app.get("empty-new-vault").has_class("suggested-action"));
    app.screenshot("vault-none-open.png");
    for button in ["tree-choose-vault", "empty-choose-vault"] {
        app.click(button);
        app.get("vault-selector-dialog");
        app.key("Escape");
        app.gone("vault-selector-dialog");
    }
}

#[test]
fn without_a_vault_there_is_nothing_to_make() {
    let app = App::start();
    assert!(!app.get("new-menu").enabled(), "its menu would be empty");
    assert_eq!(app.get("toolbar-vault-name").text(), "Add Vault");
    app.get_text("Add a vault to get started.");
    assert!(app.find("empty-choose-vault").is_none(), "there is none to choose");
    assert!(app.find("tree-choose-vault").is_none());
    for name in ["empty-new-vault", "empty-add-vault", "empty-clone-vault", "tree-add-vault"] {
        assert!(app.get(name).enabled(), "{name}");
    }
    app.key("ctrl+n");
    app.settle();
    assert_eq!(app.state("open"), json!(null));
}
