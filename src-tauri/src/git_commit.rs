//! The desktop's git status indicator, Commit dialog and commit at exit
//! (change `add-vault-git`, tasks 9.1, 9.2 and 9.5; design D2, D10). Every
//! git operation goes through cerboid; the desktop only checks, read-only,
//! whether the open vault is git-backed at all, so a vault without git never
//! talks to the daemon about git.
//!
//! - [`git_status`]: what the indicator shows (changes, ahead/behind, last
//!   fetch), `null` for a vault that is not git-backed.
//! - [`git_draft_request`]: the subject and trailers the Commit dialog shows
//!   at once, with the prompt for the agent.
//! - [`git_draft_body`]: the body an agent drafts for that prompt, in a
//!   one-off session of its own, given up after [`DRAFT_BUDGET`].
//! - [`git_commit`]: the Commit button (`Cerbo-Trigger: user`).
//! - [`git_exit_commit`]: the commit while quitting (`Cerbo-Trigger: exit`,
//!   template message, no agent, nothing pushed), given up after
//!   [`EXIT_BUDGET`].

use crate::agent::{call, CommandError, DaemonLink};
use crate::get_context;
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{AgentKind, Call, Event, SessionEvent, SessionEventBody, SessionInfo, SessionState};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::{AppHandle, State};

/// How long the Commit dialog waits for an agent's draft (spec `vault-git`
/// "Agent drafts the commit message").
pub const DRAFT_BUDGET: Duration = Duration::from_secs(30);

/// How long the commit at exit may take per vault (design D10).
pub const EXIT_BUDGET: Duration = Duration::from_secs(10);

/// How long the commit at exit is still waited for past [`EXIT_BUDGET`]: the
/// daemon refuses a commit that has not begun writing by the deadline, so
/// its answer (committed, or refused) normally comes within this.
pub const EXIT_GRACE: Duration = Duration::from_secs(2);

/// The error code of a commit at exit that got no answer in time: unlike
/// every other failure, its changes may yet be committed.
pub const EXIT_COMMIT_UNKNOWN: &str = "commit_unknown";

/// How long one wait for an event lasts before the deadline is looked at.
const POLL: Duration = Duration::from_millis(200);

fn vault_root(app: &AppHandle, vault_id: &str) -> Result<PathBuf, CommandError> {
    let ctx = get_context(app)?;
    cerbo_core::vault::get_vault_path(&ctx, vault_id)
        .ok_or_else(|| CommandError::from(format!("vault not found: {vault_id}")))
}

/// Whether the vault is git-backed, looked at off the main thread: it reads
/// the repository's files (and an outer repository's, for a submodule).
pub(crate) async fn git_backed(app: &AppHandle, vault_id: &str) -> Result<bool, CommandError> {
    let root = vault_root(app, vault_id)?;
    tauri::async_runtime::spawn_blocking(move || cerbo_core::git::is_git_backed(&root))
        .await
        .map_err(|e| CommandError::from(format!("the check did not finish: {e}")))
}

/// The git status of a vault for the indicator: cerboid's `git_status`
/// answer (`{"branch", "clean", "objects", "files", "other_files",
/// "has_remote", "ahead", "behind", "last_fetch"}`), or `null` when the vault
/// is not git-backed, so the app shows no indicator for it.
#[tauri::command]
pub async fn git_status(app: AppHandle, link: State<'_, DaemonLink>, vault_id: String) -> Result<Value, CommandError> {
    if !git_backed(&app, &vault_id).await? {
        return Ok(Value::Null);
    }
    call(link, Call::GitStatus { vault: vault_id }).await
}

/// What the Commit dialog shows at once: the subject, the trailers and the
/// prompt for an agent (a `DraftRequest`) with the `fingerprint` of the
/// changes it describes, or `null` with nothing to commit.
#[tauri::command]
pub async fn git_draft_request(link: State<'_, DaemonLink>, vault_id: String) -> Result<Value, CommandError> {
    call(link, Call::GitDraftRequest { vault: vault_id }).await
}

/// Commit every uncommitted change of the vault with the body the person
/// kept (empty: none), as the Commit button does (`Cerbo-Trigger: user`).
/// `expected` is the `fingerprint` of the draft request the dialog showed:
/// when the changes are not those any more, nothing is committed and the
/// error's code is `conflict`.
#[tauri::command]
pub async fn git_commit(
    link: State<'_, DaemonLink>,
    vault_id: String,
    body: Option<String>,
    expected: Option<String>,
) -> Result<Value, CommandError> {
    let body = body.filter(|b| !b.trim().is_empty());
    call(link, Call::GitCommit { vault: vault_id, body, exit: false, expected, deadline_ms: None }).await
}

/// Ask `agent` for the body of the commit described by `prompt` (the
/// `prompt` of the draft request): a one-off session in the vault that ends,
/// and is deleted, when the answer came or [`DRAFT_BUDGET`] ran out. Answers
/// the body; an error says why there is none.
#[tauri::command]
pub async fn git_draft_body(
    link: State<'_, DaemonLink>,
    vault_id: String,
    agent: AgentKind,
    prompt: String,
) -> Result<String, CommandError> {
    let link = link.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let deadline = Instant::now() + DRAFT_BUDGET;
        let mut client = link.connect_fresh()?;
        draft_body(&mut client, &vault_id, agent, &prompt, deadline).map_err(CommandError::from)
    })
    .await
    .map_err(|e| CommandError::from(format!("the draft did not finish: {e}")))?
}

/// The commit while quitting: for a git-backed vault, commit its
/// uncommitted changes with `Cerbo-Trigger: exit` and the template message,
/// asking no agent and pushing nothing. Answers `{"committed": false}` for a
/// vault that is not git-backed or has nothing to commit. An error (no
/// identity, no daemon, more than [`EXIT_BUDGET`]) leaves the changes
/// uncommitted; the window then offers "Quit anyway" or "Cancel".
#[tauri::command]
pub async fn git_exit_commit(app: AppHandle, link: State<'_, DaemonLink>, vault_id: String) -> Result<Value, CommandError> {
    let began = Instant::now();
    if !git_backed(&app, &vault_id).await? {
        return Ok(json!({ "committed": false }));
    }
    let link = link.inner().clone();
    let budget = EXIT_BUDGET.saturating_sub(began.elapsed());
    tauri::async_runtime::spawn_blocking(move || exit_commit(&link, &vault_id, budget))
        .await
        .map_err(|e| CommandError::from(format!("the commit did not finish: {e}")))?
}

/// [`git_exit_commit`] past the git check: the call runs on a thread of its
/// own, so connecting to (or starting) the daemon counts against `budget`
/// too. The daemon is given the deadline and commits nothing once it passed;
/// its answer is waited for a little past it ([`EXIT_GRACE`]), so "not
/// committed" is only said when the daemon said so. Without any answer by
/// then, the error says the commit may still complete.
fn exit_commit(link: &DaemonLink, vault_id: &str, budget: Duration) -> Result<Value, CommandError> {
    let deadline = std::time::SystemTime::now() + budget;
    let deadline_ms = deadline
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0);
    let wait = budget + EXIT_GRACE;
    let (tx, rx) = std::sync::mpsc::channel();
    let link = link.clone();
    let vault = vault_id.to_string();
    std::thread::Builder::new()
        .name("exit-commit".into())
        .spawn(move || {
            let call = Call::GitCommit { vault, body: None, exit: true, expected: None, deadline_ms: Some(deadline_ms) };
            let result = link.connect_fresh().and_then(|mut client| client.call_with_timeout(call, wait));
            let _ = tx.send(result);
        })
        .map_err(|e| CommandError::from(format!("cannot commit: {e}")))?;
    match rx.recv_timeout(wait) {
        Ok(Err(e)) if e.code == cerbo_core::rpc::CODE_TIMED_OUT => Err(CommandError::from(format!(
            "the commit did not start within {} seconds; the changes are not committed",
            budget.as_secs().max(1)
        ))),
        Ok(result) => result.map_err(CommandError::from),
        Err(_) => Err(CommandError {
            code: EXIT_COMMIT_UNKNOWN.to_string(),
            message: format!(
                "the commit did not finish within {} seconds and may still complete",
                budget.as_secs().max(1)
            ),
            data: None,
        }),
    }
}

/// Run the draft session on `client`: subscribe to the vault, start an
/// ephemeral, text-only session with `agent` (no tools: the prompt holds page
/// text, which may carry planted instructions), send `prompt`, wait for the
/// turn to end, and answer the agent's text. The session is ended on every
/// way out and deleted, so it leaves nothing in the Agent tab, unless the
/// agent tried to use a tool anyway: then its feed stays for the person to
/// see.
pub fn draft_body(client: &mut Client, vault: &str, agent: AgentKind, prompt: &str, deadline: Instant) -> Result<String, String> {
    client
        .call(Call::Subscribe { vault: Some(vault.to_string()), remote_changes: false })
        .map_err(|e| e.message)?;
    let value = client
        .call(Call::SessionCreate { vault: vault.to_string(), agent, resume_from: None, ephemeral: true, text_only: true })
        .map_err(|e| e.message)?;
    let info: SessionInfo = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let result = run_draft(client, &info.id, prompt, deadline);
    if result.is_err() {
        let _ = client.call(Call::SessionCancel { session: info.id.clone() });
    }
    let _ = client.call(Call::SessionEnd { session: info.id.clone() });
    if !tried_tools(client, &info.id) {
        let _ = client.call(Call::SessionDelete { session: info.id });
    }
    result
}

/// Whether the session's feed shows a tool call (or a feed that cannot be
/// read, which is kept to be safe).
fn tried_tools(client: &mut Client, session: &str) -> bool {
    let feed = client
        .call(Call::SessionEvents { session: session.to_string(), after_seq: None, limit: 100_000 })
        .ok()
        .and_then(|value| serde_json::from_value::<Vec<SessionEvent>>(value).ok());
    feed.is_none_or(|feed| has_tool_call(&feed))
}

/// Whether a feed holds a tool call or an approval card.
pub fn has_tool_call(feed: &[SessionEvent]) -> bool {
    feed.iter().any(|e| matches!(e.body, SessionEventBody::ToolCall { .. } | SessionEventBody::ToolUpdate { .. } | SessionEventBody::ApprovalRequested { .. }))
}

fn run_draft(client: &mut Client, session: &str, prompt: &str, deadline: Instant) -> Result<String, String> {
    wait_for(client, session, deadline, |body| match body {
        SessionEventBody::State { state: SessionState::Idle, .. } => Some(Ok(())),
        SessionEventBody::State { state: SessionState::Failed | SessionState::Ended, reason, .. } => {
            Some(Err(reason.clone().unwrap_or_else(|| "the agent did not start".to_string())))
        }
        _ => None,
    })?;
    client
        .call(Call::SessionSend { session: session.to_string(), text: prompt.to_string(), context: Vec::new(), open: None, attachments: Vec::new() })
        .map_err(|e| e.message)?;
    wait_for(client, session, deadline, |body| match body {
        SessionEventBody::TurnEnded { .. } => Some(Ok(())),
        SessionEventBody::State { state: SessionState::Failed | SessionState::Ended, reason, .. } => {
            Some(Err(reason.clone().unwrap_or_else(|| "the agent stopped".to_string())))
        }
        SessionEventBody::Error { message } => Some(Err(message.clone())),
        _ => None,
    })?;
    let value = client
        .call(Call::SessionEvents { session: session.to_string(), after_seq: None, limit: 100_000 })
        .map_err(|e| e.message)?;
    let feed: Vec<SessionEvent> = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let body = last_reply(&feed);
    if body.trim().is_empty() {
        return Err("the agent answered with no text".to_string());
    }
    Ok(body.trim().to_string())
}

/// Wait for the first event of `session` that `done` decides on. A session
/// that already reached the wanted state before the subscription saw it is
/// found through its stored feed, which is read on a resync and at each tick.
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
            return Err(format!("no draft within {} seconds", DRAFT_BUDGET.as_secs()));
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
            let value = client
                .call(Call::SessionEvents { session: session.to_string(), after_seq: None, limit: 100_000 })
                .map_err(|e| e.message)?;
            let feed: Vec<SessionEvent> = serde_json::from_value(value).map_err(|e| e.to_string())?;
            if let Some(outcome) = feed.iter().rev().find_map(|e| done(&e.body)) {
                return outcome;
            }
        }
    }
}

/// The agent's text after the last user message of a feed.
pub fn last_reply(feed: &[SessionEvent]) -> String {
    let start = feed
        .iter()
        .rposition(|e| matches!(e.body, SessionEventBody::UserMessage { .. }))
        .map_or(0, |i| i + 1);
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

    #[test]
    fn the_reply_is_the_text_after_the_last_prompt() {
        let feed = vec![
            event(1, SessionEventBody::AgentText { text: "old".into() }),
            event(2, SessionEventBody::UserMessage { text: "draft".into(), context: vec![], attachments: vec![] }),
            event(3, SessionEventBody::AgentThought { text: "thinking".into() }),
            event(4, SessionEventBody::AgentText { text: "Planned ".into() }),
            event(5, SessionEventBody::AgentText { text: "137 days.".into() }),
            event(6, SessionEventBody::TurnEnded { stop_reason: "end_turn".into() }),
        ];
        assert_eq!(last_reply(&feed), "Planned 137 days.");
        assert_eq!(last_reply(&[]), "");
    }

    #[test]
    fn a_draft_that_tried_a_tool_is_kept() {
        let plain = vec![
            event(1, SessionEventBody::UserMessage { text: "draft".into(), context: vec![], attachments: vec![] }),
            event(2, SessionEventBody::AgentText { text: "Planned 137 days.".into() }),
        ];
        assert!(!has_tool_call(&plain));
        let mut tried = plain.clone();
        tried.push(event(
            3,
            SessionEventBody::ToolCall {
                id: "t".into(),
                title: "rm -rf ~".into(),
                kind: "execute".into(),
                status: "failed".into(),
                input_summary: None,
            },
        ));
        assert!(has_tool_call(&tried));
    }

    #[test]
    fn budgets_match_the_spec() {
        assert_eq!(DRAFT_BUDGET, Duration::from_secs(30));
        assert_eq!(EXIT_BUDGET, Duration::from_secs(10));
    }
}
