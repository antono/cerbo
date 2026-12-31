//! Making, renaming and deleting objects and folders, and the menus that do it.

use cerbo_core::object::{ObjectType, object_delete};
use cerbo_core::tree::folder_create;
use cerbruno_shell::{Event, Mode};
use cerbruno_testkit::covers;

use super::*;

const NEW: [&str; 5] = [
    "New note",
    "New view",
    "New database",
    "New canvas",
    "New folder",
];

/// A page, and a folder with one.
fn app() -> App {
    let mut app = App::new(|vault| {
        make(vault, ObjectType::Note, "Inside", Some("box"));
        vault.page("First", "# First\n\ntext\n")
    });
    app.until_rows(&["box", "Inside", "First"]);
    app
}

fn uuid(app: &App, title: &str) -> String {
    let found = app.ui.shell().objects().by_title(title);
    found[0].uuid.clone()
}

fn edits_title(ui: &Ui) -> bool {
    ui.heard().iter().any(|e| matches!(e, Event::EditTitle))
}

impl App {
    fn open_space_menu(&mut self) {
        let [x, y, w, h] = self.ui.look("tree-rows").rect;
        let (x, y) = (x + w / 2.0, y + h - 20.0);
        self.ui.rt.pointer_move(x, y);
        self.ui.rt.secondary_down(x, y);
        self.ui.rt.secondary_up(x, y);
        self.ui.frame(0.0);
        self.ui.until_shown("menuitem", "New folder");
    }

    fn until_open(&mut self, title: &str) {
        self.until(title, |ui| {
            let target = target(ui);
            let open = target.uuid().map(|u| ui.shell().objects().label(u));
            open == Some(title)
        });
    }
}

#[test]
fn ctrl_n_makes_one_note_at_once_even_over_a_dialog() {
    covers!("shell-09", "tree-26", "tree-27");
    let mut app = app();
    app.choose("box", "New folder here");
    assert!(app.ui.shows("tree-dialog-field"));
    app.ui.keys("ctrl+n");
    assert!(!app.ui.shows("tree-dialog-field"));
    app.until_rows(&["box", "Inside", "First", "Untitled"]);
    app.until_open("Untitled");
    let made = uuid(&app, "Untitled");
    // It is ready to write, with the title to type first.
    assert_eq!(app.ui.shell().mode(), Mode::Write);
    app.until("the title is edited", edits_title);
    assert_eq!(app.meta(&made).title, "Untitled");
    assert_eq!(app.vault.read(&made).lines().next(), Some("# Untitled"));
    assert_eq!(app.meta(&made).object_type, ObjectType::Note);
    // One and no more, and no folder.
    app.settle();
    assert_eq!(app.rows(), ["box", "Inside", "First", "Untitled"]);
    assert_eq!(app.pinned(), Vec::<String>::new());
}

#[test]
fn the_new_menus_list_the_five_kinds_in_one_order() {
    covers!("tree-28", "tree-29", "tree-30", "tree-31", "viewers-05");
    let mut app = app();
    app.ui.click("button", "New");
    app.ui.until_shown("menuitem", "New folder");
    assert_eq!(app.menu(), NEW);
    app.ui.keys("escape");
    app.until("it closed", |ui| !ui.has("menuitem", "New folder"));
    app.open_space_menu();
    assert_eq!(app.menu(), NEW);
    app.ui.keys("escape");
    app.until("it closed", |ui| !ui.has("menuitem", "New folder"));
    // The palette offers the actions of the same names.
    let offered: Vec<String> = PLUGIN
        .actions
        .iter()
        .filter(|a| !a.hidden && (a.when)(app.ui.shell()))
        .map(|a| (a.label)(app.ui.shell()))
        .filter(|label| label.starts_with("New "))
        .collect();
    assert_eq!(offered, NEW);
    // A folder offers what has a place in the tree.
    app.ui.right_click("treeitem", "box");
    app.ui.until_shown("menuitem", "Rename folder");
    assert_eq!(
        app.menu(),
        [
            "New note here",
            "New database here",
            "New canvas here",
            "New folder here",
            "Rename folder",
            "Move up",
            "Move down",
        ]
    );
    app.ui.keys("escape");

    // Without a vault there is nothing to make.
    app.ui.rt.update(|s, tx| s.close_vault(tx));
    app.until("no vault", |ui| ui.shell().vault().is_none());
    app.ui.frame(1.0);
    let elements = app.ui.rt.elements();
    let of_menu = |e: &&rune::ElementInfo| e.role == "button" && e.label.as_deref() == Some("New");
    assert!(elements.iter().find(of_menu).is_none_or(|e| e.disabled));
    let on = |id: &str| {
        let action = PLUGIN.actions.iter().find(|a| a.id == id).unwrap();
        (action.when)(app.ui.shell())
    };
    assert!(!on("page.new") && !on("object.new.view") && !on("folder.new"));
}

#[test]
fn every_kind_is_made_with_a_name_to_change() {
    covers!("tree-26", "tree-30", "tree-31", "viewers-05");
    let mut app = app();
    for (item, title, kind) in [
        ("New database", "Untitled database", ObjectType::Database),
        ("New canvas", "Untitled canvas", ObjectType::Canvas),
    ] {
        app.ui.click("button", "New");
        app.ui.until_shown("menuitem", item);
        app.ui.click("menuitem", item);
        app.until_open(title);
        let edits = |ui: &Ui| {
            let heard = ui.heard().iter();
            heard.filter(|e| matches!(e, Event::EditTitle)).count()
        };
        let wanted = if kind == ObjectType::Database { 1 } else { 2 };
        app.until("its title is edited", |ui| edits(ui) == wanted);
        let made = uuid(&app, title);
        assert_eq!(app.meta(&made).object_type, kind);
        assert_eq!(app.path(&made), None);
    }
    let database = app.vault.object(&uuid(&app, "Untitled database"));
    let tables = std::fs::read_dir(database.join("tables")).unwrap();
    let tables: Vec<_> = tables.flatten().map(|t| t.file_name()).collect();
    assert_eq!(tables, ["Table.csv"]);

    // In a folder, from its menu.
    app.choose("box", "New canvas here");
    app.until("it is in the folder", |ui| {
        let canvases = ui.shell().objects().by_title("Untitled canvas");
        canvases
            .iter()
            .any(|c| c.virtual_path.as_deref() == Some("box"))
    });
}

#[test]
fn a_new_view_is_shown_and_asks_for_its_name() {
    covers!("tree-26", "tree-31");
    let mut app = app();
    app.ui.click("button", "New");
    app.ui.until_shown("menuitem", "New view");
    app.ui.click("menuitem", "New view");
    app.ui.until_said("Rename View");
    app.fill("Work");
    app.ui.keys("enter");
    app.ui.until_shown("button", "View menu: Work");
    assert!(app.rows().is_empty());
    let id = app.vault_id();
    let view = app.settings().active_views[&id].clone();
    assert_eq!(app.meta(&view).title, "Work");
    assert_eq!(app.meta(&view).object_type, ObjectType::View);
    // The open page stays.
    assert_eq!(app.open(), Some(uuid(&app, "First")));
}

#[test]
fn a_note_made_in_a_folder_or_a_view_belongs_there() {
    covers!("tree-27", "tree-20");
    let mut work = String::new();
    let mut app = App::new(|vault| {
        make(vault, ObjectType::Note, "Inside", Some("box"));
        let first = vault.page("First", "text");
        work = view(vault, "Work", &[object(&first)]);
        first
    });
    // The button on the row of the folder.
    app.ui.hover("treeitem", "box");
    app.ui.until_shown("button", "New note here");
    app.ui.click("button", "New note here");
    app.until_rows(&["box", "Inside", "Untitled", "First"]);
    let made = uuid(&app, "Untitled");
    assert_eq!(app.path(&made).as_deref(), Some("box"));
    assert_eq!(app.nodes(&work).len(), 1);

    let show = Event::ShowView(work.clone());
    app.ui.rt.update(move |s, tx| s.emit(show, tx));
    app.until_rows(&["First"]);
    app.ui.keys("ctrl+n");
    app.until_rows(&["First", "Untitled"]);
    let nodes = app.nodes(&work);
    assert_eq!(nodes.len(), 2);
    assert_ne!(nodes[1], object(&made), "a new one");
    // Only notes go into the view.
    app.ui.click("button", "New");
    app.ui.until_shown("menuitem", "New canvas");
    app.ui.click("menuitem", "New canvas");
    app.until_open("Untitled canvas");
    app.settle();
    assert_eq!(app.nodes(&work).len(), 2);
    assert_eq!(app.rows(), ["First", "Untitled"]);
}

#[test]
fn a_new_folder_is_asked_for_and_shown_open() {
    covers!("tree-22", "tree-26", "tree-29");
    let mut app = app();
    app.open_space_menu();
    app.ui.click("menuitem", "New folder");
    assert!(app.ui.says("New Folder"));
    assert!(
        app.ui
            .says("The folder stays in the sidebar while empty, until you delete it.")
    );
    // Nothing is made before it has a name.
    app.ui.keys("enter");
    app.settle();
    assert!(app.ui.shows("tree-dialog-field"));
    app.fill("box");
    app.ui.keys("enter");
    app.ui.until_said("folder already exists: box");
    app.fill("/box");
    assert!(app.ui.says("leading or trailing slash"));
    app.fill("attic/old");
    app.ui.click_key("tree-dialog-yes");
    app.until_rows(&["attic", "old", "box", "Inside", "First"]);
    assert_eq!(app.pinned(), ["attic/old"]);

    // Inside another folder, which was closed.
    app.ui.click("treeitem", "box");
    app.until_rows(&["attic", "old", "box", "First"]);
    app.choose("box", "New folder here");
    // Nobody did anything wrong yet.
    let wrong = "leading or trailing slash";
    assert!(!app.ui.says(wrong));
    app.ui.keys("enter");
    assert!(app.ui.says(wrong), "why nothing happens");
    app.ui.keys("escape");
    app.ui.frame(1.0);
    app.choose("box", "New folder here");
    assert!(!app.ui.says(wrong));
    app.ui.keys("e");
    app.ui.keys("enter");
    app.until_rows(&["attic", "old", "box", "e", "Inside", "First"]);
    assert_eq!(app.pinned(), ["attic/old", "box/e"]);
}

#[test]
fn a_folder_is_renamed_with_everything_in_it() {
    covers!("tree-20");
    let mut app = App::new(|vault| {
        make(vault, ObjectType::Note, "Deep", Some("box/red"));
        make(vault, ObjectType::Note, "Inside", Some("box"));
        folder_create(vault.ctx(), "box/none").unwrap();
        attach(vault, "scan.png", "box");
        vault.page("First", "# First\n\ntext\n")
    });
    app.until_rows(&["box", "none", "red", "Deep", "Inside", "First"]);
    app.ui.hover("treeitem", "red");
    app.ui.until_shown("button", "Rename folder");
    app.ui.click("button", "Rename folder");
    for words in ["Rename Folder", "Folder:", "box/red", "box/"] {
        assert!(app.ui.says(words), "{words}");
    }
    app.fill("");
    assert!(app.ui.says("name must not be empty"));
    app.fill("blue");
    assert!(app.ui.says("Every page under box/red moves to box/blue."));
    app.ui.keys("enter");
    app.until_rows(&["box", "blue", "Deep", "none", "Inside", "First"]);
    assert_eq!(app.path(&uuid(&app, "Deep")).as_deref(), Some("box/blue"));

    app.choose("box", "Rename folder");
    app.fill("crate");
    app.ui.click_key("tree-dialog-yes");
    app.until_rows(&["crate", "blue", "Deep", "none", "Inside", "First"]);
    assert_eq!(app.path(&uuid(&app, "Deep")).as_deref(), Some("crate/blue"));
    // Also what the filter hides, and the folder that is only stored.
    assert_eq!(app.path(&uuid(&app, "scan.png")).as_deref(), Some("crate"));
    assert_eq!(app.pinned(), ["crate/none"]);
}

/// How far down the letters of each text in the element with this key reach.
fn feet(ui: &mut Ui, key: &str) -> Vec<usize> {
    let elements = ui.rt.elements();
    let of = elements.iter().position(|e| e.key.as_deref() == Some(key));
    let left = elements[of.expect("the element")].rect[0];
    let texts = elements
        .iter()
        .filter(|e| e.parent == of && e.text.is_some());
    let places: Vec<_> = texts
        .map(|e| {
            let from = (e.rect[0] - left) as usize;
            from..from + e.rect[2] as usize
        })
        .collect();
    let pixels = ui.rt.capture_subtree_pixels(key).expect("pixels");
    let ((width, height), bytes) = (pixels.size(), pixels.rgba());
    let is_ink = |x: usize, y: usize| bytes[(y * width as usize + x) * 4 + 3] > 128;
    let lowest = |place: std::ops::Range<usize>| {
        let mut rows = (0..height as usize).rev();
        rows.find(|y| place.clone().any(|x| is_ink(x, *y)))
    };
    places
        .into_iter()
        .map(|place| lowest(place).expect("letters"))
        .collect()
}

#[test]
fn a_label_in_a_dialog_stands_on_the_line_of_its_value() {
    let mut app = app();
    app.choose("box", "Rename folder");
    app.ui.frame(1.0);
    // "Folder:" and "box": no letter goes below the line.
    let feet = feet(&mut app.ui, "tree-dialog-fact-0");
    let [label, value] = feet[..] else {
        panic!("{feet:?}")
    };
    assert!(label.abs_diff(value) <= 1, "{label} and {value}");
}

#[test]
fn what_could_not_be_moved_with_its_folder_is_told() {
    covers!("tree-20");
    let mut app = app();
    let inside = uuid(&app, "Inside");
    // Nobody can write a file that is a folder.
    let folder = app.vault.object(&inside);
    let mut mode = std::fs::metadata(&folder).unwrap().permissions();
    use std::os::unix::fs::PermissionsExt;
    mode.set_mode(0o555);
    std::fs::set_permissions(&folder, mode.clone()).unwrap();
    app.choose("box", "Rename folder");
    app.fill("crate");
    app.ui.keys("enter");
    app.ui.until_said("1 pages could not be moved");
    assert!(app.ui.says(&format!("{inside}: ")));
    mode.set_mode(0o755);
    std::fs::set_permissions(&folder, mode).unwrap();
}

#[test]
fn a_page_is_renamed_from_the_menus_and_with_r() {
    covers!("tree-23", "shell-23", "tree-17");
    let mut app = app();
    let first = uuid(&app, "First");
    app.ui.click("button", "More actions");
    app.ui.until_shown("menuitem", "Rename note");
    app.ui.click("menuitem", "Rename note");
    for words in ["Rename Page", "Current Title:", "First"] {
        assert!(app.ui.says(words), "{words}");
    }
    app.fill("Second");
    app.ui.keys("enter");
    app.until_rows(&["box", "Inside", "Second"]);
    assert_eq!(app.meta(&first).title, "Second");
    assert_eq!(app.vault.read(&first).lines().next(), Some("# Second"));

    // The key acts on the focused row, and the page opens after it.
    app.ui.click("treeitem", "Second");
    app.ui.keys("up");
    assert_eq!(app.focused().as_deref(), Some("Inside"));
    app.ui.keys("r");
    assert!(app.ui.says("Inside"));
    app.fill("Within");
    app.ui.keys("enter");
    app.until_rows(&["box", "Within", "Second"]);
    app.until_open("Within");
    // On a folder it renames the folder.
    app.ui.click("treeitem", "box");
    app.ui.click("treeitem", "box");
    app.ui.keys("r");
    assert!(app.ui.says("Rename Folder"));
}

#[test]
fn the_plain_keys_do_nothing_in_a_menu_in_a_list_and_on_a_button() {
    covers!("tree-23", "tree-24", "shell-23");
    let mut app = app();
    let quiet = |app: &mut App, place: &str| {
        for key in ["r", "m", "delete"] {
            app.ui.keys(key);
            app.ui.frame(0.0);
            let asks = app.ui.shows("tree-dialog-field") || app.ui.shows("confirm-yes");
            assert!(!asks, "{key} {place}");
        }
    };
    app.ui.click("button", "New");
    app.ui.until_shown("menuitem", "New folder");
    app.ui.frame(0.5);
    quiet(&mut app, "in the menu");
    app.ui.keys("escape");
    app.ui.frame(1.0);

    app.ui.click("combobox", "Sidebar view");
    app.ui.until_shown("option", "All notes");
    app.ui.frame(0.5);
    quiet(&mut app, "in the list of views");
    app.ui.keys("escape");
    app.ui.frame(1.0);

    app.ui.rt.update(|_, tx| tx.focus("quit-button", true));
    app.ui.frame(0.0);
    assert!(app.ui.look("quit-button").focused);
    quiet(&mut app, "on a button");

    // On a row they are about the row.
    app.ui.click("treeitem", "First");
    app.ui.keys("r");
    assert!(app.ui.says("Rename Page"));
    app.ui.keys("escape");
    app.until("it closed", |ui| !ui.shows("tree-dialog-field"));
    app.ui.frame(1.0);
    app.ui.click("treeitem", "First");
    app.ui.keys("delete");
    assert!(app.ui.says("Delete note?"));
}

#[test]
fn ctrl_n_again_while_the_note_is_made_is_about_the_same_note() {
    covers!("tree-26");
    let mut app = app();
    let release = app.block(Lane::Files, 1);
    app.ui.keys("ctrl+n");
    app.ui.keys("ctrl+n");
    drop(release);
    app.until_rows(&["box", "Inside", "First", "Untitled"]);
    app.until_open("Untitled");
    app.settle();
    assert_eq!(app.rows(), ["box", "Inside", "First", "Untitled"]);
    // The next one is another note.
    app.ui.keys("ctrl+n");
    app.until("the second note", |ui| {
        ui.shell().objects().by_title("Untitled").len() == 2
    });
}

#[test]
fn an_object_without_a_page_gets_a_new_title_and_keeps_its_file() {
    covers!("tree-17");
    let mut scan = String::new();
    let mut app = App::new(|vault| {
        scan = attach(vault, "scan.png", "");
        vault.page("First", "# First\n\ntext\n")
    });
    app.ui.click("button", "Show types");
    app.ui.until_shown("menuitemcheckbox", "Attachments");
    app.ui.click("menuitemcheckbox", "Attachments");
    app.ui.keys("escape");
    app.until_rows(&["First", "scan.png, Image"]);
    app.choose("scan.png, Image", "Rename");
    assert!(app.ui.says("Rename Image"));
    app.fill("");
    assert!(app.ui.says("name must not be empty"));
    app.fill("The plan");
    app.ui.click_key("tree-dialog-yes");
    app.until("the new title", |ui| {
        rows(ui).iter().any(|r| r.starts_with("The plan"))
    });
    assert_eq!(app.meta(&scan).title, "The plan");
    let file = app.vault.object(&scan).join("scan.png");
    assert_eq!(std::fs::read(file).unwrap(), b"137");
}

#[test]
fn the_menu_of_an_object_and_its_link() {
    covers!("tree-17");
    let mut work = String::new();
    let mut app = App::new(|vault| {
        let first = vault.page("A [draft]", "text");
        work = view(vault, "Work", &[]);
        first
    });
    app.ui.right_click("treeitem", "A [draft]");
    app.ui.until_shown("menuitem", "Delete");
    // No agent in this app, so nothing to add it to.
    assert_eq!(
        app.menu(),
        [
            "Open",
            "Move to…",
            "Rename",
            "Copy link",
            "Move up",
            "Move down",
            "Add to view: Work",
            "Delete",
        ]
    );
    app.ui.click("menuitem", "Copy link");
    let first = app.open().unwrap();
    let link = format!("[A \\[draft\\]](cerbo:///{first})");
    assert_eq!(app.ui.copied(), link);
    app.choose("A [draft]", "Add to view: Work");
    app.settle();
    assert_eq!(app.nodes(&work), [object(&first)]);
    assert_eq!(app.rows(), ["A [draft]"], "all notes are still shown");
}

/// Stands for the agent panel: only there is something to add an object to.
static AGENT: Plugin = Plugin {
    name: "agent",
    tabs: &[cerbruno_shell::Tab {
        id: "agent",
        title: "Agent",
        icon: &cerbruno_shell::icons::BOT,
        order: 1,
        badge: |_| None,
        view: |_, _, _| rune::el(),
    }],
    ..Plugin::EMPTY
};

#[test]
fn an_object_can_be_given_to_the_agent() {
    covers!("tree-17");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let first = vault.page("First", "text");
    let ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN, &VIEWERS, &AGENT]);
    let mut app = App { ui, vault, home };
    app.until_rows(&["First"]);
    app.choose("First", "Add to chat context");
    let given = app.ui.heard().iter().find_map(|e| match e {
        Event::AddToChat(item) => Some((item.title.clone(), item.uuid.clone())),
        _ => None,
    });
    assert_eq!(given, Some(("First".to_owned(), Some(first))));
}

#[test]
fn deleting_asks_truthfully_and_goes_on_with_the_first_page() {
    covers!("tree-24", "shell-114", "shell-23");
    let mut app = app();
    let first = uuid(&app, "First");
    app.ui.keys("delete");
    assert!(app.ui.says("Delete note?"));
    let words = "\"First\" goes to the trash, where you can restore it.";
    assert!(app.ui.says(words));
    // Cancel has the focus.
    assert!(app.ui.look("confirm-no").focused);
    app.ui.keys("enter");
    app.settle();
    assert!(app.vault.object(&first).exists());
    app.ui.keys("backspace");
    app.ui.keys("escape");
    app.settle();
    assert!(app.vault.object(&first).exists());

    app.ui.click("button", "More actions");
    app.ui.until_shown("menuitem", "Delete note");
    app.ui.click("menuitem", "Delete note");
    app.yes();
    app.until_rows(&["box", "Inside"]);
    app.until_open("Inside");
    assert!(!app.vault.object(&first).exists());
    assert_eq!(app.in_trash(&first), 1);
    app.until("the trash is counted", |ui| ui.shell().facts().trash == 1);
}

#[test]
fn deleting_another_row_leaves_the_open_page() {
    covers!("tree-24", "tree-17");
    let mut app = app();
    app.ui.hover("treeitem", "Inside");
    app.ui.until_shown("button", "Delete");
    app.ui.click("button", "Delete");
    app.yes();
    // Its folder was never made by anybody, so it goes too.
    app.until_rows(&["First"]);
    app.until_open("First");
    // The key with the focus on a folder deletes nothing.
    app.vault.page("Last", "text");
    folder_create(app.vault.ctx(), "bin").unwrap();
    app.until_rows(&["bin", "First", "Last"]);
    app.ui.click("treeitem", "bin");
    app.ui.keys("delete");
    app.settle();
    assert!(!app.ui.shows("confirm-yes"));
}

#[test]
fn an_unsaved_text_does_not_bring_a_deleted_page_back() {
    covers!("tree-24");
    let mut app = app();
    let first = uuid(&app, "First");
    app.until("the page is read", |ui| ui.shell().doc().is_some());
    app.ui.rt.update(|s, tx| {
        s.doc_replace(0..0, "More. ", tx);
    });
    app.ui.keys("delete");
    app.yes();
    app.until_rows(&["box", "Inside"]);
    app.settle();
    assert!(!app.vault.object(&first).exists());
    assert_eq!(app.in_trash(&first), 1);
}

#[test]
fn a_failure_is_told_and_changes_nothing() {
    covers!("tree-24");
    let mut app = app();
    let first = uuid(&app, "First");
    app.ui.keys("delete");
    // Somebody else was faster.
    object_delete(app.vault.ctx(), &first).unwrap();
    app.yes();
    app.ui.until_said("Could not delete it");
    app.until_rows(&["box", "Inside"]);
    assert_eq!(app.in_trash(&first), 1);
}

#[test]
fn what_is_typed_while_a_note_is_made_does_not_go_into_the_open_page() {
    let mut app = app();
    app.ui.click_key("viewers-field");
    let files = app.block(Lane::Files, 1);
    app.ui.keys("ctrl+n");
    app.ui.frame(0.0);
    for letter in ["a", "b", "c"] {
        app.ui.keys(letter);
    }
    drop(files);
    app.until("the title is edited", edits_title);
    app.settle();
    assert_eq!(app.ui.shell().get::<Typed>().0.text, "");
    // They wait for the text of the note. This app has no field for it, so the
    // person is told what they typed.
    assert!(app.ui.says("abc"));
}

#[test]
fn typing_goes_on_after_a_rename() {
    let mut app = app();
    let first = uuid(&app, "First");
    app.until("the page is read", |ui| ui.shell().doc().is_some());
    app.choose("First", "Rename");
    app.fill("Second");
    app.ui.keys("enter");
    app.until("the dialog is closed", |ui| !ui.shows("tree-dialog-field"));
    app.ui.rt.update(|s, tx| {
        let end = s.doc().unwrap().edit().text.len();
        s.doc_replace(end..end, "More", tx);
    });
    app.settle();
    assert_eq!(app.vault.read(&first), "# Second\n\ntext\nMore");
}

#[test]
fn a_write_that_failed_after_the_wait_does_not_keep_the_next_page_closed() {
    let mut app = App::with(&["First", "Second", "Third"]);
    let second = uuid(&app, "Second");
    app.until("the page is read", |ui| ui.shell().doc().is_some());
    app.choose("Second", "Rename");
    app.fill("Other");
    let files = app.block(Lane::Files, 1);
    app.ui.keys("enter");
    for _ in 0..3 {
        app.ui.frame(0.0);
    }
    app.ui.keys("escape");
    app.ui.frame(1.0);
    // Leaving the page waits for the new title, and gives up.
    app.ui.click("treeitem", "Third");
    app.ui.until_said("Not everything is saved");
    object_delete(app.vault.ctx(), &second).unwrap();
    drop(files);
    app.ui.until_said("It could not be changed");
    app.until_rows(&["First", "Third"]);
    app.ui.click("treeitem", "Third");
    app.until_open("Third");
}
