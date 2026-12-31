//! The agents by name, and what the tab shows as a whole.

use cerbo_core::rpc::{AgentInfo, AgentKind, SessionInfo, SessionState};
use cerbruno_shell::{Badge, BadgeKind, DotColor, LinkStatus};
use chrono::{DateTime, Utc};

pub fn label(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Opencode => "OpenCode",
        AgentKind::Claude => "Claude Agent",
        AgentKind::Agilo => "Agilo",
        AgentKind::Codex => "Codex",
        AgentKind::Antigravity => "Antigravity",
    }
}

/// The program the daemon looks for.
pub fn command(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Opencode => "opencode",
        AgentKind::Claude => "claude-agent-acp",
        AgentKind::Agilo => "cerbo-agilo",
        AgentKind::Codex => "codex-acp",
        AgentKind::Antigravity => "agy",
    }
}

/// How to sign in, in a terminal.
pub fn sign_in_hint(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Opencode => "opencode auth login",
        AgentKind::Claude => "claude, then /login",
        AgentKind::Agilo => "cerbo agent agilo",
        AgentKind::Codex => "codex login",
        AgentKind::Antigravity => "agy",
    }
}

/// The agent of a new session: the chosen one if it is there, else the first.
pub fn pick(agents: &[AgentInfo], chosen: Option<AgentKind>) -> Option<&AgentInfo> {
    let mut there = agents.iter().filter(|a| a.available);
    there
        .clone()
        .find(|a| Some(a.agent) == chosen)
        .or_else(|| there.next())
}

/// What fills the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Connecting,
    Unreachable,
    NoAgent,
    SignedOut(AgentKind),
    Chat,
}

/// `agents` is `None` until the daemon told them.
pub fn screen(
    link: &LinkStatus,
    agents: Option<&[AgentInfo]>,
    chosen: Option<AgentKind>,
) -> Screen {
    let agents = match (link, agents) {
        (LinkStatus::Unavailable(_), _) => return Screen::Unreachable,
        (LinkStatus::Connecting, _) | (_, None) => return Screen::Connecting,
        (LinkStatus::Connected { .. }, Some(agents)) => agents,
    };
    match pick(agents, chosen) {
        None => Screen::NoAgent,
        Some(agent) if agent.logged_in == Some(false) => Screen::SignedOut(agent.agent),
        Some(_) => Screen::Chat,
    }
}

/// The mark on the icon of the tab. An approval outranks everything but a lost
/// daemon.
pub fn badge(link: &LinkStatus, approvals: usize, state: Option<SessionState>) -> Badge {
    let (color, label) = if !matches!(link, LinkStatus::Connected { .. }) {
        (DotColor::Off, "Agent not connected")
    } else if approvals > 0 {
        (DotColor::Attention, "Agent waiting for approval")
    } else if matches!(state, Some(SessionState::Working | SessionState::Starting)) {
        (DotColor::Busy, "Agent working")
    } else {
        (DotColor::Good, "Agent connected")
    };
    Badge {
        kind: BadgeKind::Dot(color),
        label: label.to_owned(),
    }
}

/// Whether the agent of a session still runs.
pub fn is_live(state: SessionState) -> bool {
    match state {
        SessionState::Starting | SessionState::Idle | SessionState::Working => true,
        SessionState::Ended | SessionState::Failed => false,
    }
}

pub fn state_word(state: SessionState) -> &'static str {
    match state {
        SessionState::Starting => "starting",
        SessionState::Idle => "idle",
        SessionState::Working => "working",
        SessionState::Ended => "ended",
        SessionState::Failed => "failed",
    }
}

/// The newest session that still runs. The daemon lists the newest first.
pub fn newest_live(sessions: &[SessionInfo]) -> Option<&SessionInfo> {
    sessions.iter().find(|s| is_live(s.state))
}

/// "now", "5 min", "3 h" or "2 d"; nothing for a time that cannot be read.
pub fn age(time: &str, now: DateTime<Utc>) -> String {
    let Ok(time) = DateTime::parse_from_rfc3339(time) else {
        return String::new();
    };
    let passed = now.signed_duration_since(time);
    match (passed.num_minutes(), passed.num_hours(), passed.num_days()) {
        (..=0, ..) => "now".to_owned(),
        (minutes, 0, _) => format!("{minutes} min"),
        (_, hours, 0) => format!("{hours} h"),
        (.., days) => format!("{days} d"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(agent: AgentKind, available: bool, logged_in: Option<bool>) -> AgentInfo {
        AgentInfo {
            agent,
            available,
            reason: None,
            path: None,
            version: None,
            logged_in,
        }
    }

    fn agents() -> Vec<AgentInfo> {
        vec![
            agent(AgentKind::Opencode, true, Some(true)),
            agent(AgentKind::Claude, false, None),
            agent(AgentKind::Agilo, true, Some(false)),
            agent(AgentKind::Codex, true, None),
        ]
    }

    fn connected() -> LinkStatus {
        LinkStatus::Connected {
            version: "137".into(),
            note: None,
        }
    }

    #[test]
    fn the_chosen_agent_is_picked_if_it_is_there() {
        let agents = agents();
        let picked = |chosen| pick(&agents, chosen).map(|a| a.agent);
        assert_eq!(picked(Some(AgentKind::Codex)), Some(AgentKind::Codex));
        assert_eq!(picked(Some(AgentKind::Claude)), Some(AgentKind::Opencode));
        assert_eq!(picked(None), Some(AgentKind::Opencode));
        assert_eq!(pick(&agents[1..2], None), None);
    }

    #[test]
    fn the_first_thing_in_the_way_is_shown() {
        let agents = agents();
        let gone = LinkStatus::Unavailable("no".into());
        assert_eq!(screen(&gone, Some(&agents), None), Screen::Unreachable);
        assert_eq!(
            screen(&LinkStatus::Connecting, Some(&agents), None),
            Screen::Connecting
        );
        let with = |agents, chosen| screen(&connected(), agents, chosen);
        assert_eq!(with(None, None), Screen::Connecting);
        assert_eq!(with(Some(&agents[1..2]), None), Screen::NoAgent);
        let agilo = Some(AgentKind::Agilo);
        assert_eq!(
            with(Some(&agents), agilo),
            Screen::SignedOut(AgentKind::Agilo)
        );
        assert_eq!(with(Some(&agents), Some(AgentKind::Codex)), Screen::Chat);
    }

    #[test]
    fn the_mark_says_the_most_important_thing() {
        let label = |link: &LinkStatus, approvals, state| badge(link, approvals, state).label;
        let working = Some(SessionState::Working);
        let gone = LinkStatus::Connecting;
        assert_eq!(label(&gone, 1, working), "Agent not connected");
        let here = connected();
        assert_eq!(label(&here, 1, working), "Agent waiting for approval");
        assert_eq!(label(&here, 0, working), "Agent working");
        let starting = Some(SessionState::Starting);
        assert_eq!(label(&here, 0, starting), "Agent working");
        assert_eq!(label(&here, 0, None), "Agent connected");
    }

    #[test]
    fn ages_are_short() {
        let now = "2026-11-18T12:00:00Z".parse().expect("a time");
        assert_eq!(age("2026-11-18T11:59:50Z", now), "now");
        assert_eq!(age("2026-11-18T11:55:00Z", now), "5 min");
        assert_eq!(age("2026-11-18T09:00:00Z", now), "3 h");
        assert_eq!(age("2026-11-16T12:00:00Z", now), "2 d");
        assert_eq!(age("2026-11-18T12:01:00Z", now), "now");
        assert_eq!(age("garbage", now), "");
    }
}
