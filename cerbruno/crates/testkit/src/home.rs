//! The folders and settings of one test, away from the person's own.

use std::ffi::OsString;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cerbo_core::context::CoreContext;
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::launch::DAEMON_BIN_ENV;
use cerbo_core::vault::{self, Vault};
use cerbo_core::{CerboContext, layout, vault_identity};
use cerbruno_backend::Backend;

use crate::daemon::Daemon;
use crate::{TestVault, agent, programs};

/// The home folder of a test, with Cerbo's config, cache and data in it.
/// At the end the daemon in it is stopped and the folder removed.
pub struct TestHome {
    dir: tempfile::TempDir,
    dirs: CerboContext,
    /// `CERBOID_BIN` as it was before the test.
    cerboid: Option<OsString>,
}

impl TestHome {
    /// Call it first in the test: it changes the environment.
    #[expect(clippy::new_without_default)] // It has an effect and can panic.
    pub fn new() -> TestHome {
        TestHome::with_env(&[])
    }

    /// [`TestHome::new`] with more variables, for the app and the daemon, such
    /// as `("CERBO_TEST_FETCH_INTERVAL_MS", "1000")`.
    pub fn with_env(more: &[(&str, &str)]) -> TestHome {
        static USED: AtomicBool = AtomicBool::new(false);
        assert!(
            !USED.swap(true, Ordering::SeqCst),
            "one TestHome per process: run the tests with `cargo nextest run`"
        );
        let cerboid = std::env::var_os(DAEMON_BIN_ENV);
        let dir = tempfile::Builder::new()
            .prefix("cerbruno-")
            .tempdir()
            .expect("a temporary folder");
        // SAFETY: the test starts with this, before it has other threads.
        unsafe { set_environment(dir.path(), more) };
        let dirs = CoreContext::new().expect("the folders just made").into();
        let home = TestHome { dir, dirs, cerboid };
        agent::write_none(&home);
        home
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Cerbo's own config and cache folders.
    pub fn dirs(&self) -> &CerboContext {
        &self.dirs
    }

    pub fn backend(&self) -> Backend {
        Backend::start(self.dirs.clone())
    }

    /// Put `cerboid` where the app looks for it, without starting it.
    pub fn install_daemon(&self) {
        let link = self.path().join("cerboid");
        if !link.exists() {
            let program =
                programs::of_main_workspace("cerboid", DAEMON_BIN_ENV, self.cerboid.clone());
            std::os::unix::fs::symlink(program, link).expect("a new link");
        }
    }

    pub(crate) fn has_daemon(&self) -> bool {
        self.path().join("cerboid").exists()
    }

    /// Start the daemon of this home, or find the one that runs already.
    pub fn daemon(&self) -> Daemon {
        self.install_daemon();
        let daemon = self.daemon_if_any();
        daemon.start(&self.path().join("cerboid"));
        daemon
    }

    /// The daemon of this home, whether it runs or not: the app may start it.
    pub fn daemon_if_any(&self) -> Daemon {
        Daemon::new(
            DaemonPaths::for_user(&self.dirs.cache_dir),
            self.path().join("cerboid.log"),
        )
    }

    /// Give Cerbo a commit author in its own settings.
    pub fn git_identity(&self) {
        let text = "[user]\nname = \"Test Person\"\nemail = \"person@example.com\"\n";
        std::fs::write(self.dirs.config_dir.join("git.toml"), text).expect("a new file");
    }

    /// A new registered vault. The first one is the active vault.
    pub fn vault(&self, name: &str) -> TestVault {
        self.vault_in(self.path(), name)
    }

    /// [`TestHome::vault`] as `<name>.cerbo` in `folder`, such as a long path.
    pub fn vault_in(&self, folder: &Path, name: &str) -> TestVault {
        std::fs::create_dir_all(folder).expect("a folder");
        let root = folder.join(format!("{name}.cerbo"));
        let (vault, _) =
            vault::vault_create(&self.dirs, &root, name.to_owned(), false).expect("a new vault");
        TestVault::new(vault, self.dirs.cache_dir.clone())
    }

    /// Take `vault` out of Cerbo's list. Its folder stays.
    pub fn unregister(&self, vault: &TestVault) {
        vault::vault_remove(&self.dirs, vault.entry().id.clone()).expect("a registered vault");
    }

    /// A registered vault in the folder `name`, which does not end in
    /// `.cerbo`, so it must be renamed before it opens.
    pub fn unsuffixed_vault(&self, name: &str) -> TestVault {
        let vault = self.vault(name);
        let folder = self.path().join("elsewhere").join(name);
        std::fs::create_dir_all(folder.parent().expect("it has one")).expect("a folder");
        std::fs::rename(vault.path(), &folder).expect("a moved vault");
        self.register_at(vault, folder)
    }

    /// A registered vault in the layout from before 5 December 2026, with the
    /// page "Index", so it must be migrated before it opens.
    pub fn old_layout_vault(&self, name: &str) -> TestVault {
        let vault = self.vault(name);
        vault.page("Index", "# Index\n");
        let old = self.path().join("old").join(format!("{name}.cerbo"));
        std::fs::create_dir_all(old.join(".cerbo")).expect("a folder");
        std::fs::rename(
            layout::objects_dir(vault.path()),
            old.join(".cerbo/objects"),
        )
        .expect("moved objects");
        std::fs::remove_dir_all(vault.path()).expect("the rest of the new layout");
        let id = format!("id = \"{}\"\n", vault.entry().id);
        std::fs::write(old.join(".cerbo/vault.toml"), id).expect("a new file");
        std::fs::write(old.join(".gitignore"), "/cerbo/\n/.cerbo/trash/\n").expect("a new file");
        self.register_at(vault, old)
    }

    /// A registered vault that is an empty submodule: a project was cloned
    /// without `--recursive`, so the notes in it must be fetched first.
    pub fn unfetched_vault(&self, name: &str) -> TestVault {
        let vault = self.vault(name);
        vault.page("Index", "# Index\n");
        vault.git_init();
        let notes = self.git_remote(&vault);

        let project = self.path().join("project");
        std::fs::create_dir(&project).expect("a new folder");
        std::fs::write(project.join("main.rs"), "fn main() {}\n").expect("a new file");
        crate::git::git(&project, &["init", "--quiet", "--initial-branch=main"]);
        // Git allows a submodule in a local folder only when told so.
        let add = [
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
        ];
        crate::git::git(&project, &[&add[..], &[notes.url(), "notes"]].concat());
        crate::git::git(&project, &["add", "--all"]);
        crate::git::git(
            &project,
            &["commit", "--quiet", "--message=Start the project"],
        );
        let clone = ["clone", "--quiet", "project", "checkout"];
        crate::git::git(self.path(), &clone);

        std::fs::remove_dir_all(vault.path()).expect("the source is on the remote");
        self.register_at(vault, self.path().join("checkout/notes"))
    }

    /// Say in Cerbo's list that `vault` is in the folder `path` now.
    fn register_at(&self, vault: TestVault, path: PathBuf) -> TestVault {
        let entry = Vault {
            path,
            ..vault.entry().clone()
        };
        let mut list = vault::load_vaults(&self.dirs).expect("the list of vaults");
        for known in &mut list.vaults {
            if known.id == entry.id {
                *known = entry.clone();
            }
        }
        vault::save_vaults(&self.dirs, &list).expect("the list of vaults");
        TestVault::new(entry, self.dirs.cache_dir.clone())
    }

    /// A folder that looks like a vault from another computer: not in Cerbo's
    /// list, with an id of its own.
    pub fn unregistered_vault(&self, name: &str) -> TestVault {
        let vault = self.vault(name);
        self.unregister(&vault);
        debug_assert!(vault_identity::read(vault.path()).is_ok_and(|id| id.is_some()));
        vault
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        self.daemon_if_any().stop();
        // The app of the test may still index, and write into the folder while
        // it is removed.
        for _ in 0..100 {
            if std::fs::remove_dir_all(self.path()).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // The process ends soon, and the thread that indexes with it.
        cerbruno_backend::skip_destructors();
    }
}

/// Point everything Cerbo reads from the environment into `dir`.
///
/// # Safety
/// No other thread may read or write the environment meanwhile.
unsafe fn set_environment(dir: &Path, more: &[(&str, &str)]) {
    let set = |name: &str, value: &std::ffi::OsStr| unsafe { std::env::set_var(name, value) };
    for (variable, folder) in [
        ("HOME", "home"),
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_STATE_HOME", "state"),
        ("XDG_RUNTIME_DIR", "run"),
        ("CERBO_SSH_DIR", "ssh"),
        ("CLAUDE_CONFIG_DIR", "claude"),
        ("CODEX_HOME", "codex"),
    ] {
        let path = dir.join(folder);
        // The runtime and SSH folders must be the owner's alone.
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .expect("a new folder");
        set(variable, path.as_os_str());
    }
    let config = dir.join("config/cerbo");
    std::fs::create_dir(config).expect("a new folder");

    // Nothing is there until `install_daemon`, so the app can never find
    // the `cerboid` of the person.
    set(DAEMON_BIN_ENV, dir.join("cerboid").as_os_str());
    // Nor their key ring and notifications; see `TestHome::desktop`.
    let bus = format!("unix:path={}", dir.join("run/bus").display());
    set("DBUS_SESSION_BUS_ADDRESS", bus.as_ref());
    let secrets = dir.join("credentials.json");
    set("CERBO_TEST_CREDENTIAL_FILE", secrets.as_os_str());
    set("CERBO_TEST_MOCK_EMBEDDER", "1".as_ref());

    let foreign = |name: &str| {
        // A git hook that runs the tests sets GIT_DIR to its own repository.
        name.starts_with("GIT_")
            // A server of the test is never behind a proxy.
            || name.to_lowercase().ends_with("_proxy")
            || [
                "SSH_AUTH_SOCK",
                "WAYLAND_DISPLAY",
                "DISPLAY",
                "CERBO_SOCKET",
                "CERBO_GIT_USERNAME",
                "CERBO_GIT_TOKEN",
                "AGILO_CONFIG",
                "OPENCODE_CONFIG",
            ]
            .contains(&name)
    };
    let names: Vec<_> = std::env::vars_os()
        .filter_map(|(n, _)| n.into_string().ok())
        .collect();
    for name in names.iter().filter(|n| foreign(n)) {
        unsafe { std::env::remove_var(name) };
    }
    set("GIT_CONFIG_NOSYSTEM", "1".as_ref());
    for (name, value) in more {
        set(name, value.as_ref());
    }
}
