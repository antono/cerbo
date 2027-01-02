//! The frame around a page (`cerbo-ui-shell`, example `shell`).
use cerbo_gtk_e2e::*;
use serde_json::{Value, json};

const TABS: [&str; 5] = ["attachments", "links", "outline", "agent", "history"];

fn start() -> App {
    Setup::new().program(Program::Example("shell")).start()
}

fn set(app: &App, what: Value) {
    app.probe("shell.set", what);
    app.settle();
}

/// Left edge, or the edge at the right, once it stopped moving.
fn edges(app: &App, name: &str) -> (f64, f64) {
    app.wait(&format!("{name} to stand still"), || {
        let before = app.find(name)?.bounds();
        app.settle();
        (app.find(name)?.bounds() == before).then_some((before[0], before[0] + before[2]))
    })
}

fn tooltip(app: &App, start: &str) -> Option<String> {
    let tips = app.tree().into_iter().filter(Node::visible).filter_map(|n| n.0["tooltip"].as_str().map(str::to_owned));
    tips.into_iter().find(|t| t.starts_with(start))
}

fn tabs(app: &App) -> Vec<String> {
    let mut found: Vec<Node> = app
        .tree()
        .into_iter()
        .filter(|n| n.visible() && TABS.iter().any(|t| n.name() == format!("right-tab-{t}")))
        .collect();
    found.sort_by(|a, b| a.bounds()[0].total_cmp(&b.bounds()[0]));
    found.iter().map(|n| n.name().trim_start_matches("right-tab-").to_owned()).collect()
}

#[test]
fn everything_in_the_header_bar_is_reachable_in_the_smallest_window() {
    let app = start();
    for size in [DESKTOP, PHONE, SMALLEST] {
        app.resize(size);
        for name in ["content-header", "header-sidebar", "mode-switch", "page-menu", "header-right-panel"] {
            app.expect_on_screen(name);
        }
        app.screenshot(&format!("shell-{}.png", size.0));
    }
    app.expect_on_screen("header-back");
    app.click("page-menu");
    app.get_text("Move to Trash");
}

#[test]
fn every_button_says_what_it_does_and_its_key() {
    let app = start();
    for text in
        ["Search Pages (Ctrl+P)", "Hide Sidebar (Ctrl+\\)", "Show Right Panel (Ctrl+Shift+\\)", "New", "Main Menu"]
    {
        assert_eq!(tooltip(&app, text).as_deref(), Some(text));
    }
}

#[test]
fn the_buttons_of_the_panes_are_pressed_while_they_are_shown() {
    let app = start();
    app.as_desktop();
    app.wait_state("width", &json!("Wide"));
    let pressed = |name: &str, on: bool| {
        app.wait(&format!("{name} pressed: {on}"), || (app.get(name).0["active"] == on).then_some(()));
    };
    pressed("header-sidebar", true);
    pressed("header-right-panel", false);
    app.click("header-sidebar");
    app.click("header-right-panel");
    app.wait_state("treeShown", &json!(false));
    app.wait_state("rightShown", &json!(true));
    pressed("header-sidebar", false);
    pressed("header-right-panel", true);
    app.screenshot("shell-pressed.png");
    // Not only by a press on them.
    app.key("ctrl+\\");
    pressed("header-sidebar", true);
}

#[test]
fn messages_leave_the_bar_at_the_bottom_free() {
    let app = start();
    app.as_phone();
    app.expect_on_screen("content-bottom");
    set(&app, json!({ "notice": "3 new commits on main", "toast": "Link copied", "stays": true }));
    app.wait("both above the bar", || {
        let tree = app.tree();
        let bar = app.find("content-bottom")?.bounds()[1];
        let notice = tree.iter().find(|n| n.name() == "notices-example" && n.visible())?.bounds();
        let toast = tree.iter().find(|n| n.0["type"] == "AdwToastWidget" && n.visible())?.bounds();
        (notice[1] + notice[3] <= bar && toast[1] + toast[3] <= bar).then_some(())
    });
    app.screenshot("shell-messages-phone.png");
}

#[test]
fn the_mode_switch_and_its_hotkey_change_the_view() {
    let app = start();
    app.get("area-shell-preview");
    app.key("ctrl+e");
    app.get("area-shell-editor");
    app.click_text("Preview");
    app.get("area-shell-preview");
}

#[test]
fn a_panel_is_docked_when_wide_and_covers_the_page_when_narrow() {
    let app = start();
    app.as_desktop();
    app.key("ctrl+alt+3");
    app.wait_state("panel", &json!("outline"));
    app.expect_on_screen("area-shell-outline");
    app.screenshot("shell-panel.png");
    app.wait("the page to make room", || {
        let page = app.get("area-shell-preview").bounds();
        (page[0] + page[2] <= app.get("area-shell-outline").bounds()[0] + 1.0).then_some(())
    });
    app.as_phone();
    app.gone("area-shell-outline");
    app.click("header-right-panel");
    app.expect_on_screen("area-shell-outline");
    app.screenshot("shell-panel-phone.png");
    assert_eq!(tabs(&app), TABS, "the same tabs as in a wide window");
    app.key("Escape");
    app.gone("area-shell-outline");
}

#[test]
fn the_right_panel_covers_the_page_in_a_medium_window() {
    let app = start();
    app.resize((900, 700));
    app.wait_state("width", &json!("Medium"));
    let page = edges(&app, "area-shell-preview");
    app.key("ctrl+shift+\\");
    app.wait_state("rightShown", &json!(true));
    app.expect_on_screen("area-shell-links");
    app.screenshot("shell-medium.png");
    assert_eq!(edges(&app, "area-shell-preview"), page, "the page keeps its width");
    // A press beside it closes it and does nothing else.
    app.press_at(1, (page.0 + 60.0, 400.0));
    app.gone("area-shell-links");
    app.wait_state("rightShown", &json!(false));
    app.get("area-shell-sidebar");
}

#[test]
fn one_pane_covers_the_page_at_a_time_and_the_docked_ones_come_back() {
    let app = start();
    app.as_desktop();
    app.wait_state("width", &json!("Wide"));
    app.key("ctrl+shift+\\");
    app.wait_state("rightShown", &json!(true));
    app.as_phone();
    app.wait_state("width", &json!("Narrow"));
    app.wait_state("treeShown", &json!(false));
    app.wait_state("rightShown", &json!(false));
    app.click("header-sidebar");
    app.expect_on_screen("area-shell-sidebar");
    app.screenshot("shell-drawer.png");
    app.key("ctrl+shift+\\");
    app.gone("area-shell-sidebar");
    app.expect_on_screen("area-shell-links");
    app.key("ctrl+\\");
    app.gone("area-shell-links");
    // Its own toggle closes it too.
    app.expect_on_screen("area-shell-sidebar");
    app.key("ctrl+\\");
    app.gone("area-shell-sidebar");
    app.as_desktop();
    app.expect_on_screen("area-shell-sidebar");
    app.expect_on_screen("area-shell-links");
}

#[test]
fn the_edges_make_the_panes_wider_and_the_page_keeps_its_room() {
    let app = start();
    app.as_desktop();
    app.wait_state("width", &json!("Wide"));
    app.key("ctrl+shift+\\");
    app.wait_state("rightShown", &json!(true));
    let (start, tree) = edges(&app, "sidebar");
    assert_eq!(tree - start, 260.0, "the standard width");
    app.drag((tree + 3.0, 400.0), (tree + 63.0, 400.0));
    let (_, wider) = edges(&app, "sidebar");
    assert!((wider - tree - 60.0).abs() <= 4.0, "{wider}");
    let (panel, end) = edges(&app, "right-panel");
    assert!((320.0..=326.0).contains(&(end - panel)), "the standard width: {panel} {end}");
    app.drag((panel + 3.0, 400.0), (panel - 97.0, 400.0));
    let (left, _) = edges(&app, "right-panel");
    assert!((panel - left - 100.0).abs() <= 4.0, "{left}");
    // Far beyond every limit: the page keeps 360.
    app.drag((left + 3.0, 400.0), (5.0, 400.0));
    let (left, _) = edges(&app, "right-panel");
    let (_, tree) = edges(&app, "sidebar");
    assert!(left - tree >= 360.0, "{tree} {left}");
    // A narrower window takes from the panes, a wider one gives it back.
    app.resize((1010, 700));
    let page = edges(&app, "area-shell-preview");
    assert!(page.1 - page.0 >= 360.0, "{page:?}");
    app.as_desktop();
    app.wait("the panel to be as wide as before", || (edges(&app, "right-panel").0 == left).then_some(()));
}

#[test]
fn the_hidden_sidebar_comes_back_at_the_edge() {
    let app = start();
    app.move_to(600.0, 400.0);
    app.move_to(8.0, 400.0);
    app.settle();
    assert_eq!(app.state("treeShown"), json!(true), "nothing changes while it is docked");
    app.move_to(600.0, 400.0);
    app.key("ctrl+\\");
    app.gone("area-shell-sidebar");
    let page = edges(&app, "area-shell-preview");
    app.move_to(8.0, 400.0);
    app.expect_on_screen("area-shell-sidebar");
    app.screenshot("shell-peek.png");
    assert_eq!(edges(&app, "area-shell-preview"), page, "the page does not move");
    app.move_to(137.0, 420.0);
    app.settle();
    app.expect_on_screen("area-shell-sidebar");
    app.move_to(500.0, 420.0);
    app.gone("area-shell-sidebar");
    assert_eq!(app.state("treeShown"), json!(false), "the choice to hide it stays");
    // The toggle docks it from there.
    app.move_to(8.0, 400.0);
    app.expect_on_screen("area-shell-sidebar");
    app.key("ctrl+\\");
    app.wait("the page to make room", || {
        (edges(&app, "area-shell-preview").0 >= edges(&app, "sidebar").1).then_some(())
    });
    app.as_phone();
    app.gone("area-shell-sidebar");
    app.move_to(200.0, 300.0);
    app.move_to(8.0, 300.0);
    app.settle();
    assert!(app.find("area-shell-sidebar").is_none(), "not in a narrow window");
}

#[test]
fn the_tabs_have_names_keys_and_badges() {
    let app = start();
    app.key("ctrl+shift+\\");
    app.get("area-shell-links");
    assert_eq!(app.state("panel"), json!("links"), "it starts on Links");
    assert_eq!(tabs(&app), TABS);
    for (i, name) in ["Attachments", "Links", "Outline", "Agent not connected", "History"].iter().enumerate() {
        assert_eq!(tooltip(&app, name), Some(format!("{name} (Ctrl+Alt+{})", i + 1)));
    }
    assert!(app.find("right-tab-badge-attachments").is_none(), "no badge for none");
    set(&app, json!({ "attachments": 7 }));
    assert_eq!(app.get("right-tab-badge-attachments").text(), "7");
    assert!(tooltip(&app, "Attachments, 7 attachments").is_some());
    set(&app, json!({ "attachments": 137 }));
    assert_eq!(app.get("right-tab-badge-attachments").text(), "99+");
    app.expect_on_screen("right-tab-history");
    let inside = |name: &str| {
        let tree = app.tree();
        let at = tree.iter().position(|n| n.name() == format!("right-tab-{name}") && n.visible()).expect(name);
        let (tab, content) = (tree[at - 1].bounds(), tree[at].bounds());
        content[0] - tab[0] >= 6.0 && tab[0] + tab[2] - content[0] - content[2] >= 6.0
    };
    assert!(inside("attachments") && inside("agent"), "a badge touches the edge of its tab");
    for (state, name) in [
        ("Connected", "Agent connected"),
        ("Working", "Agent working"),
        ("WaitingForApproval", "Agent waiting for approval"),
    ] {
        set(&app, json!({ "agent": state }));
        assert!(tooltip(&app, name).is_some(), "{name}");
        app.screenshot(&format!("shell-tabs-{state}.png"));
    }
}

#[test]
fn the_tabs_stand_beside_the_close_button_and_the_title_below() {
    let app = start();
    app.key("ctrl+shift+\\");
    app.get("area-shell-links");
    let check = || {
        let bounds = |name: &str| app.get(name).bounds();
        let middle = |[_, y, _, h]: [f64; 4]| y + h / 2.0;
        let (tabs, header, title) = (bounds("right-tabs"), bounds("right-header"), bounds("right-title"));
        assert!((middle(tabs) - middle(header)).abs() <= 1.0, "{tabs:?} in {header:?}");
        assert!(middle(title) > header[1] + header[3], "{title:?} under {header:?}");
        assert_eq!(app.get("right-title").text(), "Links");
        app.expect_on_screen("right-tab-history");
        app.expect_on_screen("right-title");
    };
    check();
    app.screenshot("shell-right-panel.png");
    app.as_phone();
    // It covers the page there, so it does not stay open.
    app.gone("right-tabs");
    app.key("ctrl+shift+\\");
    check();
    app.screenshot("shell-right-panel-phone.png");
}

#[test]
fn a_tab_is_chosen_by_click_key_and_hotkey() {
    let app = start();
    // Hidden: show it there. Shown elsewhere: switch. There already: hide.
    app.key("ctrl+alt+4");
    app.get("area-shell-agent");
    app.key("ctrl+alt+5");
    app.get("area-shell-history");
    app.gone("area-shell-agent");
    app.key("ctrl+alt+5");
    app.gone("area-shell-history");
    app.key("ctrl+alt+5");
    app.click("right-tab-outline");
    app.get("area-shell-outline");
    app.wait_state("panel", &json!("outline"));
    // The keys of the strip, which go round.
    for (key, panel) in
        [("Right", "agent"), ("End", "history"), ("Right", "attachments"), ("Left", "history"), ("Home", "attachments")]
    {
        app.key(key);
        app.wait_state("panel", &json!(panel));
    }
}

#[test]
fn another_kind_of_object_has_fewer_tabs_and_the_choice_stays() {
    let app = start();
    app.key("ctrl+alt+3");
    app.get("area-shell-outline");
    set(&app, json!({ "viewer": "canvas" }));
    app.get("area-shell-agent");
    assert_eq!(tabs(&app), ["links", "agent", "history"]);
    set(&app, json!({ "viewer": null }));
    app.get("area-shell-outline");
    assert_eq!(tabs(&app), TABS);
}

#[test]
fn a_dot_shows_text_that_is_not_saved() {
    let app = start();
    let title = app.get("window-title").bounds();
    assert!(app.find("header-unsaved").is_none());
    set(&app, json!({ "unsaved": true }));
    app.expect_on_screen("header-unsaved");
    app.screenshot("shell-unsaved.png");
    assert_eq!(app.get("window-title").bounds(), title, "nothing jumps");
    app.as_phone();
    app.expect_on_screen("header-unsaved");
    set(&app, json!({ "unsaved": false }));
    app.gone("header-unsaved");
}

#[test]
fn a_message_goes_by_itself_and_one_that_stays_waits_for_the_person() {
    let app = start();
    let long = "Could not rename the page: a reason that is a good deal longer than one line of a toast can hold, 137 times over";
    set(&app, json!({ "toast": long, "stays": true }));
    app.get_text(long);
    app.as_phone();
    app.screenshot("shell-toast.png");
    // A newer one is not kept waiting.
    set(&app, json!({ "toast": "Link copied" }));
    app.get_text("Link copied");
    app.wait("it to go after a while", || app.find_text("Link copied").is_none().then_some(()));
    app.get_text(long);
    let close = app.tree().into_iter().find(|n| n.visible() && n.has_class("circular")).expect("a close button");
    app.press_at(1, close.center());
    app.wait("it to go", || app.find_text(long).is_none().then_some(()));
}

#[test]
fn what_takes_its_time_is_said() {
    let app = start();
    set(&app, json!({ "busy": "Opening Vault…" }));
    app.get("busy");
    app.get_text("Opening Vault…");
    app.screenshot("shell-busy.png");
    set(&app, json!({ "busy": null }));
    app.gone("busy");
}
