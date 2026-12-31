//! The agent programs, and what the panel shows as a whole.

use cerbo_core::rpc::{AgentInfo, AgentKind, SessionState};
use cerbo_services::daemon::ConnectionState;
use cerbo_ui::AgentBadge;

/// In the order they are offered.
pub const ALL: [AgentKind; 5] =
    [AgentKind::Opencode, AgentKind::Claude, AgentKind::Agilo, AgentKind::Codex, AgentKind::Antigravity];

pub fn label(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Opencode => "OpenCode",
        // The rules of its brand ask for this name, not the program's.
        AgentKind::Claude => "Claude Agent",
        AgentKind::Agilo => "Agilo",
        AgentKind::Codex => "Codex",
        AgentKind::Antigravity => "Antigravity",
    }
}

/// As settings files and widget names spell it.
pub fn id(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Opencode => "opencode",
        AgentKind::Claude => "claude",
        AgentKind::Agilo => "agilo",
        AgentKind::Codex => "codex",
        AgentKind::Antigravity => "antigravity",
    }
}

pub fn from_id(text: &str) -> Option<AgentKind> {
    ALL.into_iter().find(|a| id(*a) == text)
}

/// The command to install.
pub fn command(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Opencode => "opencode",
        AgentKind::Claude => "claude-agent-acp",
        AgentKind::Agilo => "cerbo-agilo",
        AgentKind::Codex => "codex-acp",
        AgentKind::Antigravity => "agy",
    }
}

pub fn sign_in(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Opencode => "opencode auth login",
        AgentKind::Claude => "claude, then /login",
        AgentKind::Agilo => "cerbo agent agilo",
        AgentKind::Codex => "codex login",
        AgentKind::Antigravity => "agy",
    }
}

/// The chosen agent if it can be used, else the first that can.
pub fn pick(agents: &[AgentInfo], chosen: Option<AgentKind>) -> Option<AgentKind> {
    let usable = || agents.iter().filter(|a| a.available).map(|a| a.agent);
    usable().find(|a| Some(*a) == chosen).or_else(|| usable().next())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Connecting,
    NoDaemon,
    NoAgent,
    SignedOut(AgentKind),
    Ready,
}

/// `agents`: `None` until the first answer.
pub fn view(connection: ConnectionState, agents: Option<&[AgentInfo]>, chosen: Option<AgentKind>) -> View {
    let agents = match (connection, agents) {
        (ConnectionState::Unavailable, _) => return View::NoDaemon,
        (ConnectionState::Connected, Some(agents)) => agents,
        _ => return View::Connecting,
    };
    let Some(agent) = pick(agents, chosen) else { return View::NoAgent };
    let signed_out = agents.iter().any(|a| a.agent == agent && a.logged_in == Some(false));
    if signed_out { View::SignedOut(agent) } else { View::Ready }
}

/// The dot on the tab: a waiting approval counts more than work.
pub fn badge(connection: ConnectionState, approvals: usize, state: Option<SessionState>) -> AgentBadge {
    match (connection, approvals, state) {
        (ConnectionState::Connected, 1.., _) => AgentBadge::WaitingForApproval,
        (ConnectionState::Connected, _, Some(SessionState::Working | SessionState::Starting)) => AgentBadge::Working,
        (ConnectionState::Connected, ..) => AgentBadge::Connected,
        _ => AgentBadge::Disconnected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ConnectionState::{Connected, Connecting, Unavailable};

    fn info(agent: AgentKind, available: bool, logged_in: Option<bool>) -> AgentInfo {
        AgentInfo { agent, available, reason: None, path: None, version: None, logged_in }
    }

    #[test]
    fn ids_are_those_of_the_protocol() {
        for agent in ALL {
            assert_eq!(serde_json::to_value(agent).unwrap(), id(agent));
            assert_eq!(from_id(id(agent)), Some(agent));
        }
    }

    #[test]
    fn the_chosen_agent_is_kept_while_it_can_be_used() {
        let both = [info(AgentKind::Opencode, true, None), info(AgentKind::Claude, true, None)];
        assert_eq!(pick(&both, Some(AgentKind::Claude)), Some(AgentKind::Claude));
        assert_eq!(pick(&both, Some(AgentKind::Codex)), Some(AgentKind::Opencode));
        assert_eq!(pick(&[info(AgentKind::Claude, false, None)], None), None);
    }

    #[test]
    fn the_panel_shows_what_is_missing() {
        let ready = [info(AgentKind::Opencode, true, None), info(AgentKind::Agilo, true, Some(false))];
        assert_eq!(view(Unavailable, None, None), View::NoDaemon);
        assert_eq!(view(Connecting, Some(&ready), None), View::Connecting);
        assert_eq!(view(Connected, None, None), View::Connecting);
        assert_eq!(view(Connected, Some(&[info(AgentKind::Codex, false, None)]), None), View::NoAgent);
        assert_eq!(view(Connected, Some(&ready), None), View::Ready, "unknown counts as signed in");
        assert_eq!(view(Connected, Some(&ready), Some(AgentKind::Agilo)), View::SignedOut(AgentKind::Agilo));
    }

    #[test]
    fn a_waiting_approval_is_told_before_work() {
        let working = Some(SessionState::Working);
        assert_eq!(badge(Unavailable, 2, working), AgentBadge::Disconnected);
        assert_eq!(badge(Connecting, 0, None), AgentBadge::Disconnected);
        assert_eq!(badge(Connected, 1, working), AgentBadge::WaitingForApproval);
        assert_eq!(badge(Connected, 0, working), AgentBadge::Working);
        assert_eq!(badge(Connected, 0, Some(SessionState::Idle)), AgentBadge::Connected);
        assert_eq!(badge(Connected, 0, None), AgentBadge::Connected);
    }
}
