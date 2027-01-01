use cerbo_core::rpc::{ApprovalInfo, Call};
use cerbruno_testkit::covers;
use serde_json::{Value, json};

use crate::home::{App, ask_first, home, open_note, open_vault};

/// An agent that wants to write `after` into the page "Bread", which is open.
fn editing(before: &str, after: &str) -> (App, String) {
    let home = home();
    let vault = home.vault("notes");
    let page = vault.page("Bread", before);
    home.agent(json!({ "turns": [[
        { "do": "mcp_call", "tool": "page_update",
          "arguments": { "page": page, "content": after } },
        { "do": "text", "text": "Went on." },
    ]] }));
    ask_first(&home, &vault);
    let mut app = open_note(home, vault, &page);
    app.say("Bake more");
    app.ui.until_shown("group", "Edit page");
    app.ui.frame(1.0);
    (app, page)
}

/// An agent that asks for a tool of its own in every turn.
fn asking() -> App {
    let home = home();
    let vault = home.vault("notes");
    home.agent(json!({ "turns": [[
        { "do": "permission", "title": "Bake 137 loaves",
          "allow": [{ "do": "text", "text": "Baked." }],
          "reject": [{ "do": "text", "text": "Not baked." }] },
    ]] }));
    ask_first(&home, &vault);
    open_vault(home, vault)
}

/// What waits for an answer, as the daemon tells it.
fn waiting(app: &App) -> Vec<ApprovalInfo> {
    let vault = Some(app.vault.entry().id.clone());
    let list: Value = app.call(Call::ApprovalList { vault });
    serde_json::from_value(list).expect("approvals")
}

#[test]
fn an_approved_change_is_applied_and_shown() {
    covers!("agent-40");
    let (mut app, page) = editing("137 loaves\n", "138 loaves\n");
    assert!(app.ui.has("heading", "Edit page"));
    assert!(app.ui.says("Edit the page \"Bread\""));
    assert!(app.ui.has("region", "Changes"));
    assert!(app.ui.says("-137 loaves") && app.ui.says("+138 loaves"));
    assert_eq!(app.vault.read(&page), "137 loaves\n", "it waits");
    let id = waiting(&app)[0].id;
    let approve = format!("agent-approve-{id}");
    let reject = format!("agent-reject-{id}");
    assert!(!app.ui.look(&approve).disabled && !app.ui.look(&reject).disabled);

    app.hold_daemon();
    app.ui.click("button", "Approve");
    assert!(app.ui.look(&approve).disabled && app.ui.look(&reject).disabled);
    app.ui.click("button", "Reject");
    app.ui.until_said("Applied");
    assert!(!app.ui.shows(&approve) && !app.ui.shows(&reject));
    app.ui.until_said("Went on.");
    app.idle();
    assert_eq!(app.vault.read(&page), "138 loaves\n");
    app.ui.until("the page as it is now", |s| {
        s.doc().is_some_and(|doc| doc.text() == "138 loaves\n")
    });
    assert!(waiting(&app).is_empty());
}

#[test]
fn a_rejected_change_leaves_the_page_alone() {
    covers!("agent-40");
    let (mut app, page) = editing("137 loaves\n", "138 loaves\n");
    app.ui.click("button", "Reject");
    app.ui.until_said("Rejected");
    app.ui.until_said("Went on.");
    app.idle();
    assert!(!app.ui.has("button", "Approve") && !app.ui.has("button", "Reject"));
    assert_eq!(app.vault.read(&page), "137 loaves\n");
    let told = app.answers();
    assert!(told.contains("the vault is unchanged"), "{told}");
}

#[test]
fn a_long_change_scrolls_in_its_card() {
    covers!("agent-40");
    let lines = |word: &str| {
        let lines = (0..137).map(|n| format!("{word} {n}\n"));
        lines.collect::<String>()
    };
    let (mut app, _) = editing(&lines("old"), &lines("new"));
    let id = waiting(&app)[0].id;
    let region = app.ui.look(&format!("agent-diff-{id}")).rect;
    assert!(region[3] <= 224.0, "{region:?}");
    let place = |app: &App| {
        let elements = app.ui.rt.elements().into_iter();
        let mut texts = elements.filter_map(|e| Some((e.text?, e.rect)));
        let diff = texts.find(|(text, _)| text.contains("-old 0\n"));
        diff.expect("the diff").1
    };
    let before = place(&app);
    assert!(before[3] > region[3], "there is more than can be seen");
    app.ui.scroll("region", "Changes", -100.0);
    app.ui.frame(1.0);
    assert!(place(&app)[1] < before[1], "the wheel turns the diff");
    assert_eq!(app.ui.look(&format!("agent-diff-{id}")).rect, region);
    assert!(app.ui.has("button", "Approve"));
}

#[test]
fn a_tool_of_the_agent_waits_for_an_answer() {
    covers!("agent-40");
    let mut app = asking();
    app.say("one");
    app.ui.until_shown("group", "Use tool: Bake 137 loaves");
    assert!(app.ui.says("edit"), "the kind of the tool");
    assert!(!app.ui.has("region", "Changes"));
    app.ui.click("button", "Approve");
    app.ui.until_said("Baked.");
    app.ui.until_said("Applied");
    app.idle();
    assert!(app.answers().contains("permission: selected allow"));
    app.say("two");
    app.ui.until_shown("button", "Reject");
    app.ui.click("button", "Reject");
    app.ui.until_said("Not baked.");
    app.ui.until_said("Rejected");
    app.idle();
    app.say("three");
    app.ui.until_shown("button", "Reject");
    app.ui.click("button", "Cancel the agent's turn");
    app.ui.until_said("Cancelled");
    app.until_gone("button", "Reject");
}

#[test]
fn a_card_nobody_answers_times_out() {
    covers!("agent-40");
    let home = home();
    let vault = home.vault("notes");
    home.agent(json!({ "turns": [[{ "do": "permission", "title": "Bake 137 loaves" }]] }));
    ask_first(&home, &vault);
    let settings = home.dirs().config_dir.join("agents.toml");
    let text = std::fs::read_to_string(&settings).expect("settings");
    std::fs::write(&settings, format!("approval_timeout_secs = 1\n{text}")).expect("written");
    let mut app = open_vault(home, vault);
    app.say("go");
    app.ui.until_said("Timed out");
    assert!(!app.ui.has("button", "Approve"));
}

#[test]
fn a_card_the_daemon_does_not_know_waits_no_longer() {
    covers!("agent-40", "agent-155");
    let mut app = asking();
    app.say("go");
    app.ui.until_shown("button", "Approve");
    let session = app.sessions()[0].id.clone();
    let App { ui, vault, home } = app;
    drop(ui);
    let sessions = home.path().join("data/cerbo/sessions");
    let log = sessions
        .join(&vault.entry().id)
        .join(format!("{session}.jsonl"));
    // As if the daemon could not write down how the question ended.
    let open = std::fs::read(&log).expect("the feed");
    home.daemon().stop();
    std::fs::write(&log, open).expect("written");
    let mut app = open_vault(home, vault);
    let state = format!("{:?}", app.sessions()[0].state).to_lowercase();
    app.ui.click("button", "Sessions");
    let old = format!("go, OpenCode · {state} · now");
    app.ui.until_shown("menuitem", &old);
    app.ui.click("menuitem", &old);
    app.ui.until_said("No longer waiting for an answer");
    assert!(app.ui.has("group", "Use tool: Bake 137 loaves"));
    assert!(!app.ui.has("button", "Approve") && !app.ui.has("button", "Reject"));
}
