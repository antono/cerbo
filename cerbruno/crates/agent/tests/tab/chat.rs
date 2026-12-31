use cerbruno_testkit::covers;
use serde_json::json;

use crate::home::{App, FIELD, home, open_vault, turns};

#[test]
fn a_first_message_starts_a_session_and_shows_the_answer() {
    covers!("agent-10", "agent-11", "agent-24");
    let mut app = turns(json!([[
        { "do": "thought", "text": "Counting" },
        { "do": "text", "text": "There are **137** apples.", "chunk_size": 5 },
    ]]));
    assert!(app.sessions().is_empty());
    assert!(app.ui.says("Ask the agent about this vault."));
    app.say("How many?");
    app.ui.until_said("There are 137 apples.");
    app.idle();
    assert_eq!(app.sessions().len(), 1);
    assert!(app.ui.says("How many?"));
    assert!(app.ui.has("button", "Thinking") && !app.ui.says("Counting"));
    app.ui.click("button", "Thinking");
    app.ui.until_said("Counting");
    assert_eq!(app.ui.look(FIELD).text.as_deref().unwrap_or_default(), "");
}

#[test]
fn shift_enter_breaks_the_line_and_blank_text_is_not_sent() {
    covers!("agent-10");
    let mut app = turns(json!([[{ "do": "echo" }]]));
    app.ui.click("button", "Send");
    app.say("   ");
    app.ui.frame(0.5);
    assert!(app.sessions().is_empty());
    app.ui.keys("ctrl+a");
    app.ui.keys("backspace");
    app.type_text("one");
    app.ui.keys("shift+enter");
    app.more("two");
    app.ui.keys("enter");
    app.until_sent(1);
    assert_eq!(app.sent(), ["one\ntwo"]);
}

#[test]
fn a_page_is_named_with_an_at_sign() {
    covers!("agent-10");
    let home = home();
    home.agent(json!({ "turns": [[{ "do": "text", "text": "Read." }]] }));
    let vault = home.vault("notes");
    let plans = vault.page("Plans [137]", "137\n");
    vault.page("Plants", "1370\n");
    let mut app = open_vault(home, vault);
    app.type_text("Read @pla");
    app.ui.until_shown("option", "Plans [137]");
    assert!(app.ui.has("option", "Plants"));
    // Escape closes the list and the word stays.
    app.ui.keys("escape");
    app.ui.frame(0.5);
    assert!(!app.ui.has("option", "Plants"));
    app.ui.keys("backspace");
    app.ui.keys("backspace");
    app.ui.keys("backspace");
    app.ui.keys("backspace");
    app.more("@pla");
    app.ui.until_shown("option", "Plans [137]");
    let place = |app: &App, name| app.ui.rt.find_all_by_role("option", name)[0].rect[1];
    // The list goes round: up from the first row is the last one.
    if place(&app, "Plans [137]") > place(&app, "Plants") {
        app.ui.keys("up");
    } else {
        app.ui.keys("down");
        app.ui.keys("down");
    }
    app.ui.keys("tab");
    app.more("now");
    assert_eq!(app.field(), "Read Plans [137] now");
    app.ui.keys("enter");
    app.ui.until_said("Read.");
    app.idle();
    let link = format!("Read [Plans \\[137\\]](cerbo:///{plans}) now");
    assert_eq!(app.sent(), [link]);
    assert!(
        app.ui.says("Read \u{2068}Plans [137]\u{2069} now"),
        "a pill, not a link"
    );
}

#[test]
fn backspace_removes_a_page_as_a_whole() {
    covers!("agent-10");
    let home = home();
    home.agent(json!({ "turns": [] }));
    let vault = home.vault("notes");
    vault.page("Plans", "137\n");
    let mut app = open_vault(home, vault);
    app.type_text("See @Plans");
    app.ui.until_shown("option", "Plans");
    app.ui.keys("enter");
    assert_eq!(app.field(), "See Plans ");
    app.ui.keys("backspace");
    app.ui.keys("backspace");
    assert_eq!(app.field(), "See ");
}

#[test]
fn messages_written_meanwhile_wait_and_go_one_by_one() {
    covers!("agent-10");
    let mut app = turns(json!([
        [{ "do": "text", "text": "First." }, { "do": "sleep", "ms": 1500 }],
        [{ "do": "text", "text": "Second." }],
        [{ "do": "text", "text": "Third." }],
    ]));
    app.say("one");
    app.ui.until_said("First.");
    assert!(app.ui.has("button", "Send when the agent is done"));
    app.say("two");
    app.say("not this");
    app.say("three");
    assert!(app.ui.has("list", "Messages waiting for the agent"));
    app.ui.click("button", "Do not send: not this");
    app.ui.until_said("Third.");
    app.idle();
    assert_eq!(app.sent(), ["one", "two", "three"]);
    assert!(!app.ui.has("list", "Messages waiting for the agent"));
}

#[test]
fn cancel_stops_the_turn_and_brings_back_what_waited() {
    covers!("agent-10", "agent-13");
    let mut app = turns(json!([
        [{ "do": "text", "text": "Counting." }, { "do": "wait_cancel" }],
        [{ "do": "text", "text": "Again." }],
    ]));
    app.say("one");
    app.ui.until_said("Counting.");
    app.say("two");
    app.say("three");
    app.type_text("four");
    app.ui.click("button", "Cancel the agent's turn");
    app.ui.until_said("Stopped");
    app.idle();
    assert_eq!(app.field(), "two\n\nthree\n\nfour");
    assert_eq!(app.sent(), ["one"]);
    app.ui.keys("enter");
    app.ui.until_said("Again.");
    assert_eq!(app.sessions().len(), 1, "it stays usable");
}
