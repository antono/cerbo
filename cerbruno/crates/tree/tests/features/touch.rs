//! The sidebar on a phone: everything is large enough for a finger, and what
//! the mouse does by hovering and dragging is in a menu.

use cerbo_core::object::object_delete;
use cerbruno_shell::How;
use rune::{Ime, TouchPhase};

use super::*;

impl App {
    /// Open the drawer of the tree, if it is closed.
    pub(super) fn drawer(&mut self) {
        self.ui.frame(0.5);
        if !self.ui.shows("tree") {
            self.ui.tap_key("toggle-tree");
        }
        self.until("the drawer", |ui| ui.shows("tree") && !rows(ui).is_empty());
        self.ui.frame(0.5);
    }

    /// Wait for something and check all that is on screen with it.
    pub(super) fn fits(&mut self, role: &str, name: &str) {
        self.until(name, |ui| ui.has(role, name));
        self.ui.frame(0.5);
        self.ui.fits_fingers(name);
    }

    /// Hold a finger on a row and choose from its menu.
    fn hold_and_choose(&mut self, row: &str, item: &str) {
        self.drawer();
        self.ui.long_press("treeitem", row);
        self.fits("menuitem", item);
        self.ui.tap("menuitem", item);
        self.ui.frame(0.5);
    }

    /// Replace the text of the field of the dialog.
    fn type_by_touch(&mut self, text: &str) {
        self.until("the dialog", |ui| ui.shows("tree-dialog-field"));
        self.ui.frame(0.5);
        self.ui.fits_fingers("the dialog");
        self.ui.tap_key("tree-dialog-field");
        self.ui.keys("ctrl+a");
        self.ui.keys("backspace");
        self.ui.rt.ime(Ime::Commit(text.into()));
        self.ui.frame(0.5);
    }

    /// Hold a finger on the empty space below the rows.
    fn hold_empty_space(&mut self) {
        let [x, y, w, h] = self.ui.look("tree-rows").rect;
        let at = (x + w / 2.0, y + h - 20.0);
        self.ui.finger(1, TouchPhase::Started, at);
        for _ in 0..40 {
            self.ui.frame(1.0 / 60.0);
        }
        self.ui.finger(1, TouchPhase::Ended, at);
    }
}

fn garden(vault: &TestVault) -> String {
    make(vault, ObjectType::Note, "Beans", Some("garden/beds"));
    make(vault, ObjectType::Note, "Bread", Some("kitchen"));
    vault.page("Apple", "text")
}

fn folder_of(ui: &Ui, title: &str) -> Option<String> {
    let found = ui.shell().objects().by_title(title);
    found.first()?.virtual_path.clone()
}

#[test]
fn a_page_is_renamed_moved_and_deleted_from_the_menu_of_its_row() {
    let mut app = App::new(garden);
    app.ui.phone();
    app.drawer();
    app.ui.fits_fingers("the tree");
    app.hold_and_choose("Bread", "Rename");
    app.type_by_touch("Rye");
    app.ui.tap_key("tree-dialog-yes");
    app.until("its name", |ui| {
        ui.shell().objects().by_title("Rye").len() == 1
    });

    app.hold_and_choose("Rye", "Move to…");
    app.type_by_touch("gar");
    app.fits("option", "garden");
    app.ui.tap("option", "garden");
    app.ui.frame(0.5);
    app.ui.tap_key("tree-dialog-yes");
    app.until("its folder", |ui| {
        folder_of(ui, "Rye").as_deref() == Some("garden")
    });

    app.hold_and_choose("Rye", "Delete");
    app.until("the question", |ui| ui.shows("confirm-yes"));
    app.ui.frame(0.5);
    app.ui.fits_fingers("the question");
    app.ui.tap_key("confirm-yes");
    app.until("it is gone", |ui| {
        ui.shell().objects().by_title("Rye").is_empty()
    });
}

#[test]
fn a_folder_is_renamed_and_moved_from_its_menu() {
    let mut app = App::new(garden);
    app.ui.phone();
    app.hold_and_choose("kitchen", "Rename folder");
    app.type_by_touch("bakery");
    app.ui.tap_key("tree-dialog-yes");
    app.until("its name", |ui| {
        folder_of(ui, "Bread").as_deref() == Some("bakery")
    });

    app.hold_and_choose("garden", "Move to…");
    app.type_by_touch("garden/beds");
    assert!(app.ui.says("a folder cannot be in itself"));
    app.type_by_touch("bakery");
    app.ui.tap_key("tree-dialog-yes");
    app.until("its folder", |ui| {
        folder_of(ui, "Beans").as_deref() == Some("bakery/garden/beds")
    });

    // And back to the root.
    app.hold_and_choose("garden", "Move to…");
    app.type_by_touch("");
    app.ui.tap_key("tree-dialog-yes");
    app.until("the root", |ui| {
        folder_of(ui, "Beans").as_deref() == Some("garden/beds")
    });
}

#[test]
fn folders_are_offered_for_a_word_that_is_not_finished() {
    let mut app = App::new(garden);
    app.ui.phone();
    app.hold_and_choose("Beans", "Move to…");
    app.type_by_touch("");
    let word = Ime::Preedit("gar".into(), Some((3, 3)), Vec::new());
    app.ui.rt.ime(word);
    app.ui.frame(0.0);
    app.ui.frame(0.5);
    app.ui.tap("option", "garden");
    app.ui.frame(0.0);
    app.ui.tap_key("tree-dialog-yes");
    app.until("the move", |ui| {
        folder_of(ui, "Beans").as_deref() == Some("garden")
    });
}

#[test]
fn a_finger_on_the_empty_space_opens_its_menu() {
    let mut app = App::new(garden);
    app.ui.phone();
    app.drawer();
    app.hold_empty_space();
    app.fits("menuitem", "New folder");
    assert_eq!(
        app.menu(),
        [
            "New note",
            "New view",
            "New database",
            "New canvas",
            "New folder"
        ]
    );
    assert!(!app.ui.says("Ctrl+N"), "no keys");
    app.ui.tap("menuitem", "New folder");
    app.type_by_touch("attic");
    app.ui.tap_key("tree-dialog-yes");
    app.until("the folder", |ui| !ui.shows("tree-dialog-field"));
    assert_eq!(app.pinned(), ["attic"]);
}

#[test]
fn a_long_tree_scrolls_to_the_open_row_and_keeps_its_place() {
    let titles: Vec<String> = (0..60).map(|i| format!("Page {i:02}")).collect();
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    let mut app = App::with(&titles);
    let scrolled = |ui: &Ui| ui.rt.scroll_offset_f64("tree-rows").unwrap().1;
    app.until("the first rows", |ui| ui.has("treeitem", "Page 05"));
    app.ui.scroll("treeitem", "Page 05", -400.0);
    app.ui.frame(1.0);
    app.ui.frame(1.0);
    let place = scrolled(&app.ui);
    assert!(place > 100.0, "{place}");

    // The same row is at the top, though all of them are higher.
    app.ui.phone();
    app.drawer();
    let larger = place * 44.0 / 28.0;
    let now = scrolled(&app.ui);
    assert!((now - larger).abs() < 1.0, "{now} and not {larger}");
    // Beside the drawer.
    app.ui.tap_at((350.0, 400.0));
    app.until("it is closed", |ui| !ui.shows("tree"));

    let last = app.ui.shell().objects().by_title("Page 50")[0].uuid.clone();
    let wanted = Target::object(last.clone());
    app.ui.rt.update(move |s, tx| s.open(wanted, How::Push, tx));
    app.until("it opens", |ui| target(ui).uuid() == Some(last.as_str()));
    app.drawer();
    let (row, list) = (app.ui.look(&last), app.ui.look("tree-rows"));
    assert_eq!(row.visible[3], 44.0);
    let below = list.rect[1] + list.rect[3] - (row.rect[1] + row.rect[3]);
    assert!((0.0..44.0).contains(&below), "{below} below the row");
}

#[test]
fn the_views_and_the_types_are_chosen_with_a_finger() {
    let mut app = App::new(|vault| {
        let note = make(vault, ObjectType::Note, "Ann", Some("people"));
        view(vault, "Work", &[folder("Now", vec![object(&note)])]);
        note
    });
    app.ui.phone();
    app.drawer();
    app.ui.tap("button", "Show types");
    app.fits("menuitemcheckbox", "Notes");
    app.ui.keys("escape");
    app.drawer();
    app.ui.tap("combobox", "Sidebar view");
    app.fits("option", "Work");
    app.ui.tap("option", "Work");
    app.until_rows(&["Now", "Ann"]);
    app.fits("button", "View menu: Work");

    // The rows of a view have a menu too.
    app.ui.long_press("treeitem", "Ann");
    app.fits("menuitem", "Remove from view");
    app.ui.keys("escape");
    app.drawer();

    app.ui.tap("button", "View menu: Work");
    app.fits("menuitem", "Rename view");
    app.ui.tap("menuitem", "Rename view");
    app.type_by_touch("Desk");
    app.ui.tap_key("tree-dialog-yes");
    app.drawer();
    app.fits("button", "View menu: Desk");
    app.ui.tap("button", "View menu: Desk");
    app.fits("menuitem", "Delete view");
    app.ui.tap("menuitem", "Delete view");
    app.until("the question", |ui| ui.shows("confirm-yes"));
    app.ui.frame(0.5);
    app.ui.fits_fingers("the question");
}

#[test]
fn why_a_view_cannot_be_read_needs_no_pointer() {
    let mut app = App::new(|vault| {
        let work = view(vault, "Work", &[]);
        let file = vault.object(&work).join("view.toml");
        std::fs::write(file, "node = 137").unwrap();
        vault.page("First", "text")
    });
    app.ui.phone();
    app.drawer();
    app.ui.tap("combobox", "Sidebar view");
    app.fits("option", "Work");
    app.ui.tap("option", "Work");
    app.ui.until_said("This view could not be loaded.");
    app.ui.frame(0.5);
    app.ui.fits_fingers("the view");
    let said = app.ui.look("tree-view-error").text.unwrap();
    assert!(
        said.len() > "This view could not be loaded. ".len(),
        "{said}"
    );
}

#[test]
fn the_trash_fits_a_phone() {
    let long = "A page with quite a long title for a phone";
    let mut app = App::with(&["First", long]);
    let uuid = app.ui.shell().objects().by_title(long)[0].uuid.clone();
    object_delete(app.vault.ctx(), &uuid).unwrap();
    app.until("the trash has it", |ui| ui.has("button", "Trash: 1 object"));
    app.ui.phone();
    app.ui.tap_key("tree-trash");
    app.fits("button", "Restore");
    let elements = app.ui.rt.elements();
    let title = elements.iter().find(|e| e.text.as_deref() == Some(long));
    let width = title.expect("its title").rect[2];
    assert!(width > 100.0, "{width} for the title");
    assert!(app.ui.says("Note · deleted just now"));
    app.ui.tap("button", "Empty trash");
    app.until("the question", |ui| ui.shows("confirm-no"));
    app.ui.frame(0.5);
    app.ui.fits_fingers("the question");
    app.ui.tap_key("confirm-no");
    app.ui.frame(0.5);
    app.ui.tap("button", "Restore");
    app.until("it is back", |ui| {
        ui.shell().objects().entry(&uuid).is_some()
    });
}
