//! Git of a vault: commit, sync, conflicts, history, sign-in and the commit
//! at quit. The daemon and the repositories are real and local.

#[path = "git/access.rs"]
mod access;
#[path = "git/commit.rs"]
mod commit;
#[path = "git/conflicts.rs"]
mod conflicts;
#[path = "git/history.rs"]
mod history;
#[path = "git/kit.rs"]
mod kit;
#[path = "git/quit.rs"]
mod quit;
#[path = "git/sync.rs"]
mod sync;
