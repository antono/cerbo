//! What the agent may do outside the vault, and does.

use std::path::PathBuf;

use cerbo_core::agent;
use cerbruno_testkit::covers;
use serde_json::json;

use crate::home::{App, ask_first, home, open_vault};

/// Close a dialog, as the one with the settings of the agents.
fn close_a_dialog(app: &mut App) {
    app.ui.rt.update(|s, _| s.modal(true));
    app.ui.frame(0.0);
    app.ui.rt.update(|s, _| s.modal(false));
    app.ui.frame(0.0);
}

#[test]
fn access_to_the_computer_is_visible() {
    covers!("agent-67");
    let home = home();
    let vault = home.vault("notes");
    let folder = |name: &str| -> PathBuf {
        let folder = home.path().join(name);
        std::fs::create_dir(&folder).expect("a new folder");
        folder.canonicalize().expect("its real place")
    };
    let (inbox, outbox, elsewhere) = (folder("inbox"), folder("outbox"), folder("elsewhere"));
    let list = inbox.join("list.txt");
    std::fs::write(&list, "137 loaves\n").expect("written");
    let target = elsewhere.join("new.txt");
    home.agent(json!({ "turns": [[
        { "do": "mcp_call", "tool": "host_read", "arguments": { "path": list } },
        { "do": "mcp_call", "tool": "host_write",
          "arguments": { "path": target, "content": "138 loaves\n" } },
        { "do": "text", "text": "Went on." },
    ]] }));
    ask_first(&home, &vault);
    let id = vault.entry().id.clone();
    let dirs = home.dirs().clone();
    agent::set_host_enabled(&dirs, &id, true).expect("saved");
    agent::add_host_path(&dirs, &id, inbox, false).expect("saved");

    // The tooltip of the gear.
    let mut app = open_vault(home, vault);
    // High enough for the whole chat.
    app.ui.resize(1280.0, 1600.0);
    app.until_help("agent-settings", "Agent settings · Ask first, 1 host path");
    agent::add_host_path(&dirs, &id, outbox, true).expect("saved");
    close_a_dialog(&mut app);
    app.until_help("agent-settings", "Agent settings · Ask first, 2 host paths");

    // What is allowed is a row, anything else a card that asks.
    app.say("Bake more");
    let card = "Write a file outside the vault";
    app.ui.until_shown("group", card);
    app.ui.frame(1.0);
    assert!(app.ui.has("heading", card));
    let file = target.display().to_string();
    assert!(app.ui.says(&format!("Create the file {file}")));
    assert!(!target.exists(), "it waits");
    app.ui.click("button", "Approve");
    app.ui.until_said("Applied");
    app.ui.until_said("Went on.");
    app.idle();
    assert_eq!(
        std::fs::read_to_string(&target).expect("the new file"),
        "138 loaves\n"
    );
    app.ui.frame(1.0);
    app.ui.click("button", "1 tool call");
    app.ui.frame(0.0);
    let mut calls = app.ui.rt.elements().into_iter().filter(|e| {
        let key = e.key.as_deref().unwrap_or_default();
        key.starts_with("agent-call-")
    });
    let call = calls.next().and_then(|e| e.accessible_name);
    let call = call.expect("a row with a name");
    let read = list.display().to_string();
    assert!(call.contains("host_read") && call.contains(&read), "{call}");

    // Nothing is counted while the access is off.
    agent::set_host_enabled(&dirs, &id, false).expect("saved");
    close_a_dialog(&mut app);
    app.until_help("agent-settings", "Agent settings · Ask first");
}
