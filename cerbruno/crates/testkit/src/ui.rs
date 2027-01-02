//! The app without a display.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cerbruno_backend::{Backend, Notice};
use cerbruno_shell::{Event, Plugin, Shell, Start, VaultChoice, app};
use rune::clipboard::{self, MemoryClipboard};
use rune::memo::MemoVerifyMode;
use rune::{
    A11yAuditOptions, A11yAuditRule, CloseResponse, ElementInfo, Env, FileDialogKind, Ime, Key,
    KeyEvent, Mods, PathAction, PhysicalInput, PhysicalKeyCode, Runtime, TouchPhase,
};

use crate::{TestHome, TestVault};

const SIZE: (f32, f32) = (1100.0, 760.0);
/// How long [`Ui::until`] waits for threads and other programs.
const PATIENCE: Duration = Duration::from_secs(20);

/// A place in the window.
type Point = (f32, f32);

pub struct Ui {
    /// For what this driver has no word for yet.
    pub rt: Runtime<Shell>,
    backend: Backend,
    clipboard: MemoryClipboard,
    outside: Outside,
    /// The seconds of all frames so far, for the fingers.
    time: f64,
}

/// What the app asked the system to show since it started. Notifications are
/// in [`crate::Desktop`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outside {
    /// Addresses for the browser.
    pub addresses: Vec<String>,
    /// Files and folders for their own program.
    pub opened: Vec<PathBuf>,
    /// Files and folders to select in the file manager.
    pub revealed: Vec<PathBuf>,
}

/// Every event of the app, in order.
#[derive(Default)]
struct Heard(Vec<Event>);

static LISTENER: Plugin = Plugin {
    name: "testkit",
    init: |s| s.insert(Heard::default()),
    on_event: Some(|s, event, _| s.get_mut::<Heard>().0.push(event.clone())),
    ..Plugin::EMPTY
};

impl Ui {
    /// The app with `vault` open and only these features in it.
    pub fn open(home: &TestHome, vault: &TestVault, plugins: &[&'static Plugin]) -> Ui {
        let start = Start {
            vault: VaultChoice::Folder(vault.path().into()),
            ..Start::default()
        };
        Ui::start(home, plugins, start)
    }

    /// [`Ui::open`] with the page `uuid` open.
    pub fn open_page(
        home: &TestHome,
        vault: &TestVault,
        uuid: &str,
        plugins: &[&'static Plugin],
    ) -> Ui {
        let start = Start {
            vault: VaultChoice::Folder(vault.path().into()),
            page: Some(uuid.to_owned()),
            ..Start::default()
        };
        Ui::start(home, plugins, start)
    }

    /// The app is linked to the daemon, as the real one is, if this home has
    /// one: call `home.daemon()` or `home.install_daemon()` before.
    pub fn start(home: &TestHome, plugins: &[&'static Plugin], start: Start) -> Ui {
        let plugins: Vec<_> = plugins.iter().copied().chain([&LISTENER]).collect();
        let wait = Start {
            wait: true,
            ..start
        };
        let backend = home.backend();
        if home.has_daemon() {
            backend.daemon().start();
        }
        let shell = Shell::new(backend.clone(), plugins.leak(), wait);
        let mut rt = app(shell)
            .headless_runtime(SIZE, Env::new(true, 1.0))
            .strict_keys(true);
        rt.verify_memos(MemoVerifyMode::STRICT);
        // Without one of its own the app would use the person's clipboard.
        let clipboard = clipboard::memory();
        rt.use_clipboard(&clipboard);
        let mut ui = Ui {
            rt,
            backend,
            clipboard,
            outside: Outside::default(),
            time: 0.0,
        };
        ui.frame(0.0);
        ui
    }

    /// Draw a frame, `dt` seconds after the last one. A key of the app that is
    /// used twice stops the test: `click_key` could mean either element. The
    /// keys of a feature start with its name and a dash; others may be from
    /// inside a widget of rune-kit, which repeats them.
    pub fn frame(&mut self, dt: f64) {
        self.rt.frame(dt);
        self.time += dt;
        let plugins = self.shell().plugins();
        let of_app = |key: &str| {
            let owner = key.split('-').next();
            owner == Some("action") || plugins.iter().any(|p| Some(p.name) == owner)
        };
        let mut seen = HashSet::new();
        for element in self.rt.elements() {
            // One that fades out may already have a successor.
            let own = element.key.filter(|key| !element.exiting && of_app(key));
            if let Some(key) = own {
                assert!(!seen.contains(&key), "two elements have the key {key}");
                seen.insert(key);
            }
        }
    }

    /// Link the app to the daemon where the home has none, as the real app
    /// does on a computer without it.
    pub fn start_link(&self) {
        self.backend.daemon().start();
    }

    /// The state behind the window, to look at.
    pub fn shell(&self) -> &Shell {
        &self.rt.state
    }

    /// What the app sent so far.
    pub fn heard(&self) -> &[Event] {
        &self.shell().get::<Heard>().0
    }

    /// Send what the watcher or the daemon would send.
    pub fn notify(&self, notice: Notice) {
        self.backend.notify(notice);
    }

    /// Draw frames until `done`, while the window's clock runs.
    pub fn until(&mut self, what: &str, done: impl Fn(&Shell) -> bool) {
        self.wait(what, 0.1, done);
    }

    /// [`Ui::until`] with the window's clock standing still, so nothing that
    /// waits for a pause can be the reason.
    pub fn until_at_once(&mut self, what: &str, done: impl Fn(&Shell) -> bool) {
        self.wait(what, 0.0, done);
    }

    fn wait(&mut self, what: &str, dt: f64, done: impl Fn(&Shell) -> bool) {
        let start = Instant::now();
        while !done(&self.rt.state) {
            assert!(start.elapsed() < PATIENCE, "never happened: {what}");
            self.frame(dt);
            std::thread::sleep(Duration::from_millis(2));
        }
        self.frame(0.0);
    }

    /// Draw frames until there is an element with this role and name. For what
    /// a feature loads by itself, after the shell has it.
    pub fn until_shown(&mut self, role: &str, name: &str) {
        let what = format!("{role} {name}");
        self.wait_until(&what, |ui| ui.has(role, name));
    }

    /// [`Ui::until_shown`] while the window's clock runs, for what a feature
    /// looks at again from time to time.
    pub fn until_shown_later(&mut self, role: &str, name: &str) {
        let start = Instant::now();
        while !self.has(role, name) {
            assert!(start.elapsed() < PATIENCE, "never happened: {role} {name}");
            self.frame(0.1);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Draw frames until the window says these words, such as an error.
    pub fn until_said(&mut self, words: &str) {
        self.wait_until(words, |ui| ui.says(words));
    }

    /// Draw frames until the app asked the system for what `done` accepts.
    pub fn until_outside(&mut self, what: &str, done: impl Fn(&Outside) -> bool) {
        self.wait_until(what, |ui| done(ui.outside()));
    }

    fn wait_until(&mut self, what: &str, mut done: impl FnMut(&mut Ui) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < PATIENCE, "never happened: {what}");
            self.frame(0.0);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Whether there is an element with this key.
    pub fn shows(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    /// Colours, place, focus and more of the element with this key.
    pub fn look(&self, key: &str) -> ElementInfo {
        let mut elements = self.rt.elements().into_iter();
        let found = elements.find(|e| e.key.as_deref() == Some(key) && !e.exiting);
        found.unwrap_or_else(|| panic!("no element {key}"))
    }

    pub fn has(&self, role: &str, name: &str) -> bool {
        !self.rt.find_all_by_role(role, name).is_empty()
    }

    /// Whether these words are somewhere in the window.
    pub fn says(&self, words: &str) -> bool {
        let elements = self.rt.elements().into_iter();
        let mut texts = elements.filter(|e| !e.exiting).filter_map(|e| e.text);
        texts.any(|t| t.contains(words))
    }

    /// The first element with this role and name, such as
    /// `("treeitem", "Plans")`.
    fn element(&self, role: &str, name: &str) -> ElementInfo {
        let found = self.rt.find_all_by_role(role, name);
        let first = found.into_iter().next();
        first.unwrap_or_else(|| panic!("no {role} named {name}"))
    }

    /// The middle of what can be seen of [`Ui::element`]. The pointer would
    /// miss one that is scrolled or squeezed away without a word.
    fn middle(&self, role: &str, name: &str) -> (f32, f32) {
        let [x, y, w, h] = self.element(role, name).visible;
        assert!(w > 0.0 && h > 0.0, "{role} {name} cannot be seen");
        (x + w / 2.0, y + h / 2.0)
    }

    /// Click the first element with this role and name.
    pub fn click(&mut self, role: &str, name: &str) {
        let (x, y) = self.middle(role, name);
        self.click_at(x, y);
    }

    /// Click a place of the window.
    pub fn click_at(&mut self, x: f32, y: f32) {
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.frame(0.0);
    }

    pub fn double_click(&mut self, role: &str, name: &str) {
        self.click(role, name);
        self.click(role, name);
    }

    pub fn right_click(&mut self, role: &str, name: &str) {
        let (x, y) = self.middle(role, name);
        self.right_click_at(x, y);
    }

    /// Right click a place of the window.
    pub fn right_click_at(&mut self, x: f32, y: f32) {
        self.rt.pointer_move(x, y);
        self.rt.secondary_down(x, y);
        self.rt.secondary_up(x, y);
        // Over a text Rune asks the system for a menu of its own too. A window
        // on Linux has none and says so at once. Without a window nobody would,
        // and the pointer would do nothing more while Rune waits.
        self.rt.resolve_popup(None).ok();
        self.frame(0.0);
    }

    /// Rest the pointer on an element.
    pub fn hover(&mut self, role: &str, name: &str) {
        let (x, y) = self.middle(role, name);
        self.rt.pointer_move(x, y);
        self.frame(0.0);
    }

    /// Drag one element onto the middle of another.
    pub fn drag(&mut self, from: (&str, &str), to: (&str, &str)) {
        let (from, to) = (self.middle(from.0, from.1), self.middle(to.0, to.1));
        self.drag_at(from, to);
    }

    /// One of several fingers comes down, moves or goes up.
    pub fn finger(&mut self, id: u64, phase: TouchPhase, (x, y): (f32, f32)) {
        self.rt.touch(id, phase, x, y, self.time);
        self.frame(1.0 / 60.0);
    }

    /// Move fingers that are down in small steps, all at the same time. Each
    /// goes from its first place to its second one.
    pub fn move_fingers(&mut self, fingers: &[(u64, Point, Point)]) {
        const STEPS: u8 = 8;
        for step in 1..=STEPS {
            let part = f32::from(step) / f32::from(STEPS);
            let at = |a: f32, b: f32| a + (b - a) * part;
            for (id, from, to) in fingers {
                let (x, y) = (at(from.0, to.0), at(from.1, to.1));
                self.rt.touch(*id, TouchPhase::Moved, x, y, self.time);
            }
            self.frame(1.0 / 60.0);
        }
    }

    pub fn tap_at(&mut self, at: (f32, f32)) {
        self.finger(1, TouchPhase::Started, at);
        self.finger(1, TouchPhase::Ended, at);
    }

    pub fn tap(&mut self, role: &str, name: &str) {
        let at = self.middle(role, name);
        self.tap_at(at);
    }

    /// Tap the element with this key.
    pub fn tap_key(&mut self, key: &str) {
        let [x, y, w, h] = self.look(key).visible;
        assert!(w > 0.0 && h > 0.0, "{key} cannot be seen");
        self.tap_at((x + w / 2.0, y + h / 2.0));
    }

    /// Hold a finger on an element until what it opens is there.
    pub fn long_press(&mut self, role: &str, name: &str) {
        let at = self.middle(role, name);
        self.finger(1, TouchPhase::Started, at);
        for _ in 0..40 {
            self.frame(1.0 / 60.0);
        }
        self.finger(1, TouchPhase::Ended, at);
    }

    /// The window of a small phone in a hand. A click or another move of the
    /// mouse makes the targets small again: go on with [`Ui::tap`].
    pub fn phone(&mut self) {
        self.rt.set_touch_controls(true);
        self.resize(360.0, 640.0);
        self.frame(0.5);
    }

    /// Check what is on screen now for a finger: everything that is pressed is
    /// large enough, and nothing stands beside the window.
    #[track_caller]
    pub fn fits_fingers(&self, place: &str) {
        let options = A11yAuditOptions::new().min_target_size(40.0);
        let small = self.rt.a11y_audit_with(&options).into_iter();
        let small = small
            .filter(|issue| issue.rule == A11yAuditRule::SmallTarget)
            // The text in a field of the kit that is only read. Nobody presses it.
            .filter(|issue| issue.key.as_deref() != Some("input"))
            .map(|issue| format!("{} {:?}: {}", issue.role, issue.key, issue.detail));
        let all = self.rt.elements();
        let width = self.rt.viewport().0;
        let beside = all.iter().filter(|e| {
            let [x, _, w, h] = e.rect;
            let within = |mut at: Option<usize>| {
                while let Some(i) = at {
                    if all[i].scroll_axes[0] {
                        return true;
                    }
                    at = all[i].parent;
                }
                false
            };
            let pressed = e.focusable || e.role == "button";
            let out = x < -0.5 || x + w > width + 0.5;
            pressed && out && w > 0.0 && h > 0.0 && !e.exiting && !e.inert && !within(e.parent)
        });
        let beside = beside.map(|e| {
            let name = e.key.as_deref().or(e.label.as_deref()).unwrap_or_default();
            format!("{} {name:?} is beside the window: {:?}", e.role, e.rect)
        });
        let wrong: Vec<_> = small.chain(beside).collect();
        assert!(wrong.is_empty(), "{place}:\n{}", wrong.join("\n"));
    }

    /// Drag with one finger.
    pub fn swipe(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.finger(1, TouchPhase::Started, from);
        self.move_fingers(&[(1, from, to)]);
        self.finger(1, TouchPhase::Ended, to);
    }

    /// Drag from place to place, in small steps as a hand does.
    pub fn drag_at(&mut self, from: (f32, f32), to: (f32, f32)) {
        const STEPS: u8 = 8;
        self.rt.pointer_move(from.0, from.1);
        self.rt.pointer_down(from.0, from.1);
        self.frame(0.0);
        for step in 1..=STEPS {
            let part = f32::from(step) / f32::from(STEPS);
            let at = |a: f32, b: f32| a + (b - a) * part;
            self.rt.pointer_move(at(from.0, to.0), at(from.1, to.1));
            self.frame(1.0 / 60.0);
        }
        self.rt.pointer_up(to.0, to.1);
        self.frame(0.0);
    }

    /// Turn the wheel over an element. Below zero shows what is further down.
    pub fn scroll(&mut self, role: &str, name: &str, dy: f32) {
        let (x, y) = self.middle(role, name);
        self.rt.wheel(x, y, dy);
        self.frame(0.0);
    }

    /// Drop files from another program on an element.
    pub fn drop_files(&mut self, files: &[PathBuf], role: &str, name: &str) {
        let at = Some(self.middle(role, name));
        self.rt.drag_files(files.to_vec(), at);
        self.frame(0.0);
        self.rt.drop_files(files.to_vec(), at);
        self.frame(0.0);
    }

    /// Choose `files` in the system's dialog the app has open, or cancel it
    /// with an empty list.
    pub fn answer_file_dialog(&mut self, kind: FileDialogKind, files: &[PathBuf]) {
        let open = self.rt.file_dialog().map(|(kind, _)| kind);
        assert_eq!(open, Some(kind), "the file dialog that is open");
        let files = (!files.is_empty()).then(|| files.to_vec());
        self.rt
            .resolve_file_dialog_files(files)
            .expect("it is open");
        self.frame(0.0);
    }

    /// The clipboard of this app, to read and to fill.
    pub fn clipboard(&self) -> &MemoryClipboard {
        &self.clipboard
    }

    pub fn copied(&self) -> String {
        let text = self.clipboard.text();
        text.map(|t| t.to_string()).unwrap_or_default()
    }

    /// Make the window this large, in points.
    pub fn resize(&mut self, width: f32, height: f32) {
        self.rt.set_viewport((width, height), 1.0);
        self.frame(0.0);
    }

    /// What the app asked the system to open so far. Nothing is really opened.
    pub fn outside(&mut self) -> &Outside {
        self.outside.addresses.extend(self.rt.take_url_requests());
        for request in self.rt.take_path_requests() {
            match request.action {
                PathAction::Open => self.outside.opened.push(request.path),
                PathAction::Reveal => self.outside.revealed.push(request.path),
            }
        }
        &self.outside
    }

    /// Click the element with this key.
    pub fn click_key(&mut self, key: &str) {
        assert!(self.shows(key), "no element {key}");
        self.rt.click(key);
        self.frame(0.0);
    }

    /// Click the field with this key and type into it.
    pub fn type_text(&mut self, field: &str, text: &str) {
        self.click_key(field);
        self.rt.ime(Ime::Commit(text.into()));
        self.frame(0.0);
    }

    /// Press keys, such as `ctrl+shift+p`, `escape` or `j`.
    pub fn keys(&mut self, chord: &str) {
        self.rt.key(key_event(chord));
        self.frame(0.0);
    }

    /// Press Ctrl and the key at a place of the keyboard, whatever it types:
    /// `ui.key_at("ctrl+shift", PhysicalKeyCode::Equal, '+')`.
    pub fn key_at(&mut self, mods: &str, code: PhysicalKeyCode, typed: char) {
        let mods = mods_of(mods.split('+'));
        let key = Key::Command(typed);
        let input = PhysicalInput::Key {
            key: code,
            mods,
            pressed: true,
            repeat: false,
            text: None,
            consumed_mods: Mods::NONE,
        };
        self.rt
            .physical_key_input(input, KeyEvent { key, mods }, Some(typed));
        self.frame(0.0);
    }

    /// Click the close button of the window. True when it closed at once.
    pub fn close(&mut self) -> bool {
        let closed = self.rt.request_close() == CloseResponse::Close;
        self.frame(0.0);
        closed
    }
}

fn mods_of<'a>(names: impl IntoIterator<Item = &'a str>) -> Mods {
    let mut mods = Mods::NONE;
    for name in names {
        match name {
            "ctrl" => (mods.ctrl, mods.cmd) = (true, true),
            "shift" => mods.shift = true,
            "alt" => mods.alt = true,
            _ => panic!("no modifier {name}"),
        }
    }
    mods
}

fn key_event(chord: &str) -> KeyEvent {
    let mut parts: Vec<&str> = chord.split('+').collect();
    let name = parts.pop().unwrap_or_default();
    let mods = mods_of(parts);
    let mut letters = name.chars();
    let key = match (name, letters.next(), letters.next()) {
        (_, Some(c), None) if mods.ctrl => Key::Command(c),
        (_, Some(_), None) => Key::Text(name.to_owned()),
        ("enter", ..) => Key::Enter,
        ("escape", ..) => Key::Escape,
        ("tab", ..) => Key::Tab,
        ("backspace", ..) => Key::Backspace,
        ("delete", ..) => Key::Delete,
        ("left", ..) => Key::Left,
        ("right", ..) => Key::Right,
        ("up", ..) => Key::Up,
        ("down", ..) => Key::Down,
        ("pageup", ..) => Key::PageUp,
        ("pagedown", ..) => Key::PageDown,
        ("space", ..) => Key::Text(" ".into()),
        ("home", ..) => Key::Home,
        ("end", ..) => Key::End,
        _ => panic!("no key {name} in {chord}"),
    };
    KeyEvent { key, mods }
}
