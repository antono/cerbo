//! What the tests of this crate share: a small stand-in for the features
//! around it, and words for what they do and look at.

#![allow(dead_code)] // Each test program uses a part of it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::time::Duration;

use cerbo_core::agent::get_host;
use cerbo_core::vault::{Vault, vault_list};
use cerbruno_shell::{
    Backend, DocState, Event, Lane, Plugin, Services, Shell, SignInAnswer, SignInAsk, SignInDone,
    Start, Tab, VaultChoice, Viewer, icons,
};
use cerbruno_testkit::{TestHome, TestVault, Ui};
use rune::{FileDialogKind, Ime, TextStyle, Tx, col, text_input};

/// Every download of a test fails at once, except from this computer. A new
/// vault would fetch its ontologies from the internet.
pub const OFFLINE: &[(&str, &str)] = &[
    ("https_proxy", "http://127.0.0.1:1"),
    ("http_proxy", "http://127.0.0.1:1"),
    ("no_proxy", "127.0.0.1,localhost"),
];

/// What the person says to a question of a git server, in this order. After
/// the last answer they cancel.
static ANSWERS: Mutex<VecDeque<SignInAnswer>> = Mutex::new(VecDeque::new());
static ASKED: Mutex<Vec<SignInAsk>> = Mutex::new(Vec::new());

pub fn will_answer(answers: impl IntoIterator<Item = SignInAnswer>) {
    ANSWERS.lock().unwrap().extend(answers);
}

pub fn asked() -> Vec<SignInAsk> {
    ASKED.lock().unwrap().clone()
}

thread_local! {
    /// The person thinks about the question, when that was wanted.
    static THINKING: RefCell<(bool, Option<SignInDone>)> = const { RefCell::new((false, None)) };
}

/// Leave the next question open until [`answer`].
pub fn will_think() {
    THINKING.with_borrow_mut(|t| t.0 = true);
}

pub fn answer(ui: &mut Ui, answer: SignInAnswer) {
    let done = THINKING.take().1.expect("an open question");
    ui.rt.update(move |s, tx| done(s, answer, tx));
    ui.frame(0.0);
}

fn sign_in(s: &mut Shell, ask: SignInAsk, done: SignInDone, tx: &mut Tx) {
    ASKED.lock().unwrap().push(ask);
    if THINKING.with_borrow(|t| t.0) {
        THINKING.with_borrow_mut(|t| t.1 = Some(done));
        return;
    }
    let answer = ANSWERS.lock().unwrap().pop_front();
    done(s, answer.unwrap_or(SignInAnswer::Cancelled), tx);
}

/// Pages, and a tab for the agent that is not set up.
pub static AROUND: Plugin = Plugin {
    name: "around",
    init: |s| s.services_mut().sign_in = sign_in,
    viewers: &[Viewer {
        id: "page",
        fits: |s, target| s.doc_for(target).map(|_| 2),
        view: |s, _, _| {
            let Some(doc) = s.doc() else {
                return col();
            };
            text_input(doc.edit(), TextStyle::new(15.0, 400.0).lh(24.0))
                .key("around-text")
                .label("Text of the page")
                .w_full()
                .return_inserts_newline(true)
                .on_edit_opt(Shell::doc_edit)
                .on_input_change(Shell::doc_typed)
        },
        header: None,
        tabs: &["agent"],
    }],
    tabs: &[Tab {
        id: "agent",
        title: "Agent",
        icon: &icons::BOT,
        order: 4,
        badge: |_| None,
        view: |s, cx, _| {
            let Services { agent_setup, .. } = s.services();
            agent_setup(s, cx)
        },
    }],
    ..Plugin::EMPTY
};

pub static PLUGINS: &[&Plugin] = &[&cerbruno_vaults::PLUGIN, &AROUND];

pub fn open(home: &TestHome, vault: &TestVault) -> Ui {
    settled(Ui::open(home, vault, PLUGINS))
}

pub fn open_page(home: &TestHome, vault: &TestVault, uuid: &str) -> Ui {
    settled(Ui::open_page(home, vault, uuid, PLUGINS))
}

/// The app as it starts, with the vault that was open last.
pub fn start(home: &TestHome) -> Ui {
    settled(Ui::start(home, PLUGINS, Start::default()))
}

/// The app started for a folder that may not open yet.
pub fn start_in(home: &TestHome, folder: &Path) -> Ui {
    let start = Start {
        vault: VaultChoice::Folder(folder.into()),
        ..Start::default()
    };
    settled(Ui::start(home, PLUGINS, start))
}

fn settled(mut ui: Ui) -> Ui {
    for _ in 0..3 {
        ui.frame(0.1);
    }
    ui
}

/// Run an action of command mode or the menus.
pub fn run(ui: &mut Ui, id: &str) {
    let action = ui.shell().actions().find(|a| a.id == id);
    let action = action.unwrap_or_else(|| panic!("no action {id}"));
    ui.rt.update(move |s, tx| s.run(action, tx));
    ui.frame(0.0);
}

pub fn emit(ui: &mut Ui, event: Event) {
    ui.rt.update(move |s, tx| s.emit(event, tx));
    ui.frame(0.0);
}

/// Choose this folder in the dialog of the system, or cancel it.
pub fn choose(ui: &mut Ui, folder: Option<&Path>) {
    let folder: Vec<PathBuf> = folder.into_iter().map(Path::to_owned).collect();
    ui.answer_file_dialog(FileDialogKind::Folder, &folder);
}

/// The id of the open vault.
pub fn opened(ui: &Ui) -> Option<String> {
    ui.shell().vault().map(|v| v.id.clone())
}

pub fn until_vault(ui: &mut Ui, id: &str) {
    ui.until("the vault opens", |s| s.vault().is_some_and(|v| v.id == id));
    ui.frame(0.1);
}

pub fn until_gate(ui: &mut Ui) {
    ui.until("a question comes before the vault opens", |s| {
        s.gate().is_some()
    });
    ui.until_shown("button", "Cancel");
}

pub fn until_closed(ui: &mut Ui) {
    ui.until("the dialog closes", |s| !s.dialog_open());
    ui.frame(0.3);
}

/// The vaults in Cerbo's list, from the file.
pub fn vaults(home: &TestHome) -> Vec<Vault> {
    vault_list(home.dirs()).expect("the list").vaults
}

pub fn named(home: &TestHome, name: &str) -> Vault {
    let mut vaults = vaults(home).into_iter();
    vaults
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("no vault {name}"))
}

/// The paths agents may use without asking, from the file.
pub fn host_paths(home: &TestHome, vault: &TestVault) -> Vec<(PathBuf, bool)> {
    let host = get_host(home.dirs(), &vault.entry().id);
    host.paths.into_iter().map(|p| (p.path, p.write)).collect()
}

/// Everything written in the element with this key.
pub fn text_of(ui: &Ui, key: &str) -> String {
    let path = ui.look(key).path;
    let elements = ui.rt.elements().into_iter();
    let inside = elements.filter(|e| e.path.starts_with(&path) && !e.exiting);
    inside.filter_map(|e| e.text).collect::<Vec<_>>().join(" ")
}

/// Whether the caret is in this field.
pub fn has_caret(ui: &Ui, field: &str) -> bool {
    let path = ui.look(field).path;
    let elements = ui.rt.elements();
    elements
        .iter()
        .any(|e| e.focused && e.path.starts_with(&path))
}

/// Whether the button with this key can be pressed.
pub fn enabled(ui: &Ui, key: &str) -> bool {
    !ui.look(key).disabled
}

/// Type where the caret is.
pub fn typed(ui: &mut Ui, text: &str) {
    ui.rt.ime(Ime::Commit(text.into()));
    ui.frame(0.0);
}

/// Click the element with this key, after scrolling to it.
pub fn press(ui: &mut Ui, key: &str) {
    let to = key.to_owned();
    ui.rt.update(move |_, tx| tx.scroll_into_view(to));
    ui.frame(0.5);
    ui.click_key(key);
}

/// Replace the text of a field.
pub fn retype(ui: &mut Ui, field: &str, text: &str) {
    press(ui, field);
    ui.keys("ctrl+a");
    typed(ui, text);
}

/// Whether a screen reader calls the switch, box, choice or option with this
/// name on, checked or selected.
pub fn is_on(ui: &Ui, name: &str) -> bool {
    let tree = ui.rt.accessibility_tree();
    let mut nodes = tree.nodes.iter().map(|(_, node)| node);
    let node = nodes
        .find(|n| n.label() == Some(name) && (n.toggled().is_some() || n.is_selected().is_some()));
    let node = node.unwrap_or_else(|| panic!("{name} is neither on nor off"));
    node.toggled() == Some(rune::a11y::Toggled::True) || node.is_selected() == Some(true)
}

/// The lane for files stands still, so a job in it is seen while it runs. It
/// goes on when this is dropped.
pub fn hold_files(ui: &mut Ui) -> Sender<()> {
    let (go_on, wait) = std::sync::mpsc::channel::<()>();
    let (runs, running) = std::sync::mpsc::channel();
    let job = move |_: &Backend| {
        runs.send(()).ok();
        wait.recv().ok();
    };
    ui.rt.update(|s, _| s.spawn(Lane::Files, job, |_, _, _| {}));
    running.recv().expect("the lane is there");
    go_on
}

/// Every job for files that was asked for so far is done.
pub fn finish_files(ui: &mut Ui) {
    drop(hold_files(ui));
    ui.frame(0.0);
}

/// Type at the end of the open page.
pub fn write_on(ui: &mut Ui, text: &str) {
    ui.click_key("around-text");
    ui.keys("ctrl+end");
    typed(ui, text);
}

/// Whether the page can be saved: its files are replaced, so its folder decides.
pub fn allow_saving(vault: &TestVault, page: &str, allowed: bool) {
    let mode = if allowed { 0o755 } else { 0o555 };
    std::fs::set_permissions(vault.object(page), PermissionsExt::from_mode(mode)).unwrap();
}

/// Wait until the page could not be saved, and for what must not come of it.
pub fn until_not_saved(ui: &mut Ui) {
    let failed = |s: &Shell| {
        s.doc()
            .is_some_and(|d| matches!(d.state(), DocState::Failed(_)))
    };
    ui.until("the save fails", failed);
    for _ in 0..3 {
        finish_files(ui);
        ui.frame(0.1);
    }
}

/// Cerbo's list of vaults, which nobody can read until it is let go. So one
/// job outside the lane for files is seen while it runs.
pub struct HeldList {
    file: PathBuf,
    pipe: PathBuf,
    text: String,
    /// Only one reader gets the text, so the others have to wait.
    _files: Sender<()>,
}

pub fn hold_list(home: &TestHome, ui: &mut Ui) -> HeldList {
    let files = hold_files(ui);
    let file = home.dirs().config_dir.join("vaults.toml");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|_| "vaults = []\n".into());
    let pipe = home.path().join("pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    std::fs::remove_file(&file).ok();
    std::fs::hard_link(&pipe, &file).unwrap();
    HeldList {
        file,
        pipe,
        text,
        _files: files,
    }
}

impl HeldList {
    pub fn let_go(self) {
        let new = self.file.with_extension("new");
        std::fs::write(&new, &self.text).unwrap();
        // Waits for the reader, who has the pipe open then.
        let mut pipe = std::fs::File::create(&self.pipe).unwrap();
        std::fs::rename(new, &self.file).unwrap();
        std::io::Write::write_all(&mut pipe, self.text.as_bytes()).unwrap();
    }
}

/// No vault can move while this lives.
pub fn hold_moves(home: &TestHome) -> std::fs::File {
    let path = cerbo_core::vault_move::lock_path(&home.dirs().config_dir);
    let file = std::fs::File::create(path).unwrap();
    file.lock().unwrap();
    file
}

/// Wait for what is announced as an error, and answer its words.
pub fn until_error(ui: &mut Ui) -> String {
    for _ in 0..2000 {
        let alert = ui.rt.elements().into_iter().find(|e| e.role == "alert");
        if let Some(key) = alert.map(|e| e.path) {
            let inside = ui.rt.elements().into_iter();
            let inside = inside.filter(|e| e.path.starts_with(&key));
            return inside.filter_map(|e| e.text).collect::<Vec<_>>().join(" ");
        }
        std::thread::sleep(Duration::from_millis(5));
        ui.frame(0.0);
    }
    panic!("nothing went wrong");
}

/// What the person typed into the field with this key.
pub fn field(ui: &Ui, key: &str) -> String {
    let input = format!("{}/value/input", ui.look(key).path);
    let elements = ui.rt.elements().into_iter();
    let mut input = elements.filter(|e| e.path == input);
    input.next().and_then(|e| e.text).unwrap_or_default()
}

/// The example an empty field shows.
pub fn example(ui: &Ui, label: &str) -> String {
    let tree = ui.rt.accessibility_tree();
    let mut nodes = tree.nodes.iter().map(|(_, node)| node);
    let node = nodes.find(|n| n.label() == Some(label) && n.placeholder().is_some());
    let example = node.and_then(|n| n.placeholder());
    example.expect("a field with an example").to_owned()
}
