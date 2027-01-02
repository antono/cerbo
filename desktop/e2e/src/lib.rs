//! Drives the real programs: its own Xvfb, D-Bus, home and XDG directories per
//! [`App`], real X11 keys and pointer (XTEST), and what is on screen read
//! through the test socket (`cerbo-test-driver`).
//!
//! ```no_run
//! use cerbo_gtk_e2e::*;
//! let app = Setup::new().vault().start();
//! app.click("header-search");
//! app.wait_state("open", &serde_json::json!(TEST_PAGE));
//! ```
//!
//! Nothing here can reach the person's own display, vaults, settings or
//! daemon. `desktop/test.sh` builds the programs and runs the tests.

mod fixtures;
mod input;
mod session;

pub use fixtures::*;
pub use session::{Program, Setup};

use serde_json::{Value, json};
use std::cell::RefCell;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, ImageFormat, InputFocus, MapState,
    Window,
};
use x11rb::rust_connection::RustConnection;

/// The sizes of the web version's suite.
pub const PHONE: (u32, u32) = (390, 640);
pub const DESKTOP: (u32, u32) = (1200, 760);
/// The smallest window the HIG asks for.
pub const SMALLEST: (u32, u32) = (360, 294);

/// Wait for two frames of a page that is on screen.
const PAGE_SETTLES: &str = "if (document.visibilityState !== 'visible') return;
    const frame = () => new Promise(requestAnimationFrame);
    await Promise.race([frame().then(frame), new Promise(r => setTimeout(r, 250))]);";

/// The elements with a `data-testid` as [`Node`]s. One that belongs to a card,
/// an edge or an object has its id at the end of its name.
const PAGE_TREE: &str = "const scale = place[2] / innerWidth;
    return [...document.querySelectorAll('[data-testid]')].map(el => {
      const r = el.getBoundingClientRect();
      const id = el.dataset.edgeId ?? el.closest('.svelte-flow__node')?.dataset.id ?? el.dataset.uuid;
      const name = el.dataset.testid + (el.dataset.side ? '-' + el.dataset.side : '') + (id ? '-' + id : '');
      return {
        name, path: path + '/' + name, type: el.tagName,
        text: (el.value || el.innerText || el.getAttribute('aria-label') || '').trim(),
        visible: r.width > 0 && r.height > 0 && el.checkVisibility(),
        sensitive: !el.disabled, focus: el === document.activeElement && document.hasFocus(), classes: [...el.classList],
        bounds: [place[0] + r.left * scale, place[1] + r.top * scale, r.width * scale, r.height * scale],
      };
    });";

const PATIENCE: Duration = Duration::from_secs(10);

/// A running program. Everything it started ends when this is dropped; a
/// failed test prints its log.
pub struct App {
    /// The program first.
    children: Vec<Child>,
    root: tempfile::TempDir,
    program: PathBuf,
    /// When and where the last clicks were.
    pressed: RefCell<Vec<(Instant, (f64, f64))>>,
    env: Vec<(OsString, OsString)>,
    pub display: String,
    /// The address of its own D-Bus session.
    pub bus: String,
    x: RustConnection,
    screen: usize,
    socket: RefCell<(UnixStream, BufReader<UnixStream>)>,
}

/// A widget as it was when it was asked for.
#[derive(Debug, Clone)]
pub struct Node(pub Value);

impl Node {
    pub fn name(&self) -> &str {
        self.0["name"].as_str().unwrap_or("")
    }

    /// Label, entry text, title of a row or status page, tooltip of an icon
    /// button.
    pub fn text(&self) -> &str {
        self.0["text"].as_str().unwrap_or("")
    }

    pub fn visible(&self) -> bool {
        self.0["visible"] == true
    }

    pub fn enabled(&self) -> bool {
        self.0["sensitive"] == true
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.0["classes"].as_array().is_some_and(|c| c.iter().any(|c| c == class))
    }

    /// Left, top, width and height in the window.
    pub fn bounds(&self) -> [f64; 4] {
        std::array::from_fn(|i| self.0["bounds"][i].as_f64().unwrap_or(0.0))
    }

    pub fn center(&self) -> (f64, f64) {
        let [x, y, w, h] = self.bounds();
        (x + w / 2.0, y + h / 2.0)
    }
}

impl App {
    /// `cerbo-gtk` with no vault.
    pub fn start() -> App {
        Setup::new().start()
    }

    /// The temporary root: `home`, `config`, `cache`, `data`, `run`, `vault.cerbo`.
    pub fn root(&self) -> &Path {
        self.root.path()
    }

    /// The copy of the fixture vault ([`Setup::vault`]).
    pub fn vault(&self) -> PathBuf {
        self.root().join(VAULT_DIR)
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.root().join("app.log")).unwrap_or_default()
    }

    // ── What is on screen ──────────────────────────────────────────────────

    /// `None` when the program has ended.
    fn try_ask(&self, request: &Value) -> Option<Value> {
        let mut socket = self.socket.borrow_mut();
        let mut line = String::new();
        writeln!(socket.0, "{request}").ok()?;
        socket.1.read_line(&mut line).ok()?;
        serde_json::from_str(&line).ok()
    }

    fn ask(&self, request: &Value) -> Value {
        self.try_ask(request).unwrap_or_else(|| panic!("no answer to {request}: the program went away"))
    }

    /// Wait until the main loop is idle and a frame was drawn. Nothing to
    /// wait for when the last key or click ended the program.
    pub fn settle(&self) {
        self.try_ask(&json!({ "cmd": "settle" }));
        self.try_ask(&json!({ "cmd": "probe", "name": "canvas.page", "args": PAGE_SETTLES }));
    }

    /// Ask a probe the program registered (`cerbo_test_driver::register_probe`).
    pub fn probe(&self, name: &str, args: Value) -> Value {
        let answer = self.ask(&json!({ "cmd": "probe", "name": name, "args": args }));
        assert!(answer.get("error").is_none(), "probe {name}: {answer}");
        answer
    }

    /// A field of `AppState::summary`: `open`, `mainView`, `mode`, ...
    pub fn state(&self, field: &str) -> Value {
        let state = self.probe("state", Value::Null);
        state.get(field).unwrap_or_else(|| panic!("no field {field} in {state}")).clone()
    }

    pub fn wait_state(&self, field: &str, value: &Value) {
        self.wait(&format!("{field} = {value}"), || (self.state(field) == *value).then_some(()));
    }

    /// Every widget of every window and popover, parents first.
    /// The marked elements of a web page (`data-testid`) follow as if they
    /// were widgets of its view.
    pub fn tree(&self) -> Vec<Node> {
        let mut all: Vec<Node> = match self.ask(&json!({ "cmd": "tree" })) {
            Value::Array(all) => all.into_iter().map(Node).collect(),
            other => panic!("not a tree: {other}"),
        };
        let Some(page) = all.iter().find(|n| n.name() == "canvas-page" && n.visible()).cloned() else { return all };
        let place = json!([page.bounds(), page.0["path"]]);
        let answer = self.probe("canvas.page", json!(format!("const [place, path] = {place};\n{PAGE_TREE}")));
        all.extend(answer.as_array().into_iter().flatten().cloned().map(Node));
        all
    }

    /// The widget of this name, if it is shown.
    pub fn find(&self, name: &str) -> Option<Node> {
        self.tree().into_iter().find(|n| n.name() == name && n.visible())
    }

    /// The deepest shown widget with exactly this text.
    pub fn find_text(&self, text: &str) -> Option<Node> {
        self.tree().into_iter().rev().find(|n| n.text() == text && n.visible())
    }

    /// Wait until a widget of this name is shown.
    pub fn get(&self, name: &str) -> Node {
        self.wait(name, || self.find(name))
    }

    pub fn get_text(&self, text: &str) -> Node {
        self.wait(text, || self.find_text(text))
    }

    /// Wait until no widget of this name is shown.
    pub fn gone(&self, name: &str) {
        self.wait(&format!("{name} to go"), || self.find(name).is_none().then_some(()));
    }

    pub fn wait<T>(&self, what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(it) = ready() {
                return it;
            }
            if Instant::now() >= deadline {
                self.keep_state();
                panic!("timed out waiting for {what}");
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// What the window showed when a test gave up: `failed-<test>.png`, and the
    /// widgets beside it.
    fn keep_state(&self) {
        let test = std::thread::current().name().unwrap_or("test").replace("::", "-");
        if self.window().is_some() {
            let picture = self.screenshot(&format!("failed-{test}.png"));
            let shown: Vec<_> = self.tree().into_iter().filter(Node::visible).map(|n| n.0.to_string()).collect();
            let _ = std::fs::write(picture.with_extension("json"), shown.join("\n"));
        }
    }

    // ── The window ─────────────────────────────────────────────────────────

    /// The largest window that a window manager would manage.
    pub fn window(&self) -> Option<Window> {
        let area =
            |w: Window| self.x.get_geometry(w).ok()?.reply().ok().map(|g| u32::from(g.width) * u32::from(g.height));
        self.managed().into_iter().max_by_key(|w| area(*w))
    }

    fn managed(&self) -> Vec<Window> {
        let root = self.x.setup().roots[self.screen].root;
        let Some(tree) = self.x.query_tree(root).ok().and_then(|c| c.reply().ok()) else { return Vec::new() };
        let managed = |w: &Window| {
            let attributes = self.x.get_window_attributes(*w).ok().and_then(|c| c.reply().ok());
            attributes.is_some_and(|a| a.map_state == MapState::VIEWABLE && !a.override_redirect)
        };
        tree.children.into_iter().filter(managed).collect()
    }

    /// The title a task switcher shows.
    pub fn window_title(&self) -> String {
        let atom = |name: &[u8]| self.x.intern_atom(false, name).unwrap().reply().unwrap().atom;
        let (name, utf8) = (atom(b"_NET_WM_NAME"), atom(b"UTF8_STRING"));
        let window = self.window().expect("a window");
        let property = self.x.get_property(false, window, name, utf8, 0, 1024).unwrap().reply().unwrap();
        assert!(property.type_ == utf8 || property.type_ == u32::from(AtomEnum::NONE));
        String::from_utf8_lossy(&property.value).into_owned()
    }

    fn window_size(&self) -> (u32, u32) {
        // The toplevel is the first widget; its path has one part.
        let top = self.tree().into_iter().find(|n| n.0["type"].as_str().is_some_and(|t| t.ends_with("Window")));
        let [_, _, w, h] = top.expect("a window").bounds();
        (w as u32, h as u32)
    }

    /// What a window manager does when the person resizes the window.
    pub fn resize(&self, (w, h): (u32, u32)) {
        let window = self.window().expect("a window");
        self.x.configure_window(window, &ConfigureWindowAux::new().width(w).height(h)).unwrap();
        self.x.flush().unwrap();
        self.wait(&format!("the size {w}x{h}"), || (self.window_size() == (w, h)).then_some(()));
        self.settle();
    }

    /// Where the window is on the screen: left, top, width and height.
    pub fn window_place(&self) -> [i32; 4] {
        let g = self.x.get_geometry(self.window().expect("a window")).unwrap().reply().unwrap();
        [g.x.into(), g.y.into(), g.width.into(), g.height.into()]
    }

    /// What a window manager does when the person closes the window there.
    pub fn close_window(&self) {
        let atom = |name: &[u8]| self.x.intern_atom(false, name).unwrap().reply().unwrap().atom;
        let (window, protocols, delete) =
            (self.window().expect("a window"), atom(b"WM_PROTOCOLS"), atom(b"WM_DELETE_WINDOW"));
        let message = ClientMessageEvent::new(32, window, protocols, [delete, x11rb::CURRENT_TIME, 0, 0, 0]);
        self.x.send_event(false, window, EventMask::NO_EVENT, message).unwrap();
        self.x.flush().unwrap();
    }

    pub fn as_phone(&self) {
        self.resize(PHONE);
    }

    pub fn as_desktop(&self) {
        self.resize(DESKTOP);
    }

    /// Fail unless the person can reach the whole widget without scrolling,
    /// once it has moved into place.
    pub fn expect_on_screen(&self, name: &str) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let ([x, y, w, h], (width, height)) = (self.get(name).bounds(), self.window_size());
            let (right, bottom) = (f64::from(width) + 0.5, f64::from(height) + 0.5);
            if w > 0.0 && h > 0.0 && x >= -0.5 && y >= -0.5 && x + w <= right && y + h <= bottom {
                return;
            }
            assert!(Instant::now() < deadline, "{name} is at {x},{y} {w}x{h} in a window of {width}x{height}");
            self.settle();
        }
    }

    /// A PNG of the window, in `shots/` beside the built programs or in
    /// `$CERBO_E2E_SHOTS`.
    pub fn screenshot(&self, file: &str) -> PathBuf {
        self.settle();
        let root = self.x.setup().roots[self.screen].root;
        let g = self.x.get_geometry(self.window().expect("a window")).unwrap().reply().unwrap();
        let image =
            self.x.get_image(ImageFormat::Z_PIXMAP, root, g.x, g.y, g.width, g.height, !0).unwrap().reply().unwrap();
        let rgb: Vec<u8> = image.data.chunks(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        let dir = std::env::var_os("CERBO_E2E_SHOTS").map_or_else(|| session::build_dir().join("shots"), Into::into);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(file);
        let out = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        let mut png = png::Encoder::new(out, g.width.into(), g.height.into());
        png.set_color(png::ColorType::Rgb);
        png.set_depth(png::BitDepth::Eight);
        png.write_header().unwrap().write_image_data(&rgb).unwrap();
        path
    }

    fn focus_window(&self) {
        // No window manager runs, so nobody else gives the window the focus.
        self.x.set_input_focus(InputFocus::PARENT, self.window().expect("a window"), x11rb::CURRENT_TIME).unwrap();
        self.x.flush().unwrap();
    }

    /// How many windows of programs the screen has.
    pub fn windows(&self) -> usize {
        self.managed().len()
    }

    /// Copy as another program: `text/uri-list`, `image/png`...
    pub fn copy(&self, mime: &str, data: &[u8]) {
        let mut xclip = Command::new("xclip")
            .args(["-selection", "clipboard", "-in", "-target", mime])
            .env("DISPLAY", &self.display)
            // Another `xclip` on the PATH may write the person's clipboard.
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("xclip (from the dev shell)");
        xclip.stdin.take().unwrap().write_all(data).unwrap();
        // It goes on in the background until the X server ends.
        assert!(xclip.wait().unwrap().success());
    }

    /// The text on the clipboard.
    pub fn copied(&self) -> String {
        let answer = Command::new("xclip")
            .args(["-selection", "clipboard", "-out"])
            .env("DISPLAY", &self.display)
            .env_remove("WAYLAND_DISPLAY")
            .stderr(Stdio::null())
            .output()
            .expect("xclip (from the dev shell)");
        String::from_utf8_lossy(&answer.stdout).into_owned()
    }

    // ── The process ────────────────────────────────────────────────────────

    /// Start the program once more, as a second click on its icon does.
    /// The test socket stays with the first.
    pub fn start_again(&mut self, args: &[&str]) -> usize {
        let mut command = Command::new(&self.program);
        command.args(args).env_clear().envs(self.env.iter().cloned());
        command.env("CERBO_TEST_DRIVER", self.root().join("driver-again.sock"));
        let log = std::fs::File::options().append(true).open(self.root().join("app.log")).unwrap();
        command.stdout(log.try_clone().unwrap()).stderr(log);
        self.children.push(session::tied(&mut command).spawn().unwrap());
        self.children.len() - 1
    }

    /// Start the program anew in the same home after it ended ([`Self::wait_exit`]);
    /// the test goes on with the new one.
    pub fn reopen(&mut self, args: &[&str]) {
        assert!(self.children[0].try_wait().unwrap().is_some(), "the program still runs");
        let mut command = Command::new(&self.program);
        command.args(args).env_clear().envs(self.env.iter().cloned());
        let log = std::fs::File::options().append(true).open(self.root().join("app.log")).unwrap();
        command.stdout(log.try_clone().unwrap()).stderr(log);
        self.children[0] = session::tied(&mut command).spawn().unwrap();
        let path = self.root().join("driver.sock");
        let stream = self.wait("the test socket", || UnixStream::connect(&path).ok());
        self.socket.replace((stream.try_clone().unwrap(), BufReader::new(stream)));
        self.wait("a window", || self.window());
        self.focus_window();
        self.settle();
    }

    /// Wait until the process [`Self::start_again`] answered has ended.
    pub fn wait_exit_of(&mut self, process: usize) -> ExitStatus {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(status) = self.children[process].try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "the program did not end");
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// Wait for the program to end by itself; answers whether it ended well.
    pub fn wait_exit(&mut self) -> bool {
        self.wait_exit_of(0).success()
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("--- app.log ---\n{}---", self.log());
        }
        for child in &mut self.children {
            // An error means it ended already.
            let _ = child.kill();
            let _ = child.wait();
        }
        session::stop_daemon(self.root.path());
    }
}
