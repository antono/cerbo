//! Starts a program where it can reach nothing of the person's.

use crate::{App, VAULT_DIR, VAULT_ID, VAULT_NAME, copy_dir, repo};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub enum Program {
    /// `cerbo-gtk`, or `$CERBO_GTK_BIN`.
    #[default]
    App,
    /// An area alone, by the name of its example: `tree`.
    Example(&'static str),
}

/// How to start. Files are made as they are asked for, so [`Setup::root`] and
/// `add_page` can be used in between.
pub struct Setup {
    root: tempfile::TempDir,
    program: Program,
    args: Vec<String>,
    env: Vec<(String, String)>,
    accessible: bool,
}

/// Where cargo put the programs: a test runs from `<dir>/deps`.
pub(crate) fn build_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("the test's own path");
    exe.parent().and_then(Path::parent).expect("target/debug").into()
}

impl Program {
    fn path(&self) -> PathBuf {
        let path = match self {
            Program::App => {
                std::env::var_os("CERBO_GTK_BIN").map_or_else(|| build_dir().join("cerbo-gtk"), PathBuf::from)
            }
            Program::Example(name) => build_dir().join("examples").join(name),
        };
        assert!(path.exists(), "{} is not built; run desktop/test.sh, which builds it first", path.display());
        path
    }
}

/// End the child with the test, also when the test is killed.
pub(crate) fn tied(command: &mut Command) -> &mut Command {
    // Safety: prctl is async-signal-safe and touches no memory of the parent.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        })
    }
}

fn write_script(path: &Path, lines: &[String]) {
    fs::write(path, format!("#!/bin/sh\n{}\n", lines.join("\n"))).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

impl Default for Setup {
    fn default() -> Self {
        Self::new()
    }
}

impl Setup {
    /// `cerbo-gtk` in an empty home, no vault, the window at 1200x760.
    pub fn new() -> Self {
        let root = tempfile::Builder::new().prefix("cerbo-gtk-").tempdir().unwrap();
        for dir in ["home", "config/cerbo", "cache/cerbo", "data", "state", "run", "ssh", "claude"] {
            fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        fs::set_permissions(root.path().join("run"), fs::Permissions::from_mode(0o700)).unwrap();
        let me = Self { root, program: Program::App, args: Vec::new(), env: Vec::new(), accessible: false };
        me.config("ui.toml", "[windowBounds]\nwidth = 1200.0\nheight = 760.0\n");
        // No agent program of the person is ever found or started.
        let agents: String = ["claude", "opencode", "codex", "antigravity", "agilo"]
            .map(|agent| format!("{agent} = \"/nonexistent/cerbo-e2e/{agent}\"\n"))
            .concat();
        me.config("agents.toml", &format!("[agent]\nsandbox = \"none\"\n{agents}"));
        me
    }

    pub fn root(&self) -> &Path {
        self.root.path()
    }

    /// The path of the fixture vault's copy.
    pub fn vault_path(&self) -> PathBuf {
        self.root().join(VAULT_DIR)
    }

    /// Write a file of Cerbo's config directory.
    pub fn config(&self, file: &str, text: &str) {
        fs::write(self.root().join("config/cerbo").join(file), text).unwrap();
    }

    pub fn program(mut self, program: Program) -> Self {
        self.program = program;
        self
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn env(mut self, name: &str, value: impl Into<String>) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }

    /// Show the widgets on the accessibility bus as well. Slower.
    pub fn accessible(mut self) -> Self {
        self.accessible = true;
        self
    }

    /// Register a copy of `test-vault.cerbo`; it is the vault that opens.
    pub fn vault(self) -> Self {
        copy_dir(&repo().join("test-vault.cerbo"), &self.vault_path());
        self.register(VAULT_ID, VAULT_NAME, &self.vault_path());
        self
    }

    /// A second vault, not the one that opens, with one page; answers the
    /// page's uuid.
    pub fn other_vault(&self, id: &str, name: &str) -> String {
        let path = self.root().join(format!("{name}.cerbo"));
        copy_dir(&repo().join("test-vault.cerbo"), &path);
        fs::remove_dir_all(path.join("vault")).unwrap();
        fs::create_dir(path.join("vault")).unwrap();
        let file = path.join("cerbo.toml");
        let text = fs::read_to_string(&file).unwrap();
        fs::write(file, text.replace(VAULT_ID, id)).unwrap();
        self.register(id, name, &path);
        crate::add_page(self.root(), &path, "Elsewhere", None, "# Elsewhere\n\n137\n")
    }

    /// Add a folder to the list of vaults. The first one opens.
    pub fn register(&self, id: &str, name: &str, path: &Path) {
        let file = self.root().join("config/cerbo/vaults.toml");
        let mut text = fs::read_to_string(&file).unwrap_or_default();
        let path = path.display();
        text += &format!("[[vaults]]\nid = \"{id}\"\nname = \"{name}\"\npath = \"{path}\"\nisAuto = false\n\n");
        fs::write(file, text).unwrap();
    }

    /// The answers to the next file and folder dialogs, one path each; an
    /// empty string is Cancel.
    pub fn picks(self, paths: &[&str]) -> Self {
        fs::write(self.root().join("picks"), paths.join("\n")).unwrap();
        self
    }

    /// The daemon of this test: the one cargo built beside the app, with the
    /// mock embedder. Without one, a program that fails, never the person's.
    fn daemon(&self) -> PathBuf {
        let script = self.root().join("cerboid");
        let built = std::env::var_os("CERBOID_BIN").map_or_else(|| build_dir().join("cerboid"), PathBuf::from);
        if built.exists() {
            let mut lines = vec!["export CERBO_TEST_MOCK_EMBEDDER=1".to_owned()];
            let shim = built.with_file_name("cerbo");
            if shim.exists() {
                lines.push(format!("export CERBO_BIN='{}'", shim.display()));
            }
            lines.push(format!("exec '{}' \"$@\"", built.display()));
            write_script(&script, &lines);
        } else {
            write_script(&script, &["echo 'cerboid is not built (desktop/test.sh builds it)' >&2; exit 1".into()]);
        }
        script
    }

    pub fn start(self) -> App {
        let program = self.program.path();
        let root = self.root.path();
        let dir = |name: &str| root.join(name).into_os_string();
        let mut env: Vec<(&str, OsString)> = vec![
            ("HOME", dir("home")),
            ("XDG_CONFIG_HOME", dir("config")),
            ("XDG_CACHE_HOME", dir("cache")),
            ("XDG_DATA_HOME", dir("data")),
            ("XDG_STATE_HOME", dir("state")),
            ("XDG_RUNTIME_DIR", dir("run")),
            ("CERBOID_BIN", self.daemon().into()),
            ("CERBO_SSH_DIR", dir("ssh")),
            ("CLAUDE_CONFIG_DIR", dir("claude")),
            ("GIT_CONFIG_NOSYSTEM", "1".into()),
            ("GIT_CONFIG_GLOBAL", "/dev/null".into()),
            ("CERBO_TEST_MOCK_EMBEDDER", "1".into()),
            ("CERBO_TEST_PICK", dir("picks")),
            ("CERBO_TEST_DRIVER", dir("driver.sock")),
            ("GDK_BACKEND", "x11".into()),
            // No GPU, no dconf, no portals: the same on every machine.
            ("GSK_RENDERER", "cairo".into()),
            ("GSETTINGS_BACKEND", "memory".into()),
            ("GDK_DEBUG", "no-portals".into()),
            // at-spi would start dbus-broker, which needs a systemd user bus.
            ("ATSPI_DBUS_IMPLEMENTATION", "dbus-daemon".into()),
            ("GTK_A11Y", if self.accessible { "atspi" } else { "none" }.into()),
        ];

        // Xvfb picks a free display itself and writes its number to fd 3.
        let (read, write) = std::io::pipe().unwrap();
        let fd = write.as_raw_fd();
        let mut command = Command::new("Xvfb");
        command
            .args(["-displayfd", "3", "-screen", "0", "1920x1080x24", "-dpi", "96", "-nolisten", "tcp"])
            .stderr(Stdio::null());
        // Safety: fcntl and dup2 are async-signal-safe.
        unsafe {
            command.pre_exec(move || {
                let ok = if fd == 3 { libc::fcntl(3, libc::F_SETFD, 0) } else { libc::dup2(fd, 3) };
                if ok < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
            });
        }
        let xvfb = tied(&mut command).spawn().expect("Xvfb (from the dev shell)");
        drop(write);
        let mut number = String::new();
        BufReader::new(read).read_line(&mut number).unwrap();
        let display = format!(":{}", number.trim());
        env.push(("DISPLAY", display.clone().into()));

        let mut bus_process = tied(
            Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address=1"])
                .envs(env.iter().cloned())
                .env_remove("WAYLAND_DISPLAY")
                .stdout(Stdio::piped())
                .stderr(Stdio::null()),
        )
        .spawn()
        .expect("dbus-daemon");
        let mut bus = String::new();
        BufReader::new(bus_process.stdout.take().unwrap()).read_line(&mut bus).unwrap();
        let bus = bus.trim().to_owned();
        env.push(("DBUS_SESSION_BUS_ADDRESS", bus.clone().into()));

        let ours = env.into_iter().map(|(name, value)| (name.into(), value));
        let theirs = self.env.iter().map(|(name, value)| (name.into(), value.into()));
        let mut all: BTreeMap<OsString, OsString> = std::env::vars_os().collect();
        all.extend(ours.chain(theirs));
        all.remove(OsStr::new("WAYLAND_DISPLAY"));
        all.remove(OsStr::new("SSH_AUTH_SOCK"));
        let env: Vec<_> = all.into_iter().collect();

        // Appended to: a second start writes there too.
        let log = fs::File::options().create(true).append(true).open(root.join("app.log")).unwrap();
        let mut command = Command::new(&program);
        command.args(&self.args).env_clear().envs(env.iter().cloned()).stdout(log.try_clone().unwrap()).stderr(log);
        let started = tied(&mut command).spawn().unwrap_or_else(|e| panic!("{}: {e}", program.display()));

        let (x, screen) = x11rb::connect(Some(&display)).unwrap();
        let mut children = vec![started, bus_process, xvfb];
        let deadline = Instant::now() + Duration::from_secs(20);
        let stream = loop {
            match UnixStream::connect(root.join("driver.sock")) {
                Ok(stream) => break stream,
                Err(e) if Instant::now() > deadline || children[0].try_wait().unwrap().is_some() => {
                    let log = fs::read_to_string(root.join("app.log")).unwrap_or_default();
                    children.iter_mut().for_each(|c| drop(c.kill().and_then(|()| c.wait())));
                    panic!("{} opened no test socket ({e}); is it built with test-driver?\n{log}", program.display());
                }
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        };
        let reader = BufReader::new(stream.try_clone().unwrap());
        let app = App {
            children,
            root: self.root,
            program,
            pressed: Default::default(),
            env,
            display,
            bus,
            x,
            screen,
            socket: RefCell::new((stream, reader)),
        };
        app.wait("a window", || app.window());
        app.focus_window();
        app.settle();
        app
    }
}

/// A daemon runs on its own after the app ended: stop the one of this test,
/// whose pid is in its own lock file.
pub(crate) fn stop_daemon(root: &Path) {
    let lock = root.join("run/cerbo/cerboid.lock");
    let Some(pid) = fs::read_to_string(lock).ok().and_then(|t| t.trim().parse::<i32>().ok()).filter(|p| *p > 1) else {
        return;
    };
    // The number may belong to another program by now: look before each signal.
    let ours = || {
        let environ = fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
        let root = root.as_os_str().as_encoded_bytes();
        environ.windows(root.len()).any(|w| w == root)
    };
    for (signal, wait) in [(libc::SIGTERM, 5000), (libc::SIGKILL, 1000)] {
        let deadline = Instant::now() + Duration::from_millis(wait);
        if ours() {
            // Safety: kill has no memory effects.
            unsafe { libc::kill(pid, signal) };
        }
        while ours() {
            if Instant::now() > deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
