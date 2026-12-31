//! What can be done with the open page from the window, in the whole app.
use cerbo_core::{page, temporary};
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fmt::Write as _;

struct Pages {
    app: App,
    first: String,
    second: String,
}

/// "First" is long and in the folder `notes`; "Second" is in the root.
fn open() -> Pages {
    let setup = Setup::new().vault();
    let mut text = "# First\n\n137 words.\n\n".to_owned();
    for part in 1..=60 {
        write!(text, "## Part {part}\n\nLine of part {part}.\n\n").unwrap();
    }
    let first = add_page(setup.root(), &setup.vault_path(), "First", Some("notes"), &text);
    let second = add_page(setup.root(), &setup.vault_path(), "Second", None, "# Second\n");
    let app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    app.as_desktop();
    Pages { app, first, second }
}

fn open_first(it: &Pages) {
    it.app.click_text("First");
    it.app.wait_state("open", &json!(it.first));
}

fn menu(app: &App, entry: &str) {
    app.click("page-menu");
    app.click_text(entry);
}

/// How far the scroller in this widget is.
fn scrolled(app: &App, widget: &str) -> f64 {
    app.probe("scroll.place", json!({ "widget": widget }))["value"].as_f64().unwrap_or(-1.0)
}

fn dialog(app: &App, name: Option<&str>) {
    app.wait(&format!("the dialog {name:?}"), || (app.probe("dialog", json!(null)) == json!(name)).then_some(()));
}

/// The dialog is open and has the focus.
fn dialog_ready(app: &App, name: &str) {
    dialog(app, Some(name));
    app.wait("the focus in the dialog", || {
        app.tree()
            .iter()
            .any(|n| n.0["focus"] == true && n.0["path"].as_str().is_some_and(|p| p.contains(&format!("/{name}/"))))
            .then_some(())
    });
}

#[test]
fn copy_link_puts_a_markdown_link_on_the_clipboard() {
    let it = open();
    open_first(&it);
    menu(&it.app, "Copy Link");
    it.app.get_text("Link copied");
    assert_eq!(it.app.copied(), format!("[First](cerbo:///{})", it.first));
}

#[test]
fn reveal_shows_the_hidden_sidebar_with_the_page() {
    let it = open();
    open_first(&it);
    let (app, row) = (&it.app, format!("tree-row-{}", it.first));
    app.click("tree-folder-notes");
    app.gone(&row);
    app.key("ctrl+\\");
    app.gone("area-tree-sidebar");
    menu(app, "Reveal in Sidebar");
    app.wait_state("treeShown", &json!(true));
    app.expect_on_screen(&row);
}

#[test]
fn single_letters_work_on_the_page_that_is_read() {
    let it = open();
    open_first(&it);
    let app = &it.app;
    app.click("page-preview");
    for (key, place) in [("j", 100.0), ("Down", 200.0), ("k", 100.0), ("Up", 0.0)] {
        app.key(key);
        app.wait(&format!("{key} to scroll to {place}"), || {
            ((scrolled(app, "page-preview") - place).abs() < 1.0).then_some(())
        });
    }
    for (key, name) in [("r", "rename-dialog"), ("m", "move-dialog")] {
        app.key(key);
        dialog_ready(app, name);
        app.key("Escape");
        dialog(app, None);
    }
    app.key("Delete");
    app.get_text("Moved “First” to the trash");
    app.wait("another page", || (app.state("open") != json!(it.first)).then_some(()));
    app.click_text("Undo");
    app.get_text("First");
    // Where text is written they are letters.
    app.click_text("Second");
    app.wait_state("open", &json!(it.second));
    app.key("ctrl+e");
    app.wait_state("mainView", &json!("editor"));
    app.type_text("rmj");
    app.wait("the letters in the text", || app.state("text").as_str().is_some_and(|t| t.contains("rmj")).then_some(()));
    dialog(app, None);
}

#[test]
fn each_tab_of_the_right_panel_keeps_its_place() {
    let it = open();
    open_first(&it);
    let app = &it.app;
    app.key("ctrl+alt+3");
    app.expect_on_screen("outline-panel");
    app.get_text("Part 1");
    app.wait("the outline to scroll", || {
        app.wheel("outline-panel", 2);
        (scrolled(app, "outline-panel") > 100.0).then_some(())
    });
    app.settle();
    let place = app.wait("it to stand still", || {
        let before = scrolled(app, "outline-panel");
        app.settle();
        (scrolled(app, "outline-panel") == before).then_some(before)
    });
    app.key("ctrl+alt+2");
    app.gone("outline-panel");
    app.expect_on_screen("right-tab-outline");
    app.key("ctrl+alt+3");
    app.get("outline-panel");
    assert_eq!(scrolled(app, "outline-panel"), place);
}

#[test]
fn a_menu_is_walked_with_arrows_and_letters() {
    let it = open();
    let app = &it.app;
    app.click("primary-menu");
    app.get_text("About Cerbo");
    let focus = || app.tree().into_iter().find(|n| n.0["focus"] == true).map(|n| n.bounds()[1]);
    let first = focus().expect("the first entry has the focus");
    app.key("Down");
    let second = focus().unwrap();
    assert!(second > first);
    app.key("k");
    assert_eq!(focus(), Some(first));
    app.key("j");
    assert_eq!(focus(), Some(second));
    app.key("Up");
    app.key("Up");
    let last = focus().unwrap();
    assert!(last > second, "it goes round");
    app.key("j");
    assert_eq!(focus(), Some(first), "and so do the letters");
    // A menu does not stay behind when its button moves away.
    app.resize((1100, 700));
    app.wait("the menu to go", || app.find_text("About Cerbo").is_none().then_some(()));
    // A second press on the button closes it.
    app.click("page-menu");
    app.get_text("Copy Link");
    app.click("page-menu");
    app.wait("the menu to go", || app.find_text("Copy Link").is_none().then_some(()));
}

#[test]
fn on_a_phone_the_sidebar_has_the_menus_and_goes_when_something_is_picked() {
    let it = open();
    let app = &it.app;
    app.as_phone();
    app.click("header-sidebar");
    for name in ["area-tree-sidebar", "new-menu", "toolbar-vault", "header-search", "primary-menu"] {
        app.expect_on_screen(name);
    }
    app.click("primary-menu");
    app.click_text("About Cerbo");
    app.expect_on_screen("about-dialog");
    app.screenshot("about-phone.png");
    app.key("Escape");
    app.gone("about-dialog");
    app.click_text("Second");
    app.wait_state("open", &json!(it.second));
    app.gone("area-tree-sidebar");
    app.expect_on_screen("header-back");
    app.expect_on_screen("header-forward");
    app.click("header-back");
    app.wait_state("open", &json!(TEST_PAGE));
}

#[test]
fn about_gives_the_facts_for_a_bug_report() {
    let it = open();
    let app = &it.app;
    app.click("primary-menu");
    app.click_text("About Cerbo");
    app.get("about-dialog");
    app.click_text("Troubleshooting");
    app.click_text("Debugging Information");
    app.click_text("Copy Text");
    let copied = app.copied();
    for name in [
        "Version",
        "Commit",
        "Date",
        "Build",
        "System",
        "GTK",
        "libadwaita",
        "Protocol",
        "Daemon",
        "Config",
        "Cache",
        "Vault storage",
    ] {
        assert!(copied.lines().any(|l| l.starts_with(&format!("{name}: "))), "{name} is not in {copied}");
    }
}

/// What an agent does with `page_create` and "temporary".
fn add_temporary(app: &App, title: &str) -> String {
    let ctx = temporary::ctx(&app.root().join("cache/cerbo"), VAULT_ID).unwrap();
    let uuid = page::page_create_with_metadata(&ctx, title.into(), None, None).unwrap();
    page::page_write(&ctx, uuid.clone(), format!("# {title}\n\n137\n")).unwrap();
    uuid
}

fn follow(app: &mut App, uuid: &str) {
    let second = app.start_again(&[&format!("cerbo:///{uuid}")]);
    assert!(app.wait_exit_of(second).success());
}

#[test]
fn a_temporary_object_is_saved_or_discarded_from_its_bar() {
    let Pages { mut app, .. } = open();
    app.wait_state("daemon", &json!("Connected"));
    let (kept, lost) = (add_temporary(&app, "Answer"), add_temporary(&app, "Other Answer"));
    follow(&mut app, &kept);
    app.wait_state("open", &json!(kept));
    app.get("temporary-bar");
    app.get_text("Temporary note");
    app.get_text("It is not in your vault and is deleted when Cerbo closes.");
    app.screenshot("temporary-bar.png");
    let ([x, _, w, _], [at, _, width, _]) = (app.get("temporary-bar").bounds(), app.get("temporary-discard").bounds());
    assert!(x + w - at - width <= 13.0, "the buttons are at the end");
    app.as_phone();
    app.expect_on_screen("temporary-save");
    app.expect_on_screen("temporary-discard");
    app.screenshot("temporary-bar-phone.png");
    app.as_desktop();
    app.click("temporary-save");
    app.gone("temporary-bar");
    assert_eq!(app.state("open"), json!(kept));
    assert!(app.vault().join("vault").join(&kept).exists());

    follow(&mut app, &lost);
    app.wait_state("open", &json!(lost));
    app.click("temporary-discard");
    dialog_ready(&app, "discard-temporary-dialog");
    app.get_text("“Other Answer” is deleted at once. It was never in your vault, so it cannot be restored.");
    app.key("Escape");
    dialog(&app, None);
    app.get("temporary-bar");
    app.click("temporary-discard");
    dialog_ready(&app, "discard-temporary-dialog");
    app.click_text("Discard");
    app.gone("temporary-bar");
    follow(&mut app, &lost);
    app.get_text("This temporary object is gone: it was deleted when Cerbo closed.");
    assert_ne!(app.state("open"), json!(lost));
}
