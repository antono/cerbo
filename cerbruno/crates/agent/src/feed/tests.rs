use serde_json::json;

use super::*;

/// Events numbered from 1, each as the daemon sends it.
pub fn log(bodies: &[Value]) -> Vec<SessionEvent> {
    let events = bodies.iter().zip(1..).map(|(body, seq)| {
        let event = json!({ "seq": seq, "at": "2026-11-18T10:00:00Z", "body": body });
        serde_json::from_value(event).expect("an event")
    });
    events.collect()
}

fn feed(bodies: &[Value]) -> Feed {
    Feed::of(&log(bodies))
}

fn approval(id: u64) -> Value {
    json!({ "type": "approval_requested", "approval": {
        "id": id, "vault": "v1", "vault_name": "Notes", "agent": "opencode", "action": "edit",
        "session": "s1", "page": "p-vendor", "summary": "Edit \"Vendor onboarding\"",
        "diff": "--- a\n+++ b\n@@ -1,2 +1,2 @@\n # Vendor onboarding\n-Draft\n+Final\n",
        "requested": 1000, "deadline": 1300,
    }})
}

fn answered(id: u64, outcome: &str) -> Value {
    json!({ "type": "approval_resolved", "approval_id": id, "outcome": outcome })
}

/// A turn that searches, asks to edit, is approved and edits.
fn edit_turn() -> Vec<Value> {
    vec![
        json!({ "type": "state", "state": "idle" }),
        json!({ "type": "user_message", "text": "Finish the vendor page",
            "context": [{ "path": "p-vendor", "title": "Vendor onboarding" }] }),
        json!({ "type": "state", "state": "working" }),
        json!({ "type": "agent_thought", "text": "I should " }),
        json!({ "type": "agent_thought", "text": "look first." }),
        json!({ "type": "tool_call", "id": "t1", "title": "cerbo_search", "kind": "search",
            "status": "in_progress", "input_summary": "vendor" }),
        json!({ "type": "tool_update", "id": "t1", "status": "completed",
            "output_summary": "3 results" }),
        json!({ "type": "agent_text", "text": "Found the page. " }),
        json!({ "type": "agent_text", "text": "Editing it now." }),
        approval(137),
        answered(137, "approved"),
        json!({ "type": "page_changed", "path": "p-vendor" }),
        json!({ "type": "page_changed", "path": "p-vendor" }),
        json!({ "type": "turn_ended", "stop_reason": "end_turn" }),
        json!({ "type": "state", "state": "idle" }),
    ]
}

fn user(text: &str) -> Value {
    json!({ "type": "user_message", "text": text })
}

fn text(text: &str) -> Value {
    json!({ "type": "agent_text", "text": text })
}

fn call(id: &str, title: &str, status: &str) -> Value {
    json!({ "type": "tool_call", "id": id, "title": title, "kind": "read", "status": status })
}

fn update(id: &str, status: &str) -> Value {
    json!({ "type": "tool_update", "id": id, "status": status })
}

fn wrote(uuid: &str, files: &[(&str, &str, &str)]) -> Value {
    let files: Vec<_> = files
        .iter()
        .map(|(path, before, after)| json!({ "path": path, "before": before, "after": after }))
        .collect();
    json!({ "type": "page_changed", "path": uuid, "files": files })
}

fn kinds(feed: &Feed) -> Vec<&'static str> {
    let kinds = feed.items.iter().map(|i| match i.body {
        ItemBody::User { .. } => "user",
        ItemBody::Agent(_) => "agent",
        ItemBody::Thought(_) => "thought",
        ItemBody::Tool(_) => "tool",
        ItemBody::Approval { .. } => "approval",
        ItemBody::Changed { .. } => "changed",
        ItemBody::Notice { .. } => "notice",
    });
    kinds.collect()
}

fn tool(feed: &Feed, at: usize) -> &ToolCall {
    match &feed.items[at].body {
        ItemBody::Tool(tool) => tool,
        other => panic!("not a tool: {other:?}"),
    }
}

fn notices(feed: &Feed) -> Vec<&str> {
    let texts = feed.items.iter().filter_map(|i| match &i.body {
        ItemBody::Notice { text, .. } => Some(text.as_str()),
        _ => None,
    });
    texts.collect()
}

fn outcomes(feed: &Feed) -> Vec<Option<ApprovalOutcome>> {
    let outcomes = feed.items.iter().filter_map(|i| match &i.body {
        ItemBody::Approval { outcome, .. } => Some(*outcome),
        _ => None,
    });
    outcomes.collect()
}

fn changes(feed: &Feed) -> Vec<Option<Vec<(String, String, String)>>> {
    let changes = feed.items.iter().filter_map(|i| match &i.body {
        ItemBody::Changed { files, .. } => Some(files.as_ref().map(|files| {
            let files = files.iter().cloned();
            files.map(|f| (f.path, f.before, f.after)).collect()
        })),
        _ => None,
    });
    changes.collect()
}

fn texts(path: &str, before: &str, after: &str) -> (String, String, String) {
    (path.into(), before.into(), after.into())
}

#[test]
fn a_recorded_turn_becomes_a_feed() {
    let feed = feed(&edit_turn());
    let expected = ["user", "thought", "tool", "agent", "approval", "changed"];
    assert_eq!(kinds(&feed), expected);
    assert_eq!(feed.state, Some(SessionState::Idle));
    assert_eq!(
        feed.items[1].body,
        ItemBody::Thought("I should look first.".into())
    );
    let said = "Found the page. Editing it now.";
    assert_eq!(feed.items[3].body, ItemBody::Agent(said.into()));
    let call = tool(&feed, 2);
    assert_eq!(call.title, "cerbo_search");
    assert_eq!(call.status, ToolStatus::Done);
    assert_eq!(call.input.as_deref(), Some("vendor"));
    assert_eq!(call.output.as_deref(), Some("3 results"));
}

#[test]
fn a_new_message_begins_after_a_tool_or_the_end_of_a_turn() {
    let feed = feed(&[
        text("a"),
        call("t", "x", "pending"),
        text("b"),
        json!({ "type": "turn_ended", "stop_reason": "end_turn" }),
        text("c"),
        text("d"),
    ]);
    assert_eq!(kinds(&feed), ["agent", "tool", "agent", "agent"]);
    assert_eq!(feed.items[3].body, ItemBody::Agent("cd".into()));
    assert_eq!(feed.items[3].key, 5);
}

#[test]
fn an_update_fills_in_the_title_and_input_of_a_call() {
    let url = r#"{"url":"https://example.org/137"}"#;
    let feed = feed(&[
        call("t", "Fetch", "pending"),
        json!({ "type": "tool_update", "id": "t", "status": "in_progress",
            "title": "Fetch https://example.org/137", "input_summary": url }),
        json!({ "type": "tool_update", "id": "t", "status": "completed", "output_summary": "page" }),
        update("nobody", "completed"),
    ]);
    assert_eq!(feed.items.len(), 1);
    let call = tool(&feed, 0);
    assert_eq!(call.title, "Fetch https://example.org/137");
    assert_eq!(call.input.as_deref(), Some(url));
    assert_eq!(call.output.as_deref(), Some("page"));
    assert_eq!(call.status, ToolStatus::Done);
}

#[test]
fn a_finished_call_stays_finished() {
    let late = feed(&[
        call("c", "Compact conversation", "in_progress"),
        update("c", "completed"),
        update("c", "in_progress"),
        call("c", "Compact conversation", "pending"),
        call("f", "X", "pending"),
        update("f", "failed"),
        update("f", "pending"),
    ]);
    assert_eq!(tool(&late, 0).status, ToolStatus::Done);
    assert_eq!(tool(&late, 1).status, ToolStatus::Failed);
    let (status, _) = group_summary(&[tool(&late, 0)]);
    assert_eq!(status, ToolStatus::Done);
}

#[test]
fn an_approval_waits_until_it_is_answered() {
    let asked = feed(&edit_turn()[..10]);
    assert_eq!(outcomes(&asked), [None]);
    let done = feed(&edit_turn());
    assert_eq!(outcomes(&done), [Some(ApprovalOutcome::Approved)]);
    let two = feed(&[approval(137), approval(138), answered(137, "timed_out")]);
    assert_eq!(outcomes(&two), [Some(ApprovalOutcome::TimedOut), None]);
}

#[test]
fn an_approval_is_cancelled_when_its_agent_is_gone() {
    for end in [
        json!({ "type": "state", "state": "ended" }),
        json!({ "type": "state", "state": "failed" }),
        json!({ "type": "resumed", "how": "load" }),
    ] {
        let feed = feed(&[
            approval(1),
            answered(1, "approved"),
            approval(137),
            end,
            approval(138),
        ]);
        let expected = [
            Some(ApprovalOutcome::Approved),
            Some(ApprovalOutcome::Cancelled),
            None,
        ];
        assert_eq!(outcomes(&feed), expected);
    }
}

#[test]
fn a_changed_object_has_one_line_per_turn() {
    assert_eq!(changes(&feed(&edit_turn())), [None]);
    let two = feed(&[user("a"), wrote("p", &[]), user("b"), wrote("p", &[])]);
    assert_eq!(changes(&two).len(), 2);
}

#[test]
fn a_change_goes_from_the_first_text_to_the_last() {
    let old = |before: &str, after: &str| json!({ "type": "page_changed", "path": "p", "before": before, "after": after });
    let page = feed(&[user("a"), old("a", "b"), old("b", "c")]);
    assert_eq!(changes(&page), [Some(vec![texts("page.md", "a", "c")])]);
    let database = feed(&[
        user("a"),
        wrote("db", &[("tables/Tasks.csv", "x", "y")]),
        wrote(
            "db",
            &[("schema.toml", "s", "t"), ("tables/Tasks.csv", "y", "z")],
        ),
    ]);
    let expected = vec![
        texts("tables/Tasks.csv", "x", "z"),
        texts("schema.toml", "s", "t"),
    ];
    assert_eq!(changes(&database), [Some(expected)]);
    let undone = feed(&[old("a", "b"), old("b", "a")]);
    assert_eq!(changes(&undone), [Some(vec![])]);
    let unknown = feed(&[user("a"), old("a", "b"), wrote("p", &[]), old("b", "c")]);
    assert_eq!(changes(&unknown), [None], "one write told no texts");
}

#[test]
fn failures_and_ends_are_notices() {
    let failed = feed(&[
        json!({ "type": "state", "state": "failed", "reason": "exited with 1", "stderr_tail": "boom" }),
        json!({ "type": "error", "message": "bad" }),
        json!({ "type": "state", "state": "failed" }),
    ]);
    assert_eq!(failed.state, Some(SessionState::Failed));
    assert_eq!(
        failed.items[0].body,
        ItemBody::Notice {
            error: true,
            text: "The agent stopped: exited with 1".into(),
            output: Some("boom".into()),
        }
    );
    assert_eq!(
        notices(&failed)[1..],
        ["bad", "The agent stopped unexpectedly"]
    );

    let stop = |why: &str| json!({ "type": "turn_ended", "stop_reason": why });
    let stopped = feed(&[
        json!({ "type": "resumed", "how": "transcript" }),
        json!({ "type": "resumed", "how": "load" }),
        stop("cancelled"),
        stop("max_tokens"),
        stop("max_turn_requests"),
        stop("refusal"),
        stop("end_turn"),
        json!({ "type": "state", "state": "ended" }),
        json!({ "type": "state", "state": "ended", "reason": "replaced" }),
    ]);
    let expected = [
        "Session resumed from its transcript",
        "Session resumed",
        "Stopped",
        "The agent stopped: it reached its length limit",
        "The agent stopped: it reached its request limit",
        "The agent declined to continue",
        "Session ended",
        "Session ended: replaced",
    ];
    assert_eq!(notices(&stopped), expected);
}

#[test]
fn the_last_choices_and_usage_count_and_have_no_line() {
    let model = json!({ "id": "model", "kind": "model", "values": [] });
    let effort = json!({ "id": "effort", "kind": "effort", "values": [] });
    let feed = feed(&[
        json!({ "type": "options", "choices": [model] }),
        json!({ "type": "usage", "used": 10, "size": 100 }),
        text("hi"),
        json!({ "type": "options", "choices": [model, effort] }),
        json!({ "type": "usage", "used": 20, "size": 100, "estimated": true }),
    ]);
    assert_eq!(kinds(&feed), ["agent"]);
    assert_eq!(feed.choices.map(|c| c.len()), Some(2));
    let usage = feed.usage.expect("a report");
    assert_eq!((usage.used, usage.estimated), (20, true));
    assert_eq!(Feed::of(&[]), Feed::default());
}

#[test]
fn events_are_merged_in_order_and_once() {
    let numbers = |events: &[SessionEvent]| events.iter().map(|e| e.seq).collect::<Vec<_>>();
    let all = log(&edit_turn());
    let mut held = all[..5].to_vec();
    assert!(!merge_events(&mut held, all[3..8].to_vec()));
    assert_eq!(numbers(&held), [1, 2, 3, 4, 5, 6, 7, 8]);

    let mut mixed = Vec::new();
    let late = [&all[2], &all[0], &all[1], &all[0]];
    assert!(!merge_events(&mut mixed, late.map(Clone::clone).to_vec()));
    assert_eq!(numbers(&mixed), [1, 2, 3]);
    assert!(merge_events(&mut mixed, all[5..7].to_vec()), "4 is missing");
    assert_eq!(last_contiguous(&mixed), 3);
    assert_eq!(last_contiguous(&[]), 0);
}

#[test]
fn a_long_text_is_cut_between_characters() {
    assert_eq!(clip("abc", 3), None);
    assert_eq!(clip(&"x".repeat(1_000_000), 137).map(str::len), Some(137));
    assert_eq!(clip("aé\u{1F600}z", 2), Some("aé"));
}

#[test]
fn the_lines_of_a_diff_have_kinds() {
    use DiffLine::{Added, Hunk, Removed, Same};
    let lines = diff_lines("--- a\n+++ b\n@@ -1 +1 @@\n x\n-y\n+z\n");
    let kinds: Vec<_> = lines.map(|(kind, _)| kind).collect();
    assert_eq!(kinds, [Same, Same, Hunk, Same, Removed, Added]);
}

const PAGE: &str = "00000000-0000-4000-8000-000000000137";
const OTHER: &str = "11111111-1111-4111-8111-111111111137";
const UNKNOWN: &str = "33333333-3333-4333-8333-333333333137";

fn title_of(uuid: &str) -> Option<&'static str> {
    match uuid {
        PAGE => Some("Vendor onboarding"),
        OTHER => Some("Pricing"),
        _ => None,
    }
}

#[test]
fn the_preview_of_a_call_says_what_it_works_on() {
    let preview = |input: &str| tool_preview(input, title_of);
    assert_eq!(
        preview(r#"{"description":"x","command":"ls -la\nmore"}"#),
        "ls -la"
    );
    assert_eq!(preview(r#"{"file_path":"/a/b.md","limit":137}"#), "/a/b.md");
    assert_eq!(
        preview(r#"{"n":137,"other":"first string"}"#),
        "first string"
    );
    assert_eq!(preview("plain text\nsecond"), "plain text");
    assert_eq!(preview(""), "");
}

#[test]
fn the_preview_of_a_call_shows_objects_by_their_titles() {
    let preview = |input: Value| tool_preview(&input.to_string(), title_of);
    assert_eq!(
        preview(json!({ "page": PAGE, "content": "x" })),
        "Vendor onboarding"
    );
    assert_eq!(
        preview(json!({ "from": PAGE, "to": OTHER })),
        "Vendor onboarding → Pricing"
    );
    assert_eq!(tool_preview(PAGE, title_of), "Vendor onboarding");
    assert_eq!(
        preview(json!({ "view": UNKNOWN, "title": "New name" })),
        "New name"
    );
    assert_eq!(preview(json!({ "page": UNKNOWN })), UNKNOWN);
}

#[test]
fn a_call_of_a_server_is_named_in_words() {
    assert_eq!(tool_label("mcp__cerbo__read_page"), "Read page");
    assert_eq!(tool_label("mcp__a_b__cerbo-edit_page"), "Cerbo edit page");
    assert_eq!(tool_label("Look at the page"), "Look at the page");
    assert_eq!(tool_label("read_page"), "read_page");
    assert_eq!(tool_label("mcp__x"), "mcp__x");
}

#[test]
fn json_gets_indents_and_text_stays() {
    assert_eq!(pretty(r#"{"a":137}"#), "{\n  \"a\": 137\n}");
    assert_eq!(pretty("{not json"), "{not json");
    assert_eq!(pretty("137"), "137");
}

#[test]
fn calls_in_a_row_are_one_group() {
    let feed = feed(&[
        call("a", "x", "completed"),
        call("b", "x", "completed"),
        text("hm"),
        call("c", "x", "completed"),
    ]);
    let groups: Vec<_> = grouped(&feed.items)
        .into_iter()
        .map(|entry| match entry {
            Entry::Tools(key, tools) => (key, tools.len()),
            Entry::Item(item) => (item.key, 0),
        })
        .collect();
    assert_eq!(groups, [(1, 2), (3, 0), (4, 1)]);
}

#[test]
fn a_group_names_the_running_call_or_counts() {
    let summary = |calls: &[Value]| {
        let feed = feed(calls);
        let tools: Vec<_> = (0..calls.len()).map(|i| tool(&feed, i)).collect();
        group_summary(&tools)
    };
    let (read, search) = ("mcp__cerbo__read_page", "mcp__cerbo__search_text");
    let running = summary(&[
        call("1", read, "completed"),
        call("2", read, "completed"),
        call("3", search, "in_progress"),
    ]);
    assert_eq!(
        running,
        (ToolStatus::Running, "Search text · 3 calls".into())
    );
    assert_eq!(summary(&[call("1", read, "pending")]).1, "Read page");
    assert_eq!(summary(&[call("1", read, "done")]).1, "1 tool call");
    let failed = summary(&[call("1", read, "done"), call("2", read, "failed")]);
    assert_eq!(
        failed,
        (ToolStatus::Failed, "2 tool calls · 1 failed".into())
    );
}
