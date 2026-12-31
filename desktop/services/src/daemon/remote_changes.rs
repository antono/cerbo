//! News about commits on the remote. The notification itself is a
//! `GNotification`: `AppMsg::Notify` of `cerbo-ui`.

use crate::{ServiceResult, Services};

impl Services {
    /// Ask the daemon to look for remote changes now and then; they arrive as
    /// `AppEvent::FromDaemon`. Call it only once the window can show them: the
    /// daemon counts a change as announced when it was sent.
    pub fn watch_remote_changes(&self) -> ServiceResult<()> {
        self.daemon.link.show_remote_changes();
        Ok(())
    }
}
