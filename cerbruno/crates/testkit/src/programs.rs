//! Programs a test starts, and where the ones of the main workspace are.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const BUILD: &str = "cargo build --locked --manifest-path ../Cargo.toml --target-dir target/daemon \
     -p cerboid -p cerbo --bins --features cerbo-core/test-utils";

/// The program `name` of the main workspace: `given`, the value of `variable`,
/// or the one built with [`BUILD`].
pub fn of_main_workspace(name: &str, variable: &str, given: Option<OsString>) -> PathBuf {
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/daemon/debug");
    let path = given.map_or_else(|| built.join(name), PathBuf::from);
    path.canonicalize().unwrap_or_else(|e| {
        panic!(
            "this test needs `{name}`, and {} cannot be used ({e}). Set {variable} to the \
             program, or build it in the dev shell, inside cerbruno/:\n    {BUILD}",
            path.display()
        )
    })
}

/// A program of the dev shell. Looked up here because `sshd` must be started
/// by its full path.
pub fn on_path(name: &str) -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
        .unwrap_or_else(|| panic!("this test needs `{name}` on PATH: run it in the dev shell"))
}

/// Run `command` to its end; returns what it printed.
pub fn run(command: &mut Command) -> String {
    let out = command
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{command:?}: {errors}");
    String::from_utf8(out.stdout).expect("text")
}

/// Start `command`. It is killed when the thread of the test ends, also when
/// the test itself is killed and cannot clean up.
pub fn start(command: &mut Command) -> Child {
    // SAFETY: prctl is a plain system call, allowed between fork and exec.
    unsafe {
        command.pre_exec(
            || match libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) {
                0 => Ok(()),
                _ => Err(std::io::Error::last_os_error()),
            },
        )
    };
    command
        .stdin(Stdio::null())
        .spawn()
        .unwrap_or_else(|e| panic!("{command:?}: {e}"))
}

/// A helper program that lives as long as this value.
pub struct Helper(pub Child);

impl Drop for Helper {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}
