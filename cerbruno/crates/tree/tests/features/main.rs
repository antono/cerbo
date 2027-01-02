//! What a person does in the sidebar, and what is on the disk afterwards.
#![allow(clippy::disallowed_methods)] // The tests read and write as another program would.

mod changing;
mod moving;
mod rows;
mod temporary;
mod touch;
mod trash;
mod views;

use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use cerbo_core::object::{ObjectMeta, ObjectType, object_create_typed};
use cerbo_core::tree::tree_layout;
use cerbo_core::ui_settings::{UiSettings, load_ui_settings};
use cerbo_core::view::{ViewNode, view_create, view_nodes};
use cerbruno_shell::{Backend, Event, Lane, Plugin, SaveHold, Shell, Target, Viewer};
use cerbruno_testkit::{TestHome, TestVault, Ui};
use cerbruno_tree::PLUGIN;
use rune::{TextEdit, col};
use rune_kit::{KitCx, TextInput};

/// Stands for the viewers of the other features: it shows every object but an
/// archive, and has a field to type in.
static VIEWERS: Plugin = Plugin {
    name: "viewers",
    init: |s| s.insert(Typed::default()),
    viewers: &[Viewer {
        id: "any",
        fits: |s, target| {
            let entry = s.objects().entry(target.uuid()?)?;
            (!entry.title.ends_with(".zip")).then_some(1)
        },
        view: |s, cx, _| {
            let field = TextInput::new(&s.get::<Typed>().0)
                .label("Text")
                .on_edit_opt(|s: &mut Shell| Some(&mut s.get_mut::<Typed>().0))
                .build(&cx.kit());
            col().child(field.key("viewers-field"))
        },
        header: None,
        tabs: &[],
    }],
    ..Plugin::EMPTY
};

#[derive(Default)]
struct Typed(TextEdit);

struct App {
    // Closed before its folders are removed.
    ui: Ui,
    vault: TestVault,
    home: TestHome,
}

impl App {
    /// A vault of pages with these titles, the first one open.
    fn with(titles: &[&str]) -> App {
        App::new(|vault| {
            let made: Vec<String> = titles.iter().map(|t| vault.page(t, "text")).collect();
            made[0].clone()
        })
    }

    /// `fill` makes the objects and returns the page to open.
    fn new(fill: impl FnOnce(&TestVault) -> String) -> App {
        let home = TestHome::new();
        App::at(home, fill)
    }

    fn at(home: TestHome, fill: impl FnOnce(&TestVault) -> String) -> App {
        let vault = home.vault("notes");
        let first = fill(&vault);
        let ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN, &VIEWERS]);
        let mut app = App { ui, vault, home };
        app.until("the sidebar is read", |ui| !rows(ui).is_empty());
        app
    }

    /// Close the app and start it again.
    fn restart(self) -> App {
        let App { ui, vault, home } = self;
        drop(ui);
        let ui = Ui::open(&home, &vault, &[&PLUGIN, &VIEWERS]);
        let mut app = App { ui, vault, home };
        app.until("the sidebar is read", |ui| !rows(ui).is_empty());
        app
    }

    fn until(&mut self, what: &str, done: impl Fn(&Ui) -> bool) {
        let start = Instant::now();
        while !done(&self.ui) {
            let late = start.elapsed() > Duration::from_secs(20);
            assert!(!late, "never happened: {what}; rows {:?}", self.rows());
            self.ui.frame(0.1);
            std::thread::sleep(Duration::from_millis(2));
        }
        self.ui.frame(0.0);
    }

    fn until_rows(&mut self, wanted: &[&str]) {
        self.until(&format!("the rows {wanted:?}"), |ui| rows(ui) == wanted);
    }

    fn rows(&self) -> Vec<String> {
        rows(&self.ui)
    }

    /// Give everything that was asked for the time to happen, to see that
    /// something does not.
    fn settle(&mut self) {
        for _ in 0..60 {
            self.ui.frame(0.1);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Keep the threads of a lane at work until the answer is dropped.
    fn block(&mut self, lane: Lane, threads: usize) -> Vec<Sender<()>> {
        let one = |_| {
            let (release, wait) = channel::<()>();
            let work = move |_: &Backend| wait.recv().is_err();
            self.ui.rt.state.spawn(lane, work, |_, _, _| {});
            release
        };
        (0..threads).map(one).collect()
    }

    /// Git works on the files until the answer is dropped.
    fn git_works(&mut self) -> SaveHold {
        self.ui.rt.state.hold_saves("a test")
    }

    /// How often git was told that its status is old.
    fn writes(&self) -> usize {
        let heard = self.ui.heard().iter();
        heard.filter(|e| matches!(e, Event::VaultWritten)).count()
    }

    /// Choose an entry of the menu of a row.
    fn choose(&mut self, row: &str, item: &str) {
        self.ui.right_click("treeitem", row);
        self.until(item, |ui| ui.has("menuitem", item));
        self.ui.click("menuitem", item);
    }

    /// The entries of the menu that is open.
    fn menu(&self) -> Vec<String> {
        let elements = self.ui.rt.elements().into_iter();
        elements
            .filter(|e| e.role.starts_with("menuitem") && !e.exiting)
            .filter_map(|e| e.label)
            .collect()
    }

    /// A place in a row: 0 is its top and 1 its bottom.
    fn place(&self, row: &str, part: f32) -> (f32, f32) {
        let found = self.ui.rt.find_all_by_role("treeitem", row);
        let [x, y, w, h] = found.first().unwrap_or_else(|| panic!("no row {row}")).rect;
        (x + w / 2.0, y + h * part)
    }

    /// Drag a row to a place in another one.
    fn drag(&mut self, row: &str, on: &str, part: f32) {
        let (from, to) = (self.place(row, 0.5), self.place(on, part));
        self.ui.drag_at(from, to);
    }

    /// Hold a row over a place without letting go.
    fn hold(&mut self, row: &str, to: (f32, f32)) {
        let (x, y) = self.place(row, 0.5);
        self.ui.rt.pointer_move(x, y);
        self.ui.rt.pointer_down(x, y);
        self.ui.frame(0.0);
        for part in [0.3, 0.6, 1.0] {
            let at = |a: f32, b: f32| a + (b - a) * part;
            self.ui.rt.pointer_move(at(x, to.0), at(y, to.1));
            self.ui.frame(1.0 / 60.0);
        }
    }

    /// The row the keys act on: it has the ring around it.
    fn focused(&self) -> Option<String> {
        let elements = self.ui.rt.elements();
        let ring = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("tree-ring") && !e.exiting)?;
        elements[ring.parent?].label.clone()
    }

    /// Answer the question that is open with its red button.
    fn yes(&mut self) {
        self.ui.click_key("confirm-yes");
    }

    fn open(&self) -> Option<String> {
        self.ui.shell().target().uuid().map(str::to_owned)
    }

    /// Replace the text of the field of the dialog.
    fn fill(&mut self, text: &str) {
        self.ui.click_key("tree-dialog-field");
        self.ui.keys("ctrl+a");
        self.ui.keys("backspace");
        self.ui.rt.ime(rune::Ime::Commit(text.into()));
        self.ui.frame(0.0);
    }

    /// What `view.toml` of all notes has for a folder.
    fn order(&self, folder: &str) -> Vec<String> {
        let layout = tree_layout(self.vault.ctx()).expect("a layout");
        layout.order.get(folder).cloned().unwrap_or_default()
    }

    fn pinned(&self) -> Vec<String> {
        tree_layout(self.vault.ctx()).expect("a layout").pinned
    }

    fn meta(&self, uuid: &str) -> ObjectMeta {
        let file = self.vault.object(uuid).join("meta.ttl");
        ObjectMeta::read_from_file(&file).expect("a meta.ttl")
    }

    fn path(&self, uuid: &str) -> Option<String> {
        self.meta(uuid).virtual_path
    }

    fn settings(&self) -> UiSettings {
        load_ui_settings(self.home.dirs()).expect("settings")
    }

    /// Wait until the settings on the disk are so.
    fn until_saved(&mut self, done: impl Fn(&UiSettings) -> bool) {
        let dirs = self.home.dirs().clone();
        self.until("it is in the settings", |_| {
            load_ui_settings(&dirs).is_ok_and(|s| done(&s))
        });
    }

    fn vault_id(&self) -> String {
        self.vault.entry().id.clone()
    }

    fn nodes(&self, view: &str) -> Vec<ViewNode> {
        view_nodes(self.vault.ctx(), view).expect("a view.toml")
    }

    /// The entries of the trash that hold this object.
    fn in_trash(&self, uuid: &str) -> usize {
        let Ok(entries) = std::fs::read_dir(self.vault.path().join("trash")) else {
            return 0;
        };
        let names = entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned());
        names.filter(|n| n.ends_with(uuid)).count()
    }
}

/// The rows of the tree from top to bottom.
fn rows(ui: &Ui) -> Vec<String> {
    let elements = ui.rt.elements().into_iter();
    elements
        .filter(|e| e.role == "treeitem" && !e.exiting)
        .filter_map(|e| e.label)
        .collect()
}

/// Make an object as another program would.
fn make(vault: &TestVault, kind: ObjectType, title: &str, folder: Option<&str>) -> String {
    let run = |_: &str| Ok(Vec::new());
    object_create_typed(vault.ctx(), kind, title, folder.map(str::to_owned), &run)
        .expect("a new object")
}

/// A file attached to the vault. Only its name says what it is.
fn attach(vault: &TestVault, name: &str, folder: &str) -> String {
    let uuid = uuid::Uuid::new_v4().to_string();
    let mut meta = format!("a schema:MediaObject ;\n\tschema:name \"{name}\"");
    if !folder.is_empty() {
        meta.push_str(&format!(" ;\n\tcerbo:virtualPath \"{folder}\""));
    }
    vault.write_object(&uuid, &meta, &[(name, b"137")]);
    uuid
}

fn view(vault: &TestVault, title: &str, nodes: &[ViewNode]) -> String {
    let run = |_: &str| Ok(Vec::new());
    view_create(vault.ctx(), title, nodes, &run).expect("a new view")
}

fn object(uuid: &str) -> ViewNode {
    ViewNode::Object { uuid: uuid.into() }
}

fn folder(name: &str, children: Vec<ViewNode>) -> ViewNode {
    ViewNode::Folder {
        name: name.into(),
        children,
    }
}

fn target(ui: &Ui) -> Target {
    ui.shell().target().clone()
}
