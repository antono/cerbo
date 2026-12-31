//! What opens when `cerbo-gtk` starts: vaults, links, a second start, `--info`.
use cerbo_gtk_e2e::*;
use serde_json::{Value, json};

const OTHER: &str = "00000000-0000-4000-8000-000000000138";

fn title(app: &App, start: &str, vault: &str) {
    let wanted = format!("{start} — {vault}");
    app.wait(&format!("the title {wanted}"), || (app.window_title() == wanted).then_some(()));
}

#[test]
fn the_last_vault_opens_with_a_page() {
    let app = Setup::new().vault().start();
    app.wait_state("vault", &json!(VAULT_ID));
    app.wait_state("open", &json!(TEST_PAGE));
    assert_eq!((app.state("objects"), app.state("mainView")), (json!(1), json!("preview")));
    title(&app, "Index", VAULT_NAME);
    // Opening the vault also starts the daemon.
    let lock = app.root().join("run/cerbo/cerboid.lock");
    app.wait("the daemon", || lock.exists().then_some(()));
    app.screenshot("start-wide.png");
    app.as_phone();
    app.expect_on_screen("header-sidebar");
    app.screenshot("start-phone.png");
}

#[test]
fn an_empty_vault_gets_its_index_page() {
    let setup = Setup::new();
    let page = setup.other_vault(OTHER, "Empty");
    std::fs::remove_dir_all(setup.root().join("Empty.cerbo/vault").join(page)).unwrap();
    let app = setup.start();
    title(&app, "Index", "Empty");
    assert_eq!(app.state("objects"), json!(1));
}

#[test]
fn a_link_opens_its_page() {
    let app = Setup::new().vault().arg(format!("cerbo://{VAULT_ID}/{TEST_PAGE}")).start();
    app.wait_state("open", &json!(TEST_PAGE));
    title(&app, "Index", VAULT_NAME);
}

#[test]
fn a_link_without_a_vault_belongs_to_the_last_one() {
    let setup = Setup::new().vault();
    let page = add_page(setup.root(), &setup.vault_path(), "Second", None, "# Second\n");
    let app = setup.arg(format!("cerbo:///{page}")).start();
    app.wait_state("open", &json!(page));
}

#[test]
fn a_link_into_another_vault_opens_only_that_one() {
    let setup = Setup::new().vault();
    let page = setup.other_vault(OTHER, "Other");
    let app = setup.arg(format!("cerbo://{OTHER}/{page}")).start();
    app.wait_state("vault", &json!(OTHER));
    app.wait_state("open", &json!(page));
    title(&app, "Elsewhere", "Other");
    assert_eq!(app.state("steps"), json!(1), "the last vault was not opened before");
}

#[test]
fn a_link_nobody_can_follow_is_said_and_the_vault_opens() {
    let app = Setup::new().vault().arg(format!("cerbo://{OTHER}/{TEST_PAGE}")).start();
    app.wait("the message", || {
        app.tree().into_iter().find(|n| n.text().contains("a vault that is not registered here"))
    });
    app.wait_state("open", &json!(TEST_PAGE));
}

#[test]
fn a_link_goes_to_the_running_app() {
    let setup = Setup::new().vault();
    let page = setup.other_vault(OTHER, "Other");
    let mut app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    let second = app.start_again(&[&format!("cerbo://{OTHER}/{page}")]);
    assert!(app.wait_exit_of(second).success());
    app.wait_state("open", &json!(page));
    title(&app, "Elsewhere", "Other");
    assert_eq!(app.windows(), 1);
}

#[test]
fn a_start_without_a_link_opens_a_window_of_its_own() {
    let mut app = Setup::new().vault().start();
    app.wait_state("open", &json!(TEST_PAGE));
    app.start_again(&[]);
    app.wait("a second window", || (app.windows() == 2).then_some(()));
    // The first one still takes the links.
    let page = add_page(app.root(), &app.vault(), "Second", None, "# Second\n");
    let third = app.start_again(&[&format!("cerbo:///{page}")]);
    assert!(app.wait_exit_of(third).success());
    app.wait_state("open", &json!(page));
}

#[test]
fn a_change_by_another_program_reaches_the_lists() {
    let app = Setup::new().vault().start();
    app.wait_state("open", &json!(TEST_PAGE));
    for n in 0..5 {
        add_page(app.root(), &app.vault(), &format!("Page {n}"), None, "137\n");
    }
    app.wait_state("objects", &json!(6));
}

#[test]
fn info_and_version_are_printed_without_a_window() {
    let mut app = Setup::new().vault().start();
    app.wait_state("open", &json!(TEST_PAGE));
    let second = app.start_again(&["--info"]);
    assert!(app.wait_exit_of(second).success());
    let (log, folder) = (app.log(), app.vault());
    assert!(log.contains("Vaults: 1 registered"), "{log}");
    assert!(log.contains(&format!("├── {VAULT_NAME} ({}) - 1 pages", folder.display())), "{log}");
    let second = app.start_again(&["--version"]);
    assert!(app.wait_exit_of(second).success());
    assert!(app.log().contains(concat!("cerbo-gtk ", env!("CARGO_PKG_VERSION"))), "{}", app.log());
    let second = app.start_again(&["--debug", &format!("cerbo:///{TEST_PAGE}")]);
    assert!(app.wait_exit_of(second).success());
    assert!(app.log().contains("Debug mode enabled"), "{}", app.log());
    assert_eq!(app.windows(), 1);
}

#[test]
fn a_broken_window_size_is_ignored_and_the_new_one_is_kept() {
    let setup = Setup::new();
    setup.config("ui.toml", "[windowBounds]\nwidth = inf\nheight = -137.0\n");
    let mut app = setup.start();
    app.resize((1370, 700));
    app.key("ctrl+q");
    assert!(app.wait_exit());
    let kept = std::fs::read_to_string(app.root().join("config/cerbo/ui.toml")).unwrap();
    assert!(kept.contains("width = 1370.0") && kept.contains("height = 700.0"), "{kept}");
}

#[test]
fn preferences_have_the_general_page() {
    let app = Setup::new().vault().start();
    app.wait_state("open", &json!(TEST_PAGE));
    app.key("ctrl+,");
    app.get("preferences-dialog");
    app.get("preferences-style");
    app.click("preferences-zoom-in");
    app.wait("110%", || (app.get("preferences-zoom-reset").text() == "110%").then_some(()));
    app.screenshot("preferences.png");
    app.click("preferences-zoom-reset");
    app.as_phone();
    app.expect_on_screen("preferences-zoom-in");
    app.screenshot("preferences-phone.png");
    app.key("Escape");
    app.gone("preferences-dialog");
    assert_eq!(app.probe("icons.missing", Value::Null), json!([]));
}
