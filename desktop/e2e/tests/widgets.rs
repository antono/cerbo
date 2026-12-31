//! The shared widgets (`cerbo_ui::widgets`), in the example `widgets`.
use cerbo_gtk_e2e::*;

fn start() -> App {
    Setup::new().program(Program::Example("widgets")).start()
}

/// Every part of the page, for looking at.
fn shots(app: &App, name: &str, width: u32) {
    app.resize((width, 640));
    for (part, widget) in ["preferences-style", "menu-row", "sample-diff", "sample-size"].iter().enumerate() {
        reveal(app, widget);
        app.screenshot(&format!("{name}-{part}.png"));
    }
    press(app, "open-form");
    app.wait("the focus", || has_focus(app, "sample-title").then_some(()));
    app.type_text("Work");
    app.key("Tab");
    app.type_text("no");
    app.get("sample-folder-suggestions-row-notes");
    app.key("Down");
    app.screenshot(&format!("{name}-path.png"));
    app.type_text("//");
    app.get("sample-message");
    std::thread::sleep(std::time::Duration::from_millis(500));
    app.screenshot(&format!("{name}-form.png"));
    app.key("Escape");
    app.gone("sample-dialog");
    for (button, dialog) in [("ask-destructive", "destructive-dialog"), ("ask-extra", "extra-dialog")] {
        press(app, button);
        app.get(dialog);
        std::thread::sleep(std::time::Duration::from_millis(400));
        app.screenshot(&format!("{name}-{dialog}.png"));
        app.key("Escape");
        app.gone(dialog);
    }
    // The page's own window is all a screenshot shows: open these high up.
    app.resize((width, 1000));
    for (button, shown) in [
        ("menu-more", "menu-more-menu"),
        ("model-button", "model-picker-search"),
        ("when-choose", "when-picker-calendar"),
    ] {
        press(app, button);
        app.get(shown);
        std::thread::sleep(std::time::Duration::from_millis(300));
        app.screenshot(&format!("{name}-{button}.png"));
        app.key("Escape");
        app.gone(shown);
    }
    press(app, "show-notices");
    app.get("notice-sync");
    app.screenshot(&format!("{name}-notices.png"));
}

/// Pictures in every style; look at them after a change.
#[test]
#[ignore = "takes pictures, checks nothing: run it with --ignored"]
fn looks() {
    let styles: [(&str, &[(&str, &str)]); 4] = [
        ("light", &[]),
        ("dark", &[("ADW_DEBUG_COLOR_SCHEME", "prefer-dark")]),
        ("contrast", &[("ADW_DEBUG_HIGH_CONTRAST", "1")]),
        ("contrast-dark", &[("ADW_DEBUG_HIGH_CONTRAST", "1"), ("ADW_DEBUG_COLOR_SCHEME", "prefer-dark")]),
    ];
    for (style, env) in styles {
        let setup = Setup::new().program(Program::Example("widgets"));
        let app = env.iter().fold(setup, |setup, (name, value)| setup.env(name, *value)).start();
        shots(&app, &format!("widgets-{style}"), 900);
        app.click("notices-sync-close");
        app.click("notices-failed-close");
        shots(&app, &format!("widgets-{style}-narrow"), 360);
    }
}

/// Scroll the page until the widget is well inside it, or its top is when it
/// is taller than the page.
fn reveal(app: &App, name: &str) {
    app.wait(&format!("{name} in view"), || {
        let ([_, y, _, h], page) = (app.get(name).bounds(), app.get("widgets-page").bounds());
        let below = if h > page[3] - 100.0 { y > page[1] + 100.0 } else { y + h > page[1] + page[3] - 12.0 };
        if y >= page[1] && !below {
            return Some(());
        }
        app.wheel("widgets-page", if below { 1 } else { -1 });
        None
    });
}

fn press(app: &App, name: &str) {
    reveal(app, name);
    app.click(name);
}

fn result(app: &App, text: &str) {
    app.wait(text, || (app.get("result").text() == text).then_some(()));
}

fn has_focus(app: &App, name: &str) -> bool {
    // An entry gives the focus to the text inside it.
    app.tree().iter().any(|n| n.0["focus"] == true && n.0["path"].as_str().unwrap_or("").contains(&format!("/{name}")))
}

#[test]
fn every_icon_is_there() {
    let app = start();
    assert_eq!(app.probe("icons.missing", serde_json::Value::Null), serde_json::json!([]));
    app.wheel("widgets-page", 100);
    app.screenshot("widgets-icons.png");
}

#[test]
fn a_question_answers_with_a_button_and_escape_is_cancel() {
    let app = start();
    press(&app, "ask-plain");
    app.click_text("Fetch");
    result(&app, "answer: confirm");
    // Enter must not destroy anything.
    press(&app, "ask-destructive");
    app.get("destructive-dialog");
    app.key("Return");
    result(&app, "answer: cancel");
    app.gone("destructive-dialog");
    press(&app, "ask-destructive");
    app.click_text("Save");
    result(&app, "answer: save");
}

#[test]
fn a_question_is_answered_with_the_arrows() {
    let app = start();
    let focus = |text: &str| {
        app.wait(&format!("the focus on {text}"), || {
            app.tree().iter().any(|n| n.0["focus"] == true && n.text().replace('_', "") == text).then_some(())
        });
    };
    press(&app, "ask-plain");
    focus("Fetch");
    app.key("Left");
    focus("Cancel");
    app.key("Right");
    focus("Fetch");
    app.key("Left");
    // No other key does anything.
    app.type_text("xj");
    app.get("plain-dialog");
    app.key("Return");
    result(&app, "answer: cancel");
    app.gone("plain-dialog");
    press(&app, "ask-extra");
    focus("Cancel");
    app.key("Right");
    focus("Quit");
    app.key("Return");
    result(&app, "answer: confirm");
}

#[test]
fn a_form_waits_for_its_fields_and_says_what_is_wrong() {
    let app = start();
    press(&app, "open-form");
    app.wait("the focus", || has_focus(&app, "sample-title").then_some(()));
    assert!(!app.get("sample-submit").enabled(), "the name is missing");
    assert!(app.find("sample-message").is_none(), "nobody is told off before typing");
    app.type_text("Work");
    assert!(app.get("sample-submit").enabled());
    app.key("Tab");
    app.type_text("/x");
    assert!(app.get("sample-message").text().contains("leading or trailing slash"));
    assert!(app.get("sample-folder").has_class("error"));
    app.wait("room for the message", || {
        let (date, message) = (app.get("sample-date").bounds(), app.get("sample-message").bounds());
        (date[1] + date[3] <= message[1]).then_some(())
    });
    assert!(!app.get("sample-submit").enabled());
    app.key("BackSpace");
    app.key("BackSpace");
    app.gone("sample-message");
    assert!(!app.get("sample-folder").has_class("error"));
    app.key("Return");
    result(&app, "created: Work in None");
    app.gone("sample-dialog");
}

#[test]
fn a_failed_form_stays_with_its_error_and_can_be_corrected() {
    let app = start();
    press(&app, "open-form");
    app.wait("the focus", || has_focus(&app, "sample-title").then_some(()));
    app.type_text("taken\n");
    app.wait("the error", || {
        (app.find("sample-message")?.text() == "A vault of this name exists already.").then_some(())
    });
    app.wait("the focus back", || has_focus(&app, "sample-title").then_some(()));
    app.key("End");
    app.type_text("2");
    app.gone("sample-message");
    app.key("Return");
    result(&app, "created: taken2 in None");
}

#[test]
fn a_busy_form_does_not_close_and_cancel_stops_its_work() {
    let app = start();
    press(&app, "open-form");
    app.wait("the focus", || has_focus(&app, "sample-title").then_some(()));
    app.type_text("slow\n");
    app.get("sample-spinner");
    app.get("sample-progress");
    assert!(!app.get("sample-submit").enabled());
    app.click("sample-cancel");
    app.wait("the stop", || (app.find("sample-message")?.text() == "Stopped. Nothing was created.").then_some(()));
    app.gone("sample-spinner");
    app.get("sample-dialog");
    app.key("Escape");
    app.gone("sample-dialog");
}

#[test]
fn a_path_is_completed_with_the_keyboard() {
    let app = start();
    press(&app, "open-form");
    app.wait("the focus", || has_focus(&app, "sample-title").then_some(()));
    app.type_text("Work");
    app.key("Tab");
    app.type_text("no");
    app.get("sample-folder-suggestions-row-notes");
    // Esc closes the list and not the dialog.
    app.key("Escape");
    app.gone("sample-folder-suggestions-list");
    app.get("sample-dialog");
    app.type_text("t");
    app.key("Down");
    app.key("Down");
    app.key("Return");
    app.wait("the choice", || (app.get("sample-folder").has_class("error"), app.find_text("notes/rust")).1);
    app.gone("sample-folder-suggestions-list");
    app.get("sample-dialog");
    app.key("ctrl+a");
    app.type_text("wo");
    app.get("sample-folder-suggestions-list");
    // Tab takes the first one and stays in the field.
    app.key("Tab");
    app.get_text("work/137");
    assert!(has_focus(&app, "sample-folder"));
    app.key("Return");
    result(&app, "created: Work in Some(\"work/137\")");
}

#[test]
fn the_picker_keeps_the_focus_in_its_entry() {
    let app = start();
    press(&app, "model-button");
    app.wait("the focus", || has_focus(&app, "model-picker-search").then_some(()));
    app.type_text("go 13");
    app.get("model-picker-row-model-13");
    app.key("Down");
    app.key("Down");
    app.key("Up");
    assert!(has_focus(&app, "model-picker-search"));
    app.key("Return");
    app.gone("model-picker-list");
    app.wait("a choice", || app.get("result").text().starts_with("picked: model-13").then_some(()));
    press(&app, "model-button");
    app.type_text("nothing like this");
    app.get("model-picker-nothing");
    app.key("Escape");
    app.gone("model-picker-search");
    press(&app, "model-button");
    app.type_text("137");
    app.click("model-picker-row-model-137");
    result(&app, "picked: model-137");
}

#[test]
fn a_menu_opens_by_button_pointer_and_key_with_its_state() {
    let app = start();
    reveal(&app, "menu-row");
    app.click("menu-more");
    app.click_text("Pinned");
    result(&app, "pinned: false");
    app.right_click("menu-row");
    app.click_text("By Date");
    result(&app, "sort: date");
    app.wait("the menu to go", || app.find_text("By Date").is_none().then_some(()));
    // The first click only gives the row the focus.
    app.click("menu-row");
    for key in ["Menu", "shift+F10"] {
        app.key(key);
        app.get("menu-context");
        let up = app.get_text("Move Up");
        let grey = app
            .tree()
            .iter()
            .any(|n| !n.enabled() && up.0["path"].as_str().unwrap().starts_with(n.0["path"].as_str().unwrap()));
        assert!(grey, "an entry that does not apply is grey");
        app.key("Escape");
        app.wait("the menu to go", || app.find("menu-context").is_none().then_some(()));
    }
    app.key("Menu");
    app.key("Return");
    result(&app, "open");
}

#[test]
fn a_date_is_typed_or_chosen() {
    let app = start();
    press(&app, "when-choose");
    app.get("when-picker-calendar");
    app.click("when-picker-clear");
    result(&app, "date: Ok(None)");
    app.click("when-picker-now");
    app.wait("today", || app.get("result").text().starts_with("date: Ok(Some(\"2").then_some(()));
    app.key("Escape");
    app.gone("when-picker-calendar");
}

#[test]
fn a_fold_of_the_diff_opens() {
    let app = start();
    reveal(&app, "sample-diff");
    let text = || app.get("sample-diff-text").text().to_owned();
    assert!(text().contains("The desktoplaptop has 1632 GB"), "{}", text());
    assert!(!text().contains("Paragraph 6"));
    app.click("sample-diff-hidden");
    app.wait("the lines", || text().contains("Paragraph 6 stays").then_some(()));
    assert!(text().contains("Paragraph 3 stays as it is.\nParagraph 4"), "{}", text());
    app.gone("sample-diff-hidden");
}

#[test]
fn a_notice_stays_and_is_replaced_by_its_id() {
    let app = start();
    press(&app, "show-notices");
    app.get_text("3 new commits on main");
    app.expect_on_screen("notice-resolve");
    app.click("notice-sync");
    app.get_text("Synced: 3 new commits pulled.");
    app.click("notices-sync-close");
    app.gone("notices-sync");
    app.get("notices-failed");
    app.click("notices-failed-close");
    app.gone("notices");
}

#[test]
fn style_and_zoom_follow_the_preferences() {
    let app = start();
    let icon = || app.get("sample-search").bounds()[2];
    let before = icon();
    for _ in 0..5 {
        app.click("preferences-zoom-in");
    }
    app.wait("200%", || (app.get("preferences-zoom-reset").text() == "200%").then_some(()));
    assert!(!app.get("preferences-zoom-in").enabled());
    assert!(icon() >= before + 8.0, "icons grow too: {before} to {}", icon());
    app.screenshot("widgets-zoom-200.png");
    app.click("preferences-zoom-reset");
    app.wait("100%", || (app.get("preferences-zoom-reset").text() == "100%").then_some(()));
    app.wait("the size of before", || (icon() == before).then_some(()));
}

#[test]
fn the_shortcuts_dialog_searches() {
    let app = start();
    press(&app, "open-shortcuts");
    app.get("shortcuts-dialog");
    app.get_text("Quit application");
    app.type_text("sidebar");
    app.wait("the search", || app.find_text("Quit application").is_none().then_some(()));
    app.get_text("Show or hide the sidebar");
    app.screenshot("widgets-shortcuts.png");
    app.key("Escape");
    app.key("Escape");
    app.gone("shortcuts-dialog");
}

#[test]
fn everything_can_be_reached_in_a_narrow_window() {
    let app = start();
    for size in [PHONE, SMALLEST] {
        app.resize(size);
        press(&app, "open-form");
        for name in ["sample-cancel", "sample-submit"] {
            app.expect_on_screen(name);
        }
        app.key("Escape");
        app.gone("sample-dialog");
        press(&app, "ask-destructive");
        app.wait("the buttons", || app.find_text("Discard"));
        app.key("Escape");
        app.gone("destructive-dialog");
        press(&app, "model-button");
        // A popover is a window of its own and may stand out of ours.
        app.get("model-picker-search");
        app.key("Escape");
        app.gone("model-picker-search");
        press(&app, "show-notices");
        for name in ["notice-sync", "notices-sync-close"] {
            app.expect_on_screen(name);
        }
        app.click("notices-sync-close");
        app.click("notices-failed-close");
        app.gone("notices");
    }
}

#[test]
fn files_and_pictures_are_pasted() {
    let app = start();
    let paste = |wanted: &str| {
        // The app hears of a new owner of the clipboard a moment later.
        app.wait(wanted, || {
            press(&app, "paste");
            (app.get("result").text() == wanted).then_some(())
        });
    };
    let file = app.root().join("notes 137.txt");
    std::fs::write(&file, "137").unwrap();
    let uri = format!("file://{}", file.display()).replace(' ', "%20");
    app.copy("text/uri-list", format!("{uri}\r\n").as_bytes());
    paste(&format!("files: {}", file.display()));
    app.copy("UTF8_STRING", b"137");
    paste("nothing to paste");
    app.copy("x-special/gnome-copied-files", format!("copy\n{uri}").as_bytes());
    paste(&format!("files: {}", file.display()));
    let picture = std::fs::read(app.screenshot("widgets-paste.png")).unwrap();
    app.copy("image/png", &picture);
    paste("a picture");
}
