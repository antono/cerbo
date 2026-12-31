//! The body of a commit message, drafted by an agent in a session of its own.

use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{AgentKind, Call, Event, RpcError, SessionEvent, SessionEventBody, SessionInfo, SessionState};
use std::time::{Duration, Instant};

/// How long the Commit dialog waits for a draft.
pub(super) const BUDGET: Duration = Duration::from_secs(30);

/// How long one wait for an event lasts before the deadline is looked at.
const POLL: Duration = Duration::from_millis(200);

/// Ask `agent` for the text `prompt` wants. The session is text-only: the
/// prompt holds page text, which may carry planted instructions, so the agent
/// gets no tools. It is ended on every way out and deleted, unless the agent
/// tried a tool anyway: then its feed stays for the person to see.
pub(super) fn body(
    client: &mut Client,
    vault: &str,
    agent: AgentKind,
    prompt: &str,
    deadline: Instant,
) -> Result<String, String> {
    call(client, Call::Subscribe { vault: Some(vault.into()), remote_changes: false })?;
    let create =
        Call::SessionCreate { vault: vault.into(), agent, resume_from: None, ephemeral: true, text_only: true };
    let info: SessionInfo = serde_json::from_value(call(client, create)?).map_err(|e| e.to_string())?;
    let session = info.id;
    let result = run(client, &session, prompt, deadline);
    // Cleaning up: a failure of these steps changes nothing about the draft.
    if result.is_err() {
        let _ = client.call(Call::SessionCancel { session: session.clone() });
    }
    let _ = client.call(Call::SessionEnd { session: session.clone() });
    // A feed that cannot be read is kept, to be safe.
    if feed(client, &session).is_ok_and(|feed| !has_tool_call(&feed)) {
        let _ = client.call(Call::SessionDelete { session });
    }
    result
}

fn call(client: &mut Client, call: Call) -> Result<serde_json::Value, String> {
    client.call(call).map_err(|e: RpcError| e.message)
}

fn feed(client: &mut Client, session: &str) -> Result<Vec<SessionEvent>, String> {
    let value = call(client, Call::SessionEvents { session: session.into(), after_seq: None, limit: 100_000 })?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}

fn has_tool_call(feed: &[SessionEvent]) -> bool {
    use SessionEventBody::{ApprovalRequested, ToolCall, ToolUpdate};
    feed.iter().any(|e| matches!(e.body, ToolCall { .. } | ToolUpdate { .. } | ApprovalRequested { .. }))
}

fn run(client: &mut Client, session: &str, prompt: &str, deadline: Instant) -> Result<String, String> {
    let stopped = |body: &SessionEventBody, why: &str| match body {
        SessionEventBody::State { state: SessionState::Failed | SessionState::Ended, reason, .. } => {
            Some(Err(reason.clone().unwrap_or_else(|| why.into())))
        }
        _ => None,
    };
    wait_for(client, session, deadline, |body| match body {
        SessionEventBody::State { state: SessionState::Idle, .. } => Some(Ok(())),
        other => stopped(other, "the agent did not start"),
    })?;
    let send = Call::SessionSend {
        session: session.into(),
        text: prompt.into(),
        context: Vec::new(),
        open: None,
        attachments: Vec::new(),
    };
    call(client, send)?;
    wait_for(client, session, deadline, |body| match body {
        SessionEventBody::TurnEnded { .. } => Some(Ok(())),
        SessionEventBody::Error { message } => Some(Err(message.clone())),
        other => stopped(other, "the agent stopped"),
    })?;
    let text = last_reply(&feed(client, session)?);
    match text.trim() {
        "" => Err("the agent answered with no text".into()),
        text => Ok(text.into()),
    }
}

/// Wait for the first event of `session` that `done` decides on. One that came
/// before the subscription saw it is found in the stored feed, which is read
/// after a resync and every 2 s.
fn wait_for(
    client: &mut Client,
    session: &str,
    deadline: Instant,
    done: impl Fn(&SessionEventBody) -> Option<Result<(), String>>,
) -> Result<(), String> {
    let mut last_look = Instant::now();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!("no draft within {} seconds", BUDGET.as_secs()));
        }
        let mut look = last_look.elapsed() >= Duration::from_secs(2);
        match client.next_event(POLL.min(left))? {
            Some(Event::Session { session: s, event, .. }) if s == session => {
                if let Some(outcome) = done(&event.body) {
                    return outcome;
                }
            }
            Some(Event::Resync) => look = true,
            _ => {}
        }
        if look {
            last_look = Instant::now();
            if let Some(outcome) = feed(client, session)?.iter().rev().find_map(|e| done(&e.body)) {
                return outcome;
            }
        }
    }
}

/// The agent's text after the last user message of a feed.
fn last_reply(feed: &[SessionEvent]) -> String {
    let start = feed.iter().rposition(|e| matches!(e.body, SessionEventBody::UserMessage { .. })).map_or(0, |i| i + 1);
    feed[start..]
        .iter()
        .filter_map(|e| match &e.body {
            SessionEventBody::AgentText { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(seq: u64, body: SessionEventBody) -> SessionEvent {
        SessionEvent { seq, at: "2026-12-06T00:00:00Z".into(), body }
    }

    fn prompt(seq: u64) -> SessionEvent {
        event(seq, SessionEventBody::UserMessage { text: "draft".into(), context: vec![], attachments: vec![] })
    }

    #[test]
    fn the_reply_is_the_text_after_the_last_prompt() {
        let feed = [
            event(1, SessionEventBody::AgentText { text: "old".into() }),
            prompt(2),
            event(3, SessionEventBody::AgentThought { text: "thinking".into() }),
            event(4, SessionEventBody::AgentText { text: "Planned ".into() }),
            event(5, SessionEventBody::AgentText { text: "137 days.".into() }),
            event(6, SessionEventBody::TurnEnded { stop_reason: "end_turn".into() }),
        ];
        assert_eq!(last_reply(&feed), "Planned 137 days.");
        assert_eq!(last_reply(&[]), "");
    }

    #[test]
    fn a_draft_that_tried_a_tool_is_told_from_a_plain_one() {
        let mut feed = vec![prompt(1), event(2, SessionEventBody::AgentText { text: "Planned 137 days.".into() })];
        assert!(!has_tool_call(&feed));
        feed.push(event(
            3,
            SessionEventBody::ToolCall {
                id: "t".into(),
                title: "rm -rf ~".into(),
                kind: "execute".into(),
                status: "failed".into(),
                input_summary: None,
            },
        ));
        assert!(has_tool_call(&feed));
    }
}
