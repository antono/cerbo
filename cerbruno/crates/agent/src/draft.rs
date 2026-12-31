//! The text of a commit, written by the agent in a session of its own.

use std::time::{Duration, Instant};

use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{
    AgentInfo, AgentKind, Call, Event, SessionEvent, SessionEventBody, SessionInfo, SessionState,
};
use cerbruno_backend::{Backend, Lane};
use cerbruno_shell::Shell;
use serde::de::DeserializeOwned;

use crate::chat::Chat;
use crate::status;

/// How long the person waits for a draft.
const LIMIT: Duration = Duration::from_secs(30);
/// An event may be lost, so the stored ones are read this often.
const LOOK: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(200);
const ALL: usize = 100_000;

/// Ask the picked agent; the answer goes into the facts.
pub fn write(s: &mut Shell) {
    s.facts_mut().commit_draft = None;
    let chosen = s.get::<Chat>().agent();
    s.spawn_vault(
        Lane::Free,
        move |b, vault| draft(b, &vault.id, chosen),
        |s, draft, _| s.facts_mut().commit_draft = Some(draft),
    );
}

fn draft(b: &Backend, vault: &str, chosen: Option<AgentKind>) -> Result<String, String> {
    let until = Instant::now() + LIMIT;
    let mut client = b.daemon().connect(LIMIT).map_err(|e| e.message)?;
    let agent = match chosen {
        Some(agent) => agent,
        None => {
            let agents: Vec<AgentInfo> = ask(&mut client, Call::AgentList {})?;
            status::pick(&agents, None)
                .ok_or("No agent is installed")?
                .agent
        }
    };
    let vault = vault.to_owned();
    let request: serde_json::Value = ask(
        &mut client,
        Call::GitDraftRequest {
            vault: vault.clone(),
        },
    )?;
    let prompt = request["prompt"]
        .as_str()
        .ok_or("There is nothing to describe")?;
    let subscribe = Call::Subscribe {
        vault: Some(vault.clone()),
        remote_changes: false,
    };
    client.call(subscribe).map_err(|e| e.message)?;
    // Without tools: the prompt holds text of pages, and that may carry
    // instructions of others.
    let create = Call::SessionCreate {
        vault,
        agent,
        resume_from: None,
        ephemeral: true,
        text_only: true,
    };
    let session = ask::<SessionInfo>(&mut client, create)?.id;
    let draft = turn(&mut client, &session, prompt, until);
    let of = || session.clone();
    if draft.is_err() {
        let _ = client.call(Call::SessionCancel { session: of() });
    }
    let _ = client.call(Call::SessionEnd { session: of() });
    // A draft that tried a tool anyway stays, for the person to see.
    if events(&mut client, &session).is_ok_and(|events| !used_tools(&events)) {
        let _ = client.call(Call::SessionDelete { session: of() });
    }
    draft
}

fn ask<T: DeserializeOwned>(client: &mut Client, call: Call) -> Result<T, String> {
    let answer = client.call(call).map_err(|e| e.message)?;
    serde_json::from_value(answer).map_err(|e| e.to_string())
}

fn events(client: &mut Client, session: &str) -> Result<Vec<SessionEvent>, String> {
    let call = Call::SessionEvents {
        session: session.to_owned(),
        after_seq: None,
        limit: ALL,
    };
    ask(client, call)
}

fn used_tools(events: &[SessionEvent]) -> bool {
    events.iter().any(|e| {
        matches!(
            e.body,
            SessionEventBody::ToolCall { .. }
                | SessionEventBody::ToolUpdate { .. }
                | SessionEventBody::ApprovalRequested { .. }
        )
    })
}

fn turn(
    client: &mut Client,
    session: &str,
    prompt: &str,
    until: Instant,
) -> Result<String, String> {
    wait(client, session, until, |body| match body {
        SessionEventBody::State {
            state: SessionState::Idle,
            ..
        } => Some(Ok(())),
        body => stopped(body, "the agent did not start"),
    })?;
    let send = Call::SessionSend {
        session: session.to_owned(),
        text: prompt.to_owned(),
        context: Vec::new(),
        open: None,
        attachments: Vec::new(),
    };
    client.call(send).map_err(|e| e.message)?;
    wait(client, session, until, |body| match body {
        SessionEventBody::TurnEnded { .. } => Some(Ok(())),
        SessionEventBody::Error { message } => Some(Err(message.clone())),
        body => stopped(body, "the agent stopped"),
    })?;
    let reply = reply(&events(client, session)?);
    if reply.is_empty() {
        return Err("the agent answered with no text".to_owned());
    }
    Ok(reply)
}

fn stopped(body: &SessionEventBody, without_reason: &str) -> Option<Result<(), String>> {
    match body {
        SessionEventBody::State {
            state: SessionState::Failed | SessionState::Ended,
            reason,
            ..
        } => Some(Err(reason
            .clone()
            .unwrap_or_else(|| without_reason.to_owned()))),
        _ => None,
    }
}

/// Wait for the first event `done` decides on.
fn wait(
    client: &mut Client,
    session: &str,
    until: Instant,
    done: impl Fn(&SessionEventBody) -> Option<Result<(), String>>,
) -> Result<(), String> {
    let mut looked = Instant::now();
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!("no draft within {} seconds", LIMIT.as_secs()));
        }
        let mut look = looked.elapsed() >= LOOK;
        match client.next_event(POLL.min(left))? {
            Some(Event::Session {
                session: of, event, ..
            }) if of == session => {
                if let Some(outcome) = done(&event.body) {
                    return outcome;
                }
            }
            Some(Event::Resync) => look = true,
            _ => {}
        }
        if look {
            looked = Instant::now();
            let stored = events(client, session)?;
            if let Some(outcome) = stored.iter().rev().find_map(|e| done(&e.body)) {
                return outcome;
            }
        }
    }
}

/// What the agent wrote after the last message to it.
fn reply(events: &[SessionEvent]) -> String {
    let asked = |e: &SessionEvent| matches!(e.body, SessionEventBody::UserMessage { .. });
    let start = events.iter().rposition(asked).map_or(0, |at| at + 1);
    let words = events[start..].iter().filter_map(|e| match &e.body {
        SessionEventBody::AgentText { text } => Some(text.as_str()),
        _ => None,
    });
    words.collect::<String>().trim().to_owned()
}
