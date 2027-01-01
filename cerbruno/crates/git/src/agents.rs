//! Asking an agent of the vault to do something. The sessions themselves are
//! shown by the Agent tab.

use std::time::{Duration, Instant};

use cerbo_core::rpc::{AgentInfo, AgentKind, Call, PageRef, SessionInfo, SessionState};
use cerbruno_backend::Backend;

/// How long an agent may take to start.
const START: Duration = Duration::from_secs(60);

/// The agent to use when no session is open.
pub fn available(b: &Backend) -> Option<AgentKind> {
    let agents = b.daemon().call(Call::AgentList {}).ok()?;
    let agents: Vec<AgentInfo> = serde_json::from_value(agents).ok()?;
    agents.into_iter().find(|a| a.available).map(|a| a.agent)
}

fn sessions(b: &Backend, vault: &str) -> Result<Vec<SessionInfo>, String> {
    let vault = Some(vault.to_owned());
    let list = b.daemon().call(Call::SessionList { vault });
    serde_json::from_value(list.map_err(|e| e.message)?).map_err(|e| e.to_string())
}

/// Send `text` to the newest session that listens, or to a new one. For the
/// `Free` lane.
pub fn send(b: &Backend, vault: &str, text: String, context: Vec<PageRef>) -> Result<(), String> {
    let idle = |s: &SessionInfo| s.state == SessionState::Idle;
    let session = match sessions(b, vault)?.into_iter().find(idle) {
        Some(session) => session.id,
        None => start(b, vault)?,
    };
    let call = Call::SessionSend {
        session,
        text,
        context,
        open: None,
        attachments: Vec::new(),
    };
    b.daemon().call(call).map(drop).map_err(|e| e.message)
}

fn start(b: &Backend, vault: &str) -> Result<String, String> {
    let agent = available(b).ok_or("No agent is available.")?;
    let call = Call::SessionCreate {
        vault: vault.to_owned(),
        agent,
        resume_from: None,
        ephemeral: false,
        text_only: false,
    };
    let made = b.daemon().call(call).map_err(|e| e.message)?;
    let made: SessionInfo = serde_json::from_value(made).map_err(|e| e.to_string())?;
    let until = Instant::now() + START;
    loop {
        let state = sessions(b, vault)?
            .into_iter()
            .find(|s| s.id == made.id)
            .map(|s| s.state);
        match state {
            Some(SessionState::Idle) => return Ok(made.id),
            Some(SessionState::Starting) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Some(SessionState::Starting) => return Err("the agent did not start in time".into()),
            _ => return Err("the agent failed to start".into()),
        }
    }
}
