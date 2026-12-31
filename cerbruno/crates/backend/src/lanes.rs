//! The threads that work for the window.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, Weak};

use cerbo_core::guide;

use crate::{Backend, Inner, Notice, lock};

/// Where a job runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    /// One thread: every read and write of the vault, in the order asked.
    Files,
    /// One thread: SPARQL, links, search, embeddings.
    Index,
    /// Up to four threads: short calls to the daemon.
    Daemon,
    /// A thread per job: clone, import, sizes, HTTP, long calls to the daemon.
    Free,
}

const DAEMON_THREADS: usize = 4;

pub(crate) type Job = Box<dyn FnOnce(&Backend) + Send>;

pub(crate) struct Lanes {
    files: Sender<Job>,
    index: Sender<Job>,
    daemon: Sender<Job>,
}

impl Lanes {
    pub fn start(backend: Weak<Inner>) -> Lanes {
        Lanes {
            files: threads(&backend, Lane::Files, 1),
            index: threads(&backend, Lane::Index, 1),
            daemon: threads(&backend, Lane::Daemon, DAEMON_THREADS),
        }
    }

    pub fn run(&self, backend: &Backend, lane: Lane, job: Job) {
        let queue = match lane {
            Lane::Files => &self.files,
            Lane::Index => &self.index,
            Lane::Daemon => &self.daemon,
            Lane::Free => {
                let backend = backend.clone();
                start_thread(lane, move || perform(&backend, lane, job));
                return;
            }
        };
        // The threads end only when this sender is dropped.
        queue.send(job).ok();
    }
}

/// End the process without the destructors of RocksDB: a job may still be inside
/// it and would crash. Those run first that were registered last, so call this
/// at the very end.
pub fn skip_destructors() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        use std::ffi::{c_int, c_void};
        unsafe extern "C" {
            safe fn on_exit(run: extern "C" fn(c_int, *mut c_void), arg: *mut c_void) -> c_int;
            safe fn _exit(status: c_int) -> !;
        }
        extern "C" fn end(status: c_int, _: *mut c_void) {
            _exit(status)
        }
        on_exit(end, std::ptr::null_mut());
    }
}

fn threads(backend: &Weak<Inner>, lane: Lane, count: usize) -> Sender<Job> {
    let (queue, jobs) = channel::<Job>();
    let jobs = Arc::new(Mutex::new(jobs));
    for _ in 0..count {
        let (jobs, backend) = (jobs.clone(), backend.clone());
        start_thread(lane, move || {
            while let Some(job) = next(&jobs) {
                // A strong reference would keep the backend, and with it this
                // thread's own queue, alive for ever.
                let Some(backend) = backend.upgrade().map(Backend) else {
                    return;
                };
                perform(&backend, lane, job);
            }
        });
    }
    queue
}

fn next(jobs: &Mutex<Receiver<Job>>) -> Option<Job> {
    lock(jobs).recv().ok()
}

fn start_thread(lane: Lane, run: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name(format!("{lane:?}").to_lowercase())
        .spawn(run)
        .expect("the system can start a thread");
}

fn perform(backend: &Backend, lane: Lane, job: Job) {
    // Only one job is lost to a panic, not the lane with all that follow.
    let run = || catch_unwind(AssertUnwindSafe(|| job(backend)));
    let result = if lane == Lane::Files {
        let (result, warnings) = guide::collecting_warnings(run);
        if !warnings.is_empty() {
            backend.notify(Notice::Warnings(warnings));
        }
        result
    } else {
        run()
    };
    if let Err(panic) = result {
        backend.notify(Notice::JobFailed(reason(&*panic)));
    }
    backend.wake();
}

/// Run `work`, and answer with an error when it panics. For a job somebody
/// waits for, such as a save: a job that panics never answers otherwise.
pub fn no_panic<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|panic| Err(format!("Internal error: {}", reason(&*panic))))
}

fn reason(panic: &(dyn Any + Send)) -> String {
    panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("unknown reason")
        .to_owned()
}
