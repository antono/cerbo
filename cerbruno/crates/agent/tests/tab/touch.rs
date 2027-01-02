//! The tab on a phone: everything by touch.

use cerbo_core::rpc::AgentKind;
use cerbruno_shell::{Mode, Side};
use cerbruno_testkit::{TestHome, Ui};
use rune::{FileDialogKind, TouchPhase};
use serde_json::{Value, json};

use crate::home::{App, FIELD, app, ask_first, home, open, open_note, open_vault, turns};

/// The window of a small phone, with the tab in the sheet.
fn on_phone(app: &mut App) {
    app.ui.phone();
    app.ui.rt.update(|s, _| s.show_tab(Some("agent")));
    app.ui.frame(0.5);
}

/// So high that the whole feed is in sight: what the edge of the sheet cuts
/// would count as small.
fn all_in_sight(app: &mut App) {
    app.ui.resize(360.0, 1370.0);
    app.ui.frame(0.5);
}

fn fits(app: &mut App, place: &str) {
    app.ui.frame(0.5);
    app.ui.fits_fingers(place);
}

fn write(app: &mut App, text: &str) {
    app.ui.tap_key(FIELD);
    app.more(text);
}

fn send(app: &mut App, text: &str) {
    write(app, text);
    app.ui.tap_key("agent-send");
    app.ui.frame(0.0);
}

/// Hold a finger on a text. Without a window nobody answers the menu that Rune
/// asks the system for.
fn hold(app: &mut App, role: &str, name: &str) {
    app.ui.long_press(role, name);
    app.ui.rt.resolve_popup(None).ok();
    app.ui.frame(0.5);
}

/// What can be seen of the element with this key, in points from the top.
#[track_caller]
fn seen(app: &App, key: &str) -> (f32, f32) {
    let [_, y, _, h] = app.ui.look(key).visible;
    assert!(h >= 40.0, "{key} is {h} high");
    (y, y + h)
}

fn choices() -> Value {
    let option = |value: &str, name: &str| json!({ "value": value, "name": name });
    json!([
        { "id": "model", "category": "model", "type": "select", "name": "Model",
          "currentValue": "m137",
          "options": [option("m137", "Large Model 137"), option("m138", "Small 138")] },
        { "id": "effort", "category": "thought_level", "type": "select", "name": "Effort",
          "currentValue": "medium",
          "options": [option("low", "Low"), option("medium", "Medium")] },
    ])
}

#[test]
fn the_send_button_sends_and_return_breaks_the_line() {
    let mut app = turns(json!([[{ "do": "echo" }]]));
    on_phone(&mut app);
    fits(&mut app, "the empty tab");
    write(&mut app, "one");
    app.ui.keys("enter");
    app.more("two");
    assert_eq!(app.field(), "one\ntwo");
    assert!(app.sessions().is_empty(), "nothing is sent yet");
    assert_eq!(app.ui.look("agent-send").help.as_deref(), Some("Send"));
    app.ui.tap("button", "Send");
    app.until_sent(1);
    assert_eq!(app.sent(), ["one\ntwo"]);
}

#[test]
fn the_field_and_its_buttons_stay_over_the_keyboard() {
    let mut app = turns(json!([[{ "do": "echo" }]]));
    on_phone(&mut app);
    write(&mut app, "one");
    app.ui.rt.set_keyboard_inset(300.0);
    for _ in 0..5 {
        app.ui.keys("enter");
    }
    app.ui.frame(0.5);
    let sheet = app.ui.look("right-panel").rect[1];
    let (top, _) = seen(&app, FIELD);
    let (_, bottom) = seen(&app, "agent-send");
    assert!(top >= sheet && bottom <= 340.0, "{sheet} {top} {bottom}");
    assert!(!app.ui.shows("agent-header"), "no room for it");
    app.ui.rt.set_keyboard_inset(0.0);
    app.ui.frame(0.5);
    seen(&app, "agent-new");
}

#[test]
fn the_feed_can_be_read_and_opened() {
    let mut app = turns(json!([[
        { "do": "thought", "text": "Counting" },
        { "do": "tool_call", "id": "a", "title": "make bread", "kind": "execute",
          "status": "completed", "raw_input": { "command": "make bread" } },
        { "do": "tool_update", "id": "a", "status": "completed", "text": "baked" },
        { "do": "text", "text": "Here:\n\n```sh\nmake bread\n```\n\nAll 137 are done." },
    ]]));
    on_phone(&mut app);
    send(&mut app, "Bake");
    app.ui.until_said("All 137 are done.");
    app.idle();
    all_in_sight(&mut app);
    fits(&mut app, "the chat");
    app.ui.tap("button", "Thinking");
    app.ui.until_said("Counting");
    let group = app.ui.rt.elements().into_iter().find_map(|e| {
        let key = e.key?;
        key.starts_with("agent-tools-").then_some(key)
    });
    app.ui.tap_key(&group.expect("the calls"));
    app.ui.frame(0.5);
    app.ui.tap_key("agent-call-a");
    fits(&mut app, "the details of a call");
    // Nothing is over the message, and its button is there all the same.
    app.ui.tap("button", "Copy message");
    assert!(app.ui.copied().contains("All 137 are done."));
}

#[test]
fn a_long_message_opens() {
    let mut app = turns(json!([[{ "do": "text", "text": "Done." }]]));
    on_phone(&mut app);
    send(&mut app, &"137 loaves to bake. ".repeat(300));
    app.ui.until_said("Done.");
    app.idle();
    all_in_sight(&mut app);
    fits(&mut app, "a long message");
    app.ui.tap("button", "Show more");
    app.ui.until_shown("button", "Show less");
}

#[test]
fn a_change_is_approved_in_the_sheet() {
    let home = home();
    let vault = home.vault("notes");
    home.agent(json!({ "turns": [[
        { "do": "permission", "title": "Bake 137 loaves",
          "allow": [{ "do": "text", "text": "Baked." }],
          "reject": [{ "do": "text", "text": "Not baked." }] },
    ]] }));
    ask_first(&home, &vault);
    let mut app = open_vault(home, vault);
    on_phone(&mut app);
    send(&mut app, "one");
    app.ui.until_shown("button", "Reject");
    fits(&mut app, "the question");
    seen(&app, "agent-send");
    app.ui.tap("button", "Approve");
    app.ui.until_said("Baked.");
    app.idle();
    send(&mut app, "two");
    app.ui.until_shown("button", "Reject");
    app.ui.frame(0.5);
    app.ui.tap("button", "Reject");
    app.ui.until_said("Not baked.");
    app.idle();
}

#[test]
fn the_buttons_of_a_long_change_are_in_sight() {
    let home = home();
    let lines = |word: &str| {
        let lines = (0..137).map(|n| format!("{word} {n}\n"));
        lines.collect::<String>()
    };
    let vault = home.vault("notes");
    let page = vault.page("Bread", &lines("old"));
    home.agent(json!({ "turns": [[
        { "do": "mcp_call", "tool": "page_update",
          "arguments": { "page": page, "content": lines("new") } },
        { "do": "text", "text": "Went on." },
    ]] }));
    ask_first(&home, &vault);
    let mut app = open_vault(home, vault);
    on_phone(&mut app);
    send(&mut app, "Bake more");
    app.ui.until_shown("button", "Approve");
    app.ui.frame(0.5);
    app.ui.tap("button", "Approve");
    app.ui.until_said("Went on.");
    app.idle();
    all_in_sight(&mut app);
    fits(&mut app, "a changed page");
}

#[test]
fn the_sessions_and_the_settings_leave_the_field_in_sight() {
    let mut app = app(json!({ "config_options": choices(), "turns": [[
        { "do": "text", "text": "Here." },
    ]] }));
    on_phone(&mut app);
    for name in ["one", "two", "three", "four"] {
        app.ui.tap("button", "New session");
        app.ui.frame(0.0);
        send(&mut app, name);
        app.ui.until_said("Here.");
        app.idle();
    }
    app.ui.tap("button", "Sessions");
    app.ui.until_shown("menu", "Sessions");
    app.ui.frame(0.5);
    let (_, bottom) = seen(&app, "agent-send");
    assert!(bottom <= 640.0, "{bottom}");
    all_in_sight(&mut app);
    fits(&mut app, "the sessions");
    let count = app.sessions().len();
    app.ui.tap("button", "Delete session one");
    app.until_sessions(count - 1);
    app.ui.tap("button", "Sessions");
    app.ui.resize(360.0, 640.0);
    app.ui.tap("button", "Agent settings");
    app.ui.until_shown("combobox", "Agent");
    app.ui.frame(0.5);
    let (_, bottom) = seen(&app, "agent-send");
    assert!(bottom <= 640.0, "{bottom}");
    all_in_sight(&mut app);
    fits(&mut app, "the settings");
    app.ui.tap("combobox", "Agent");
    app.ui.until_shown("option", "OpenCode");
    fits(&mut app, "the list of agents");
}

#[test]
fn the_model_the_effort_and_the_context_open() {
    let mut app = app(json!({ "config_options": choices(), "turns": [[
        { "do": "usage", "used": 74_000, "size": 200_000 },
        { "do": "config" },
    ]] }));
    on_phone(&mut app);
    send(&mut app, "one");
    app.ui.until_said("config: model=m137 effort=medium");
    app.idle();
    fits(&mut app, "the choices");
    app.ui.tap_key("agent-model");
    app.ui.until_shown("option", "Small 138");
    fits(&mut app, "the models");
    app.ui.tap("option", "Small 138");
    app.until_help("agent-model", "Model: Small 138");
    app.ui.frame(0.5);
    app.ui.tap_key("agent-effort-trigger");
    app.ui.until_shown("option", "Low");
    fits(&mut app, "the efforts");
    app.ui.tap("option", "Low");
    app.until_help("agent-effort-trigger", "Effort: Low");
    app.ui.frame(0.5);
    app.ui.tap_key("agent-context");
    app.ui.until_said("Context window");
    fits(&mut app, "the context");
}

#[test]
fn what_goes_with_a_message_can_be_taken_away() {
    let mut app = turns(json!([
        [{ "do": "text", "text": "Counting." }, { "do": "wait_cancel" }],
    ]));
    on_phone(&mut app);
    send(&mut app, "one");
    app.ui.until_said("Counting.");
    send(&mut app, "two");
    app.ui.until_shown("list", "Messages waiting for the agent");
    fits(&mut app, "a message that waits");
    app.ui.tap("button", "Do not send: two");
    app.until_gone("list", "Messages waiting for the agent");
    let file = app.file("list.txt", b"137");
    app.ui.tap("button", "Attach files");
    app.ui.answer_file_dialog(FileDialogKind::Open, &[file]);
    app.ui.until_shown("button", "Remove list.txt");
    fits(&mut app, "a file");
    app.ui.tap("button", "Remove list.txt");
    app.until_gone("button", "Remove list.txt");
    app.ui.tap("button", "Cancel the agent's turn");
    app.ui.until_said("Stopped");
    app.idle();
}

#[test]
fn a_page_is_chosen_from_the_list_with_a_finger() {
    let home = home();
    home.agent(json!({ "turns": [] }));
    let vault = home.vault("notes");
    vault.page("Plans", "137\n");
    let mut app = open_vault(home, vault);
    on_phone(&mut app);
    write(&mut app, "See @pla");
    app.ui.until_shown("option", "Plans");
    fits(&mut app, "the pages to mention");
    app.ui.tap("option", "Plans");
    assert_eq!(app.field(), "See Plans ");
}

#[test]
fn a_held_word_of_a_page_gets_a_comment() {
    let home = home();
    home.agent(json!({ "turns": [] }));
    let vault = home.vault("notes");
    let page = vault.page("Bread", "Rise at dawn, 137 loaves to bake.\n");
    let mut app = open_note(home, vault, &page);
    app.ui.rt.update(|s, tx| s.set_mode(Mode::Read, tx));
    app.ui.phone();
    assert!(!app.ui.shell().panel_shown(Side::Right));
    let [x, y, _, h] = app.ui.look("note-text").rect;
    let word = (x + 10.0, y + 8.0);
    hold_at(&mut app, word);
    app.ui.until_shown("button", "Comment");
    assert!(
        !app.ui.has("menuitem", "Add page to chat context"),
        "the finger only selected"
    );
    let bubble = app.ui.look("agent-bubble").rect;
    assert!(
        bubble[1] >= y + h.min(20.0) && bubble[3] >= 44.0,
        "{bubble:?}"
    );
    // The page of this test has no sizes for fingers.
    for key in ["agent-bubble", "agent-bubble-add"] {
        seen(&app, key);
        let [x, _, w, _] = app.ui.look(key).rect;
        assert!(x >= 0.0 && x + w <= 360.0, "{key}");
    }
    app.ui.tap("button", "Comment");
    app.ui.until_shown("textbox", "Comment for the agent");
    fits(&mut app, "the comment");
    app.ui.rt.set_keyboard_inset(300.0);
    app.ui.frame(0.5);
    for key in ["agent-comment-add", "agent-comment-cancel"] {
        let (_, bottom) = seen(&app, key);
        assert!(bottom <= 340.0, "{key} {bottom}");
    }
    app.more("Is that");
    app.ui.keys("enter");
    app.more("enough?");
    app.ui.tap_key("agent-comment-add");
    app.ui.rt.set_keyboard_inset(0.0);
    app.ui.until("the dialog is gone", |s| !s.dialog_open());
    app.ui.frame(0.5);
    assert!(app.ui.shell().panel_shown(Side::Right), "the sheet opens");
    assert_eq!(app.ui.look("agent-context-0").role, "listitem");
    fits(&mut app, "the chip of a passage");
}

fn hold_at(app: &mut App, at: (f32, f32)) {
    app.ui.finger(1, TouchPhase::Started, at);
    for _ in 0..40 {
        app.ui.frame(1.0 / 60.0);
    }
    app.ui.finger(1, TouchPhase::Ended, at);
    app.ui.rt.resolve_popup(None).ok();
    app.ui.frame(0.5);
}

#[test]
fn a_held_word_of_the_chat_gets_a_comment() {
    let mut app = turns(json!([[{ "do": "text", "text": "Done." }]]));
    on_phone(&mut app);
    send(&mut app, "Bake 137 loaves");
    app.ui.until_said("Done.");
    app.idle();
    app.ui.frame(0.5);
    hold(&mut app, "article", "You");
    app.ui.until_shown("button", "Comment");
    app.ui.tap_key("agent-bubble");
    app.ui.until_said("The agent chat");
    assert!(app.ui.shell().panel_shown(Side::Right), "the sheet stays");
}

/// A phone that shows something else than the chat.
fn without_chat(home: TestHome, words: &str) -> App {
    let vault = home.vault("notes");
    let ui = Ui::open(&home, &vault, &[&cerbruno_agent::PLUGIN]);
    let mut app = App { ui, vault, home };
    app.ui.until_said(words);
    on_phone(&mut app);
    fits(&mut app, words);
    app
}

#[test]
fn without_an_agent_the_button_is_reached() {
    let home = home();
    home.daemon();
    let mut app = without_chat(home, "No agent installed");
    app.home.agent(json!({ "turns": [] }));
    all_in_sight(&mut app);
    app.ui.tap("button", "Check again");
    app.ui.until_shown("textbox", "Message to the agent");
}

#[test]
fn two_agents_are_chosen_with_a_finger() {
    let home = home();
    home.agent(json!({ "turns": [] }));
    home.agent_as(AgentKind::Codex, json!({ "turns": [] }));
    let mut app = open(home);
    on_phone(&mut app);
    app.ui.tap("button", "Agent settings");
    app.ui.until_shown("combobox", "Agent");
    app.ui.frame(0.5);
    app.ui.tap("combobox", "Agent");
    app.ui.until_shown("option", "Codex");
    app.ui.frame(0.5);
    app.ui.tap("option", "Codex");
    app.until_sessions(1);
    assert_eq!(app.sessions()[0].agent, AgentKind::Codex);
}
