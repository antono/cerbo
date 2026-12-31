//! Moving between objects, links and menus, in the whole app.
use cerbo_gtk_e2e::*;
use serde_json::json;

struct Pages {
    app: App,
    first: String,
    second: String,
}

fn open() -> Pages {
    let setup = Setup::new().vault();
    let page =
        |title: &str| add_page(setup.root(), &setup.vault_path(), title, None, &format!("# {title}\n\n137 words.\n"));
    let (first, second) = (page("First"), page("Second"));
    let app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    app.as_desktop();
    Pages { app, first, second }
}

fn says(app: &App, text: &str) {
    app.wait(text, || app.tree().into_iter().find(|n| n.visible() && n.text().contains(text)));
}

#[test]
fn back_and_forward_walk_the_opened_objects() {
    let Pages { app, first, second } = open();
    assert!(!app.get("header-back").enabled() && !app.get("header-forward").enabled());
    app.click_text("First");
    app.wait_state("open", &json!(first));
    app.click_text("Second");
    app.wait_state("open", &json!(second));
    assert_eq!(app.state("steps"), json!(3));
    // The open one again is no step.
    app.click_text("Second");
    app.settle();
    assert_eq!(app.state("steps"), json!(3));

    app.key("alt+Left");
    app.wait_state("open", &json!(first));
    app.click("header-back");
    app.wait_state("open", &json!(TEST_PAGE));
    assert!(!app.get("header-back").enabled());
    app.click("header-forward");
    app.wait_state("open", &json!(first));
    app.key("alt+Right");
    app.wait_state("open", &json!(second));
    assert!(!app.get("header-forward").enabled());

    // Opening after going back drops what was ahead.
    app.key("alt+Left");
    app.wait_state("open", &json!(first));
    app.click_text("Index");
    app.wait_state("open", &json!(TEST_PAGE));
    assert_eq!(app.state("steps"), json!(3));
    assert!(!app.get("header-forward").enabled());
}

#[test]
fn a_step_whose_page_is_gone_is_passed_over() {
    let Pages { app, first, second } = open();
    app.click_text("First");
    app.wait_state("open", &json!(first));
    app.click_text("Second");
    app.wait_state("open", &json!(second));
    let ctx = vault_ctx(app.root(), &app.vault());
    cerbo_core::page::page_delete(&ctx, first).unwrap();
    app.wait("the row to go", || app.find_text("First").is_none().then_some(()));
    app.key("alt+Left");
    app.wait_state("open", &json!(TEST_PAGE));
}

#[test]
fn a_dead_link_says_what_is_wrong() {
    let Pages { mut app, .. } = open();
    let gone = "00000000-0000-4000-8000-000000000999";
    for (link, text) in [
        ("cerbo:nonsense".to_owned(), "cannot open the link"),
        (format!("cerbo:///{gone}"), "Nothing in this vault has the id"),
    ] {
        let second = app.start_again(&[&link]);
        assert!(app.wait_exit_of(second).success());
        says(&app, text);
        assert_eq!(app.state("open"), json!(TEST_PAGE));
    }
    app.screenshot("dead-link.png");
}

#[test]
fn the_primary_menu_works_from_the_keyboard() {
    let Pages { app, .. } = open();
    app.click("primary-menu");
    app.get_text("Keyboard Shortcuts");
    app.key("Escape");
    app.wait("the menu to close", || app.find_text("About Cerbo").is_none().then_some(()));
    let focus = app.tree().into_iter().find(|n| n.0["focus"] == true);
    assert!(focus.is_some(), "the focus is still in the window");
    // A press on the button of the open menu closes it.
    app.click("primary-menu");
    app.get_text("About Cerbo");
    app.key("Up");
    app.key("Return");
    app.get("about-dialog");
    app.screenshot("about.png");
    app.key("Escape");
    app.gone("about-dialog");
}

#[test]
fn the_style_is_in_the_menu_and_named_after_the_other_one() {
    let Pages { app, .. } = open();
    app.click("primary-menu");
    app.click_text("Dark Style");
    app.wait_state("theme", &json!("dark"));
    app.click("primary-menu");
    app.click_text("Light Style");
    app.wait_state("theme", &json!("light"));
    app.click("primary-menu");
    app.get_text("Dark Style");
}

#[test]
fn the_new_menu_makes_objects_at_once() {
    let Pages { app, .. } = open();
    app.click("new-menu");
    app.settle();
    app.screenshot("new-menu.png");
    let place = |text: &str| app.get_text(text).bounds()[1];
    let order = ["New Note", "New View", "New Database", "New Canvas", "New Folder…"].map(place);
    assert!(order.is_sorted(), "{order:?}");
    app.click_text("New Database");
    app.wait_state("mainView", &json!("database"));
    app.key("ctrl+n");
    app.wait("a new note", || (app.state("mainView") == json!("editor")).then_some(()));
    assert_ne!(app.state("open"), json!(TEST_PAGE));
}

#[test]
fn the_page_menu_names_what_can_be_done_with_the_page() {
    let Pages { app, .. } = open();
    app.click("page-menu");
    for text in ["Rename…", "Move…", "Copy Link", "Reveal in Sidebar", "Move to Trash"] {
        app.get_text(text);
    }
    app.screenshot("page-menu.png");
    app.key("Escape");
    app.as_phone();
    app.click("page-menu");
    app.get_text("Move to Trash");
    app.screenshot("page-menu-phone.png");
}

#[test]
fn what_covers_the_page_has_its_name_in_the_header() {
    let Pages { app, .. } = open();
    app.click("trash-button");
    app.wait_state("mainView", &json!("trash"));
    app.wait("its name", || (app.get("window-title").text() == "Trash").then_some(()));
    assert_eq!(app.window_title(), "Index — E2E Vault");
    app.gone("page-menu");
    app.screenshot("trash-title.png");
    // Opening something leaves it.
    app.click_text("First");
    app.wait_state("mainView", &json!("preview"));
    app.get("page-menu");
}

#[test]
fn keys_of_the_page_are_not_for_text_fields() {
    let Pages { app, first, .. } = open();
    app.click_text("First");
    app.wait_state("open", &json!(first));
    app.key("ctrl+p");
    app.wait_state("open", &json!(first));
    app.type_text("rmj");
    // Alt with an arrow belongs to the text.
    app.key("alt+Left");
    app.settle();
    assert_eq!(app.state("open"), json!(first));
    app.key("Escape");
    app.key("Escape");
    app.key("alt+Left");
    app.wait_state("open", &json!(TEST_PAGE));
}
