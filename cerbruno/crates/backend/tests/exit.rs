//! The process can end while a job runs.

use std::process::Command;

use cerbo_core::semantic::{IndexOptions, SemanticIndex};
use cerbruno_backend::{Lane, VaultSession};
use cerbruno_testkit::TestHome;

const INNER: &str = "CERBRUNO_TEST_EXIT";

/// Runs itself again, because the crash would be in the end of the process.
#[test]
fn an_index_that_is_being_made_does_not_crash_the_exit() {
    if std::env::var_os(INNER).is_some() {
        return leave_while_indexing();
    }
    for _ in 0..5 {
        let mut again = Command::new(std::env::current_exe().unwrap());
        let status = again
            .args([
                "--exact",
                "an_index_that_is_being_made_does_not_crash_the_exit",
            ])
            .env(INNER, "1")
            .status()
            .unwrap();
        assert!(status.success(), "{status}");
    }
}

fn leave_while_indexing() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Page", "one");
    let backend = home.backend();
    let session: VaultSession = backend.open(vault.entry()).unwrap();
    let (started, wait) = std::sync::mpsc::channel();
    backend.run(Lane::Index, move |_| {
        let ctx = session.index_ctx();
        loop {
            SemanticIndex::open(&ctx, IndexOptions::default()).ok();
            started.send(()).ok();
        }
    });
    wait.recv().unwrap();
}
