use crate::daemon::ConnectionStatus;
use crate::local::{ImportProgress, SemanticProgress};
use cerbo_core::git::CloneProgress;
use cerbo_core::rpc;
use std::sync::Arc;

/// Something the interface did not ask for. Sent from any thread through the
/// [`EventSink`]; `cerbo-ui` hands it to the areas on the GTK thread as
/// `News::Service`.
#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
    /// Objects of a vault were added, removed, renamed or moved: read the
    /// lists again. At most one per burst of file changes.
    ObjectsChanged { vault: String },
    /// An object's file changed on disk and it was not this app's own save:
    /// an open editor compares and may show the conflict bar.
    ObjectFileChanged { vault: String, uuid: String },
    /// The vault's index is ready (also after a rebuild): ask for links,
    /// similar notes and search again.
    IndexReady { vault: String },
    /// The vault's index could not be opened or built.
    IndexFailed { vault: String, message: String },
    /// Model download and embedding of a vault's pages.
    Semantic { vault: String, progress: SemanticProgress },
    /// A vault import moved on.
    Import(ImportProgress),
    /// The running clone moved on, at most every 100 ms.
    Clone(CloneProgress),
    /// Guide files whose Cerbo block could not be written; one toast each.
    GuideWarnings(Vec<String>),
    /// The connection to `cerboid` changed.
    Daemon(ConnectionStatus),
    /// Anything `cerboid` sent: sessions, approvals, temporary objects, page
    /// changes by agents, remote commits, sync conflicts.
    FromDaemon(rpc::Event),
    /// The operating system handed the app a `cerbo://` link.
    LinkArrived(String),
}

pub type EventSink = Arc<dyn Fn(AppEvent) + Send + Sync>;
