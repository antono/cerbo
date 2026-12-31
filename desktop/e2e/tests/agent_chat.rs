//! A chat with the scripted agent, in the whole app.

mod agent_kit;

use agent_kit::*;
use cerbo_gtk_e2e::*;
use serde_json::{Value, json};

/// A turn that says one thing.
fn text(words: &str) -> Value {
    json!([{ "do": "text", "text": words }])
}

#[test]
fn the_first_message_starts_a_session_and_streams_the_reply() {
    let app = start(json!({ "turns": [[
        { "do": "thought", "text": "Let me see." },
        { "do": "tool_call", "id": "t1", "title": "Read", "kind": "read", "status": "pending", "raw_input": {} },
        { "do": "tool_update", "id": "t1", "status": "in_progress", "title": "Look at the page",
          "raw_input": { "path": "notes/137.md", "limit": 137 } },
        { "do": "tool_update", "id": "t1", "status": "completed", "text": "looked" },
        { "do": "text", "text": "The **answer** is 137.\n\n```rust\nlet n = 137;\n```\n", "chunk_size": 5 },
    ]] }));
    assert_eq!(app.get("agent-current").text(), "OpenCode");
    assert_eq!(app.get("agent-connection").text(), "Connected");
    assert!(!app.get("agent-send").enabled(), "nothing to send");
    app.screenshot("agent-ready.png");
    say(&app, "How many?");
    wait_reply(&app, "answer is 137.");
    wait_idle(&app);
    assert_eq!(texts(&app, "agent-message-text")[0], "How many?");
    assert_eq!(app.get("agent-input").text(), "");
    assert!(app.get("agent-sandbox-warning").text().contains("without a sandbox"));
    // What the agent thought and did is one line, closed until it is asked for.
    let tools = app.get("agent-tools");
    assert!(tools.has_class("done"));
    assert_eq!(texts(&app, "agent-tools-summary"), ["1 tool call"]);
    assert!(app.find("agent-tools-list").is_none() && app.find("agent-thought-text").is_none());
    app.click("agent-tools-toggle");
    wait_texts(&app, "agent-tool-name", &["Thinking", "Look at the page"]);
    let previews = texts(&app, "agent-tool-preview");
    assert!(previews[0] == "Let me see." && previews[1].contains("notes/137.md"), "{previews:?}");
    press_nth(&app, "agent-tool-toggle", 0);
    assert_eq!(app.get("agent-thought-text").text(), "Let me see.");
    press_nth(&app, "agent-tool-toggle", 1);
    app.gone("agent-thought-text");
    assert!(app.get("agent-tool-input").text().contains("\"limit\": 137"));
    assert_eq!(app.get("agent-tool-output").text(), "looked");
    app.settle();
    app.screenshot("agent-chat.png");

    app.click("agent-sessions-toggle");
    app.get("agent-sessions");
    assert_eq!(sessions(&app).len(), 1);
}

#[test]
fn a_tool_of_the_vault_names_the_page_by_its_title() {
    let app = start(json!({ "turns": [[
        { "do": "tool_call", "id": "t-137", "title": "mcp__cerbo__page_read", "kind": "read", "status": "pending",
          "raw_input": { "page": TEST_PAGE } },
        { "do": "tool_update", "id": "t-137", "status": "completed", "text": "# Index" },
        { "do": "text", "text": "Read it." },
    ]] }));
    say(&app, "Read the page");
    wait_reply(&app, "Read it.");
    assert_eq!(app.get("agent-tools-summary").text(), "1 tool call");
    app.click("agent-tools-toggle");
    assert_eq!(app.get("agent-tool-name").text(), "Page read");
    assert_eq!(app.get("agent-tool-preview").text(), "Index");
    app.click("agent-tool-toggle");
    let meta = app.get("agent-tool-meta");
    assert!(meta.text().contains("mcp__cerbo__page_read") && meta.text().contains("t-137"));
    assert!(app.get("agent-tool-input").text().contains(TEST_PAGE));
}

#[test]
fn calls_in_a_row_are_one_line_that_opens_to_a_list() {
    let app = start(json!({ "turns": [[
        { "do": "tool_call", "id": "1", "title": "mcp__cerbo__list_pages", "kind": "read", "status": "completed",
          "raw_input": { "limit": 137 } },
        { "do": "tool_call", "id": "2", "title": "mcp__cerbo__search_text", "kind": "search", "status": "failed",
          "raw_input": { "query": "137" } },
        { "do": "tool_call", "id": "3", "title": "mcp__cerbo__read_page", "kind": "read", "status": "pending",
          "raw_input": { "page": "x" } },
        { "do": "sleep", "ms": 2500 },
        { "do": "tool_update", "id": "3", "status": "completed", "text": "read" },
        { "do": "text", "text": "All done" },
    ]] }));
    say(&app, "Go");
    app.wait("the running line", || (app.find("agent-tools-summary")?.text() == "Read page · 3 calls").then_some(()));
    assert!(app.get("agent-tools").has_class("running"));
    assert!(app.find("agent-tools-list").is_none());
    wait_reply(&app, "All done");
    assert_eq!(app.get("agent-tools-summary").text(), "3 tool calls · 1 failed");
    assert!(app.get("agent-tools").has_class("failed"));

    app.click("agent-tools-toggle");
    assert_eq!(texts(&app, "agent-tool-name"), ["List pages", "Search text", "Read page"]);
    // One at a time.
    for at in [0, 1] {
        press_nth(&app, "agent-tool-toggle", at);
        app.wait("only this one open", || {
            let open: Vec<bool> = all(&app, "agent-tool-row").iter().map(|r| r.has_class("open")).collect();
            (open == [at == 0, at == 1, false]).then_some(())
        });
    }
    // The one before slides shut.
    app.wait("only one body", || (all(&app, "agent-tool-body").len() == 1).then_some(()));
    app.screenshot("agent-tools.png");
    app.click("agent-tools-toggle");
    app.gone("agent-tools-list");
}

#[test]
fn thoughts_between_calls_are_steps_of_the_same_line() {
    let call = |id: &str, tool: &str| {
        json!({ "do": "tool_call", "id": id, "title": format!("mcp__cerbo__{tool}"), "kind": "read",
            "status": "completed", "raw_input": { "limit": 137 } })
    };
    let app = start(json!({ "turns": [
        [{ "do": "thought", "text": "**First**\n\nLook at 137 pages." }, call("1", "page_list"),
         { "do": "thought", "text": "Second" }, { "do": "sleep", "ms": 2500 },
         call("2", "page_read"), { "do": "text", "text": "All done" }],
        [{ "do": "thought", "text": "Only this, 137" }, { "do": "text", "text": "Short" }],
    ] }));
    say(&app, "Go");
    // The agent is in its second thought: the line spins and counts the call.
    app.wait("the thinking line", || (app.find("agent-tools-summary")?.text() == "Thinking · 1 call").then_some(()));
    assert!(app.get("agent-tools").has_class("running"));
    wait_reply(&app, "All done");
    wait_idle(&app);
    wait_texts(&app, "agent-tools-summary", &["2 tool calls"]);
    assert!(app.get("agent-tools").has_class("done"));
    app.click("agent-tools-toggle");
    wait_texts(&app, "agent-tool-name", &["Thinking", "Page list", "Thinking", "Page read"]);
    assert_eq!(texts(&app, "agent-tool-preview")[0], "First");
    // A call and a thought close each other.
    press_nth(&app, "agent-tool-toggle", 1);
    app.get("agent-tool-body");
    press_nth(&app, "agent-tool-toggle", 0);
    assert_eq!(app.get("agent-thought-text").text(), "**First**\n\nLook at 137 pages.");
    app.gone("agent-tool-body");
    app.settle();
    app.screenshot("agent-thoughts.png");
    app.click("agent-tools-toggle");
    app.gone("agent-tools-list");

    // A thought alone opens with its text, and has no tick.
    say(&app, "And?");
    wait_reply(&app, "Short");
    wait_idle(&app);
    wait_texts(&app, "agent-tools-summary", &["2 tool calls", "Thinking"]);
    press_nth(&app, "agent-tools-toggle", 1);
    assert_eq!(app.get("agent-thought-text").text(), "Only this, 137");
    let marks = all(&app, "agent-tools-state");
    assert_eq!(marks[0].0["tooltip"], "Done");
    assert_ne!(marks[1].0["tooltip"], "Done");
}

#[test]
fn every_call_of_a_long_group_can_be_reached() {
    let mut turn = vec![json!({ "do": "text", "text": "A line.\n\n".repeat(60) })];
    for n in 0..20 {
        turn.push(json!({ "do": "tool_call", "id": format!("c{n}"), "title": format!("Step {n}"), "kind": "execute",
            "status": "completed", "raw_input": { "command": format!("echo {n}") } }));
    }
    let app = start(json!({ "turns": [turn] }));
    say(&app, "Work");
    app.wait("the calls", || (app.find("agent-tools-summary")?.text() == "20 tool calls").then_some(()));
    wait_idle(&app);
    assert!(app.get("agent-feed").has_class("stuck"), "the newest is in view");
    app.click("agent-tools-toggle");
    app.settle();
    let toggles = all(&app, "agent-tool-toggle");
    assert_eq!(toggles.len(), 20);
    for _ in 0..12 {
        app.wheel("agent-feed", 5);
    }
    app.settle();
    let last = all(&app, "agent-tool-toggle").pop().unwrap();
    let feed = app.get("agent-feed").bounds();
    assert!(last.center().1 < feed[1] + feed[3], "the last call is in view");
    app.press_at(1, last.center());
    app.wait("it to open", || all(&app, "agent-tool-row").pop()?.has_class("open").then_some(()));
}

#[test]
fn the_chat_follows_its_end_until_the_person_scrolls_up() {
    let lines = |word: &str| format!("{word}\n\n").repeat(60);
    let app = start(json!({ "turns": [
        text(&lines("First")),
        [{ "do": "sleep", "ms": 1200 }, { "do": "text", "text": lines("Second"), "chunk_size": 60 }],
    ] }));
    say(&app, "One");
    wait_reply(&app, "First");
    wait_idle(&app);
    app.settle();
    assert!(app.find("agent-jump-latest").is_none());
    say(&app, "Two");
    app.wait("the message", || (texts(&app, "agent-message-text").len() == 3).then_some(()));
    app.wheel("agent-feed", -6);
    app.settle();
    let jump = app.get("agent-jump-latest");
    let place = |app: &App| texts_place(app);
    let before = place(&app);
    wait_reply(&app, "Second");
    wait_idle(&app);
    app.settle();
    assert_eq!(place(&app), before, "the place stays while the agent writes");
    assert!(jump.enabled());
    app.screenshot("agent-jump.png");
    app.click("agent-jump-latest");
    app.gone("agent-jump-latest");
    assert!(app.get("agent-feed").has_class("stuck"));
}

/// Where the first message is on the screen.
fn texts_place(app: &App) -> i64 {
    all(app, "agent-message-text")[0].bounds()[1] as i64
}

#[test]
fn a_reopened_app_shows_the_session_and_what_came_meanwhile() {
    let mut app = start(json!({ "turns": [
        text("First answer 137"),
        [{ "do": "text", "text": "Working on it" }, { "do": "sleep", "ms": 6000 },
         { "do": "text", "text": "Late news 137" }],
    ] }));
    say(&app, "First question");
    wait_reply(&app, "First answer 137");
    wait_idle(&app);
    say(&app, "Second question");
    wait_reply(&app, "Working on it");
    app.key("ctrl+q");
    // The work goes on without the window.
    assert!(app.wait_exit(), "it ended well:\n{}", app.log());
    app.reopen(&[]);
    show(&app);
    wait_reply(&app, "First answer 137");
    assert!(texts(&app, "agent-message-text").contains(&"Second question".to_owned()));
    wait_reply(&app, "Late news 137");
}

#[test]
fn messages_wait_for_the_agent_and_go_one_by_one() {
    let app = start(json!({ "turns": [
        [{ "do": "text", "text": "busy" }, { "do": "sleep", "ms": 60000 }],
        [{ "do": "text", "text": "slow" }, { "do": "sleep", "ms": 3000 }, { "do": "text", "text": " answer one" }],
        text("answer two"),
    ] }));
    say(&app, "first");
    wait_reply(&app, "busy");
    app.get("agent-cancel");
    for words in ["one", "drop me", "two"] {
        say(&app, words);
    }
    wait_texts(&app, "agent-queued-text", &["one", "drop me", "two"]);
    app.screenshot("agent-queue.png");
    press_nth(&app, "agent-queued-remove", 1);
    wait_texts(&app, "agent-queued-text", &["one", "two"]);
    app.click("agent-cancel");
    app.gone("agent-queued");
    app.wait("the texts to come back", || (app.get("agent-input").text() == "one\n\ntwo").then_some(()));
    app.gone("agent-cancel");
    app.click("agent-input");
    app.key("ctrl+a");
    app.type_text("one");
    app.key("Return");
    wait_reply(&app, "slow");
    say(&app, "two");
    wait_texts(&app, "agent-queued-text", &["two"]);
    wait_reply(&app, "answer two");
    let mine: Vec<String> = texts(&app, "agent-message-text")
        .into_iter()
        .filter(|t| ["first", "one", "two"].contains(&t.as_str()))
        .collect();
    assert_eq!(mine, ["first", "one", "two"]);
    let said = replies(&app);
    assert!(said.find("answer one") < said.find("answer two"));
}

#[test]
fn an_old_session_can_be_opened_again_and_deleted() {
    let app = start(json!({ "turns": [text("An answer")] }));
    say(&app, "About vendors");
    wait_reply(&app, "An answer");
    wait_idle(&app);
    new_session(&app);
    say(&app, "About money");
    wait_reply(&app, "An answer");
    wait_idle(&app);
    app.click("agent-sessions-toggle");
    app.wait("both sessions once", || (sessions(&app).len() == 2).then_some(()));
    assert_eq!(texts(&app, "agent-session-title"), ["About money", "About vendors"]);
    assert!(texts(&app, "agent-session-about")[0].starts_with("OpenCode · "));
    app.screenshot("agent-sessions.png");
    // The old one ended: only it can be deleted.
    assert_eq!(all(&app, "agent-session-delete").len(), 1);
    app.click_text("About vendors");
    app.gone("agent-sessions");
    app.wait("its chat", || (texts(&app, "agent-message-text").first()? == "About vendors").then_some(()));
    app.click("agent-sessions-toggle");
    app.get("agent-sessions");
    let deletes = all(&app, "agent-session-delete");
    assert!(!deletes.is_empty());
    let row = app.get_text("About vendors").center().1;
    let delete = deletes.iter().find(|d| (d.center().1 - row).abs() < 20.0).expect("a button in its row");
    app.press_at(1, delete.center());
    app.wait("one session", || (texts(&app, "agent-session-title") == ["About money"]).then_some(()));
}

#[test]
fn a_crash_is_told_with_the_output_of_the_agent() {
    let app = start(json!({ "turns": [[
        { "do": "text", "text": "Hold on" },
        { "do": "crash", "stderr": "panic at line 137", "code": 137 },
    ]] }));
    say(&app, "Break");
    let notice = app.get("agent-notice");
    assert!(notice.has_class("error"));
    app.click_text("Agent Output");
    assert!(app.get("agent-notice-detail").text().contains("panic at line 137"));
    app.settle();
    app.screenshot("agent-crash.png");
    // That session is over: the next message starts another.
    say(&app, "Again");
    wait_texts(&app, "agent-message-text", &["Again", "Hold on"]);
}

#[test]
fn a_link_in_a_reply_opens_the_page() {
    let setup = setup(&json!({}));
    let other = add_page(setup.root(), &setup.vault_path(), "Vendors", None, "# Vendors\n\n137\n");
    script(setup.root(), "opencode", &json!({ "turns": [text(&format!("See [the list](cerbo:///{other})."))] }));
    let app = open(setup);
    say(&app, "Where?");
    wait_reply(&app, "See the list.");
    wait_idle(&app);
    app.press_at(1, place_of(&app, "agent-message-text", "the list"));
    app.wait_state("open", &json!(other));
}

#[test]
fn a_long_message_is_cut_until_it_is_opened() {
    let app = start(json!({ "turns": [text(&"word ".repeat(1500))] }));
    say(&app, "Tell me a lot");
    wait_reply(&app, "word");
    wait_idle(&app);
    app.settle();
    let shown = |app: &App| texts(app, "agent-message-text").pop().unwrap().len();
    let short = shown(&app);
    assert!(short < 4200, "{short}");
    assert_eq!(app.get("agent-expand").text(), "Show More");
    app.click("agent-expand");
    app.wait("the whole text", || (shown(&app) > 7000).then_some(()));
    assert_eq!(app.get("agent-expand").text(), "Show Less");
}

#[test]
fn the_whole_panel_fits_a_phone() {
    let app = start(json!({ "turns": [[
        { "do": "tool_call", "id": "1", "title": "Search the vault for vendors", "kind": "search",
          "status": "completed", "raw_input": { "query": "vendors of the year 137" } },
        { "do": "text", "text": "Here is a table.\n\n| Vendor | Price |\n|---|---|\n| One | 137 |\n" },
    ], [{ "do": "text", "text": "busy" }, { "do": "sleep", "ms": 60000 }]] }));
    phone(&app);
    for part in ["agent-new-session", "agent-sessions-toggle", "agent-settings-toggle", "agent-attach", "agent-send"] {
        app.expect_on_screen(part);
    }
    say(&app, "Hello from the phone");
    wait_reply(&app, "Here is a table.");
    wait_idle(&app);
    app.click("agent-tools-toggle");
    app.click("agent-tool-toggle");
    app.expect_on_screen("agent-tool-toggle");
    app.settle();
    app.screenshot("agent-chat-phone.png");
    say(&app, "More");
    wait_reply(&app, "busy");
    say(&app, "waits");
    for part in ["agent-queued-remove", "agent-cancel", "agent-send"] {
        app.expect_on_screen(part);
    }
    app.click("agent-sessions-toggle");
    app.get("agent-sessions");
    app.expect_on_screen("agent-session-title");
    app.screenshot("agent-sessions-phone.png");
}

#[test]
fn the_chat_is_readable_in_the_dark() {
    let setup = setup(&json!({ "turns": [[
        { "do": "thought", "text": "Hm" },
        { "do": "tool_call", "id": "1", "title": "Search", "kind": "search", "status": "failed" },
        { "do": "text", "text": "See **this**: `x = 137`." },
    ]] }));
    let app = open(setup.env("ADW_DEBUG_COLOR_SCHEME", "prefer-dark"));
    say(&app, "Dark?");
    wait_reply(&app, "See this");
    wait_idle(&app);
    app.settle();
    app.screenshot("agent-chat-dark.png");
}
