//! Hotkeys, the shortcuts dialog and what is remembered, in the whole app.
use cerbo_gtk_e2e::*;
use serde_json::json;

fn open() -> App {
    let app = Setup::new().vault().start();
    app.wait_state("open", &json!(TEST_PAGE));
    app
}

fn kept(app: &App, file: &str, text: &str) {
    let path = app.root().join("config/cerbo").join(file);
    app.wait(&format!("{text} in {file}"), || {
        std::fs::read_to_string(&path).unwrap_or_default().contains(text).then_some(())
    });
}

#[test]
fn a_hotkey_works_with_a_layout_without_latin_letters() {
    let app = open();
    app.wait_state("mode", &json!("Preview"));
    app.relabel_key('e', 'у');
    app.key("ctrl+у");
    app.wait_state("mode", &json!("Write"));
    app.key("ctrl+у");
    app.wait_state("mode", &json!("Preview"));
    app.relabel_key('t', 'е');
    app.key("ctrl+е");
    app.wait_state("theme", &json!("dark"));
}

#[test]
fn the_shortcuts_dialog_opens_and_closes() {
    let app = open();
    app.key("F1");
    app.get("shortcuts-dialog");
    let texts: Vec<String> =
        app.tree().iter().skip_while(|n| n.name() != "shortcuts-dialog").map(|n| n.text().to_owned()).collect();
    let mut last = 0;
    for section in ["General", "Navigation", "Sidebar", "Preview"] {
        if let Some(at) = texts.iter().position(|t| t == section) {
            assert!(at >= last, "{section} is out of order");
            last = at;
        } else {
            assert_eq!(section, "Sidebar", "only the tree adds that one");
        }
    }
    for text in ["Open page search", "Show or hide the sidebar", "Go back in history", "Rename current note"] {
        assert!(texts.iter().any(|t| t == text), "{text} is not listed");
    }
    app.screenshot("shortcuts-wide.png");
    // Its own key, then Esc.
    app.key("F1");
    app.gone("shortcuts-dialog");
    app.key("ctrl+shift+/");
    app.get("shortcuts-dialog");
    app.key("Escape");
    app.gone("shortcuts-dialog");
    app.as_phone();
    app.key("F1");
    app.get("shortcuts-dialog");
    app.screenshot("shortcuts-phone.png");
    app.key("Escape");
    app.gone("shortcuts-dialog");
}

#[test]
fn over_a_dialog_only_some_keys_work() {
    let app = open();
    app.key("ctrl+,");
    app.get("preferences-dialog");
    app.key("ctrl+\\");
    app.settle();
    assert_eq!(app.state("treeShown"), json!(true), "the dialog keeps it away");
    // The style changes and the dialog stays.
    app.key("ctrl+t");
    app.wait_state("theme", &json!("dark"));
    app.get("preferences-dialog");
    app.screenshot("preferences-dark.png");
    // Help closes what is open first.
    app.key("F1");
    app.get("shortcuts-dialog");
    app.gone("preferences-dialog");
}

#[test]
fn the_interface_zoom_is_in_the_menu_and_remembered() {
    let app = open();
    let before = app.get("window-title").bounds()[2];
    app.key("ctrl+shift+=");
    app.key("ctrl+shift+=");
    kept(&app, "ui.toml", "zoom = 1.25");
    app.wait("larger text", || (app.get("window-title").bounds()[2] > before).then_some(()));
    app.screenshot("zoom-125.png");
    app.key("ctrl+shift+-");
    kept(&app, "ui.toml", "zoom = 1.1");
    app.click("primary-menu");
    app.get_text("Zoom In (125%)");
    app.get_text("Zoom Out (100%)");
    app.screenshot("menu-zoom.png");
    app.click_text("Reset Zoom (100%)");
    kept(&app, "ui.toml", "zoom = 1.0");
}

#[test]
fn what_was_chosen_is_there_at_the_next_start() {
    let setup = Setup::new().vault();
    setup.config(
        "ui.toml",
        "theme = \"dark\"\nzoom = 1.5\nsidebarWidth = 300\nleftSidebarVisible = true\nrightSidebarVisible = true\n\
         rightPanelTab = \"outline\"\n[windowBounds]\nwidth = 1700.0\nheight = 900.0\n",
    );
    setup.config("gtk.toml", "right_panel_width = 350\n");
    let app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    app.wait_state("theme", &json!("dark"));
    let window = app.get("area-shell-window").bounds();
    assert!((1690.0..=1700.0).contains(&window[2]) && (890.0..=900.0).contains(&window[3]), "{window:?}");
    app.wait_state("panel", &json!("outline"));
    app.wait_state("rightShown", &json!(true));
    app.wait("the widths", || {
        let width = |name: &str| app.find(name).map(|n| n.bounds()[2]);
        // In the unit of the text, so 1.5 times as many pixels.
        (width("sidebar") == Some(450.0) && width("right-panel") == Some(525.0)).then_some(())
    });
    app.screenshot("start-zoomed.png");
}

#[test]
fn choices_are_written_when_they_are_made() {
    let app = open();
    app.key("ctrl+alt+3");
    kept(&app, "ui.toml", "rightPanelTab = \"outline\"");
    kept(&app, "ui.toml", "rightSidebarVisible = true");
    let edge = app.wait("the panel to stand still", || {
        let [at, _, width, _] = app.find("right-panel")?.bounds();
        app.settle();
        (at + width <= 1200.0 && app.find("right-panel")?.bounds()[0] == at).then_some(at)
    });
    app.drag((edge + 3.0, 400.0), (edge - 97.0, 400.0));
    kept(&app, "gtk.toml", "right_panel_width = 4");
    app.drag((268.0, 400.0), (308.0, 400.0));
    kept(&app, "ui.toml", "sidebarWidth = 30");
    app.key("ctrl+\\");
    kept(&app, "ui.toml", "leftSidebarVisible = false");
    // What covers the page in a narrow window is no choice.
    app.as_phone();
    app.click("header-sidebar");
    app.wait_state("treeShown", &json!(true));
    app.key("Escape");
    kept(&app, "ui.toml", "leftSidebarVisible = false");
    app.key("ctrl+t");
    kept(&app, "ui.toml", "theme = \"dark\"");
}
