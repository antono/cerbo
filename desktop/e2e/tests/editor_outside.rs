//! Another program changes the open page or the vault.
mod editor;

use cerbo_gtk_e2e::*;
use editor::*;
use serde_json::json;
use std::time::Duration;

const START: &str = "# Trip\n\nbody\n";

/// Type, and let another program write the page before that is saved.
fn clash(app: &App, uuid: &str, typed: &str, outside: &str) {
    app.key("ctrl+End");
    app.type_text(typed);
    replace_file(&path(app, uuid), outside);
    wait_question(app);
}

#[test]
fn an_unedited_page_follows_its_file() {
    let (app, uuid) = whole("# Trip\n\nbody\n\n[index](cerbo:///ba079793-b2ff-4ca6-ba88-8764ce6668c3)\n");
    // In the preview too.
    replace_file(&path(&app, &uuid), START);
    app.wait("the text", || (app.state("text") == START).then_some(()));
    write(&app);
    app.key("ctrl+End");
    let new = "# Trip\n\nby another program 137\n\nbody\n";
    replace_file(&path(&app, &uuid), new);
    wait_text(&app, new);
    assert_eq!(caret(&app), new.len(), "the caret stays with its text");
    assert!(dialog(&app).is_null());
    // It is no edit of the person's: nothing to undo or to save.
    app.key("ctrl+z");
    assert_eq!(text(&app), new);
    assert_eq!(app.state("unsaved"), false);
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(file(&app, &uuid), new);
}

#[test]
fn a_change_without_news_asks_nothing() {
    let (app, uuid) = whole(START);
    write(&app);
    app.key("ctrl+End");
    app.type_text("137");
    // Another program writes what is typed here, then what was there before.
    replace_file(&path(&app, &uuid), "# Trip\n\nbody\n137");
    app.wait_state("unsaved", &json!(false));
    app.type_text("!");
    replace_file(&path(&app, &uuid), "# Trip\n\nbody\n137");
    wait_file(&app, &uuid, "# Trip\n\nbody\n137!");
    app.wait_state("unsaved", &json!(false));
    assert!(dialog(&app).is_null());
    assert_eq!(text(&app), "# Trip\n\nbody\n137!");
}

#[test]
fn a_draft_waits_for_the_answer_and_the_file_can_win() {
    let (app, uuid) = whole(START);
    write(&app);
    let outside = "# Trip\n\nfrom outside\n";
    clash(&app, &uuid, "my draft", outside);
    app.get_text("External Changes Detected");
    for button in ["Cancel", "Preview Diff", "Load Changes", "Overwrite"] {
        app.get_text(button);
    }
    // Longer than an edit waits: the save must not come before the answer.
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(file(&app, &uuid), outside);
    assert_eq!(text(&app), "# Trip\n\nbody\nmy draft");
    // The file is read when the person decides, not when it changed.
    let later = "# Trip\n\nfrom outside, later\n";
    replace_file(&path(&app, &uuid), later);
    std::thread::sleep(Duration::from_millis(500));
    app.click_text("Load Changes");
    wait_text(&app, later);
    app.wait("no question", || dialog(&app).is_null().then_some(()));
    assert_eq!(app.state("unsaved"), false);
    app.key("ctrl+z");
    assert_eq!(text(&app), later);
    assert_eq!(file(&app, &uuid), later);
}

/// Close the question without an answer.
fn put_off(app: &App) {
    app.key("Escape");
    app.wait("no question", || dialog(app).is_null().then_some(()));
    app.wait("the banner", || app.find("external-change-banner").filter(|n| n.bounds()[3] > 20.0));
    app.settle();
    app.wait("the focus", || (app.get(PAGE).0["focus"] == true).then_some(()));
}

fn no_banner(app: &App) {
    app.wait("the banner to go", || {
        let shown = app.tree().into_iter().any(|n| n.name() == "external-change-banner" && n.bounds()[3] > 1.0);
        (!shown).then_some(())
    });
}

#[test]
fn escape_keeps_both_texts_and_the_question() {
    let (app, uuid) = whole(START);
    write(&app);
    let outside = "# Trip\n\nfrom outside\n";
    clash(&app, &uuid, "one", outside);
    put_off(&app);
    app.screenshot("editor-conflict-later.png");
    // Typing goes on, and no later save takes the text on disk away.
    app.type_text("two");
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(file(&app, &uuid), outside);
    assert_eq!(text(&app), "# Trip\n\nbody\nonetwo");
    assert_eq!(app.state("unsaved"), true);
    // Another change is no reason to ask again by itself.
    let later = "# Trip\n\nfrom outside, later\n";
    replace_file(&path(&app, &uuid), later);
    std::thread::sleep(Duration::from_millis(500));
    assert!(dialog(&app).is_null());
    // The page is not left before there is an answer.
    app.key("ctrl+w");
    wait_question(&app);
    assert_eq!(app.state("open"), json!(uuid));
    assert_eq!(file(&app, &uuid), later);
    put_off(&app);
    assert_eq!(app.state("open"), json!(uuid));
    app.click_text("Choose…");
    wait_question(&app);
    app.click_text("Load Changes");
    wait_text(&app, later);
    no_banner(&app);
    assert_eq!(app.state("unsaved"), false);
    // Saving goes on as before.
    app.key("ctrl+End");
    app.type_text("137");
    wait_file(&app, &uuid, "# Trip\n\nfrom outside, later\n137");
}

#[test]
fn a_draft_taken_back_needs_no_answer() {
    let (app, uuid) = whole(START);
    write(&app);
    let outside = "# Trip\n\nfrom outside\n";
    clash(&app, &uuid, "x", outside);
    put_off(&app);
    app.key("BackSpace");
    wait_text(&app, outside);
    no_banner(&app);
    assert_eq!(app.state("unsaved"), false);
    assert!(dialog(&app).is_null());
    assert_eq!(file(&app, &uuid), outside);
}

#[test]
fn overwrite_keeps_the_draft() {
    let (app, uuid) = whole(START);
    write(&app);
    clash(&app, &uuid, "one", "# Trip\n\nfrom outside\n");
    put_off(&app);
    app.click_text("Choose…");
    wait_question(&app);
    app.click_text("Overwrite");
    wait_file(&app, &uuid, "# Trip\n\nbody\none");
    app.wait_state("unsaved", &json!(false));
    no_banner(&app);
    app.wait("the text again", || dialog(&app).is_null().then_some(()));
    app.wait("the focus", || (app.get(PAGE).0["focus"] == true).then_some(()));
    clash(&app, &uuid, "two", "# Trip\n\nfrom outside\n");
    app.click_text("Overwrite");
    wait_file(&app, &uuid, "# Trip\n\nbody\nonetwo");
    app.wait_state("unsaved", &json!(false));
    // Its own write asks nothing, and typing goes on.
    app.wait("the text again", || dialog(&app).is_null().then_some(()));
    app.wait("the focus", || (app.get(PAGE).0["focus"] == true).then_some(()));
    app.type_text("three");
    wait_file(&app, &uuid, "# Trip\n\nbody\nonetwothree");
    assert!(dialog(&app).is_null());
}

#[test]
fn the_difference_is_shown_on_demand() {
    let (app, uuid) = whole(START);
    write(&app);
    clash(&app, &uuid, "my draft", "# Trip\n\nfrom outside\n");
    app.key("p");
    app.get("external-change-diff");
    wait_said(&app, "from outside");
    app.wait("the button to go", || app.find_text("Preview Diff").is_none().then_some(()));
    assert!(app.find_text("On disk").is_some() && app.find_text("Your draft").is_some());
    app.screenshot("editor-conflict.png");
    // The arrows and Tab choose, Enter answers what is marked.
    let marked = || app.tree().into_iter().find(|n| n.0["focus"] == true).map(|n| n.text().replace('_', ""));
    for _ in 0..6 {
        if marked().as_deref() == Some("Load Changes") {
            break;
        }
        app.key("Tab");
    }
    assert_eq!(marked().as_deref(), Some("Load Changes"));
    app.key("Return");
    wait_text(&app, "# Trip\n\nfrom outside\n");
}

#[test]
fn the_question_fits_a_phone() {
    let (app, uuid) = whole(START);
    write(&app);
    app.as_phone();
    // The narrow window gives the focus to its header.
    app.expect_on_screen("page-editor-scroller");
    app.click("page-editor-scroller");
    app.wait("the focus", || (app.get(PAGE).0["focus"] == true).then_some(()));
    let long: String = (0..137).map(|n| format!("line {n} from outside\n\n")).collect();
    clash(&app, &uuid, "my draft", &format!("# Trip\n\n{long}"));
    let reach = |labels: &[&str]| {
        for label in labels {
            app.wait(&format!("{label} on the screen"), || {
                let [x, y, w, h] = app.find_text(label)?.bounds();
                (x >= 0.0 && y >= 0.0 && x + w <= 390.0 && y + h <= 640.0).then_some(())
            });
        }
    };
    reach(&["Cancel", "Preview Diff", "Load Changes", "Overwrite"]);
    app.screenshot("editor-conflict-phone.png");
    app.click_text("Preview Diff");
    app.get("external-change-diff");
    wait_said(&app, "from outside");
    reach(&["Cancel", "Load Changes", "Overwrite"]);
    app.screenshot("editor-conflict-diff-phone.png");
    app.click_text("Overwrite");
    wait_file(&app, &uuid, "# Trip\n\nbody\nmy draft");
}

#[test]
fn links_and_pickers_follow_the_vault() {
    let new = "22222222-2222-4222-8222-000000000137";
    let source = format!("# Trip\n\nsee \n\n[lake](cerbo:///{new})\n\nend\n");
    let (app, uuid) = whole(&source);
    write(&app);
    third_line(&app);
    let link = source.find("lake").unwrap() + 1;
    app.wait("a broken link", || looks(&app, link).contains("BrokenLink").then_some(()));

    let old = app.vault().join("vault").join(TEST_PAGE);
    let folder = app.vault().join("vault").join(new);
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("page.md"), "# Lake 137\n").unwrap();
    let meta = std::fs::read_to_string(old.join("meta.ttl")).unwrap();
    let meta = meta.replace(TEST_PAGE, new).replace("\"Index\"", "\"Lake 137\"").replace("\"index\"", "\"lake-137\"");
    std::fs::write(folder.join("meta.ttl"), meta).unwrap();
    app.wait("a link", || looks(&app, link).contains("\"Link\"").then_some(()));
    app.type_text("[Lake");
    app.get(&format!("page-picker-row-{new}"));
    app.key("Escape");

    let bin = app.root().join("gone");
    std::fs::rename(&folder, &bin).unwrap();
    let link = link + "[Lake".len();
    app.wait("a broken link again", || looks(&app, link).contains("BrokenLink").then_some(()));
    third_line(&app);
    app.type_text(" [Lake");
    app.get("page-picker-nothing");
    app.key("Escape");
    let typed = source.replace("see \n", "see [Lake [Lake\n");
    wait_file(&app, &uuid, &typed);
}
