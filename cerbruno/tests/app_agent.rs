//! The page and the Agent tab together, against a scripted agent and a real
//! daemon.

mod common;

use std::time::{Duration, Instant};

use cerbo_core::rpc::{Call, PageRef, SessionEvent, SessionEventBody, SessionInfo};
use cerbruno::PLUGINS;
use cerbruno_testkit::{Daemon, ModelServer, TestHome, TestVault, Ui, covers};
use common::{FIELD, settle, show_agent_tab, type_on, write_mode};
use rune::QuitReason;
use serde_json::json;

/// What went with the messages of the newest session and what the agent said,
/// as the daemon stored them.
fn stored(daemon: &Daemon, vault: &TestVault) -> (Vec<PageRef>, String) {
    let vault = Some(vault.entry().id.clone());
    let sessions = daemon.call(Call::SessionList { vault }).unwrap();
    let sessions: Vec<SessionInfo> = serde_json::from_value(sessions).unwrap();
    let Some(session) = sessions.into_iter().next() else {
        return Default::default();
    };
    let events = daemon.call(Call::SessionEvents {
        session: session.id,
        after_seq: None,
        limit: 1000,
    });
    let events: Vec<SessionEvent> = serde_json::from_value(events.unwrap()).unwrap();
    let (mut sent, mut answer) = (Vec::new(), String::new());
    for event in events {
        match event.body {
            SessionEventBody::UserMessage { context, .. } => sent.extend(context),
            SessionEventBody::AgentText { text } => answer += &text,
            _ => {}
        }
    }
    (sent, answer)
}

/// [`stored`], once the agent said `words`.
fn until_answered(
    ui: &mut Ui,
    daemon: &Daemon,
    vault: &TestVault,
    words: &str,
) -> (Vec<PageRef>, String) {
    let start = Instant::now();
    loop {
        let (sent, answer) = stored(daemon, vault);
        if answer.contains(words) {
            return (sent, answer);
        }
        let late = start.elapsed() > Duration::from_secs(20);
        assert!(!late, "the agent never answered: {sent:?} {answer}");
        ui.frame(0.0);
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_comment_on_a_passage_reaches_the_agent() {
    let home = TestHome::new();
    show_agent_tab(&home);
    // It answers with what it was asked.
    home.agent(json!({ "turns": [[{ "do": "echo" }]] }));
    let daemon = home.daemon();
    let vault = home.vault("notes");
    let page = vault.page("Bread", "Rise at dawn, 137 loaves to bake.\n");
    let mut ui = Ui::open_page(&home, &vault, &page, PLUGINS);
    ui.until_shown("textbox", "Message to the agent");
    settle(&mut ui);

    // Select the line in the page that is read.
    let [x, y, w, _] = ui.look("read-text").rect;
    ui.drag_at((x + 1.0, y + 12.0), (x + w - 1.0, y + 12.0));
    ui.frame(0.3);
    ui.until_shown("button", "Comment");
    ui.click_key("agent-bubble");
    ui.until_shown("textbox", "Comment for the agent");
    type_on(&mut ui, "Is that enough?");
    ui.keys("enter");
    ui.until("the dialog is gone", |s| !s.dialog_open());
    ui.until_shown("listitem", "“Rise at dawn, 137 loaves to bake.” Bread");
    settle(&mut ui);
    assert!(ui.look("agent-field").focused, "ready to send");
    ui.keys("enter");

    let (sent, answer) = until_answered(&mut ui, &daemon, &vault, "enough?");
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path, page);
    let quote = sent[0].quote.as_deref();
    assert_eq!(quote, Some("Rise at dawn, 137 loaves to bake."));
    assert_eq!(sent[0].comment.as_deref(), Some("Is that enough?"));
    assert!(answer.contains(&page) && answer.contains("137 loaves"));
}

#[test]
fn a_passage_selected_in_write_mode_reaches_the_agent() {
    covers!("agent-19");
    let home = TestHome::new();
    show_agent_tab(&home);
    home.agent(json!({ "turns": [[{ "do": "echo" }]] }));
    let daemon = home.daemon();
    let vault = home.vault("notes");
    let page = vault.page("Bread", "Rise at dawn, 137 loaves to bake.\n");
    let mut ui = Ui::open_page(&home, &vault, &page, PLUGINS);
    ui.until_shown("textbox", "Message to the agent");
    write_mode(&mut ui);
    settle(&mut ui);
    ui.click_key(FIELD);
    ui.keys("ctrl+a");
    ui.frame(0.3);

    let [x, y, ..] = ui.look(FIELD).rect;
    ui.right_click_at(x + 20.0, y + 12.0);
    ui.until_shown("menuitem", "Add selection to chat context");
    settle(&mut ui);
    ui.click("menuitem", "Add selection to chat context");
    ui.until_shown("listitem", "“Rise at dawn, 137 loaves to bake.” Bread");
    settle(&mut ui);
    assert!(ui.look("agent-field").focused, "ready to type");
    type_on(&mut ui, "Is that enough?");
    ui.keys("enter");

    let (sent, _) = until_answered(&mut ui, &daemon, &vault, "enough?");
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path, page);
    let quote = sent[0].quote.as_deref();
    assert_eq!(quote, Some("Rise at dawn, 137 loaves to bake."));
    assert_eq!(sent[0].comment, None);
    assert_eq!(vault.read(&page), "Rise at dawn, 137 loaves to bake.\n");
}

#[test]
fn a_picture_and_a_diagram_of_the_agent_fill_the_window() {
    covers!("agent-24", "editor-65", "agent-161");
    const HOUSE: &str = "b7000137-0000-4000-8000-000000000001";
    let home = TestHome::new();
    show_agent_tab(&home);
    let words = format!(
        "![House](cerbo:///{HOUSE})\n\n```mermaid\nflowchart LR\n  A[Start137] --> B[End137]\n```\n\nThat is all."
    );
    home.agent(json!({ "turns": [[{ "do": "text", "text": words }]] }));
    let _daemon = home.daemon();
    let vault = home.vault("notes");
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="137" height="60"><rect width="137" height="60" fill="#2563eb"/></svg>"##;
    let meta = "a schema:MediaObject ;\n\tschema:name \"house.svg\" ;\n\tcerbo:virtualPath \"\"";
    vault.write_object(HOUSE, meta, &[("house.svg", svg.as_bytes())]);
    let page = vault.page("Bread", "Rise at dawn.");
    let mut ui = Ui::open_page(&home, &vault, &page, PLUGINS);
    ui.until_shown("textbox", "Message to the agent");
    settle(&mut ui);
    ui.type_text("agent-field", "Draw it");
    ui.keys("enter");
    ui.until_said("That is all.");
    ui.until_shown("image", "House");
    settle(&mut ui);
    assert!(!ui.says("flowchart LR"), "drawn, not told");
    let panel = ui.look("right-panel").rect;
    let elements = ui.rt.elements().into_iter();
    let mut figures = elements.filter(|e| e.role == "figure" && !e.exiting);
    let [x, y, w, h] = figures.next().expect("the diagram").rect;
    assert!(x >= panel[0] && x + w <= panel[0] + panel[2], "{x} {w}");

    ui.click("image", "House");
    settle(&mut ui);
    assert!(ui.has("dialog", "House"));
    ui.keys("escape");
    settle(&mut ui);
    assert!(!ui.shows("read-zoom"));
    ui.click_at(x + w / 2.0, y + h / 2.0);
    settle(&mut ui);
    assert!(ui.has("dialog", "Diagram"));
}

#[test]
fn it_is_said_that_the_agent_runs_without_a_sandbox() {
    covers!("agent-156");
    let home = TestHome::new();
    show_agent_tab(&home);
    home.agent(json!({ "turns": [[{ "do": "text", "text": "137 loaves." }]] }));
    let _daemon = home.daemon();
    let vault = home.vault("notes");
    let page = vault.page("Bread", "Rise at dawn.");
    let mut ui = Ui::open_page(&home, &vault, &page, PLUGINS);
    ui.until_shown("textbox", "Message to the agent");
    settle(&mut ui);
    ui.type_text("agent-field", "How many?");
    ui.keys("enter");
    ui.until_said("137 loaves.");
    settle(&mut ui);
    let words = ui.rt.elements().into_iter().filter_map(|e| e.text);
    let told: Vec<_> = words.filter(|t| t.contains("without a sandbox")).collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(ui.shows("agent-sandbox"));
}

#[test]
fn choosing_agilo_shows_the_form_that_sets_it_up() {
    covers!("agent-80");
    const KEY: &str = "sk-or-v1-137137137137137137";
    let server = ModelServer::start(KEY);
    let home = TestHome::with_env(&[("CERBO_TEST_OPENROUTER_URL", &server.url())]);
    show_agent_tab(&home);
    home.agent(json!({ "turns": [] }));
    home.agilo();
    let daemon = home.daemon();
    let vault = home.vault("notes");
    let page = vault.page("Bread", "Rise at dawn.");
    let mut ui = Ui::open_page(&home, &vault, &page, PLUGINS);
    ui.until_shown("textbox", "Message to the agent");
    settle(&mut ui);
    assert!(!ui.shows("vaults-agilo-tab-form"), "OpenCode is set up");

    ui.click("button", "Agent settings");
    ui.until_shown("combobox", "Agent");
    settle(&mut ui);
    ui.click("combobox", "Agent");
    ui.until_shown("option", "Agilo");
    settle(&mut ui);
    ui.click("option", "Agilo");
    ui.until_said("Set up Agilo");
    settle(&mut ui);
    assert!(ui.shows("vaults-agilo-tab-form"));
    assert!(!ui.has("textbox", "Message to the agent"));
    assert!(!ui.says("is not signed in") && !ui.shows("agent-error"));

    ui.click("button", "Agent settings");
    settle(&mut ui);
    ui.rt.update(|_, tx| tx.copy(KEY));
    ui.frame(0.0);
    ui.click_key("vaults-agilo-tab-key");
    ui.keys("ctrl+v");
    // The tab looks once a second whether the key is there.
    ui.until_shown_later("textbox", "Message to the agent");
    assert!(!ui.shows("vaults-agilo-tab-form"));
    let sessions = Call::SessionList {
        vault: Some(vault.entry().id.clone()),
    };
    assert_eq!(daemon.call(sessions).unwrap(), json!([]), "none failed");
}

#[test]
fn a_session_goes_on_while_the_app_is_closed() {
    covers!("agent-05");
    let home = TestHome::new();
    show_agent_tab(&home);
    home.agent(json!({ "turns": [[
        { "do": "text", "text": "Baking." },
        { "do": "sleep", "ms": 2000 },
        { "do": "text", "text": " Baked 137 loaves." },
    ]] }));
    let daemon = home.daemon();
    let vault = home.vault("notes");
    let page = vault.page("Bread", "Rise at dawn.");
    let mut ui = Ui::open_page(&home, &vault, &page, PLUGINS);
    ui.until_shown("textbox", "Message to the agent");
    settle(&mut ui);
    ui.type_text("agent-field", "Please begin");
    ui.keys("enter");
    ui.until_said("Baking.");
    assert!(!ui.says("137 loaves"));
    ui.rt.request_quit(QuitReason::SessionEnd);
    drop(ui);

    // Said while there is no window.
    let start = Instant::now();
    while !stored(&daemon, &vault).1.contains("137 loaves") {
        let late = start.elapsed() > Duration::from_secs(20);
        assert!(!late, "the agent did not go on");
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut ui = Ui::open_page(&home, &vault, &page, PLUGINS);
    ui.until_said("Baked 137 loaves.");
    assert!(ui.says("Baking.") && ui.says("Please begin"));
}
