//! A private machine: directories, a daemon, and `Services` connected to it.

use cerbo_core::CerboContext;
use cerbo_core::rpc::Event;
use cerbo_core::vault::Vault;
use cerbo_services::daemon::{ConnectionState, GitIdentity};
use cerbo_services::{AppEvent, Services};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, LazyLock, Mutex, Once};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(30);

/// The `cerboid` of this tree: `$CERBOID_BIN`, else cargo builds it into the
/// target directory the test itself is in.
pub static CERBOID: LazyLock<PathBuf> = LazyLock::new(|| {
    if let Some(given) = std::env::var_os("CERBOID_BIN") {
        return given.into();
    }
    let exe = std::env::current_exe().unwrap();
    let debug = exe.parent().and_then(Path::parent).unwrap();
    let built = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "--locked", "-p", "cerboid", "--bins"])
        .arg("--target-dir")
        .arg(debug.parent().unwrap())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .unwrap();
    assert!(built.success(), "cerboid does not build");
    debug.join("cerboid")
});

/// This process's own home, for what core reads from the environment. Every
/// test calls it first, so the others wait here while the environment changes.
pub fn private_home() -> &'static Path {
    static HOME: LazyLock<tempfile::TempDir> = LazyLock::new(|| tempfile::tempdir().unwrap());
    static SET: Once = Once::new();
    let home = HOME.path();
    SET.call_once(|| {
        LazyLock::force(&CERBOID);
        let dir = |name: &str| {
            let dir = home.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            dir.into_os_string()
        };
        let set = [
            ("HOME", dir("home")),
            ("XDG_CONFIG_HOME", dir("config")),
            ("XDG_CACHE_HOME", dir("cache")),
            ("XDG_DATA_HOME", dir("data")),
            ("XDG_STATE_HOME", dir("state")),
            ("XDG_RUNTIME_DIR", dir("run")),
            ("CLAUDE_CONFIG_DIR", dir("claude")),
            ("CERBO_SSH_DIR", dir("ssh")),
            ("CERBO_TEST_MOCK_EMBEDDER", "1".into()),
            ("CERBOID_BIN", CERBOID.clone().into()),
            // No secret service: the person's keyring is never asked.
            ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus".into()),
            ("GIT_CONFIG_GLOBAL", "/dev/null".into()),
            ("GIT_CONFIG_NOSYSTEM", "1".into()),
        ];
        // Safety: the other tests wait in `call_once`; no other thread runs.
        unsafe {
            set.into_iter().for_each(|(name, value)| std::env::set_var(name, value));
            for name in ["SSH_AUTH_SOCK", "CERBO_SSH_PASSPHRASE", "CERBO_GIT_USERNAME", "CERBO_GIT_TOKEN"] {
                std::env::remove_var(name);
            }
        }
    });
    home
}

pub struct Machine {
    pub services: Arc<Services>,
    events: Mutex<Receiver<AppEvent>>,
    daemon: Child,
    pub root: tempfile::TempDir,
}

impl Drop for Machine {
    fn drop(&mut self) {
        self.services.shutdown();
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// A machine before its daemon runs.
pub struct Setup {
    pub ctx: CerboContext,
    pub root: tempfile::TempDir,
}

impl Setup {
    pub fn new() -> Self {
        private_home();
        let root = tempfile::tempdir().unwrap();
        let ctx =
            CerboContext { config_dir: root.path().join("config/cerbo"), cache_dir: root.path().join("cache/cerbo") };
        for dir in [&ctx.config_dir, &ctx.cache_dir] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let storage = format!("vaults_dir = {:?}\n", root.path().join("storage"));
        std::fs::write(cerbo_core::storage::settings_path(&ctx.config_dir), storage).unwrap();
        // OpenCode is the scripted agent; the others are not to be found,
        // wherever this computer keeps them.
        let fake = CERBOID.with_file_name("fake-acp-agent");
        let mut agents = format!("[agent]\nsandbox = \"none\"\nopencode = {fake:?}\n");
        for name in ["claude", "agilo", "codex", "antigravity"] {
            agents += &format!("{name} = \"/nonexistent/{name}\"\n");
        }
        std::fs::write(ctx.config_dir.join("agents.toml"), agents).unwrap();
        let setup = Self { ctx, root };
        setup.write("data/opencode/auth.json", "{}");
        setup
    }

    pub fn write(&self, path: &str, text: &str) {
        let path = self.root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// What the scripted agent does with each prompt.
    pub fn agent_turns(self, turns: serde_json::Value) -> Self {
        let script = serde_json::json!({ "turns": turns });
        self.write("data/cerbo/agents/opencode/home/fake-acp-script.json", &script.to_string());
        self
    }

    pub fn vault(&self, name: &str) -> Vault {
        let path = self.root.path().join(format!("{name}.cerbo"));
        cerbo_core::vault::vault_create(&self.ctx, &path, name.into(), false).unwrap().0
    }

    pub fn start(self) -> Machine {
        self.start_with(&[])
    }

    pub fn start_with(self, env: &[(&str, &str)]) -> Machine {
        let dir = |name: &str| {
            let dir = self.root.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        };
        let daemon = Command::new(&*CERBOID)
            .env("HOME", dir("home"))
            .env("XDG_CONFIG_HOME", dir("config"))
            .env("XDG_CACHE_HOME", dir("cache"))
            .env("XDG_DATA_HOME", dir("data"))
            .env("CERBO_BIN", CERBOID.with_file_name("fake-acp-agent"))
            // Its socket is then below its cache directory.
            .env_remove("XDG_RUNTIME_DIR")
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(self.root.path().join("cerboid.log")).unwrap())
            .spawn()
            .unwrap();
        let (services, events) = services(|sink| Services::start_in(self.ctx, sink));
        let machine = Machine { services, events, daemon, root: self.root };
        machine.connected();
        machine
    }
}

type Started = cerbo_services::ServiceResult<Arc<Services>>;

/// `Services` whose news goes into the channel.
pub fn services(
    start: impl FnOnce(cerbo_services::EventSink) -> Started,
) -> (Arc<Services>, Mutex<Receiver<AppEvent>>) {
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let services = start(Arc::new(move |event| drop(tx.lock().unwrap().send(event)))).unwrap();
    (services, Mutex::new(rx))
}

/// The first news `want` answers; what comes before it is dropped.
pub fn wait_for<T>(events: &Mutex<Receiver<AppEvent>>, what: &str, want: impl Fn(&AppEvent) -> Option<T>) -> T {
    let deadline = Instant::now() + PATIENCE;
    let mut seen = Vec::new();
    loop {
        let Ok(event) = events.lock().unwrap().recv_timeout(deadline.saturating_duration_since(Instant::now())) else {
            panic!("no {what}; seen: {seen:#?}");
        };
        if let Some(found) = want(&event) {
            return found;
        }
        seen.push(event);
    }
}

impl Machine {
    pub fn wait_for<T>(&self, what: &str, want: impl Fn(&AppEvent) -> Option<T>) -> T {
        wait_for(&self.events, what, want)
    }

    pub fn daemon_says<T>(&self, what: &str, want: impl Fn(&Event) -> Option<T>) -> T {
        self.wait_for(what, |event| match event {
            AppEvent::FromDaemon(event) => want(event),
            _ => None,
        })
    }

    pub fn connected(&self) {
        self.wait_for("connection", |event| {
            matches!(event, AppEvent::Daemon(s) if s.state == ConnectionState::Connected).then_some(())
        });
    }

    pub fn sign_commits(&self) {
        let ann = GitIdentity { name: "Ann".into(), email: "ann@example.com".into() };
        self.services.git_identity_set(&ann).unwrap();
        assert_eq!(self.services.git_identity().unwrap(), Some(ann));
    }

    pub fn page(&self, vault: &str, title: &str, text: &str) -> String {
        let ctx = self.services.vault_ctx(vault).unwrap();
        let page = cerbo_core::page::page_create(&ctx, title.into()).unwrap();
        self.write_page(vault, &page, text);
        page
    }

    pub fn write_page(&self, vault: &str, page: &str, text: &str) {
        let ctx = self.services.vault_ctx(vault).unwrap();
        cerbo_core::page::page_write(&ctx, page.into(), text.into()).unwrap();
    }

    pub fn read_page(&self, vault: &str, page: &str) -> String {
        let root = self.services.vault_root(vault).unwrap();
        std::fs::read_to_string(cerbo_core::layout::object_dir(&root, page).join(cerbo_core::layout::PAGE_FILE))
            .unwrap()
    }

    /// An empty bare repository.
    pub fn bare(&self, name: &str) -> PathBuf {
        use cerbo_core::git::git2::Repository;
        let path = self.root.path().join(name);
        Repository::init_bare(&path).unwrap().set_head("refs/heads/main").unwrap();
        path
    }
}
