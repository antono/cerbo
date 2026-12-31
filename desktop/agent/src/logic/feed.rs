//! The feed as a pure function of a session's events, so that replaying a
//! session gives what the live panel showed.

use super::tools::{Step, ToolCall, kept_status};
use cerbo_core::git::FileVersions;
use cerbo_core::rpc::{
    AgentChoice, ApprovalInfo, ApprovalOutcome, AttachmentInfo, FileTexts, PageRef, ResumeHow, SessionEvent,
    SessionEventBody, SessionState, UsageReport,
};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    User {
        text: String,
        context: Vec<PageRef>,
        files: Vec<AttachmentInfo>,
    },
    Agent(String),
    Thought(String),
    Tool(ToolCall),
    Approval {
        info: Box<ApprovalInfo>,
        outcome: Option<ApprovalOutcome>,
    },
    /// An object the agent changed in a turn. `files`: from before the turn's
    /// first write to after its last, when every write carried its texts.
    Changed {
        uuid: String,
        files: Option<Vec<FileVersions>>,
    },
    Notice {
        failed: bool,
        text: String,
        detail: Option<String>,
    },
}

/// `key` is the `seq` of the item's first event, so it stays while the item
/// grows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub key: u64,
    pub body: Body,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionView {
    pub items: Vec<Item>,
    /// The last one announced.
    pub state: Option<SessionState>,
    pub choices: Option<Vec<AgentChoice>>,
    pub usage: Option<UsageReport>,
}

fn stop_notice(reason: &str) -> Option<&'static str> {
    Some(match reason {
        "cancelled" => "Stopped",
        "max_tokens" => "The agent stopped: it reached its length limit",
        "max_turn_requests" => "The agent stopped: it reached its request limit",
        "refusal" => "The agent declined to continue",
        _ => return None,
    })
}

#[derive(Default)]
struct Builder {
    view: SessionView,
    /// Streamed text joins the item before it; anything else starts a new one.
    open_text: bool,
    tools: HashMap<String, usize>,
}

impl Builder {
    fn push(&mut self, key: u64, body: Body) {
        self.view.items.push(Item { key, body });
        self.open_text = false;
    }

    fn notice(&mut self, key: u64, failed: bool, text: impl Into<String>, detail: Option<String>) {
        self.push(key, Body::Notice { failed, text: text.into(), detail });
    }

    fn text(&mut self, key: u64, text: &str, thought: bool) {
        if self.open_text {
            match (self.view.items.last_mut().map(|i| &mut i.body), thought) {
                (Some(Body::Agent(all)), false) | (Some(Body::Thought(all)), true) => return all.push_str(text),
                _ => {}
            }
        }
        self.push(key, if thought { Body::Thought(text.into()) } else { Body::Agent(text.into()) });
        self.open_text = true;
    }

    fn tool(&mut self, id: &str) -> Option<&mut ToolCall> {
        match &mut self.view.items[*self.tools.get(id)?].body {
            Body::Tool(call) => Some(call),
            _ => None,
        }
    }

    /// The agent behind every unanswered approval is gone.
    fn cancel_pending(&mut self) {
        for item in &mut self.view.items {
            if let Body::Approval { outcome: outcome @ None, .. } = &mut item.body {
                *outcome = Some(ApprovalOutcome::Cancelled);
            }
        }
    }

    fn changed(&mut self, key: u64, path: &str, new: Option<Vec<FileVersions>>) {
        let turn = self.view.items.iter_mut().rev().take_while(|i| !matches!(i.body, Body::User { .. }));
        let row = turn.filter_map(|i| match &mut i.body {
            Body::Changed { uuid, files } if uuid == path => Some(files),
            _ => None,
        });
        match row.last() {
            None => self.push(key, Body::Changed { uuid: path.into(), files: new }),
            Some(files) => {
                // A write without texts leaves a difference nobody can show.
                *files = files.take().zip(new).map(|(old, new)| merge_files(old, new));
            }
        }
    }

    fn add(&mut self, event: &SessionEvent) {
        let key = event.seq;
        match &event.body {
            SessionEventBody::UserMessage { text, context, attachments } => {
                self.push(key, Body::User { text: text.clone(), context: context.clone(), files: attachments.clone() });
            }
            SessionEventBody::AgentText { text } => self.text(key, text, false),
            SessionEventBody::AgentThought { text } => self.text(key, text, true),
            SessionEventBody::ToolCall { id, title, kind, status, input_summary } => {
                if let Some(call) = self.tool(id) {
                    call.title.clone_from(title);
                    call.kind.clone_from(kind);
                    call.status = kept_status(&call.status, status).into();
                    call.input.clone_from(input_summary);
                    return;
                }
                self.tools.insert(id.clone(), self.view.items.len());
                let call = ToolCall {
                    id: id.clone(),
                    title: title.clone(),
                    kind: kind.clone(),
                    status: status.clone(),
                    input: input_summary.clone(),
                    output: None,
                };
                self.push(key, Body::Tool(call));
            }
            SessionEventBody::ToolUpdate { id, status, output_summary, title, input_summary } => {
                let Some(call) = self.tool(id) else { return };
                call.status = kept_status(&call.status, status).into();
                if let Some(title) = title {
                    call.title.clone_from(title);
                }
                if input_summary.is_some() {
                    call.input.clone_from(input_summary);
                }
                if output_summary.is_some() {
                    call.output.clone_from(output_summary);
                }
            }
            SessionEventBody::ApprovalRequested { approval } => {
                self.push(key, Body::Approval { info: approval.clone(), outcome: None });
            }
            SessionEventBody::ApprovalResolved { approval_id, outcome: new } => {
                let card = self.view.items.iter_mut().find_map(|i| match &mut i.body {
                    Body::Approval { info, outcome } if info.id == *approval_id => Some(outcome),
                    _ => None,
                });
                if let Some(outcome) = card {
                    *outcome = Some(*new);
                }
            }
            SessionEventBody::PageChanged { path, files, before, after } => {
                self.changed(key, path, changed_files(files, before.as_deref(), after.as_deref()));
            }
            SessionEventBody::TurnEnded { stop_reason } => {
                self.open_text = false;
                if let Some(text) = stop_notice(stop_reason) {
                    self.notice(key, false, text, None);
                }
            }
            SessionEventBody::State { state, reason, stderr_tail } => {
                self.view.state = Some(*state);
                self.open_text = false;
                let reason = reason.as_deref();
                match state {
                    SessionState::Failed => {
                        self.cancel_pending();
                        let text = reason.map(|r| format!("The agent stopped: {r}"));
                        let text = text.unwrap_or_else(|| "The agent stopped unexpectedly".into());
                        self.notice(key, true, text, stderr_tail.clone());
                    }
                    SessionState::Ended => {
                        self.cancel_pending();
                        let text = reason.map(|r| format!("Session ended: {r}"));
                        self.notice(key, false, text.unwrap_or_else(|| "Session ended".into()), None);
                    }
                    _ => {}
                }
            }
            SessionEventBody::Resumed { how } => {
                // The new process does not hold what the old one asked.
                self.cancel_pending();
                let text = match how {
                    ResumeHow::Load => "Session resumed",
                    ResumeHow::Transcript => "Session resumed from its transcript",
                };
                self.notice(key, false, text, None);
            }
            SessionEventBody::Options { choices } => self.view.choices = Some(choices.clone()),
            SessionEventBody::Error { message } => self.notice(key, true, message.clone(), None),
            SessionEventBody::Usage(usage) => self.view.usage = Some(usage.clone()),
        }
    }
}

/// The feed of one session from its events in order.
pub fn build(events: &[SessionEvent]) -> SessionView {
    let mut builder = Builder::default();
    events.iter().for_each(|e| builder.add(e));
    builder.view
}

/// Feeds from before `files` carry the page's text in `before` and `after`.
fn changed_files(files: &[FileTexts], before: Option<&str>, after: Option<&str>) -> Option<Vec<FileVersions>> {
    let version = |path: &str, before: &str, after: &str| FileVersions {
        path: path.into(),
        before: before.into(),
        after: after.into(),
        too_large: false,
    };
    if !files.is_empty() {
        return Some(files.iter().map(|f| version(&f.path, &f.before, &f.after)).collect());
    }
    Some(vec![version("page.md", before?, after?)])
}

/// Two writes as one change. Files that end as they began drop out.
fn merge_files(mut all: Vec<FileVersions>, later: Vec<FileVersions>) -> Vec<FileVersions> {
    for file in later {
        match all.iter_mut().find(|f| f.path == file.path) {
            Some(known) => known.after = file.after,
            None => all.push(file),
        }
    }
    all.retain(|f| f.before != f.after);
    all
}

/// Add `incoming` to `held`, in order and each once. `true`: one is missing in
/// between, so ask for those after [`last_contiguous`].
pub fn merge_events(held: &mut Vec<SessionEvent>, incoming: Vec<SessionEvent>) -> bool {
    let mut known: HashSet<u64> = held.iter().map(|e| e.seq).collect();
    let before = held.len();
    held.extend(incoming.into_iter().filter(|e| known.insert(e.seq)));
    if held.len() == before {
        return false;
    }
    held.sort_by_key(|e| e.seq);
    held.windows(2).any(|w| w[1].seq != w[0].seq + 1)
}

/// The highest `seq` up to which nothing is missing; 0 for none.
pub fn last_contiguous(events: &[SessionEvent]) -> u64 {
    let Some(first) = events.first() else { return 0 };
    let run = events.iter().zip(first.seq..).take_while(|(e, expected)| e.seq == *expected);
    run.last().map_or(0, |(e, _)| e.seq)
}

/// How many entries are drawn at first, and how many more on request.
pub const WINDOW: usize = 150;

/// The newest `limit`, and how many older ones are held back.
pub fn window<T>(items: &[T], limit: usize) -> (&[T], usize) {
    let hidden = items.len().saturating_sub(limit);
    (&items[hidden..], hidden)
}

/// How much of a message shows before "Show More".
pub const TEXT_LIMIT: usize = 4000;

/// The first [`TEXT_LIMIT`] characters, or `None` when that is all of it.
pub fn clip(text: &str) -> Option<&str> {
    text.char_indices().nth(TEXT_LIMIT).map(|(at, _)| &text[..at])
}

/// What the feed draws: an item, or a run of tool calls and thoughts as one
/// entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    One(Item),
    /// `key` is the first step's, so an open group stays open while others
    /// join. Every step has the key of its item. `thinking`: the last step is a
    /// thought the agent is in now.
    Tools {
        key: u64,
        steps: Vec<(u64, Step)>,
        thinking: bool,
    },
}

impl Entry {
    pub fn key(&self) -> u64 {
        match self {
            Entry::One(item) => item.key,
            Entry::Tools { key, .. } => *key,
        }
    }
}

/// `working`: the agent is in a turn, so a thought at the end goes on.
pub fn group(items: &[Item], working: bool) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for item in items {
        let step = match &item.body {
            Body::Tool(call) => Step::Call(call.clone()),
            Body::Thought(text) => Step::Thought(text.clone()),
            _ => {
                out.push(Entry::One(item.clone()));
                continue;
            }
        };
        match out.last_mut() {
            Some(Entry::Tools { steps, .. }) => steps.push((item.key, step)),
            _ => out.push(Entry::Tools { key: item.key, steps: vec![(item.key, step)], thinking: false }),
        }
    }
    if let Some(Entry::Tools { steps, thinking, .. }) = out.last_mut() {
        *thinking = working && matches!(steps.last(), Some((_, Step::Thought(_))));
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLine {
    Hunk,
    Added,
    Removed,
    Context,
}

/// What a line of a unified diff is.
pub fn diff_line(line: &str) -> DiffLine {
    match line.as_bytes() {
        [b'@', b'@', ..] => DiffLine::Hunk,
        [b'+', b'+', b'+', ..] | [b'-', b'-', b'-', ..] => DiffLine::Context,
        [b'+', ..] => DiffLine::Added,
        [b'-', ..] => DiffLine::Removed,
        _ => DiffLine::Context,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::logic::tools::Status;
    use serde_json::{Value, json};

    pub fn log(bodies: Value) -> Vec<SessionEvent> {
        let bodies: Vec<SessionEventBody> = serde_json::from_value(bodies).unwrap();
        let at = "2026-11-18T10:00:00Z";
        bodies.into_iter().zip(1..).map(|(body, seq)| SessionEvent { seq, at: at.into(), body }).collect()
    }

    pub fn approval(id: u64) -> Value {
        json!({"id": id, "vault": "v1", "vault_name": "V", "agent": "fake", "action": "edit",
            "summary": "Edit Vendor onboarding", "diff": "@@ -1 +1 @@\n-a\n+b\n", "requested": 1, "deadline": 2})
    }

    fn edit_turn() -> Vec<SessionEvent> {
        log(json!([
            {"type": "user_message", "text": "Fix the vendor page"},
            {"type": "state", "state": "working"},
            {"type": "agent_thought", "text": "I should "},
            {"type": "agent_thought", "text": "look first."},
            {"type": "tool_call", "id": "t1", "title": "cerbo_search", "kind": "search", "status": "pending", "input_summary": "vendor"},
            {"type": "tool_update", "id": "t1", "status": "completed", "output_summary": "3 results"},
            {"type": "agent_text", "text": "Found the page. "},
            {"type": "agent_text", "text": "Editing it now."},
            {"type": "approval_requested", "approval": approval(137)},
            {"type": "approval_resolved", "approval_id": 137, "outcome": "approved"},
            {"type": "page_changed", "path": "p1"},
            {"type": "page_changed", "path": "p1"},
            {"type": "turn_ended", "stop_reason": "end_turn"},
            {"type": "state", "state": "idle"},
        ]))
    }

    fn kinds(view: &SessionView) -> Vec<&'static str> {
        view.items
            .iter()
            .map(|i| match i.body {
                Body::User { .. } => "user",
                Body::Agent(_) => "agent",
                Body::Thought(_) => "thought",
                Body::Tool(_) => "tool",
                Body::Approval { .. } => "approval",
                Body::Changed { .. } => "page",
                Body::Notice { .. } => "notice",
            })
            .collect()
    }

    fn notices(view: &SessionView) -> Vec<(&str, bool, Option<&str>)> {
        view.items
            .iter()
            .filter_map(|i| match &i.body {
                Body::Notice { failed, text, detail } => Some((text.as_str(), *failed, detail.as_deref())),
                _ => None,
            })
            .collect()
    }

    fn outcome(view: &SessionView, at: usize) -> Option<ApprovalOutcome> {
        match &view.items[at].body {
            Body::Approval { outcome, .. } => *outcome,
            other => panic!("{other:?}"),
        }
    }

    fn call(view: &SessionView, at: usize) -> &ToolCall {
        match &view.items[at].body {
            Body::Tool(call) => call,
            other => panic!("{other:?}"),
        }
    }

    fn rows(view: &SessionView) -> Vec<Option<Vec<(&str, &str, &str)>>> {
        view.items
            .iter()
            .filter_map(|i| match &i.body {
                Body::Changed { files, .. } => {
                    Some(files.as_ref().map(|all| {
                        all.iter().map(|f| (f.path.as_str(), f.before.as_str(), f.after.as_str())).collect()
                    }))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_recorded_turn_becomes_a_feed() {
        let view = build(&edit_turn());
        assert_eq!(kinds(&view), ["user", "thought", "tool", "agent", "approval", "page"]);
        assert_eq!(view.state, Some(SessionState::Idle));
        assert_eq!(view.items[1].body, Body::Thought("I should look first.".into()));
        assert_eq!(view.items[3].body, Body::Agent("Found the page. Editing it now.".into()));
        let tool = call(&view, 2);
        assert_eq!((tool.title.as_str(), tool.input.as_deref()), ("cerbo_search", Some("vendor")));
        assert_eq!((tool.status.as_str(), tool.output.as_deref()), ("completed", Some("3 results")));
        assert_eq!(outcome(&view, 4), Some(ApprovalOutcome::Approved));
    }

    #[test]
    fn a_tool_or_a_turn_end_starts_a_new_message() {
        let view = build(&log(json!([
            {"type": "agent_text", "text": "a"},
            {"type": "tool_call", "id": "t", "title": "x", "kind": "read", "status": "pending"},
            {"type": "agent_text", "text": "b"},
            {"type": "turn_ended", "stop_reason": "end_turn"},
            {"type": "agent_text", "text": "c"},
        ])));
        assert_eq!(kinds(&view), ["agent", "tool", "agent", "agent"]);
        assert_eq!(view.items[3], Item { key: 5, body: Body::Agent("c".into()) });
    }

    #[test]
    fn an_update_fills_in_title_and_input() {
        let view = build(&log(json!([
            {"type": "tool_update", "id": "nope", "status": "completed"},
            {"type": "tool_call", "id": "t", "title": "Fetch", "kind": "fetch", "status": "pending"},
            {"type": "tool_update", "id": "t", "status": "in_progress", "title": "Fetch 137", "input_summary": "{}"},
            {"type": "tool_update", "id": "t", "status": "completed", "output_summary": "page"},
        ])));
        assert_eq!(view.items.len(), 1, "an unknown call is ignored");
        let tool = call(&view, 0);
        assert_eq!((tool.title.as_str(), tool.input.as_deref()), ("Fetch 137", Some("{}")));
        assert_eq!((tool.status.as_str(), tool.output.as_deref()), ("completed", Some("page")));
    }

    #[test]
    fn a_finished_call_stays_finished() {
        for (end, status) in [("completed", Status::Done), ("failed", Status::Failed)] {
            let view = build(&log(json!([
                {"type": "tool_call", "id": "c", "title": "Compact", "kind": "other", "status": "in_progress"},
                {"type": "tool_update", "id": "c", "status": end},
                {"type": "tool_update", "id": "c", "status": "in_progress"},
                {"type": "tool_call", "id": "c", "title": "Compact", "kind": "other", "status": "pending"},
            ])));
            assert_eq!((view.items.len(), call(&view, 0).status()), (1, status));
        }
    }

    #[test]
    fn an_approval_waits_until_it_is_answered() {
        assert_eq!(outcome(&build(&edit_turn()[..9]), 4), None);
        let view = build(&log(json!([
            {"type": "approval_requested", "approval": approval(137)},
            {"type": "approval_requested", "approval": approval(138)},
            {"type": "approval_resolved", "approval_id": 137, "outcome": "timed_out"},
        ])));
        assert_eq!((outcome(&view, 0), outcome(&view, 1)), (Some(ApprovalOutcome::TimedOut), None));
    }

    #[test]
    fn an_open_approval_ends_with_its_agent() {
        for end in [
            json!({"type": "state", "state": "ended"}),
            json!({"type": "state", "state": "failed"}),
            json!({"type": "resumed", "how": "load"}),
        ] {
            let ask = json!({"type": "approval_requested", "approval": approval(137)});
            let view = build(&log(json!([ask, end])));
            assert_eq!(outcome(&view, 0), Some(ApprovalOutcome::Cancelled));
            let answer = json!({"type": "approval_resolved", "approval_id": 137, "outcome": "approved"});
            let view = build(&log(json!([ask, answer, end])));
            assert_eq!(outcome(&view, 0), Some(ApprovalOutcome::Approved));
        }
    }

    #[test]
    fn a_changed_object_has_one_row_a_turn() {
        assert_eq!(rows(&build(&edit_turn())).len(), 1);
        let two = build(&log(json!([
            {"type": "user_message", "text": "a"}, {"type": "page_changed", "path": "p"},
            {"type": "user_message", "text": "b"}, {"type": "page_changed", "path": "p"},
        ])));
        assert_eq!(rows(&two), [None, None]);
    }

    #[test]
    fn a_row_keeps_the_first_text_and_the_last() {
        let view = build(&log(json!([
            {"type": "page_changed", "path": "p", "before": "a", "after": "b"},
            {"type": "page_changed", "path": "p", "before": "b", "after": "c"},
        ])));
        assert_eq!(rows(&view), [Some(vec![("page.md", "a", "c")])]);
        let view = build(&log(json!([
            {"type": "page_changed", "path": "db", "files": [{"path": "tables/Tasks.csv", "before": "x", "after": "y"}]},
            {"type": "page_changed", "path": "db", "files": [
                {"path": "schema.toml", "before": "s", "after": "t"},
                {"path": "tables/Tasks.csv", "before": "y", "after": "z"},
                {"path": "same.csv", "before": "q", "after": "q"},
            ]},
        ])));
        assert_eq!(rows(&view), [Some(vec![("tables/Tasks.csv", "x", "z"), ("schema.toml", "s", "t")])]);
    }

    #[test]
    fn a_write_without_texts_drops_the_diff_for_good() {
        let view = build(&log(json!([
            {"type": "page_changed", "path": "p", "before": "a", "after": "b"},
            {"type": "page_changed", "path": "p"},
            {"type": "page_changed", "path": "p", "before": "b", "after": "c"},
        ])));
        assert_eq!(rows(&view), [None]);
    }

    #[test]
    fn ends_and_failures_are_told() {
        let view = build(&log(json!([
            {"type": "state", "state": "failed", "reason": "exited with 1", "stderr_tail": "boom"},
            {"type": "error", "message": "bad"},
            {"type": "state", "state": "failed"},
            {"type": "state", "state": "ended", "reason": "idle"},
            {"type": "resumed", "how": "transcript"},
            {"type": "turn_ended", "stop_reason": "cancelled"},
            {"type": "turn_ended", "stop_reason": "end_turn"},
        ])));
        assert_eq!(
            notices(&view),
            [
                ("The agent stopped: exited with 1", true, Some("boom")),
                ("bad", true, None),
                ("The agent stopped unexpectedly", true, None),
                ("Session ended: idle", false, None),
                ("Session resumed from its transcript", false, None),
                ("Stopped", false, None),
            ]
        );
    }

    #[test]
    fn the_last_choices_and_the_last_usage_count() {
        let model = json!({"id": "model", "kind": "model", "values": []});
        let view = build(&log(json!([
            {"type": "options", "choices": []}, {"type": "options", "choices": [model]},
            {"type": "usage", "used": 10, "size": 100}, {"type": "usage", "used": 20, "size": 100, "estimated": true},
        ])));
        assert!(view.items.is_empty());
        assert_eq!(view.choices.map(|c| c.len()), Some(1));
        assert_eq!(view.usage.map(|u| (u.used, u.estimated)), Some((20, true)));
        assert_eq!(build(&[]), SessionView::default());
    }

    #[test]
    fn events_are_merged_once_and_in_order() {
        let all = edit_turn();
        let mut held = all[..5].to_vec();
        assert!(!merge_events(&mut held, all[3..8].to_vec()));
        assert_eq!(held, all[..8]);
        let mut held = Vec::new();
        merge_events(&mut held, vec![all[2].clone(), all[0].clone(), all[1].clone(), all[0].clone()]);
        assert_eq!(held, all[..3]);
        assert!(merge_events(&mut held, all[5..7].to_vec()), "a gap");
        assert_eq!(last_contiguous(&held), 3);
        assert_eq!(last_contiguous(&[]), 0);
    }

    #[test]
    fn the_newest_entries_are_drawn() {
        assert_eq!(window(&[1, 2, 3], 5), (&[1, 2, 3][..], 0));
        assert_eq!(window(&[1, 2, 3, 4, 5], 2), (&[4, 5][..], 3));
    }

    #[test]
    fn long_text_is_cut_between_characters() {
        assert_eq!(clip("abc"), None);
        assert_eq!(clip(&"x".repeat(TEXT_LIMIT)), None);
        let long = "ä".repeat(TEXT_LIMIT + 137);
        assert_eq!(clip(&long).map(|t| t.chars().count()), Some(TEXT_LIMIT));
    }

    #[test]
    fn calls_and_thoughts_in_a_row_are_one_entry() {
        let tool = |id: &str| json!({"type": "tool_call", "id": id, "title": "x", "kind": "read", "status": "done"});
        let thought = json!({"type": "agent_thought", "text": "hm"});
        let text = json!({"type": "agent_text", "text": "So"});
        let view = build(&log(json!([tool("a"), thought, tool("b"), text, thought, tool("c"), thought])));
        let found = |items: &[Item], working| -> Vec<(u64, Vec<u64>, bool)> {
            let entries = group(items, working);
            let of = |e: &Entry| match e {
                Entry::Tools { steps, thinking, .. } => (steps.iter().map(|(key, _)| *key).collect(), *thinking),
                Entry::One(_) => (vec![], false),
            };
            entries.iter().map(|e| (e.key(), of(e).0, of(e).1)).collect()
        };
        let all = |thinking| vec![(1, vec![1, 2, 3], false), (4, vec![], false), (5, vec![5, 6, 7], thinking)];
        assert_eq!(found(&view.items, true), all(true));
        assert_eq!(found(&view.items, false), all(false), "the turn is over");
        assert_eq!(found(&view.items[..3], true), [(1, vec![1, 2, 3], false)], "a call is the newest");
    }

    #[test]
    fn diff_lines_have_a_kind() {
        let kinds: Vec<_> = "--- a\n+++ b\n@@ -1 +1 @@\n x\n-y\n+z".lines().map(diff_line).collect();
        use DiffLine::*;
        assert_eq!(kinds, [Context, Context, Hunk, Context, Removed, Added]);
    }
}
