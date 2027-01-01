//! The `cerboid` of a test.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{Call, ClientKind, RpcError};
use serde_json::Value;

use crate::programs;

const STARTS_WITHIN: Duration = Duration::from_secs(15);
const STOPS_WITHIN: Duration = Duration::from_secs(5);
const ANSWERS_WITHIN: Duration = Duration::from_secs(30);

/// The daemon of a [`crate::TestHome`], running or not.
pub struct Daemon {
    paths: DaemonPaths,
    log: PathBuf,
}

impl Daemon {
    pub(crate) fn new(paths: DaemonPaths, log: PathBuf) -> Daemon {
        Daemon { paths, log }
    }

    pub fn is_running(&self) -> bool {
        self.paths.daemon_alive()
    }

    /// The process id of the running daemon.
    pub fn pid(&self) -> Option<u32> {
        self.is_running().then(|| self.paths.lock_pid()).flatten()
    }

    /// Ask as a client of a person asks, on a connection of its own.
    pub fn call(&self, call: Call) -> Result<Value, RpcError> {
        self.connect()
            .map_err(RpcError::failed)?
            .call_with_timeout(call, ANSWERS_WITHIN)
    }

    /// A connection, to follow events.
    pub fn connect(&self) -> Result<Client, String> {
        Client::connect(&self.paths.socket, ClientKind::App, Some("testkit"))
            .map_err(|e| e.to_string())
    }

    #[expect(clippy::zombie_processes)] // `stop` waits for it, by its number.
    pub(crate) fn start(&self, program: &Path) {
        if self.is_running() {
            return;
        }
        let log = std::fs::File::create(&self.log).expect("a log file");
        let mut child = programs::start(Command::new(program).stderr(log));
        let begin = Instant::now();
        while let Err(why) = self.connect() {
            let ended = child.try_wait().expect("a child of ours");
            assert!(
                ended.is_none() && begin.elapsed() < STARTS_WITHIN,
                "cerboid did not start ({why}). It said:\n{}",
                std::fs::read_to_string(&self.log).unwrap_or_default()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Stop the daemon, whoever started it, and wait until it is gone. The lock
    /// file in the test's own folder names it, so no other daemon can be meant.
    pub fn stop(&self) {
        for signal in [libc::SIGTERM, libc::SIGKILL] {
            let Some(pid) = self.pid().and_then(|pid| i32::try_from(pid).ok()) else {
                return;
            };
            // SAFETY: plain system calls. The process holds the lock, so the
            // number is still its own. It is a child of this process if the kit
            // or the app started it, and then stays until somebody asks.
            let gone = || unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) } != 0;
            unsafe { libc::kill(pid, signal) };
            let begin = Instant::now();
            while (self.is_running() || !gone()) && begin.elapsed() < STOPS_WITHIN {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}
