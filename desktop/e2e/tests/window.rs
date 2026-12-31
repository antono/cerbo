//! `cerbo-gtk` starts and every area is in its place.
use cerbo_gtk_e2e::*;
use serde_json::{Value, json};

#[test]
fn the_app_starts_with_every_area_in_its_slot() {
    let app = App::start();
    let names: Vec<String> = app.tree().iter().map(|n| n.name().to_owned()).collect();
    for name in [
        "area-shell-window",
        "notices",
        "area-shell-empty",
        "area-tree-sidebar",
        "trash-view",
        "area-editor-editor",
        "area-preview-preview",
        "area-preview-image",
        "area-preview-pdf",
        "attachments-panel",
        "outline-panel",
        "database-viewer",
        "canvas-viewer",
        "area-viewers-ontology",
        "area-knowledge-links",
        "vault-history",
        "object-diff",
        "history-panel",
        "area-agent-agent",
    ] {
        assert!(names.iter().any(|n| n == name), "{name} is not in the window: {names:?}");
    }
    app.expect_on_screen("area-tree-sidebar");
    app.expect_on_screen("area-shell-empty");
    app.get_text("Welcome to Cerbo");
    assert_eq!(app.window_title(), "Cerbo");
    app.screenshot("window-wide.png");
}

#[test]
fn every_icon_is_in_the_theme() {
    assert_eq!(App::start().probe("icons.missing", Value::Null), json!([]));
}

#[test]
fn the_sidebar_covers_the_content_on_a_phone() {
    let app = App::start();
    app.wait_state("width", &json!("Wide"));
    app.as_phone();
    app.wait_state("width", &json!("Narrow"));
    app.gone("area-tree-sidebar");
    for name in ["header-sidebar", "empty-new-vault"] {
        app.expect_on_screen(name);
    }
    app.screenshot("window-phone.png");
    app.click("header-sidebar");
    app.wait_state("treeShown", &json!(true));
    app.expect_on_screen("area-tree-sidebar");
    app.expect_on_screen("primary-menu");
    app.screenshot("window-phone-sidebar.png");
    app.key("Escape");
    app.gone("area-tree-sidebar");
    app.as_desktop();
    app.get("area-tree-sidebar");
    app.resize(SMALLEST);
    app.expect_on_screen("header-sidebar");
}

#[test]
fn hotkeys_menus_and_dialogs_work() {
    let app = App::start();
    app.key("F9");
    app.gone("area-tree-sidebar");
    app.key("ctrl+\\");
    app.get("area-tree-sidebar");

    app.click("primary-menu");
    app.screenshot("primary-menu.png");
    app.click_text("Keyboard Shortcuts");
    app.get("shortcuts-dialog");
    app.screenshot("shortcuts.png");
    app.key("Escape");
    app.gone("shortcuts-dialog");

    // F10 opens the primary menu.
    app.key("F10");
    app.click_text("About Cerbo");
    app.get("about-dialog");
    app.key("Escape");
    app.gone("about-dialog");
}

#[test]
fn the_dark_style_reaches_the_window() {
    let app = App::start();
    app.key("ctrl+t");
    app.wait_state("theme", &json!("dark"));
    app.screenshot("window-dark.png");
    app.key("ctrl+t");
    app.wait_state("theme", &json!("light"));
}

#[test]
fn closing_the_window_ends_the_app() {
    let mut app = App::start();
    app.key("ctrl+q");
    assert!(app.wait_exit(), "it did not end well");
}
