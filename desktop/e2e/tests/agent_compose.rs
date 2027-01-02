//! Writing a message: pages, quotes, comments and files that go with it.

mod agent_kit;

use agent_kit::*;
use cerbo_gtk_e2e::*;
use serde_json::{Value, json};
use std::fs;

fn echo() -> Value {
    json!({ "turns": [[{ "do": "echo" }]] })
}

fn at_vendors() -> (App, String) {
    start_at_vendors(|_| echo())
}

/// The names of the files that wait for the message.
fn files(app: &App) -> Vec<String> {
    texts(app, "agent-attachment-name")
}

/// Select in the text of the page and open the menu there.
fn menu_on(app: &App, widget: &str, words: &str) {
    select(app, widget, words);
    app.press_at(3, place_of(app, widget, words));
    app.get_text("Add Selection to Chat Context");
}

// ── The field ──────────────────────────────────────────────────────────────

#[test]
fn the_field_grows_and_only_enter_sends() {
    let (app, _) = at_vendors();
    assert!(!app.get("agent-send").enabled());
    let one = app.get("agent-input").bounds()[3];
    write(&app, "   ");
    app.key("Return");
    assert!(!app.get("agent-send").enabled(), "blank text is no message");
    assert!(all(&app, "agent-message").is_empty());
    app.key("ctrl+a");
    app.type_text("one");
    for line in ["two", "three", "four"] {
        app.key("shift+Return");
        app.type_text(line);
    }
    assert_eq!(app.get("agent-input").text(), "one\ntwo\nthree\nfour");
    app.wait("a higher field", || (app.get("agent-input").bounds()[3] > one + 20.0).then_some(()));
    app.wait("the first line below the edge", || {
        let top = app.get("agent-input-scroll").bounds()[1];
        (box_of(&app, "agent-input", "one")[1] >= top).then_some(())
    });
    wait_tooltip(&app, "agent-send", "Send (Enter)");
    app.screenshot("agent-field.png");
    for _ in 0..40 {
        app.key("shift+Return");
    }
    app.wait("half of the window at most", || {
        (app.get("agent-input-scroll").bounds()[3] <= f64::from(DESKTOP.1) / 2.0 + 1.0).then_some(())
    });
    app.key("Return");
    let prompt = wait_prompt(&app, "one\ntwo\nthree\nfour");
    assert!(prompt.starts_with("echo: "));
    wait_text(&app, "agent-input", "");
}

#[test]
fn an_at_sign_names_a_page_that_goes_as_a_link() {
    let (app, page) = at_vendors();
    write(&app, "mail a@b");
    app.settle();
    assert!(app.find("agent-mentions-list").is_none(), "not inside a word");
    app.key("ctrl+a");
    app.type_text("See @");
    let row = format!("agent-mentions-row-{page}");
    app.get(&row);
    app.get(&format!("agent-mentions-row-{TEST_PAGE}"));
    app.screenshot("agent-mentions.png");
    // Escape closes only the list.
    app.key("Escape");
    app.gone("agent-mentions-list");
    app.type_text("ven");
    app.get(&row);
    assert!(app.find(&format!("agent-mentions-row-{TEST_PAGE}")).is_none());
    app.key("Return");
    wait_text(&app, "agent-input-pill", "Vendors");
    app.gone("agent-mentions-list");
    assert!(app.find("agent-context-chip").is_none(), "a named page is no context");
    // The space after it, then the whole pill.
    app.key("BackSpace");
    app.key("BackSpace");
    app.gone("agent-input-pill");
    assert_eq!(app.get("agent-input").text(), "See ");

    // Up from the first goes to the last, Down back to the first; Tab chooses.
    app.type_text("@");
    app.get(&row);
    app.key("Up");
    app.key("Down");
    app.key("Down");
    app.key("Tab");
    wait_text(&app, "agent-input-pill", "Vendors");
    app.type_text("now");
    app.key("Return");
    wait_prompt(&app, &format!("See [Vendors](cerbo:///{page}) now"));
    wait_text(&app, "agent-message-text", "See Vendors now");
    wait_idle(&app);

    // The name in the sent message opens the page.
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
    let [x, y, _, h] = app.get("agent-message-text").bounds();
    app.press_at(1, (x + 45.0, y + h / 2.0));
    app.wait_state("open", &json!(page));
}

#[test]
fn what_is_open_is_told_once_and_not_shown() {
    let (app, page) = at_vendors();
    say(&app, "First");
    let first = wait_prompt(&app, "First");
    assert!(first.contains(&format!("the note [Vendors](cerbo:///{page}) open")), "{first}");
    wait_idle(&app);
    say(&app, "Second");
    let second = wait_prompt(&app, "Second");
    assert!(!second.contains("the person has"), "{second}");
    wait_idle(&app);
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
    say(&app, "Third");
    let third = wait_prompt(&app, "Third");
    assert!(third.contains(&format!("the note [Index](cerbo:///{TEST_PAGE}) open")), "{third}");
    // The daemon has the message before the panel draws it.
    app.wait("the messages as they were written", || {
        let all = texts(&app, "agent-message-text");
        let mine: Vec<&String> = all.iter().filter(|t| !t.starts_with("echo")).collect();
        (mine == ["First", "Second", "Third"]).then_some(())
    });
}

// ── Objects and quotes ─────────────────────────────────────────────────────

#[test]
fn an_object_of_the_tree_goes_once_as_context() {
    let (app, page) = at_vendors();
    say(&app, "Alone");
    assert!(!wait_prompt(&app, "Alone").contains("Alpha"), "the open page is not sent");
    wait_idle(&app);
    app.click("header-right-panel");
    app.gone("agent-composer");
    for _ in 0..2 {
        app.right_click(&format!("tree-row-{page}"));
        app.click_text("Add to Chat");
        app.get("agent-context-chip");
    }
    app.settle();
    assert_eq!(texts(&app, "agent-context-label"), ["Vendors"]);
    wait_tooltip(&app, "agent-context-remove", "Remove Vendors From the Context");
    // The caret is in the field.
    app.type_text("Look");
    wait_text(&app, "agent-input", "Look");
    app.key("Return");
    app.gone("agent-context-chip");
    app.get("agent-message-object");
    wait_text(&app, "agent-message-tag", "Vendors");
    wait_idle(&app);

    app.right_click(&format!("tree-row-{page}"));
    app.click_text("Add to Chat");
    app.click("agent-context-remove");
    app.gone("agent-context-chip");
}

#[test]
fn a_passage_of_the_preview_is_quoted() {
    let (app, page) = at_vendors();
    menu_on(&app, "page-preview", "Alpha costs");
    app.screenshot("agent-selection-menu.png");
    app.click_text("Add Selection to Chat Context");
    wait_text(&app, "agent-context-label", "“Alpha costs”");
    assert_eq!(app.get("agent-context-source").text(), "Vendors");
    app.screenshot("agent-quote.png");
    // Context without a word is a message.
    app.click("agent-send");
    let prompt = wait_prompt(&app, "Quoted from");
    assert!(
        prompt.contains(&format!("Quoted from \"Vendors\" (cerbo://{VAULT_ID}/{page}):\n> Alpha costs")),
        "{prompt}"
    );
    app.gone("agent-context-chip");
    assert_eq!(app.get("agent-message-quote-text").text(), "Alpha costs");
    assert_eq!(app.get("agent-message-quote-source").text(), "Vendors");
}

#[test]
fn the_open_page_is_added_from_the_menu_of_its_text() {
    let (app, _) = at_vendors();
    app.press_at(3, place_of(&app, "page-preview", "Beta costs"));
    app.get_text("Add Page to Chat Context");
    for entry in ["Add Selection to Chat Context", "Comment…"] {
        assert!(app.find_text(entry).is_none(), "{entry} without a selection");
    }
    app.click_text("Add Page to Chat Context");
    wait_text(&app, "agent-context-label", "Vendors");
    assert!(app.get("agent-context-chip").has_class("object"));
}

#[test]
fn a_passage_is_quoted_while_writing() {
    let (app, page) = at_vendors();
    app.key("ctrl+e");
    app.wait_state("mode", &json!("Write"));
    // The page can be added before anything was selected.
    app.press_at(3, place_of(&app, "page-editor-input", "Beta costs"));
    app.get_text("Add Page to Chat Context");
    assert!(app.find_text("Comment…").is_none(), "no comment without a selection");
    app.key("Escape");
    app.settle();
    menu_on(&app, "page-editor-input", "Alpha costs");
    app.get_text("Add Page to Chat Context");
    app.click_text("Comment…");
    wait_dialog(&app, Some("comment-dialog"));
    app.type_text("Why 137?");
    app.key("Return");
    wait_dialog(&app, None);
    wait_text(&app, "agent-context-comment", "Why 137?");
    say(&app, "Tell me");
    let prompt = wait_prompt(&app, "Comment: Why 137?");
    assert!(prompt.contains(&format!("(cerbo://{VAULT_ID}/{page}):\n> Alpha costs")), "{prompt}");
}

#[test]
fn the_bubble_beside_a_selection_asks_for_a_comment() {
    let (app, _) = at_vendors();
    select(&app, "page-preview", "Alpha costs");
    app.get("selection-comment");
    app.screenshot("agent-bubble.png");
    app.click("selection-comment");
    wait_dialog(&app, Some("comment-dialog"));
    assert!(app.find("selection-bubble").is_none());
    assert_eq!(app.get("comment-source").text(), "“Vendors”");
    assert_eq!(app.get("comment-quote").text(), "Alpha costs");
    assert!(!app.get("comment-add").enabled(), "a comment needs words");
    app.key("Return");
    wait_dialog(&app, Some("comment-dialog"));

    // It grows up to four lines, then it scrolls.
    // The dialog grows while it opens, and the field with it.
    let height = || {
        app.wait("the field to rest", || {
            let before = app.get("comment-input-scroll").bounds();
            std::thread::sleep(std::time::Duration::from_millis(50));
            app.settle();
            (app.get("comment-input-scroll").bounds() == before).then_some(before[3])
        })
    };
    let one = height();
    app.type_text("Why");
    app.key("shift+Return");
    app.type_text("137?");
    app.wait("a second line", || (height() > one).then_some(()));
    let two = height();
    app.key("shift+Return");
    app.key("shift+Return");
    let four = height();
    assert!(four > two, "{four} > {two}");
    app.key("shift+Return");
    app.key("shift+Return");
    assert_eq!(height(), four);
    app.screenshot("agent-comment.png");
    app.click("comment-cancel");
    wait_dialog(&app, None);
    assert!(app.find("agent-context-chip").is_none(), "Cancel adds nothing");

    select(&app, "page-preview", "Beta costs");
    app.click("selection-comment");
    wait_dialog(&app, Some("comment-dialog"));
    app.type_text("Less than 137?");
    app.click("comment-add");
    wait_dialog(&app, None);
    wait_text(&app, "agent-context-comment", "Less than 137?");
    app.click("agent-send");
    wait_text(&app, "agent-message-comment", "Less than 137?");
    wait_prompt(&app, "Comment: Less than 137?");
}

#[test]
fn a_passage_of_the_chat_is_quoted_and_without_one_there_is_no_menu() {
    let app = start(json!({ "turns": [[{ "do": "text", "text": "The answer is 137 today." }], [{ "do": "echo" }]] }));
    say(&app, "Tell");
    wait_reply(&app, "The answer is 137");
    wait_idle(&app);
    app.press_at(3, place_of(&app, "agent-message-text", "today"));
    app.settle();
    for entry in ["Add Selection to Chat Context", "Add Page to Chat Context", "Comment…"] {
        assert!(app.find_text(entry).is_none(), "{entry} without a selection");
    }
    app.key("Escape");
    app.settle();
    menu_on(&app, "agent-message-text", "answer is 137");
    assert!(app.find_text("Add Page to Chat Context").is_none());
    app.click_text("Add Selection to Chat Context");
    wait_text(&app, "agent-context-source", "Agent chat");
    app.click("agent-send");
    wait_prompt(&app, "Quoted from the agent chat:\n> answer is 137");
}

// ── Files ──────────────────────────────────────────────────────────────────

/// `name` with `size` bytes, in a folder of the person.
fn file(setup: &Setup, name: &str, size: usize) -> String {
    let path = setup.root().join("home").join(name);
    fs::write(&path, vec![b'a'; size]).unwrap();
    path.display().to_string()
}

fn blocks() -> Value {
    json!({ "turns": [[{ "do": "blocks" }]] })
}

#[test]
fn chosen_files_go_as_links_and_without_a_word() {
    let setup = setup(&blocks());
    let (one, two) = (file(&setup, "notes-137.txt", 137), file(&setup, "other.txt", 1500));
    let both = format!("{one}\t{two}");
    let app = open(setup.picks(&[both.as_str()]));
    app.click("agent-attach");
    app.wait("both files", || (files(&app) == ["notes-137.txt", "other.txt"]).then_some(()));
    assert_eq!(texts(&app, "agent-attachment-size"), ["137 B", "1.5 KB"]);
    wait_tooltip(&app, "agent-attachment-remove", "Remove notes-137.txt");
    app.screenshot("agent-files.png");
    press_nth(&app, "agent-attachment-remove", 1);
    app.wait("one file", || (files(&app) == ["notes-137.txt"]).then_some(()));
    app.click("agent-send");
    wait_reply(&app, "link notes-137.txt");
    assert!(replies(&app).contains("read 137 bytes"), "{}", replies(&app));
    assert!(!replies(&app).contains("other.txt"));
    app.gone("agent-attachment-chip");
    app.get("agent-message-file");
    wait_tooltip(&app, "agent-message-file", "notes-137.txt · 137 B");
}

#[test]
fn a_pasted_picture_is_attached_and_goes_as_a_picture() {
    let mut script = blocks();
    script["prompt_capabilities"] = json!({ "image": true, "audio": false, "embeddedContext": true });
    let app = start(script);
    write(&app, "look at this");
    app.copy("image/png", &png(64));
    app.key("ctrl+v");
    app.get("agent-attachment-thumb");
    app.settle();
    assert_eq!(files(&app), ["pasted-image.png"], "one chip");
    assert_eq!(app.get("agent-input").text(), "look at this");
    app.screenshot("agent-picture.png");
    app.key("Return");
    wait_reply(&app, "image image/png");
}

#[test]
fn copied_files_are_attached_and_text_is_pasted_as_it_is() {
    let setup = setup(&blocks());
    let path = file(&setup, "copied 137.txt", 4);
    let app = open(setup);
    write(&app, "see ");
    app.copy("text/uri-list", format!("file://{}\r\n", path.replace(' ', "%20")).as_bytes());
    app.key("ctrl+v");
    app.wait("the file", || (files(&app) == ["copied 137.txt"]).then_some(()));
    assert_eq!(app.get("agent-input").text(), "see ");
    app.copy("UTF8_STRING", b"**bold** 137");
    app.key("ctrl+v");
    wait_text(&app, "agent-input", "see **bold** 137");
    assert_eq!(files(&app).len(), 1);
}

#[test]
fn files_over_the_limits_are_refused_and_the_others_stay() {
    let setup = setup(&blocks());
    let big = file(&setup, "big.bin", 11 * 1024 * 1024);
    let small = file(&setup, "small.txt", 4);
    let many: Vec<String> = (0..11).map(|i| file(&setup, &format!("file-{i}.txt"), 4)).collect();
    let (first, second) = (format!("{big}\t{small}"), many.join("\t"));
    let app = open(setup.picks(&[first.as_str(), second.as_str()]));
    app.click("agent-attach");
    wait_text(&app, "agent-attachment-problem", "big.bin is too large: a file may be at most 10 MiB.");
    assert_eq!(files(&app), ["small.txt"]);
    app.click("agent-attach");
    wait_text(&app, "agent-attachment-problem", "A message takes at most 10 files.");
    app.wait("ten files", || (files(&app).len() == 10).then_some(()));
}

#[test]
fn cancel_brings_back_what_waited_with_its_context() {
    let setup = setup(&json!({ "turns": [[{ "do": "text", "text": "busy" }, { "do": "wait_cancel" }]] }));
    let page = add_page(setup.root(), &setup.vault_path(), "Vendors", None, VENDORS);
    let path = file(&setup, "notes-137.txt", 137);
    let app = open(setup.picks(&[path.as_str()]));
    say(&app, "Work");
    wait_reply(&app, "busy");
    wait_tooltip(&app, "agent-send", "Send when the agent is done (Enter)");
    app.click("agent-attach");
    app.wait("the file", || (files(&app).len() == 1).then_some(()));
    app.right_click(&format!("tree-row-{page}"));
    app.click_text("Add to Chat");
    app.get("agent-context-chip");
    app.click("agent-send");
    app.get("agent-queued-item");
    // A message without a word is named by what goes with it.
    wait_text(&app, "agent-queued-text", "Vendors");
    app.gone("agent-attachment-chip");
    write(&app, "typed since");
    app.click("agent-cancel");
    app.gone("agent-queued-item");
    app.wait("the file again", || (files(&app) == ["notes-137.txt"]).then_some(()));
    assert_eq!(texts(&app, "agent-context-label"), ["Vendors"]);
    assert_eq!(app.get("agent-input").text().trim(), "typed since");
}

#[test]
fn a_message_that_cannot_be_sent_stays_in_the_field() {
    let app = start(json!({ "init_error": "no luck 137" }));
    say(&app, "Keep me");
    wait_text(&app, "agent-error", "The agent failed to start.");
    assert_eq!(app.get("agent-input").text(), "Keep me");
    app.wait("the button again", || app.get("agent-send").enabled().then_some(()));
}

#[test]
fn the_buttons_of_the_field_stand_in_the_middle_of_a_line() {
    let (app, _) = at_vendors();
    let gaps = || {
        let ([x, y, w, h], [bx, by, bw, bh]) = (app.get("agent-field").bounds(), app.get("agent-send").bounds());
        (by - y, y + h - by - bh, x + w - bx - bw)
    };
    let even = |what: &str| {
        app.wait(what, || {
            let (above, below, beside) = gaps();
            ((above - below).abs() <= 1.0 && (below - beside).abs() <= 1.0).then_some(())
        });
    };
    even("the buttons in the middle");
    app.click("agent-input");
    app.type_text("One");
    even("the buttons in the middle beside text");
    app.screenshot("agent-field-one-line.png");
    for _ in 0..3 {
        app.key("ctrl+Plus");
    }
    // Larger text and a small window hide the panel: there is less room.
    let show = || {
        app.settle();
        if app.find("agent-field").is_none() {
            app.key("ctrl+alt+4");
        }
        app.click("agent-input");
    };
    show();
    even("the buttons in the middle beside larger text");
    app.screenshot("agent-field-large.png");
    app.as_phone();
    app.gone("agent-field");
    show();
    even("the buttons in the middle on a phone");
    app.key("ctrl+End");
    app.key("shift+Return");
    app.type_text("Two");
    app.wait("the buttons at the last line", || {
        let (above, below, beside) = gaps();
        (above > below + 10.0 && (below - beside).abs() <= 1.0).then_some(())
    });
    app.screenshot("agent-field-two-lines-phone.png");
}

#[test]
fn the_composer_and_the_comment_fit_a_phone() {
    let (app, _) = at_vendors();
    app.as_phone();
    app.wait_state("rightShown", &json!(false));
    select(&app, "page-preview", "Alpha costs");
    app.expect_on_screen("selection-comment");
    app.click("selection-comment");
    wait_dialog(&app, Some("comment-dialog"));
    for part in ["comment-cancel", "comment-input", "comment-add"] {
        app.expect_on_screen(part);
    }
    app.screenshot("agent-comment-phone.png");
    app.type_text("Why 137?");
    app.click("comment-add");
    wait_dialog(&app, None);
    app.get("agent-composer");
    app.copy("image/png", &png(64));
    app.click("agent-input");
    app.key("ctrl+v");
    app.get("agent-attachment-chip");
    app.type_text("@");
    app.get("agent-mentions-list");
    for part in ["agent-context-remove", "agent-attachment-remove", "agent-mentions-list", "agent-attach", "agent-send"]
    {
        app.expect_on_screen(part);
    }
    app.screenshot("agent-composer-phone.png");
}
