use cerbo_core::rpc::{PageRef, SessionEventBody};
use cerbruno_shell::{ChatItem, Event, Mode};
use cerbruno_testkit::covers;
use serde_json::json;

use crate::home::{App, FIELD, home, open_note};
use crate::note::Note;

const TEXT: &str = "Rise at dawn, 137 loaves to bake.\n";

/// The page "Bread" is open beside the tab, for reading.
fn reading() -> (App, String) {
    let home = home();
    home.agent(json!({ "turns": [
        [{ "do": "echo" }],
        [{ "do": "text", "text": "Second." }],
    ] }));
    let vault = home.vault("notes");
    let page = vault.page("Bread", TEXT);
    let mut app = open_note(home, vault, &page);
    app.ui.rt.update(|s, tx| s.set_mode(Mode::Read, tx));
    app.ui.frame(0.0);
    (app, page)
}

/// Drag over the first line of the element with this key.
fn select(app: &mut App, key: &str) {
    let [x, y, w, _] = app.ui.look(key).rect;
    app.ui.drag_at((x + 1.0, y + 8.0), (x + w - 1.0, y + 8.0));
    app.ui.frame(0.0);
}

/// What went with each message, as the daemon stored it.
fn context(app: &App) -> Vec<Vec<PageRef>> {
    let events = app.stored().into_iter();
    let context = events.filter_map(|e| match e.body {
        SessionEventBody::UserMessage { context, .. } => Some(context),
        _ => None,
    });
    context.collect()
}

fn focused(app: &App) -> bool {
    app.ui.look(FIELD).focused
}

#[test]
fn nothing_is_added_by_itself() {
    covers!("agent-18");
    let (mut app, _) = reading();
    app.say("What is open?");
    app.until_sent(1);
    assert!(context(&app)[0].is_empty());
    assert!(!app.ui.has("list", "Context"));
}

#[test]
fn an_object_of_the_tree_becomes_a_chip_and_goes_with_the_message() {
    covers!("agent-18", "agent-22");
    let (mut app, page) = reading();
    app.ui
        .rt
        .update(|s, _| s.show_panel(cerbruno_shell::Side::Right, false));
    app.ui.frame(0.0);
    let item = ChatItem {
        uuid: Some(page.clone()),
        title: "Bread".into(),
        ..ChatItem::default()
    };
    let twice = item.clone();
    app.ui
        .rt
        .update(move |s, tx| s.emit(Event::AddToChat(item), tx));
    app.ui.until_shown("listitem", "Bread");
    assert!(focused(&app), "ready to write");
    app.ui
        .rt
        .update(move |s, tx| s.emit(Event::AddToChat(twice), tx));
    app.ui.frame(0.0);
    assert_eq!(app.ui.rt.find_all_by_role("listitem", "Bread").len(), 1);
    app.ui.click("button", "Remove Bread from the context");
    assert!(!app.ui.has("listitem", "Bread"));
    let again = ChatItem {
        uuid: Some(page.clone()),
        title: "Bread".into(),
        ..ChatItem::default()
    };
    app.ui
        .rt
        .update(move |s, tx| s.emit(Event::AddToChat(again), tx));
    app.say("");
    app.until_sent(1);
    let sent = &context(&app)[0];
    assert_eq!(
        (sent[0].path.as_str(), sent[0].title.as_str()),
        (page.as_str(), "Bread")
    );
    assert!(sent[0].quote.is_none());
    assert!(!app.ui.has("button", "Remove Bread from the context"));
    assert!(app.ui.has("listitem", "Bread"), "in the bubble now");
}

#[test]
fn the_menu_of_the_page_adds_the_page_or_the_selection() {
    covers!("agent-19", "agent-21");
    let (mut app, page) = reading();
    let [x, y, ..] = app.ui.look("note-text").rect;
    let menu = |app: &mut App| {
        app.right_click_at(x + 20.0, y + 8.0);
        app.ui.until_shown("menuitem", "Add page to chat context");
    };
    menu(&mut app);
    assert!(!app.ui.has("menuitem", "Add selection to chat context"));
    app.ui.click("menuitem", "Add page to chat context");
    app.ui.until_shown("listitem", "Bread");
    assert!(focused(&app));
    // With a passage selected, the passage too.
    select(&mut app, "note-text");
    menu(&mut app);
    app.ui.click("menuitem", "Add selection to chat context");
    let chip = "“Rise at dawn, 137 loaves to bake.” Bread";
    app.ui.until_shown("listitem", chip);
    app.say("And this?");
    app.until_sent(1);
    let sent = &context(&app)[0];
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].path, page);
    assert_eq!(
        sent[1].quote.as_deref(),
        Some("Rise at dawn, 137 loaves to bake.")
    );
    assert!(app.ui.has("listitem", "Quote from Bread"));
}

#[test]
fn what_lies_over_the_page_lets_the_hand_through() {
    covers!("agent-21");
    let (mut app, _) = reading();
    app.ui.click("button", "Press");
    assert_eq!(app.ui.shell().get::<Note>().pressed, 1);
    app.ui.type_text("note-field", "typed");
    assert_eq!(app.ui.shell().get::<Note>().field.text, "typed");
    let top = |app: &App| app.ui.look("note-text").rect[1];
    let before = top(&app);
    app.ui.scroll("button", "Press", -60.0);
    app.ui.frame(1.0);
    assert!(top(&app) < before, "the wheel turns the page");
    let file = app.file("list.txt", b"137");
    app.ui
        .drop_files(std::slice::from_ref(&file), "button", "Press");
    assert_eq!(app.ui.shell().get::<Note>().dropped, [file]);
    app.ui.hover("textbox", "Message to the agent");
    assert!(!app.ui.shell().get::<Note>().hovered);
    app.ui.hover("button", "Press");
    assert!(app.ui.shell().get::<Note>().hovered, "it can be hovered");
}

#[test]
fn a_selection_in_write_mode_can_be_commented_and_added() {
    covers!("agent-19", "agent-20");
    let (mut app, page) = reading();
    app.ui.rt.update(|s, tx| s.set_mode(Mode::Write, tx));
    let of = page.clone();
    // As the feature for writing tells it.
    app.ui.rt.update(move |s, _| {
        s.facts_mut().selection = Some(ChatItem {
            uuid: Some(of),
            title: "Bread".into(),
            quote: Some("137 loaves".into()),
            comment: None,
        });
    });
    app.ui.right_click("button", "Press");
    app.ui
        .until_shown("menuitem", "Add selection to chat context");
    app.ui.click("menuitem", "Add selection to chat context");
    app.ui.until_shown("listitem", "“137 loaves” Bread");
    app.ui.right_click("button", "Press");
    app.ui.until_shown("menuitem", "Comment…");
    app.ui.click("menuitem", "Comment…");
    app.ui.until_shown("textbox", "Comment for the agent");
    assert!(app.ui.says("“Bread”"));
    // A blank one is no comment.
    assert!(app.ui.look("agent-comment-add").disabled);
    app.ui.keys("enter");
    assert!(app.ui.has("textbox", "Comment for the agent"));
    app.ui.click("button", "Cancel");
    app.ui.until_shown("listitem", "“137 loaves” Bread");
    assert!(!app.ui.has("textbox", "Comment for the agent"));
}

#[test]
fn the_bubble_over_a_selection_asks_for_a_comment() {
    covers!("agent-20", "agent-18", "viewers-77", "viewers-78");
    let (mut app, page) = reading();
    assert!(!app.ui.shows("agent-bubble"));
    let [x, y, w, _] = app.ui.look("note-text").rect;
    app.ui.rt.pointer_move(x + 1.0, y + 8.0);
    app.ui.rt.pointer_down(x + 1.0, y + 8.0);
    app.ui.rt.pointer_move(x + w / 2.0, y + 8.0);
    app.ui.frame(0.0);
    app.ui.rt.pointer_move(x + w - 1.0, y + 8.0);
    app.ui.frame(0.0);
    assert!(!app.ui.shows("agent-bubble"), "not while dragging");
    app.ui.rt.pointer_up(x + w - 1.0, y + 8.0);
    app.ui.frame(0.3);
    app.ui.until_shown("button", "Comment");
    let bubble = app.ui.look("agent-bubble").rect;
    assert!(bubble[1] + bubble[3] <= y, "above the passage");
    app.ui.click("button", "Comment");
    app.ui.until_shown("textbox", "Comment for the agent");
    assert!(app.ui.says("“Bread”"));
    assert!(app.ui.says("Rise at dawn, 137 loaves to bake."));
    assert!(app.ui.look("agent-comment-field").focused);
    app.more("Is that");
    app.ui.keys("shift+enter");
    app.more("enough?");
    let field = app.ui.look("agent-comment-field");
    assert_eq!(field.text.as_deref(), Some("Is that\nenough?"));
    app.ui.keys("enter");
    app.ui.until("the dialog is gone", |s| !s.dialog_open());
    let chip = "“Rise at dawn, 137 loaves to bake.” Bread";
    app.ui.until_shown("listitem", chip);
    assert!(focused(&app));
    // It goes without any other text.
    app.ui.keys("enter");
    app.until_sent(1);
    let sent = &context(&app)[0][0];
    assert_eq!(sent.path, page);
    assert_eq!(sent.comment.as_deref(), Some("Is that\nenough?"));
    assert!(app.ui.says("Is that\nenough?"), "in the bubble");
    let prompt = app.answers();
    assert!(prompt.contains(&format!("cerbo:///{page}")), "{prompt}");
    assert!(prompt.contains("137 loaves") && prompt.contains("enough?"));
}

#[test]
fn the_comment_box_grows_to_four_lines_and_escape_closes_it() {
    covers!("viewers-77", "viewers-78", "agent-20");
    let (mut app, page) = reading();
    let item = ChatItem {
        uuid: Some(page),
        title: "Bread".into(),
        quote: Some("A long passage of 137 words. ".repeat(60)),
        comment: None,
    };
    app.ui
        .rt
        .update(move |s, tx| s.emit(Event::CommentOn(item), tx));
    app.ui.until_shown("textbox", "Comment for the agent");
    app.ui.frame(1.0);
    let height = |app: &App| app.ui.rt.find_all_by_role("dialog", "Comment")[0].rect[3];
    let field = |app: &App| app.ui.look("agent-comment-field").visible[3];
    let (dialog, line) = (height(&app), field(&app));
    assert!(app.ui.look("agent-comment-quote").rect[3] <= 140.0);
    for _ in 0..3 {
        app.ui.keys("shift+enter");
        app.ui.frame(1.0);
    }
    let four = field(&app);
    assert!((four / line - 4.0).abs() < 0.2, "{line} {four}");
    for _ in 0..4 {
        app.ui.keys("shift+enter");
        app.ui.frame(1.0);
    }
    assert!((field(&app) - four).abs() < 1.0);
    assert!(height(&app) > dialog);
    app.ui.keys("escape");
    app.ui.until("it is closed", |s| !s.dialog_open());
    assert!(!app.ui.has("list", "Context"));
}

#[test]
fn a_passage_of_the_chat_can_be_quoted_and_commented() {
    covers!("agent-19", "agent-20", "agent-21");
    let (mut app, _) = reading();
    app.say("Bake 137 loaves");
    app.until_sent(1);
    app.ui.until_shown("article", "Agent");
    app.right_click("article", "Agent");
    assert!(!app.ui.has("menuitem", "Add selection to chat context"));
    assert!(!app.ui.has("menuitem", "Add page to chat context"));
    app.ui.keys("escape");
    app.ui.frame(0.0);
    app.ui.double_click("article", "You");
    app.ui.frame(0.0);
    app.right_click("article", "You");
    app.ui
        .until_shown("menuitem", "Add selection to chat context");
    app.ui.click("menuitem", "Copy");
    let word = app.ui.copied();
    assert!(
        !word.is_empty() && "Bake 137 loaves".contains(&word),
        "{word}"
    );
    app.right_click("article", "You");
    app.ui
        .until_shown("menuitem", "Add selection to chat context");
    app.ui.click("menuitem", "Add selection to chat context");
    app.ui
        .until_shown("listitem", &format!("“{word}” Agent chat"));
    // Else these would be the third and the fourth click of one row.
    app.ui.frame(1.0);
    app.ui.double_click("article", "You");
    app.ui.frame(0.3);
    app.ui.until_shown("button", "Comment");
    app.ui.click("button", "Comment");
    app.ui.until_said("The agent chat");
    app.more("Why?");
    app.ui.click("button", "Add to chat context");
    app.ui.until("the dialog is gone", |s| !s.dialog_open());
    // The same passage: the comment is new, the chip is not.
    assert_eq!(app.ui.look("agent-context-0").role, "listitem");
    assert!(!app.ui.shows("agent-context-1"));
    app.ui.keys("enter");
    app.until_sent(2);
    let sent = &context(&app)[1][0];
    assert_eq!(
        (sent.path.as_str(), sent.title.as_str()),
        ("", "Agent chat")
    );
    assert_eq!(sent.comment.as_deref(), Some("Why?"));
}
