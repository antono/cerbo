use cerbo_core::rpc::AgentKind;
use cerbruno_shell::{DiffSource, Target};
use cerbruno_testkit::covers;
use serde_json::{Value, json};

use crate::home::{App, app, home, open_vault, turns};

fn y(app: &App, role: &str, name: &str) -> f32 {
    app.ui.rt.find_all_by_role(role, name)[0].rect[1]
}

fn call(id: &str, title: &str, input: Value) -> Value {
    json!({ "do": "tool_call", "id": id, "title": title, "kind": "execute",
            "status": "in_progress", "raw_input": input })
}

fn done(id: &str, output: &str) -> Value {
    json!({ "do": "tool_update", "id": id, "status": "completed", "text": output })
}

#[test]
fn an_answer_is_markdown_that_can_be_copied() {
    covers!("agent-24", "editor-80", "agent-153");
    let words = "# Plan\n\n- one\n- [x] two\n\n> quoted\n\n```rust\nlet loaves = 137;\n```\n\n| a | b |\n|---|---|\n| 1 | cell |\n\n<button>Click me</button>\n\n<script>alert(1)</script>";
    let mut app = turns(json!([[{ "do": "text", "text": words, "chunk_size": 7 }]]));
    app.say("Plan it");
    app.idle();
    app.ui.frame(1.0);
    app.ui.until_said("<button>Click");
    app.idle();
    assert!(app.ui.has("heading", "Plan"));
    assert!(app.ui.says("quoted") && app.ui.says("let loaves = 137;") && app.ui.says("cell"));
    assert!(!app.ui.has("button", "Click me"), "only its text");
    let boxes = app.ui.rt.find_all_by_role("checkbox", "two");
    assert_eq!(boxes.len(), 1);
    assert!(!boxes[0].focusable, "not to tick");
    // The person's message is at the right, the answer below it.
    let you = app.ui.rt.find_all_by_role("article", "You")[0].rect;
    let agent = app.ui.rt.find_all_by_role("article", "Agent")[0].rect;
    assert!(you[0] > agent[0] && agent[1] >= you[1] + you[3]);
    let copy = app.ui.rt.find_all_by_role("button", "Copy message")[0].clone();
    assert!(copy.layer_opacity * copy.opacity < 0.1, "{copy:?}");
    app.ui.hover("article", "Agent");
    app.ui.frame(1.0);
    app.ui.click("button", "Copy message");
    assert_eq!(app.ui.copied(), words);
    app.ui.until_shown("button", "Copied");
}

#[test]
fn selected_words_of_a_message_can_be_seen() {
    let mut app = turns(json!([[{ "do": "text", "text": "Baked." }]]));
    app.ask("Bake bread", "Baked.");
    app.ui.frame(1.0);
    // The marks over a selection are translucent and blue.
    let selections = |app: &App| {
        let drawn = app.ui.rt.instances.iter().map(|drawn| drawn.fill);
        let marks = drawn
            .filter(|[red, _, blue, alpha]| (0.25..0.35).contains(alpha) && *blue > 1.2 * *red);
        marks.count()
    };
    let before = selections(&app);
    let message = app.ui.rt.find_all_by_role("article", "You")[0].path.clone();
    let words = app.ui.rt.elements().into_iter();
    let mut words = words.filter(|e| e.path.starts_with(&message));
    let words = words.find(|e| e.text.as_deref() == Some("Bake bread"));
    let [x, y, _, height] = words.expect("the words").rect;
    for _ in 0..2 {
        app.ui.click_at(x + 10.0, y + height / 2.0);
    }
    let selected = app.ui.rt.text_selection().map(|(_, range)| range.len());
    assert!(selected.is_some_and(|len| len > 0));
    app.ui.frame(0.0);
    assert!(selections(&app) > before);
}

#[test]
fn code_has_a_header_with_its_language_and_can_be_copied() {
    covers!("agent-24");
    let words = "Bake:\n\n```rust\nlet loaves = 137;\nbake(loaves);\n```\n\n1. Then\n\n   ```sh\n   \
                 ./eat\n   ```\n\nDone.";
    let mut app = turns(json!([[{ "do": "text", "text": words, "chunk_size": 7 }]]));
    app.ask("How?", "Done.");
    app.ui.frame(1.0);
    let texts = app.ui.rt.elements().into_iter().filter_map(|e| e.text);
    let texts: Vec<String> = texts.collect();
    let names = texts
        .iter()
        .filter(|t| ["rust", "sh"].contains(&t.as_str()));
    assert_eq!(names.count(), 2, "{texts:?}");
    assert!(app.ui.says("bake(loaves);"));
    let buttons = app.ui.rt.find_all_by_role("button", "Copy code");
    let mut buttons: Vec<_> = buttons.into_iter().map(|b| (b.rect, b.key)).collect();
    buttons.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
    let [(_, Some(rust)), (_, Some(shell))] = &buttons[..] else {
        panic!("{buttons:?}");
    };

    app.ui.click_key(rust);
    assert_eq!(app.ui.copied(), "let loaves = 137;\nbake(loaves);");
    app.ui.until_shown("button", "Copied");
    let others = app.ui.rt.find_all_by_role("button", "Copy code");
    assert_eq!(others.len(), 1, "only the one that was pressed says it");
    app.ui.click_key(shell);
    assert_eq!(app.ui.copied(), "./eat");

    // The whole message is still what the agent wrote.
    app.ui.hover("article", "Agent");
    app.ui.frame(1.0);
    app.ui.click("button", "Copy message");
    assert_eq!(app.ui.copied(), words);
}

#[test]
fn notices_say_how_a_turn_ended() {
    covers!("agent-24");
    let mut app = turns(json!([
        [{ "do": "stop", "reason": "max_tokens" }],
        [{ "do": "stop", "reason": "max_turn_requests" }],
        [{ "do": "stop", "reason": "refusal" }],
    ]));
    for (n, words) in [
        "The agent stopped: it reached its length limit",
        "The agent stopped: it reached its request limit",
        "The agent declined to continue",
    ]
    .into_iter()
    .enumerate()
    {
        app.say(&format!("{n}"));
        app.ui.until_said(words);
        app.idle();
    }
}

#[test]
fn a_long_message_is_cut_until_the_person_wants_it() {
    covers!("agent-24", "agent-154");
    let mut app = turns(json!([[{ "do": "text", "text": "Read." }]]));
    let long = "word ".repeat(1000) + "THE END";
    app.ask(&long, "Read.");
    assert!(!app.ui.says("THE END"));
    app.ui.click("button", "Show more");
    app.ui.until_said("THE END");
    app.ui.click("button", "Show less");
    app.ui.frame(0.0);
    assert!(!app.ui.says("THE END"));
}

#[test]
fn it_follows_the_end_unless_the_person_scrolled_away() {
    covers!("agent-24");
    let lines = |word: &str| format!("{word}\n\n").repeat(60);
    let mut app = turns(json!([
        [{ "do": "text", "text": lines("first") + "END ONE" }],
        [{ "do": "text", "text": lines("second") + "END TWO" }],
        [{ "do": "text", "text": lines("third") + "END THREE" }],
    ]));
    let seen = |app: &App, words: &str| {
        let mut elements = app.ui.rt.elements().into_iter();
        let found = elements.find(|e| e.text.as_deref() == Some(words));
        found.is_some_and(|e| e.visible[3] > 0.0)
    };
    app.ask("one", "END ONE");
    app.ui.frame(1.0);
    assert!(seen(&app, "END ONE"), "at the end by itself");
    assert!(!app.ui.has("button", "Jump to the newest message"));
    app.ui.scroll("log", "Agent conversation", 900.0);
    app.ui.frame(1.0);
    assert!(app.ui.has("button", "Jump to the newest message"));
    app.ask("two", "END TWO");
    app.ui.frame(1.0);
    assert!(!seen(&app, "END TWO"), "it stays where the person reads");
    app.ui.click("button", "Jump to the newest message");
    app.ui.frame(1.0);
    app.ui.frame(1.0);
    assert!(seen(&app, "END TWO"));
    assert!(!app.ui.has("button", "Jump to the newest message"));
    app.ask("three", "END THREE");
    app.ui.frame(1.0);
    assert!(seen(&app, "END THREE"), "it follows again");
}

/// Turn the wheel until the way to older entries can be seen.
fn to_the_top(app: &mut App) {
    up_to(app, "agent-earlier");
}

/// Turn the wheel until the element with this key can be seen as a whole.
fn up_to(app: &mut App, key: &str) {
    for _ in 0..137 {
        let place = app.ui.look(key);
        if place.visible[3] >= place.rect[3] {
            app.ui.frame(1.0);
            return;
        }
        app.ui.scroll("log", "Agent conversation", 300.0);
        app.ui.frame(0.1);
    }
    panic!("the wheel does not reach {key}");
}

#[test]
fn only_the_newest_entries_are_shown_at_first() {
    covers!("agent-24", "agent-154");
    // A thought between two texts, so that nothing is joined.
    let steps: Vec<_> = (0..200)
        .flat_map(|n| {
            [
                json!({ "do": "text", "text": format!("entry {n}.") }),
                json!({ "do": "thought", "text": "hm" }),
            ]
        })
        .collect();
    let mut app = turns(json!([steps]));
    app.say("many");
    app.ui.until_said("entry 199.");
    app.idle();
    app.ui.frame(1.0);
    assert!(!app.ui.says("entry 0."));
    assert!(app.ui.says("entry 150.") && !app.ui.says("entry 120."));
    to_the_top(&mut app);
    // Clicked where it is: `click_key` lets everything settle before, and Rune
    // then puts a feed that follows its end back there.
    app.ui.click("button", "Show 150 earlier of 251");
    app.ui.frame(1.0);
    assert!(app.ui.says("entry 60."));
    let place = {
        let mut elements = app.ui.rt.elements().into_iter();
        let first = elements.find(|e| e.text.as_deref() == Some("entry 126."));
        first.expect("the one that was first").visible
    };
    assert!(place[3] > 0.0, "what was read stays in sight: {place:?}");
    to_the_top(&mut app);
    app.ui.click("button", "Show 101 earlier of 101");
    app.ui.until_said("entry 0.");
    assert!(!app.ui.shows("agent-earlier"));
}

#[test]
fn links_open_objects_of_this_and_other_vaults_and_the_web() {
    covers!("agent-25", "editor-80");
    let home = home();
    let vault = home.vault("notes");
    let other = home.vault("other");
    let page = vault.page("Bread", "137\n");
    let far = other.page("Far", "137\n");
    let far_id = other.entry().id.clone();
    let missing = "00000000-0000-4000-8000-000000000137";
    home.agent(json!({ "turns": [[{ "do": "text", "text": format!(
        "[far](cerbo://{far_id}/{far})\n\n[near](cerbo:///{page})\n\n[gone](cerbo:///{missing})\n\n\
         [nowhere](cerbo://{missing}/{page})\n\n[web](https://example.com/137)\n\n\
         [mail](mailto:a@example.com)\n\n[local](file:///etc/hosts)\n\n\
         [code](javascript:alert(1))") }]] }));
    let mut app = open_vault(home, vault);
    app.ask("links", "code");
    app.ui.click("link", "web");
    app.ui.click("link", "mail");
    let addresses = ["https://example.com/137", "mailto:a@example.com"];
    assert_eq!(app.ui.outside().addresses, addresses);
    for name in ["local", "code"] {
        if app.ui.has("link", name) {
            app.ui.click("link", name);
        }
    }
    assert_eq!(app.ui.outside().addresses, addresses);
    assert!(app.ui.outside().opened.is_empty());
    app.ui.click("link", "near");
    app.ui
        .until("the page", |s| s.target().uuid() == Some(page.as_str()));
    app.ui.click("link", "gone");
    app.ui.until_said(missing);
    app.ui.click("link", "nowhere");
    app.ui
        .until_said("The link points to a vault that is not registered here");
    // The messages about the other two lie over the lower links by now.
    app.ui.click("link", "far");
    app.ui.until("the other vault", |s| {
        s.vault().is_some_and(|v| v.name == "other") && s.target().uuid() == Some(far.as_str())
    });
}

#[test]
fn calls_in_a_row_are_one_line() {
    covers!("agent-35", "agent-38", "agent-39");
    let mut app = turns(json!([[
        call("a", "cargo build", json!({ "command": "cargo build" })),
        { "do": "sleep", "ms": 300 },
        call("b", "cargo test", json!({ "command": "cargo test" })),
        { "do": "sleep", "ms": 500 },
        done("a", "built"),
        { "do": "tool_update", "id": "a", "status": "in_progress" },
        done("b", "tested"),
        { "do": "text", "text": "Both ran." },
        call("c", "cargo doc", json!({ "command": "cargo doc" })),
        { "do": "tool_update", "id": "c", "status": "failed", "text": "error 137" },
    ]]));
    app.say("Run");
    app.ui.until_shown("button", "cargo build");
    app.ui.click("button", "cargo build");
    app.ui.until_shown("button", "cargo test · 2 calls");
    let rows = |app: &App| {
        app.ui
            .rt
            .elements()
            .into_iter()
            .filter(|e| {
                e.key
                    .as_deref()
                    .is_some_and(|key| key.starts_with("agent-call-"))
            })
            .count()
    };
    app.ui.until_shown("img", "Running");
    assert_eq!(rows(&app), 2, "it stays open, with the new call");
    app.ui.until_shown("button", "2 tool calls");
    app.ui.until_shown("button", "1 tool call · 1 failed");
    app.idle();
    // The late update did not turn it back.
    assert!(app.ui.has("button", "2 tool calls") && !app.ui.has("img", "Running"));
    assert!(y(&app, "button", "2 tool calls") < y(&app, "button", "1 tool call · 1 failed"));
}

#[test]
fn a_group_of_many_calls_is_shown_in_full() {
    covers!("agent-39", "agent-36");
    let steps: Vec<_> = (0..40)
        .flat_map(|n| {
            let id = format!("c{n}");
            [
                call(&id, "ls", json!({ "path": format!("folder-{n}") })),
                done(&id, "ok"),
            ]
        })
        .collect();
    let mut app = turns(json!([steps]));
    app.say("Run");
    app.ui.until_shown("button", "40 tool calls");
    app.idle();
    app.ui.click("button", "40 tool calls");
    app.ui.until_said("folder-0");
    let rows: Vec<_> = app
        .ui
        .rt
        .elements()
        .into_iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|key| key.starts_with("agent-call-"))
        })
        .collect();
    assert_eq!(rows.len(), 40);
    let list = app.ui.rt.find_all_by_role("list", "Tool calls")[0].rect;
    let height: f32 = rows.iter().map(|r| r.rect[3]).sum();
    assert!(
        list[3] >= height,
        "{list:?} {height}: only the feed scrolls"
    );
}

#[test]
fn a_call_shows_titles_and_opens_alone() {
    covers!("agent-36", "agent-37", "agent-153", "agent-158");
    let home = home();
    let vault = home.vault("notes");
    let page = vault.page("Bread", "137\n");
    let wine = vault.page("Wine", "137\n");
    home.agent(json!({ "turns": [[
        { "do": "tool_call", "id": "a", "title": "mcp__cerbo__page_read", "kind": "read",
          "status": "completed", "raw_input": { "page": page } },
        { "do": "tool_update", "id": "a", "status": "completed",
          "raw_output": { "found": 137, "page": page } },
        { "do": "tool_call", "id": "b", "title": "mcp__cerbo__page_add_link", "kind": "edit",
          "status": "failed", "raw_input": { "from": page, "to": wine } },
        { "do": "tool_update", "id": "b", "status": "failed", "text": "no such line" },
        { "do": "text", "text": "Done." },
    ]] }));
    let mut app = open_vault(home, vault);
    app.ask("Read", "Done.");
    app.ui.click("button", "2 tool calls · 1 failed");
    app.ui.frame(1.0);
    app.ui.until_shown("button", "Page read: Bread");
    assert!(app.ui.has("button", "Page add link: Bread → Wine"));
    app.ui.click("button", "Page read: Bread");
    app.ui.until_shown("group", "Details of the call");
    for part in ["Tool", "Call", "Input", "Output"] {
        assert!(app.ui.says(part), "{part}");
    }
    assert!(app.ui.says("mcp__cerbo__page_read"));
    assert!(app.ui.says("\"found\": 137"), "indented");
    app.ui.click("button", "Copy input");
    assert!(app.ui.copied().contains(&page), "{}", app.ui.copied());
    app.ui.click("button", "Copy output");
    assert!(app.ui.copied().contains("137"));
    app.ui.click("button", "Page add link: Bread → Wine");
    app.ui.until_said("no such line");
    assert!(app.ui.says("Error"));
    assert!(!app.ui.says("\"found\": 137"), "one at a time");
    assert_eq!(
        app.ui
            .rt
            .find_all_by_role("group", "Details of the call")
            .len(),
        1
    );
}

#[test]
fn a_changed_page_opens_as_a_diff_and_the_list_follows() {
    covers!("agent-26", "agent-04");
    let home = home();
    let vault = home.vault("notes");
    let page = vault.page("Bread", "137 loaves\n");
    let update = |text: &str| {
        json!({ "do": "mcp_call", "tool": "page_update",
        "arguments": { "page": page, "content": text } })
    };
    home.agent(json!({ "turns": [[
        update("138 loaves\n"),
        update("139 loaves\n"),
        { "do": "mcp_call", "tool": "page_create",
          "arguments": { "title": "Made by the agent", "content": "137\n" } },
        { "do": "text", "text": "Changed." },
    ]] }));
    crate::home::change_freely(&home, &vault);
    let mut app = crate::home::open_note(home, vault, &page);
    assert!(app.ui.says("137 loaves"));
    app.say("Bake two more");
    app.ui.until_said("Changed.");
    app.ui.until_said("139 loaves");
    app.idle();
    assert_eq!(app.vault.read(&page), "139 loaves\n");
    app.ui.until("the new page in the list", |s| {
        s.objects().iter().any(|o| o.title == "Made by the agent")
    });
    let rows = app.ui.rt.find_all_by_role("button", "Changed: Bread");
    assert_eq!(rows.len(), 1, "both changes are one row");
    app.ui.click("button", "Changed: Bread");
    app.ui
        .until("the diff", |s| matches!(s.target(), Target::Diff(_)));
    let Target::Diff(DiffSource::Given { title, files, .. }) = app.ui.shell().target() else {
        panic!("{:?}", app.ui.shell().target());
    };
    assert_eq!(title, "Changes by the agent");
    let shown = format!("{files:?}");
    assert!(
        shown.contains("137 loaves") && shown.contains("139 loaves"),
        "{shown}"
    );
    assert!(!shown.contains("138 loaves"), "from the first to the last");
}

#[test]
fn a_changed_database_opens_as_a_diff_of_its_files() {
    covers!("agent-26");
    let home = home();
    let vault = home.vault("notes");
    let library = vault.library();
    let edit = |edit: Value| {
        json!({ "do": "mcp_call", "tool": "database_edit",
        "arguments": { "database": library.database, "edit": edit } })
    };
    home.agent(json!({ "turns": [[
        edit(json!({ "kind": "addRow", "table": "books", "cells": { "title": "Fiasco" } })),
        edit(json!({ "kind": "addColumn", "table": "books", "name": "year", "type": "number" })),
        { "do": "text", "text": "Changed." },
    ]] }));
    crate::home::change_freely(&home, &vault);
    let mut app = crate::home::open_note(home, vault, library.page);
    app.say("Add Fiasco");
    app.ui.until_said("Changed.");
    app.idle();
    app.ui.until_shown("button", "Changed: Library");
    let rows = app.ui.rt.find_all_by_role("button", "Changed: Library");
    assert_eq!(rows.len(), 1, "both changes are one row");
    // The agent repeats what the tool answered, which is the whole database.
    let row = rows[0].key.clone().expect("the key of the row");
    up_to(&mut app, &row);
    app.ui.click("button", "Changed: Library");
    app.ui
        .until("the diff", |s| matches!(s.target(), Target::Diff(_)));
    let Target::Diff(DiffSource::Given { title, files, .. }) = app.ui.shell().target() else {
        panic!("{:?}", app.ui.shell().target());
    };
    assert_eq!(title, "Changes by the agent");
    let mut paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        ["schema.toml", "tables/books.csv"],
        "not the authors"
    );
    let file = |path: &str| files.iter().find(|f| f.path == path).unwrap();
    let (schema, books) = (file("schema.toml"), file("tables/books.csv"));
    assert!(schema.after.contains("year") && !schema.before.contains("year"));
    assert!(books.after.contains("Fiasco") && books.after.contains("year"));
    assert!(books.before.contains("Solaris") && !books.before.contains("Fiasco"));
}

#[test]
fn an_answer_of_another_agent_looks_the_same() {
    covers!("agent-09", "agent-24");
    let home = home();
    let vault = home.vault("notes");
    home.agent_as(
        AgentKind::Claude,
        json!({ "turns": [[
        { "do": "text", "text": "Hello from Claude." },
    ]] }),
    );
    let mut app = open_vault(home, vault);
    app.ask("hi", "Hello from Claude.");
    assert!(app.ui.says("Claude Agent"));
    assert_eq!(app.sessions()[0].agent, AgentKind::Claude);
}

#[test]
fn an_empty_chat_says_what_it_is_for() {
    covers!("agent-24");
    let app = app(json!({ "turns": [] }));
    assert!(app.ui.says("Ask the agent about this vault."));
}

#[test]
fn a_loading_session_says_so_and_an_ended_one_too() {
    covers!("agent-24");
    let mut app = turns(json!([[{ "do": "text", "text": "Said before." }]]));
    app.ask("one", "Said before.");
    app.ui.click("button", "New session");
    app.until_ended("one");
    // The next window has read only the session that runs.
    let mut app = app.reopen();
    app.ui.until_shown("textbox", "Message to the agent");
    app.ui.until_said("Ask the agent about this vault.");
    app.ui.click("button", "Sessions");
    let old = "one, OpenCode · ended · now";
    app.ui.until_shown("menuitem", old);
    app.hold_daemon();
    app.ui.click("menuitem", old);
    assert!(app.ui.says("Loading the session…"));
    assert!(!app.ui.says("Ask the agent about this vault."));
    app.ui.until_said("Said before.");
    assert!(!app.ui.says("Loading the session…"));
    assert!(app.ui.says("Session ended"));
}
