//! Databases and canvases, used like a person uses them.
#![allow(clippy::disallowed_methods)] // Tests write files as another program would.

mod canvas;
mod cells;
mod columns;
mod rows;
mod touch;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cerbo_core::object::{ObjectType, object_create_typed};
use cerbruno_data::PLUGIN;
use cerbruno_shell::{Action, Chord, Event, Flush, How, Lane, Plugin, Shell, Target};
use cerbruno_testkit::fixtures::{Hardware, Library};
use cerbruno_testkit::{TestHome, TestVault, Ui};
use rune::a11y::Role;
use rune::{ChordKey, Color, Ime, Key, KeyEvent, Mods};

/// The commands of the sidebar for the whole object (that is another crate).
/// They have the same keys as a cell and a card.
static COMMANDS: Plugin = Plugin {
    name: "commands",
    init: |s| s.insert(Commands::default()),
    actions: &[
        Action {
            id: "page.delete",
            keys: &[
                Chord::key(ChordKey::Delete),
                Chord::key(ChordKey::Backspace),
            ],
            outside_text: true,
            run: |s, _| s.get_mut::<Commands>().0.push("page.delete"),
            ..Action::EMPTY
        },
        Action {
            id: "page.rename",
            keys: &[Chord::key(ChordKey::Char('r'))],
            outside_text: true,
            run: |s, _| s.get_mut::<Commands>().0.push("page.rename"),
            ..Action::EMPTY
        },
    ],
    ..Plugin::EMPTY
};

/// Those of [`COMMANDS`] that ran.
#[derive(Default)]
struct Commands(Vec<&'static str>);

/// What "New" of the sidebar does (that is another crate): makes an untitled
/// object, opens it and asks for its title. Returns its uuid.
fn new_object(ui: &mut Ui, kind: ObjectType, title: &'static str) -> String {
    ui.rt.update(move |s: &mut Shell, _| {
        s.spawn_vault(
            Lane::Files,
            move |_, vault| {
                let none = |_: &str| Err("not a view".to_owned());
                object_create_typed(&vault.ctx(), kind, title, None, &none)
            },
            |s, made, tx| s.open(Target::object(made.unwrap()), How::Push, tx),
        );
    });
    ui.until_said(title);
    ui.rt
        .update(|s: &mut Shell, tx| s.emit(Event::EditTitle, tx));
    ui.frame(0.0);
    let uuid = ui.shell().target().uuid();
    uuid.unwrap().to_owned()
}

/// The app with one object open.
struct App {
    ui: Ui,
    object: String,
    vault: TestVault,
    home: TestHome,
}

impl App {
    fn open(home: TestHome, vault: TestVault, object: &str) -> App {
        let ui = Ui::open_page(&home, &vault, object, &[&PLUGIN]);
        App::with(ui, home, vault, object)
    }

    /// [`App::open`] with [`COMMANDS`].
    fn open_with_commands(home: TestHome, vault: TestVault, object: &str) -> App {
        let ui = Ui::open_page(&home, &vault, object, &[&PLUGIN, &COMMANDS]);
        App::with(ui, home, vault, object)
    }

    fn with(ui: Ui, home: TestHome, vault: TestVault, object: &str) -> App {
        App {
            ui,
            object: object.to_owned(),
            vault,
            home,
        }
    }

    fn library() -> (App, Library) {
        let home = TestHome::new();
        let vault = home.vault("notes");
        let made = vault.library();
        (App::open(home, vault, made.database), made)
    }

    fn hardware() -> (App, Hardware) {
        let home = TestHome::new();
        let vault = home.vault("notes");
        let made = vault.hardware();
        (App::open(home, vault, made.database), made)
    }

    /// A database "Mine" with one table `t` of these files.
    fn mine(schema: &str, rows: &str) -> App {
        let home = TestHome::new();
        let vault = home.vault("notes");
        App::mine_in(home, vault, schema, rows)
    }

    fn mine_in(home: TestHome, vault: TestVault, schema: &str, rows: &str) -> App {
        let uuid = "dc000137-0000-4000-8000-000000000137";
        vault.write_object(
            uuid,
            "a schema:Dataset ;\n\tschema:name \"Mine\"",
            &[
                ("schema.toml", schema.as_bytes()),
                ("tables/t.csv", rows.as_bytes()),
            ],
        );
        App::open(home, vault, uuid)
    }

    fn path(&self, file: &str) -> PathBuf {
        self.vault.object(&self.object).join(file)
    }

    fn file(&self, file: &str) -> String {
        std::fs::read_to_string(self.path(file)).unwrap_or_default()
    }

    /// Wait until `file` of the object has `part` in it.
    fn until_stored(&mut self, file: &str, part: &str) {
        self.until_file(file, part, |text| text.contains(part));
    }

    fn until_file(&mut self, file: &str, what: &str, is: impl Fn(&str) -> bool) {
        let start = Instant::now();
        while !is(&self.file(file)) {
            let late = start.elapsed() > Duration::from_secs(20);
            assert!(!late, "never in {file}: {what}\n{}", self.file(file));
            self.ui.frame(0.05);
            std::thread::sleep(Duration::from_millis(2));
        }
        self.ui.frame(0.0);
    }

    /// Give work that must not happen the time to happen.
    fn let_time_pass(&mut self) {
        for _ in 0..40 {
            self.ui.frame(0.05);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Type into what has the focus.
    fn write(&mut self, text: &str) {
        self.ui.rt.ime(Ime::Commit(text.to_owned()));
        self.ui.frame(0.0);
    }

    /// Type in place of what the focused field has.
    fn rewrite(&mut self, text: &str) {
        self.ui.keys("ctrl+a");
        self.ui.keys("backspace");
        self.write(text);
    }

    /// Press the key of one character.
    fn press(&mut self, typed: &str) {
        self.press_key(Key::Text(typed.to_owned()));
    }

    fn press_key(&mut self, key: Key) {
        let mods = Mods::NONE;
        self.ui.rt.key(KeyEvent { key, mods });
        self.ui.frame(0.0);
    }

    /// Let writes into `folder` of the object fail, or work again.
    fn allow_writes(&self, folder: &str, yes: bool) {
        use std::os::unix::fs::PermissionsExt;
        let mode = PermissionsExt::from_mode(if yes { 0o755 } else { 0o555 });
        std::fs::set_permissions(self.path(folder), mode).unwrap();
    }

    /// Ask for another page, as a click on a link does.
    fn leave_for(&mut self, page: &str) {
        let to = Target::object(page);
        self.ui.rt.update(|s, tx| s.open(to, How::Push, tx));
        self.ui.frame(0.0);
    }

    /// Somebody asks once whether everything is saved and does not wait for
    /// the answer, as when saving takes too long.
    fn ask_once(&mut self) {
        let flush = PLUGIN.flush.unwrap();
        self.ui.rt.update(move |s: &mut Shell, tx| {
            assert_eq!(flush(s, tx), Flush::Saving);
        });
    }

    /// Another part of the app closes what is open, as before its own dialog.
    fn close_dialogs(&mut self) {
        self.ui.rt.update(|s: &mut Shell, tx| s.close_dialogs(tx));
        self.ui.frame(0.5);
    }

    /// Close the window and wait until it did. Its clock stands still, so what
    /// is saved then is saved because the window closes.
    fn close_window(&mut self) {
        if self.ui.close() {
            return;
        }
        let start = Instant::now();
        while self.ui.rt.take_shell_request() != Some(rune::Shell::Close) {
            let late = start.elapsed() > Duration::from_secs(20);
            assert!(!late, "the window stays open");
            self.ui.frame(0.0);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The commands for the whole object that ran so far.
    fn commands(&self) -> &[&'static str] {
        &self.ui.shell().get::<Commands>().0
    }

    /// Nothing has the focus, as after a question that was answered.
    fn lose_focus(&mut self) {
        self.ui.rt.update(|_, tx| tx.blur());
        self.ui.frame(0.0);
        let mut elements = self.ui.rt.elements().into_iter();
        assert!(!elements.any(|e| e.focused));
    }

    /// The lower edge of an element in the window.
    fn bottom(&self, key: &str) -> f32 {
        let [_, y, _, h] = self.ui.look(key).rect;
        y + h
    }

    /// Whether other features were told that files of the vault changed.
    fn told_of_a_write(&self) -> bool {
        let mut heard = self.ui.heard().iter();
        heard.any(|e| matches!(e, Event::VaultWritten))
    }

    fn cell(&self, row: usize, column: usize) -> String {
        let look = self.ui.look(&cell(row, column));
        look.label.unwrap_or_default()
    }

    /// Wait until the cell shows `text`, also behind a dialog.
    fn until_cell(&mut self, row: usize, column: usize, text: &str) {
        let start = Instant::now();
        while !self.ui.shows(&cell(row, column)) || self.cell(row, column) != text {
            let late = start.elapsed() > Duration::from_secs(20);
            assert!(!late, "never in cell {row} {column}: {text}");
            self.ui.frame(0.05);
            std::thread::sleep(Duration::from_millis(2));
        }
        self.ui.frame(0.0);
    }

    fn click_cell(&mut self, row: usize, column: usize) {
        self.ui.click_key(&cell(row, column));
    }

    fn scroll_sideways(&mut self, dx: f32) {
        self.ui.rt.wheel_xy(600.0, 300.0, dx, 0.0);
        self.ui.frame(0.5);
    }

    /// Click "Yes" or "No" of the question, and wait until it went away.
    fn answer(&mut self, yes: bool) {
        self.ui
            .click_key(if yes { "confirm-yes" } else { "confirm-no" });
        self.ui.frame(0.5);
    }

    fn in_dialog(&self) -> bool {
        self.ui.shows("data-dialog-dialog")
    }

    fn until_closed(&mut self) {
        let start = std::time::Instant::now();
        while self.in_dialog() {
            assert!(start.elapsed().as_secs() < 20, "the dialog stays");
            self.ui.frame(0.05);
        }
    }

    /// Go to the cell with the keyboard, which brings it into view.
    fn go(&mut self, row: usize, column: usize) {
        self.scroll_sideways(5000.0);
        self.ui.click_key(&cell(row, 0));
        for _ in 0..column {
            self.ui.keys("right");
        }
        self.ui.frame(0.5);
        assert!(self.is_selected(row, column));
    }

    /// Select the cell and open its editor.
    fn edit(&mut self, row: usize, column: usize) {
        self.go(row, column);
        self.ui.keys("enter");
        // Popups come in with a short motion.
        self.ui.frame(0.5);
    }

    fn is_selected(&self, row: usize, column: usize) -> bool {
        let tree = self.ui.rt.accessibility_tree();
        let nodes: HashMap<_, _> = tree.nodes.iter().map(|(id, n)| (*id, n)).collect();
        let count = |role| nodes.values().filter(|n| n.role() == role).count();
        let columns = count(Role::ColumnHeader);
        // The cells from the top, as a screen reader walks them.
        let mut waiting = vec![tree.tree.as_ref().unwrap().root];
        let mut cells = Vec::new();
        while let Some(node) = waiting.pop().map(|id| nodes[&id]) {
            waiting.extend(node.children().iter().rev());
            if node.role() == Role::GridCell {
                cells.push(node.is_selected() == Some(true));
            }
        }
        cells.iter().filter(|selected| **selected).count() == 1 && cells[row * columns + column]
    }

    /// Whether the ground of the element is tinted, which marks a problem.
    fn is_marked(&self, key: &str) -> bool {
        let fill = self.ui.look(key).fill;
        fill == Color::srgb(0xef4444).alpha(0.12) || fill == Color::srgb(0xf59e0b).alpha(0.12)
    }

    /// The names in the open list of choices, from the top.
    fn choices(&self) -> Vec<String> {
        let elements = self.ui.rt.elements().into_iter();
        let options = elements.filter(|e| e.role == "option" && !e.exiting);
        options.filter_map(|e| e.accessible_name).collect()
    }

    /// Open the menu of this button and choose from it.
    fn menu(&mut self, button: &str, item: &str) {
        self.ui.click("button", button);
        self.ui.frame(0.5);
        self.ui.click("menuitem", item);
        self.ui.frame(0.5);
    }
}

fn cell(row: usize, column: usize) -> String {
    format!("data-cell-{row}-{column}")
}
