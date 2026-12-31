//! The list of sessions and the approvals that wait.

use cerbo_core::rpc::{ApprovalInfo, Event, OpenRef, OpenState, SessionEventBody, SessionInfo, SessionState};
use cerbo_ui::AppState;
use gtk::glib;
use std::time::Duration;

pub fn is_live(state: SessionState) -> bool {
    matches!(state, SessionState::Starting | SessionState::Idle | SessionState::Working)
}

/// How long an agent may take to start.
const START_LIMIT: Duration = Duration::from_secs(60);

/// Whether a session that was just made takes a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Ready,
    Waiting,
    Problem(&'static str),
}

/// `waited`: since it was made.
pub fn start(state: Option<SessionState>, waited: Duration) -> Start {
    match state {
        Some(SessionState::Starting) if waited > START_LIMIT => Start::Problem("the agent did not start in time"),
        Some(SessionState::Starting) => Start::Waiting,
        Some(SessionState::Failed) => Start::Problem("the agent failed to start"),
        Some(SessionState::Ended) => Start::Problem("the session ended"),
        _ => Start::Ready,
    }
}

/// The session a vault opens with: the newest that lives. `sessions` is newest
/// first.
pub fn pick(sessions: &[SessionInfo]) -> Option<String> {
    sessions.iter().find(|s| is_live(s.state)).map(|s| s.id.clone())
}

/// The state to show. The list knows best that a session is over; otherwise the
/// feed is newer.
pub fn state(listed: Option<SessionState>, feed: Option<SessionState>) -> Option<SessionState> {
    match listed {
        Some(SessionState::Ended | SessionState::Failed) => listed,
        _ => feed.or(listed),
    }
}

pub fn state_label(state: SessionState) -> &'static str {
    match state {
        SessionState::Starting => "starting",
        SessionState::Idle => "idle",
        SessionState::Working => "working",
        SessionState::Ended => "ended",
        SessionState::Failed => "failed",
    }
}

/// `now`, `5 min`, `3 h`, `2 d`; empty for a time nobody can read.
pub fn age(rfc3339: &str, now: i64) -> String {
    let Ok(then) = glib::DateTime::from_iso8601(rfc3339, None) else { return String::new() };
    match (now - then.to_unix()).max(0) {
        0..60 => "now".into(),
        s @ 60..3600 => format!("{} min", s / 60),
        s @ 3600..86_400 => format!("{} h", s / 3600),
        s => format!("{} d", s / 86_400),
    }
}

/// Bring the waiting approvals up to date. The feed's own events count too, and
/// each may come twice.
pub fn track(pending: &mut Vec<ApprovalInfo>, event: &Event) {
    let (asked, answered) = match event {
        Event::ApprovalRequested { approval } => (Some(approval), None),
        Event::ApprovalResolved { approval, .. } => (None, Some(*approval)),
        Event::Session { event, .. } => match &event.body {
            SessionEventBody::ApprovalRequested { approval } => (Some(&**approval), None),
            SessionEventBody::ApprovalResolved { approval_id, .. } => (None, Some(*approval_id)),
            _ => return,
        },
        _ => return,
    };
    if let Some(asked) = asked.filter(|a| !pending.iter().any(|p| p.id == a.id)) {
        pending.push(asked.clone());
    }
    pending.retain(|p| Some(p.id) != answered);
}

/// What is open in the window, for the agent.
pub fn open_state(s: &AppState) -> OpenState {
    let object = s.open_uuid().and_then(|u| s.object(u)).map(|o| OpenRef {
        uuid: o.uuid.clone(),
        title: o.title.clone(),
        object_type: serde_json::to_value(o.object_type)
            .ok()
            .and_then(|v| v.as_str().map(Into::into))
            .unwrap_or_else(|| "Note".into()),
        temporary: s.temporary.iter().any(|t| t.uuid == o.uuid),
    });
    let view = match &s.active_view {
        Some(id) => s.views.iter().find(|v| v.uuid == *id),
        None => s.views.iter().find(|v| v.default),
    };
    let view = view.map(|v| OpenRef {
        uuid: v.uuid.clone(),
        title: v.title.clone(),
        object_type: "View".into(),
        temporary: false,
    });
    OpenState { object, view }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::feed::tests::{approval, log};
    use cerbo_core::object::{ObjectEntry, ObjectType};
    use cerbo_core::rpc::{AgentKind, ApprovalOutcome};
    use cerbo_ui::{Shown, Viewer};
    use serde_json::json;

    fn session(id: &str, state: SessionState) -> SessionInfo {
        SessionInfo {
            id: id.into(),
            vault: "v1".into(),
            agent: AgentKind::Opencode,
            title: id.into(),
            state,
            created_at: String::new(),
            updated_at: String::new(),
            resumable: true,
            sandboxed: true,
            warning: None,
            choices: vec![],
        }
    }

    #[test]
    fn a_vault_opens_with_its_newest_live_session() {
        use SessionState::*;
        let all = [session("c", Ended), session("b", Idle), session("a", Working)];
        assert_eq!(pick(&all), Some("b".into()));
        assert_eq!(pick(&[session("c", Failed)]), None);
        assert_eq!(state(Some(Ended), Some(Working)), Some(Ended));
        assert_eq!(state(Some(Idle), Some(Working)), Some(Working));
        assert_eq!(state(Some(Starting), None), Some(Starting));
    }

    #[test]
    fn a_start_is_awaited_for_a_minute_and_each_end_has_its_words() {
        use SessionState::*;
        let of = |state, seconds| start(Some(state), Duration::from_secs(seconds));
        assert_eq!(of(Starting, 60), Start::Waiting);
        assert_eq!(of(Starting, 61), Start::Problem("the agent did not start in time"));
        assert_eq!(of(Failed, 1), Start::Problem("the agent failed to start"));
        assert_eq!(of(Ended, 1), Start::Problem("the session ended"));
        assert_eq!(of(Idle, 137), Start::Ready);
        assert_eq!(of(Working, 1), Start::Ready);
        assert_eq!(start(None, Duration::ZERO), Start::Ready);
    }

    #[test]
    fn ages_are_short() {
        let now = glib::DateTime::from_iso8601("2026-11-18T12:00:00Z", None).unwrap().to_unix();
        let of = |t: &str| age(t, now);
        assert_eq!(of("2026-11-18T11:59:50Z"), "now");
        assert_eq!(of("2026-11-18T11:55:00.137Z"), "5 min");
        assert_eq!(of("2026-11-18T10:00:00+01:00"), "3 h");
        assert_eq!(of("2026-11-16T12:00:00Z"), "2 d");
        assert_eq!(of("garbage"), "");
    }

    #[test]
    fn approvals_wait_once_until_they_are_answered() {
        let in_feed =
            |body| Event::Session { vault: "v1".into(), session: "s".into(), event: log(json!([body])).remove(0) };
        let mut pending = Vec::new();
        let asked = in_feed(json!({"type": "approval_requested", "approval": approval(137)}));
        track(&mut pending, &asked);
        let again = Event::ApprovalRequested { approval: pending[0].clone() };
        track(&mut pending, &again);
        track(&mut pending, &in_feed(json!({"type": "agent_text", "text": "hi"})));
        track(&mut pending, &Event::Resync);
        assert_eq!(pending.iter().map(|a| a.id).collect::<Vec<_>>(), [137]);
        let outcome = ApprovalOutcome::Approved;
        track(&mut pending, &Event::ApprovalResolved { vault: "v1".into(), approval: 137, outcome });
        assert!(pending.is_empty());
        track(&mut pending, &asked);
        track(&mut pending, &in_feed(json!({"type": "approval_resolved", "approval_id": 137, "outcome": "timed_out"})));
        assert!(pending.is_empty());
    }

    #[test]
    fn the_agent_is_told_what_is_open() {
        let entry = |uuid: &str, title: &str, object_type| ObjectEntry {
            uuid: uuid.into(),
            title: title.into(),
            object_type,
            virtual_path: None,
            has_page: object_type == ObjectType::Note,
            file: None,
        };
        let shown = |uuid: &str, viewer| Some(Shown { uuid: uuid.into(), viewer, temporary: false, edit_title: false });
        let mut s = AppState {
            objects: vec![entry("p1", "Index", ObjectType::Note), entry("d1", "Books", ObjectType::Database)],
            shown: shown("p1", None),
            ..Default::default()
        };
        let object = |s: &AppState| open_state(s).object.map(|o| (o.title, o.object_type, o.temporary));
        assert_eq!(object(&s), Some(("Index".into(), "Note".into(), false)));
        s.shown = shown("d1", Some(Viewer::Database));
        assert_eq!(object(&s), Some(("Books".into(), "Database".into(), false)));
        s.temporary = vec![entry("t1", "Draft", ObjectType::Note)];
        s.shown = shown("t1", None);
        assert_eq!(object(&s), Some(("Draft".into(), "Note".into(), true)));
        s.shown = shown("gone", None);
        assert_eq!(open_state(&s), OpenState::default());
    }
}
