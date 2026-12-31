//! What the tests of cerbruno share: a home of their own, vaults in it, the
//! programs and servers around them, and the app driven like a person drives
//! it, without a display.
//!
//! Folders are chosen by environment variables, which a whole process shares,
//! so every test needs a process of its own: run them with `cargo nextest`.
#![allow(clippy::disallowed_methods)] // Tests write files as another program would.

mod agent;
mod daemon;
mod desktop;
pub mod fixtures;
mod git;
mod home;
mod model;
pub mod parity;
mod programs;
mod ssh;
mod ui;
mod vault;

pub use daemon::Daemon;
pub use desktop::{Desktop, Notification};
pub use git::{Busy, GitRemote};
pub use home::TestHome;
pub use model::ModelServer;
pub use ssh::SshServer;
pub use ui::{Outside, Ui};
pub use vault::TestVault;
