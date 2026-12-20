//! How far a clone got (spec `vault-git`, "Clone progress", design D1).
//!
//! ```text
//! Connecting ─► Receiving ─► Resolving ─► CheckingOut ─► Downloading ─► Registering
//! (no total)    objects      deltas       files          attachments    (no total)
//! ```
//!
//! [`ProgressSink`] receives every update unthrottled; a caller that shows
//! them throttles on its side.

use std::sync::Arc;

/// The stage a clone is in, in the order a clone passes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CloneStage {
    /// The remote is contacted; it has not yet said how much it sends.
    Connecting,
    /// Objects come in: `done` of `total` objects, `bytes` received.
    Receiving,
    /// Deltas are resolved: `done` of `total` deltas.
    Resolving,
    /// Files are written: `done` of `total` files.
    CheckingOut,
    /// Attachments' bytes come from LFS: `done` of `total` attachments,
    /// `bytes` of them.
    Downloading,
    /// The vault is added to the vault list.
    Registering,
}

/// One progress update.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CloneProgress {
    pub stage: CloneStage,
    pub done: u64,
    /// Unknown (a spinner) until the step says it.
    pub total: Option<u64>,
    pub bytes: Option<u64>,
}

impl CloneProgress {
    /// A stage whose total is not known.
    pub fn stage(stage: CloneStage) -> CloneProgress {
        CloneProgress { stage, done: 0, total: None, bytes: None }
    }
}

/// Where a clone sends its progress.
#[derive(Clone)]
pub struct ProgressSink(Arc<dyn Fn(CloneProgress) + Send + Sync>);

impl ProgressSink {
    pub fn new(f: impl Fn(CloneProgress) + Send + Sync + 'static) -> ProgressSink {
        ProgressSink(Arc::new(f))
    }

    pub fn send(&self, progress: CloneProgress) {
        (self.0)(progress)
    }
}

impl std::fmt::Debug for ProgressSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProgressSink")
    }
}

/// Send to an optional sink.
pub(crate) fn report(sink: Option<&ProgressSink>, progress: CloneProgress) {
    if let Some(sink) = sink {
        sink.send(progress);
    }
}

/// The update for a libgit2 transfer callback: receiving until every object
/// is in, then resolving deltas; connecting while the remote has not said a
/// total.
pub(crate) fn from_transfer(p: &git2::Progress<'_>) -> CloneProgress {
    let total = p.total_objects() as u64;
    if total == 0 {
        return CloneProgress { bytes: Some(p.received_bytes() as u64), ..CloneProgress::stage(CloneStage::Connecting) };
    }
    if p.received_objects() < p.total_objects() || p.total_deltas() == 0 {
        return CloneProgress {
            stage: CloneStage::Receiving,
            done: p.received_objects() as u64,
            total: Some(total),
            bytes: Some(p.received_bytes() as u64),
        };
    }
    CloneProgress {
        stage: CloneStage::Resolving,
        done: p.indexed_deltas() as u64,
        total: Some(p.total_deltas() as u64),
        bytes: None,
    }
}

/// The update for a libgit2 checkout callback.
pub(crate) fn from_checkout(done: usize, total: usize) -> CloneProgress {
    CloneProgress {
        stage: CloneStage::CheckingOut,
        done: done as u64,
        total: (total > 0).then_some(total as u64),
        bytes: None,
    }
}
