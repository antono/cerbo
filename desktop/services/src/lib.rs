//! The native desktop's backend: everything `src-tauri` does behind its
//! commands, without Tauri and without GTK.
//!
//! - One [`Services`] per process, shared as `Arc<Services>`.
//! - Every method blocks. The interface calls them through `AreaCx::ask` and
//!   `AreaCx::write` of `cerbo-ui`, never on the GTK thread.
//! - News goes out through one [`EventSink`] as [`AppEvent`].
//! - Everything about a vault takes the vault's id, so a late answer or a late
//!   save can never land in the vault that is open by then.
//!
//! The work is in two halves with their own state, start and stop:
//! [`local`] reads and writes files, [`daemon`] talks to `cerboid` and git,
//! [`model`] holds the rules several areas share.

mod about;
mod context;
pub mod daemon;
mod error;
mod event;
pub mod local;
pub mod model;
mod queue;

pub use about::{AboutInfo, VERSION};
pub use error::{IndexError, ServiceError, ServiceResult};
pub use event::{AppEvent, EventSink};

use cerbo_core::CerboContext;
use std::sync::Arc;

pub struct Services {
    ctx: CerboContext,
    sink: EventSink,
    writes: queue::WriteQueue,
    pub(crate) local: local::State,
    pub(crate) daemon: daemon::State,
}

impl Services {
    /// Start with the user's own config and cache directories (XDG).
    pub fn start(sink: EventSink) -> ServiceResult<Arc<Self>> {
        let ctx = cerbo_core::context::CoreContext::new()?.into();
        Self::start_in(ctx, sink)
    }

    /// Start with the given config and cache directories (tests).
    pub fn start_in(ctx: CerboContext, sink: EventSink) -> ServiceResult<Arc<Self>> {
        context::prepare(&ctx)?;
        let services = Arc::new(Self {
            local: local::State::new(&ctx)?,
            daemon: daemon::State::new(&ctx)?,
            writes: queue::WriteQueue::start(),
            ctx,
            sink,
        });
        local::start(&services)?;
        daemon::start(&services)?;
        Ok(services)
    }

    /// Finish the queued writes, then stop both halves. Call it once, when
    /// the app quits; a queued write is never dropped.
    pub fn shutdown(&self) {
        self.flush_writes();
        self.daemon_stop();
        self.local_stop();
    }

    /// Tell the interface something. Callable from any thread.
    pub fn emit(&self, event: AppEvent) {
        (self.sink)(event);
    }

    /// Run `job` after every job queued before it, on the one writer thread.
    /// Returns at once, so jobs queued from the GTK thread run in the order
    /// the user made them. `done` runs on the writer thread.
    ///
    /// A job must call the plain methods of [`Services`], not queue and wait
    /// for another job: that would wait for itself.
    pub fn queue_write<T: Send + 'static>(
        self: &Arc<Self>,
        job: impl FnOnce(&Services) -> ServiceResult<T> + Send + 'static,
        done: impl FnOnce(ServiceResult<T>) + Send + 'static,
    ) {
        let services = Arc::clone(self);
        self.writes.push(Box::new(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&services)));
            done(
                result
                    .unwrap_or_else(|_| Err(ServiceError::failed("the change crashed; nothing is known to be saved"))),
            );
        }));
    }

    /// Wait until every write queued so far is done. Not from a queued job.
    pub fn flush_writes(&self) {
        self.writes.flush();
    }
}
