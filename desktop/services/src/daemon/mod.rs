//! `cerboid` and git: the connection, agents, approvals, commits, sync.

mod agent_settings;
mod agents;
mod approvals;
mod clone;
mod clone_progress;
mod credentials;
mod draft;
mod git;
mod git_types;
mod link;
mod remote_changes;

pub use agent_settings::{AgiloChange, HostPathAdded};
pub use agents::{OutgoingMessage, pasted_picture};
pub use clone::{CloneAnswer, CloneRequest};
pub use credentials::{GitIdentity, LogoutReport};
pub use git::CODE_COMMIT_UNKNOWN;
pub use git_types::*;
pub use link::{ConnectionState, ConnectionStatus};

use crate::{ServiceResult, Services};
use cerbo_core::CerboContext;
use std::sync::Arc;

/// What this half keeps between calls.
pub(crate) struct State {
    link: link::DaemonLink,
}

impl State {
    pub fn new(ctx: &CerboContext) -> ServiceResult<Self> {
        Ok(Self { link: link::DaemonLink::for_context(ctx) })
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.link.stop();
    }
}

/// Start this half's threads. They hold a `Weak<Services>`, not an `Arc`.
pub(crate) fn start(services: &Arc<Services>) -> ServiceResult<()> {
    link::start(services)
}

impl Services {
    pub(crate) fn daemon_stop(&self) {
        self.daemon.link.stop();
    }
}
