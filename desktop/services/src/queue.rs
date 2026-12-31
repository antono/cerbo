//! One writer thread for everything that changes a vault. Saves of a page
//! then land in the order they were made, and a rename never overtakes the
//! save before it.

use std::sync::mpsc::{Sender, channel};

type Job = Box<dyn FnOnce() + Send>;

pub(crate) struct WriteQueue {
    jobs: Sender<Job>,
}

impl WriteQueue {
    pub fn start() -> Self {
        let (jobs, inbox) = channel::<Job>();
        std::thread::Builder::new()
            .name("cerbo-writes".into())
            .spawn(move || {
                for job in inbox {
                    // A panicking `done` must not end every later save.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
            })
            .expect("start the writer thread");
        Self { jobs }
    }

    pub fn push(&self, job: Job) {
        // The thread lives as long as this sender.
        let _ = self.jobs.send(job);
    }

    pub fn flush(&self) {
        let (tx, rx) = channel();
        self.push(Box::new(move || {
            let _ = tx.send(());
        }));
        let _ = rx.recv();
    }
}
