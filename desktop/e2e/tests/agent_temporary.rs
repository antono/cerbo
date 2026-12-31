//! What the agent makes for one look: objects outside the vault.

mod agent_kit;

use agent_kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;

const TITLE: &str = "Quick Report";

/// The agent made a temporary note; answers its uuid.
fn with_report() -> (App, String) {
    let app = start(json!({ "turns": [[{ "do": "mcp_call", "tool": "page_create", "arguments": {
        "title": TITLE, "content": "# Quick Report\n\nIt is 137.\n", "temporary": true
    } }]] }));
    permit(&app, "auto");
    say(&app, "Make a report");
    let uuid = app
        .wait("the note to open", || app.state("open").as_str().filter(|open| *open != TEST_PAGE).map(str::to_owned));
    wait_idle(&app);
    (app, uuid)
}

#[test]
fn a_temporary_note_opens_marked_and_is_listed_apart() {
    let (app, uuid) = with_report();
    app.get("temporary-bar");
    assert_eq!(app.get("temporary-title").text(), "Temporary note");
    app.get_text("It is not in your vault and is deleted when Cerbo closes.");
    let row = format!("temporary-row-{uuid}");
    assert!(inside(&app, &row).contains(TITLE));
    assert!(app.find(&format!("tree-row-{uuid}")).is_none(), "it is not in the tree");
    app.screenshot("agent-temporary.png");
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
    app.gone("temporary-bar");
    app.click(&row);
    app.wait_state("open", &json!(uuid));
    app.get("temporary-bar");
    app.as_phone();
    app.wait_state("rightShown", &json!(false));
    for part in ["temporary-save", "temporary-discard"] {
        app.expect_on_screen(part);
    }
    app.screenshot("agent-temporary-phone.png");
}

#[test]
fn a_saved_one_becomes_an_object_of_the_vault() {
    let (app, uuid) = with_report();
    app.click("temporary-save");
    app.gone("temporary-bar");
    app.get(&format!("tree-row-{uuid}"));
    app.gone(&format!("temporary-row-{uuid}"));
    assert!(page_file(&app, &uuid).contains("It is 137."));
    assert_eq!(app.state("open"), json!(uuid));
}

#[test]
fn a_discarded_one_is_gone_after_a_question() {
    let (app, uuid) = with_report();
    app.click("temporary-discard");
    wait_dialog(&app, Some("discard-temporary-dialog"));
    app.click_text("Cancel");
    wait_dialog(&app, None);
    assert_eq!(app.state("open"), json!(uuid));
    app.click("temporary-discard");
    wait_dialog(&app, Some("discard-temporary-dialog"));
    app.click_text("Discard");
    app.wait_state("open", &json!(TEST_PAGE));
    app.gone(&format!("temporary-row-{uuid}"));
    assert!(page_file(&app, &uuid).is_empty());
}
