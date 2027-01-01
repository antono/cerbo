//! The real program in a real window: on a virtual display, drawn by the
//! processor. Everything else is tested without a display, which is faster.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use cerbo_core::uri;
use cerbruno_testkit::{TestHome, TestVault, covers};
use serde_json::{Value, json};

/// Software drawing in a debug build is slow, and more so beside other tests.
const PATIENCE: Duration = Duration::from_secs(60);

/// The program. nextest says where it is now; what Cargo compiles into the test
/// is wrong in a copied build folder.
fn program() -> PathBuf {
    let path = std::env::var_os("NEXTEST_BIN_EXE_cerbo-rune").expect("run the tests with nextest");
    path.into()
}

/// The program, driven through the socket Rune's own tools use.
struct Window {
    /// `xvfb-run`, which ends when the program ends.
    display: Child,
    /// The requests go out here, the answers come back as lines.
    socket: BufReader<UnixStream>,
}

fn on_software_vulkan(command: &mut Command) -> &mut Command {
    let driver = std::env::var_os("CERBRUNO_SOFTWARE_VULKAN")
        .expect("CERBRUNO_SOFTWARE_VULKAN: run the tests in the dev shell");
    command.env("VK_DRIVER_FILES", driver).stdin(Stdio::null())
}

impl Window {
    fn open(home: &TestHome, name: &str, args: &[&str]) -> Window {
        let path = home.path().join(format!("run/{name}.sock"));
        let mut command = Command::new("xvfb-run");
        // -d: Xvfb picks a free display itself, so tests can start together.
        command
            .args(["-d", "-s", "-screen 0 1920x1080x24 -dpi 96"])
            .arg(program())
            .arg("--inspect-socket")
            .arg(&path)
            .args(args);
        let display = on_software_vulkan(&mut command)
            .spawn()
            .expect("xvfb-run is in the dev shell");
        let socket = until("the window opens", || UnixStream::connect(&path).ok());
        socket.set_read_timeout(Some(PATIENCE)).unwrap();
        let socket = BufReader::new(socket);
        let mut window = Window { display, socket };
        window.ask("wait", json!({ "key": "toolbar", "timeout": 30 }));
        window
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": 137, "method": method, "params": params });
        writeln!(self.socket.get_mut(), "{request}").unwrap();
        let mut answer = String::new();
        self.socket.read_line(&mut answer).unwrap();
        let mut answer: Value = serde_json::from_str(&answer).unwrap();
        assert!(answer.get("error").is_none(), "{method} {params}: {answer}");
        answer["result"].take()
    }

    fn shows(&mut self, key: &str) {
        self.ask("wait", json!({ "key": key, "timeout": 30 }));
    }

    fn says(&mut self, text: &str) {
        self.ask("wait", json!({ "text": text, "timeout": 30 }));
    }

    fn click(&mut self, key: &str) {
        self.shows(key);
        self.ask("input", json!({ "type": "tap", "key": key }));
    }

    /// The page is open for reading: go on to its text field.
    fn write(&mut self) {
        self.click("write-mode");
        self.click("write-field");
    }

    fn type_text(&mut self, text: &str) {
        self.ask("input", json!({ "type": "type", "text": text }));
    }

    /// Quit as a person does, and wait until the program has ended.
    fn quit(mut self) {
        self.click("quit-button");
        self.shows("quit-yes");
        // The last answer may not come any more.
        let quit = json!({ "type": "tap", "key": "quit-yes", "awaitFrame": false });
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "input", "params": quit });
        writeln!(self.socket.get_mut(), "{request}").unwrap();
        let ended = until("the program ends", || self.display.try_wait().unwrap());
        assert!(ended.success(), "{ended}");
    }

    /// The program and the X server.
    fn children(&self) -> Vec<i32> {
        let pid = self.display.id();
        let list = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"));
        let list = list.unwrap_or_default();
        list.split_whitespace().flat_map(str::parse).collect()
    }

    /// What the window tells the window manager. For a window without a page:
    /// `xprop` finds only titles in plain letters.
    fn x_properties(&self) -> String {
        let of = |pid: i32, name: &str| {
            let all = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
            let mut all = all.split(|b| *b == 0).map(String::from_utf8_lossy);
            let value = all.find_map(|v| v.strip_prefix(name).map(str::to_owned));
            value.unwrap_or_default()
        };
        let program = program().canonicalize().unwrap();
        let is_ours = |pid: &i32| {
            std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| exe == program)
        };
        let pid = self.children().into_iter().find(is_ours).expect("it runs");
        let out = Command::new("xprop")
            .env("DISPLAY", of(pid, "DISPLAY="))
            .env("XAUTHORITY", of(pid, "XAUTHORITY="))
            .args(["-name", "Cerbo"])
            .output()
            .expect("xprop is in the dev shell");
        let errors = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{errors}");
        String::from_utf8(out.stdout).unwrap()
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // A failed test leaves them running, and `xvfb-run` waits for them.
        for pid in self.children() {
            // SAFETY: a plain system call; both are children of our child.
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
        self.display.wait().ok();
    }
}

fn until<T>(what: &str, mut done: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = done() {
            return found;
        }
        assert!(start.elapsed() < PATIENCE, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn page(home: &TestHome) -> (TestVault, String) {
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    (vault, id)
}

/// Every page starts with the vault that was open last.
fn open(home: &TestHome, id: &str) -> Window {
    Window::open(home, "app", &["--page", id])
}

#[test]
fn what_is_typed_is_in_the_file_after_closing() {
    let home = TestHome::new();
    let (vault, id) = page(&home);
    let mut window = open(&home, &id);
    window.write();
    window.type_text("137 apples");
    window.quit();
    let text = vault.read(&id);
    assert!(text.contains("137 apples"), "{text}");
}

#[test]
fn the_window_has_no_frame_and_a_smallest_size() {
    covers!("shell-35", "shell-56");
    let home = TestHome::new();
    let window = Window::open(&home, "app", &[]);
    let about = window.x_properties();
    assert!(
        about.contains(r#"WM_CLASS(STRING) = "cerbo-rune""#),
        "{about}"
    );
    assert!(about.contains("minimum size: 360 by 480"), "{about}");
    // The third number asks for decorations: none.
    let hints = about.lines().find(|l| l.starts_with("_MOTIF_WM_HINTS"));
    let hints = hints.unwrap_or_else(|| panic!("{about}"));
    let numbers: Vec<_> = hints.split(['=', ',']).map(str::trim).collect();
    assert_eq!(numbers.get(3), Some(&"0x0"), "{hints}");
}

#[test]
fn the_daemon_is_started_and_outlives_the_window() {
    covers!("agent-02", "agent-06");
    let home = TestHome::new();
    home.install_daemon();
    let (_vault, id) = page(&home);
    let mut window = open(&home, &id);
    window.shows(&format!("read-page-{id}"));
    let daemon = home.daemon_if_any();
    let pid = until("the daemon starts", || daemon.pid());
    window.quit();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(daemon.pid(), Some(pid));
}

#[test]
fn a_link_opens_its_object_in_its_vault() {
    covers!("shell-81");
    let home = TestHome::new();
    // The first vault is the one that would open.
    let [one, two] = ["one", "two"].map(|name| home.vault(name));
    one.page("Plan", "one");
    let boiler = two.page("Boiler", "137 litres");
    let link = uri::absolute(&two.entry().id, &boiler);
    let mut window = Window::open(&home, "app", &[&link]);
    window.shows(&format!("read-page-{boiler}"));
    window.says("137 litres");
    window.quit();
}

#[test]
fn a_change_from_outside_asks_which_text_to_keep() {
    let home = TestHome::new();
    let (vault, id) = page(&home);
    let mut window = open(&home, &id);
    vault.write(&id, "from another program");
    window.says("from another program");
    window.write();
    window.type_text("mine");
    vault.write(&id, "once more");
    window.says("External changes detected");
    window.click("read-changes-overwrite");
    until("mine is saved", || {
        vault.read(&id).contains("mine").then_some(())
    });
}

#[test]
fn two_windows_on_one_vault_see_each_other() {
    let home = TestHome::new();
    let (vault, id) = page(&home);
    let mut first = open(&home, &id);
    let mut second = Window::open(&home, "second", &["--page", &id]);
    first.write();
    first.type_text("137 apples");
    second.says("137 apples");
    first.quit();
    second.write();
    second.type_text("more ");
    second.quit();
    let text = vault.read(&id);
    assert!(
        text.contains("137 apples") && text.contains("more"),
        "{text}"
    );
}

#[test]
fn a_picture_of_the_window_is_not_empty_in_either_theme() {
    let home = TestHome::new();
    let (_vault, id) = page(&home);
    let sizes = ["light", "dark"].map(|theme| {
        let file: PathBuf = home.path().join(format!("{theme}.png"));
        let mut command = Command::new(program());
        command
            .args([
                "--page", &id, "--theme", theme, "--size", "1100x760", "--snap",
            ])
            .arg(&file);
        let status = on_software_vulkan(&mut command).status().unwrap();
        assert!(status.success(), "{theme}: {status}");
        std::fs::read(file).unwrap()
    });
    let [light, dark] = &sizes;
    // One colour alone would be compressed to almost nothing.
    assert!(light.len() > 10_000 && dark.len() > 10_000);
    assert_ne!(light, dark);
}

#[test]
fn a_wrong_argument_opens_no_window_and_says_why() {
    covers!("shell-185");
    let home = TestHome::new();
    let run = |arg: &str| {
        let out = Command::new(program())
            .arg(arg)
            .current_dir(home.path())
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let [said, errors] = [out.stdout, out.stderr].map(|t| String::from_utf8(t).unwrap());
        (out.status.code(), said, errors)
    };
    let (code, said, errors) = run("--valt");
    assert_eq!((code, said.as_str()), (Some(2), ""));
    assert!(errors.starts_with("cerbo-rune: unknown argument: --valt\n"));
    assert!(errors.contains("Usage: cerbo-rune"), "{errors}");

    let (code, said, _) = run("--version");
    let version = format!("cerbo-rune {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!((code, said), (Some(0), version));
    let (code, said, _) = run("--help");
    assert!(code == Some(0) && said.contains("--version"));
}
