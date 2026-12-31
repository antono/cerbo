//! The rows, the type filter and the keys.

use cerbo_core::object::{ObjectType, object_delete};
use cerbo_core::page::page_update_title;
use cerbo_core::tree::{folder_create, layout_path};
use cerbo_core::ui_settings::save_ui_settings;
use cerbruno_shell::How;
use cerbruno_testkit::covers;

use super::*;

/// Two folders with a page each and two pages at the root.
fn garden(vault: &TestVault) -> String {
    make(vault, ObjectType::Note, "Beans", Some("garden/beds"));
    make(vault, ObjectType::Note, "Tools", Some("garden"));
    make(vault, ObjectType::Note, "Bread", Some("kitchen"));
    make(vault, ObjectType::Note, "Zebra", None);
    vault.page("Apple", "text")
}

const GARDEN: [&str; 8] = [
    "garden", "beds", "Beans", "Tools", "kitchen", "Bread", "Apple", "Zebra",
];

#[test]
fn folders_come_before_objects_in_the_order_of_names_and_the_stored_order_first() {
    covers!("tree-01");
    let mut app = App::new(|vault| {
        folder_create(vault.ctx(), "attic").unwrap();
        garden(vault)
    });
    let mut sorted = vec!["attic"];
    sorted.extend(GARDEN);
    // An empty folder shows because it is pinned.
    app.until_rows(&sorted);
    // Deeper rows are further in.
    let left = |app: &App, key: &str| {
        let row = app.ui.rt.find_all_by_role("treeitem", key)[0].clone();
        let elements = app.ui.rt.elements();
        let label = elements.iter().find(|e| {
            e.key.as_deref() == Some("label")
                && e.rect[1] >= row.rect[1]
                && e.rect[1] < row.rect[1] + row.rect[3]
        });
        label.unwrap().rect[0]
    };
    assert_eq!(left(&app, "beds") - left(&app, "garden"), 14.0);
    assert!(left(&app, "Beans") > left(&app, "beds") - 1.0);

    let zebra = app.ui.shell().objects().by_title("Zebra")[0].uuid.clone();
    app.vault.store_order(&[&zebra, "kitchen/"]);
    app.until_rows(&[
        "Zebra", "kitchen", "Bread", "attic", "garden", "beds", "Beans", "Tools", "Apple",
    ]);
}

#[test]
fn a_vault_without_pages_says_so() {
    covers!("tree-01");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = Ui::open(&home, &vault, &[&PLUGIN]);
    // A new vault has one page.
    ui.until_shown("treeitem", "Index");
    let index = ui.shell().target().uuid().unwrap().to_owned();
    // The watcher tells only what is left of changes within 200 ms.
    std::thread::sleep(Duration::from_millis(500));
    object_delete(vault.ctx(), &index).unwrap();
    ui.until_said("No pages yet.");
    vault.page("First", "text");
    ui.until_shown("treeitem", "First");
    assert!(!ui.says("No pages yet."));
}

#[test]
fn every_object_but_a_view_has_a_row_that_names_its_type_and_opens_it() {
    covers!("tree-02", "tree-03", "agent-90");
    let (mut library, mut board) = (None, None);
    let mut app = App::new(|vault| {
        vault.mixed();
        library = Some(vault.library().database);
        board = Some(vault.board().canvas);
        vault.attachments();
        make(vault, ObjectType::View, "Work", None);
        vault.page("First", "text")
    });
    // Attachments and what agents remember are hidden at first.
    let shown = [
        "img",
        "Trip",
        "Ann",
        "Board, Canvas",
        "Dashin",
        "Files",
        "First",
        "Library, Database",
        "Reading",
        "Vocab, Ontology",
    ];
    app.until_rows(&shown);
    app.ui.click("button", "Show types");
    app.ui.until_shown("menuitemcheckbox", "Attachments");
    app.ui.click("menuitemcheckbox", "Attachments");
    app.ui.click("menuitemcheckbox", "Agent memories");
    app.ui.keys("escape");
    app.until_rows(&[
        "Agent memory",
        "Trip rule, Agent memory",
        "img",
        "map.png, Image",
        "Trip",
        "Ann",
        "Board, Canvas",
        "Dashin",
        "dot.png, Image",
        "Files",
        "First",
        "Library, Database",
        "paper.pdf, PDF",
        "Reading",
        "Vocab, Ontology",
    ]);
    for (row, uuid) in [
        ("Library, Database", library.unwrap()),
        ("Board, Canvas", board.unwrap()),
        ("map.png, Image", "b7000137-0000-4000-8000-000000000002"),
        (
            "Trip rule, Agent memory",
            "b7000137-0000-4000-8000-000000000004",
        ),
    ] {
        app.ui.click("treeitem", row);
        app.ui
            .until_at_once(row, |s| s.target().uuid() == Some(uuid));
    }
    // A memory is a page.
    app.ui.until_at_once("its text", |s| s.doc().is_some());
}

#[test]
fn a_closed_folder_stays_closed_over_a_restart_and_a_new_name() {
    covers!("tree-04");
    let mut app = App::new(garden);
    app.until_rows(&GARDEN);
    app.ui.click("treeitem", "garden");
    let closed = ["garden", "kitchen", "Bread", "Apple", "Zebra"];
    app.until_rows(&closed);
    app.ui.click("treeitem", "kitchen");
    app.until_rows(&["garden", "kitchen", "Apple", "Zebra"]);
    app.ui.click("treeitem", "kitchen");
    app.until_rows(&closed);
    let id = app.vault_id();
    let closed_is = |id: &str, folder: &str| {
        let (id, folder) = (id.to_owned(), folder.to_owned());
        move |saved: &UiSettings| saved.collapsed_folders.get(&id) == Some(&vec![folder.clone()])
    };
    app.until_saved(closed_is(&id, "garden"));

    let mut app = app.restart();
    app.until_rows(&closed);
    // The new name keeps it closed.
    app.choose("garden", "Rename folder");
    app.fill("yard");
    app.ui.keys("enter");
    app.until_rows(&["kitchen", "Bread", "yard", "Apple", "Zebra"]);
    app.until_saved(closed_is(&id, "yard"));

    // Opening what is in it opens the folders above.
    let beans = app.ui.shell().objects().by_title("Beans")[0].uuid.clone();
    let target = Target::object(beans);
    app.ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    app.until_rows(&[
        "kitchen", "Bread", "yard", "beds", "Beans", "Tools", "Apple", "Zebra",
    ]);
}

#[test]
fn a_folder_that_is_gone_is_forgotten() {
    covers!("tree-04");
    let mut app = App::new(garden);
    app.until_rows(&GARDEN);
    app.ui.click("treeitem", "kitchen");
    let id = app.vault_id();
    app.until_saved(|s| s.collapsed_folders.get(&id) == Some(&vec!["kitchen".to_owned()]));
    let bread = app.ui.shell().objects().by_title("Bread")[0].uuid.clone();
    object_delete(app.vault.ctx(), &bread).unwrap();
    app.until_saved(|s| s.collapsed_folders.get(&id) == Some(&Vec::new()));
}

#[test]
fn the_open_row_is_scrolled_into_view_by_the_smallest_move() {
    covers!("tree-04");
    let titles: Vec<String> = (0..60).map(|i| format!("Page {i:02}")).collect();
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    let mut app = App::with(&titles);
    app.until("the first rows", |ui| ui.has("treeitem", "Page 00"));
    assert!(!app.ui.has("treeitem", "Page 59"));
    let last = app.ui.shell().objects().by_title("Page 50")[0].uuid.clone();
    let target = Target::object(last.clone());
    app.ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    app.until("its row", |ui| {
        ui.has("treeitem", "Page 50") && ui.look(&last).visible[3] == 28.0
    });
    let (row, list) = (app.ui.look(&last), app.ui.look("tree-rows"));
    let below = list.rect[1] + list.rect[3] - (row.rect[1] + row.rect[3]);
    assert!((0.0..28.0).contains(&below), "{below} below the row");
}

#[test]
fn the_tree_follows_what_happens_outside_the_app_and_a_save_changes_nothing() {
    covers!("tree-05", "editor-60");
    let mut app = App::new(garden);
    app.until_rows(&GARDEN);
    app.ui.click("treeitem", "kitchen");
    app.ui.keys("up");
    assert_eq!(app.focused().as_deref(), Some("Tools"));

    let page = make(&app.vault, ObjectType::Note, "New", Some("garden"));
    app.until_rows(&[
        "garden", "beds", "Beans", "New", "Tools", "kitchen", "Apple", "Zebra",
    ]);
    page_update_title(app.vault.ctx(), page.clone(), "Yarrow".into()).unwrap();
    app.until_rows(&[
        "garden", "beds", "Beans", "Tools", "Yarrow", "kitchen", "Apple", "Zebra",
    ]);
    // What was open, closed and focused still is.
    assert_eq!(app.focused().as_deref(), Some("Tools"));
    let apple = app.open().unwrap();
    assert_eq!(app.ui.shell().objects().label(&apple), "Apple");

    let lists = |app: &App| {
        let heard = app.ui.heard().iter();
        heard
            .filter(|e| matches!(e, cerbruno_shell::Event::ObjectsChanged))
            .count()
    };
    let before = lists(&app);
    app.vault.write(&page, "# Yarrow\n\nOther text\n");
    app.settle();
    assert_eq!(lists(&app), before, "the lists were not read again");

    // The open page is deleted: the first one of the list opens.
    object_delete(app.vault.ctx(), &apple).unwrap();
    app.until("another page", |ui| {
        let target = target(ui);
        let title = target.uuid().map(|u| ui.shell().objects().label(u));
        title == Some("Beans")
    });
}

#[test]
fn with_the_last_page_deleted_nothing_is_open() {
    covers!("tree-05");
    let mut app = App::with(&["Only"]);
    let only = app.open().unwrap();
    object_delete(app.vault.ctx(), &only).unwrap();
    app.until("nothing", |ui| target(ui) == Target::Nothing);
}

#[test]
fn the_arrows_step_over_the_shown_rows_and_wrap() {
    covers!("tree-08", "tree-12");
    let mut app = App::new(garden);
    app.until_rows(&GARDEN);
    app.ui.click("treeitem", "beds");
    app.until_rows(&[
        "garden", "beds", "Tools", "kitchen", "Bread", "Apple", "Zebra",
    ]);
    let open = app.open();
    let walk = [
        ("down", "Tools"),
        ("tab", "kitchen"),
        ("up", "Tools"),
        ("shift+tab", "beds"),
        ("up", "garden"),
        ("up", "Zebra"),
        ("down", "garden"),
        ("shift+tab", "Zebra"),
        ("tab", "garden"),
    ];
    for (key, row) in walk {
        app.ui.keys(key);
        assert_eq!(app.focused().as_deref(), Some(row), "after {key}");
    }
    assert_eq!(app.open(), open, "only the focus moved");
}

/// How many points of a row have the blue of a focus ring.
fn blue(ui: &mut Ui, row: &str) -> usize {
    let path = ui.rt.find_all_by_role("treeitem", row)[0].path.clone();
    let pixels = ui.rt.capture_subtree_pixels(&path).expect("pixels");
    let bytes = pixels.rgba();
    let is_blue = |p: &&[u8]| p[3] > 60 && p[2] > p[0].saturating_add(50);
    bytes.chunks(4).filter(is_blue).count()
}

#[test]
fn the_buttons_of_a_row_have_no_ring_while_the_keys_are_in_the_tree() {
    let mut app = App::new(garden);
    app.until_rows(&GARDEN);
    app.ui.click("treeitem", "Zebra");
    app.ui.keys("up");
    assert_eq!(app.focused().as_deref(), Some("Apple"));
    app.ui.hover("treeitem", "Bread");
    app.ui.until_shown("button", "Move to…");
    app.ui.frame(1.0);
    assert!(app.ui.look("tree").focus_visible, "rings show now");
    assert!(blue(&mut app.ui, "Apple") > 0, "the row of the keys");
    assert_eq!(blue(&mut app.ui, "Bread"), 0);
}

#[test]
fn letters_step_close_and_open_but_not_in_a_field() {
    covers!("tree-09", "tree-10");
    let mut app = App::new(garden);
    app.until_rows(&GARDEN);
    app.ui.click("treeitem", "Zebra");
    app.ui.keys("j");
    assert_eq!(app.focused().as_deref(), Some("garden"));
    app.ui.keys("k");
    assert_eq!(app.focused().as_deref(), Some("Zebra"));
    app.ui.keys("j");
    // Left closes and right opens a folder; then they go out and in.
    for (close, open) in [("h", "l"), ("left", "right")] {
        app.ui.keys(close);
        app.until_rows(&["garden", "kitchen", "Bread", "Apple", "Zebra"]);
        assert_eq!(app.focused().as_deref(), Some("garden"));
        app.ui.keys(open);
        app.until_rows(&GARDEN);
        app.ui.keys(open);
        assert_eq!(app.focused().as_deref(), Some("beds"));
        app.ui.keys(open);
        assert_eq!(app.focused().as_deref(), Some("Beans"));
        app.ui.keys(close);
        assert_eq!(app.focused().as_deref(), Some("beds"));
        app.ui.keys("up");
    }
    // Enter and Space on a folder.
    for key in ["enter", "space"] {
        app.ui.keys(key);
        app.until_rows(&["garden", "kitchen", "Bread", "Apple", "Zebra"]);
        app.ui.keys(key);
        app.until_rows(&GARDEN);
    }
    // On an object Space does nothing, Enter opens it.
    app.ui.keys("down");
    app.ui.keys("down");
    let open = app.open();
    app.ui.keys("space");
    app.settle();
    assert_eq!(app.open(), open);
    app.ui.keys("enter");
    let beans = app.ui.shell().objects().by_title("Beans")[0].uuid.clone();
    app.ui
        .until_at_once("it opens", |s| s.target().uuid() == Some(&beans));

    app.ui.click_key("viewers-field");
    for key in ["j", "h", "k", "l", "m", "r"] {
        app.ui.type_text("viewers-field", key);
        app.ui.keys(key);
    }
    app.settle();
    assert_eq!(app.rows(), GARDEN);
    assert!(!app.ui.shows("tree-dialog"));
}

#[test]
fn m_moves_an_object_and_renames_a_folder() {
    covers!("tree-11");
    let mut app = App::new(garden);
    app.until_rows(&GARDEN);
    app.ui.click("treeitem", "Zebra");
    app.ui.keys("down");
    app.ui.keys("m");
    assert!(app.ui.says("Rename Folder") && app.ui.says("garden"));
    app.ui.keys("escape");
    app.until("it closed", |ui| !ui.shows("tree-dialog-field"));
    app.ui.click("treeitem", "Tools");
    app.ui.keys("m");
    assert!(app.ui.says("Move Page") && app.ui.says("Tools"));
    // In the field it is a letter, which goes over the selected path.
    app.ui.keys("m");
    assert!(app.ui.says("Move Page"));
    app.ui.keys("enter");
    app.until("it is moved", |ui| rows(ui).contains(&"m".to_owned()));
    let tools = app.ui.shell().objects().by_title("Tools")[0].uuid.clone();
    assert_eq!(app.path(&tools).as_deref(), Some("m"));
}

#[test]
fn shift_j_and_k_open_the_next_and_the_previous_object() {
    covers!(
        "shell-24",
        "shell-25",
        "shell-23",
        "editor-46",
        "editor-83",
        "tree-14"
    );
    let mut app = App::new(|vault| {
        vault.board();
        attach(vault, "old.zip", "");
        make(vault, ObjectType::Note, "Hidden", Some("closed"));
        vault.page("First", "text")
    });
    app.until_rows(&[
        "closed",
        "Hidden",
        "Ann",
        "Board, Canvas",
        "Dashin",
        "First",
    ]);
    app.ui.click("button", "Show types");
    app.ui.until_shown("menuitemcheckbox", "Attachments");
    app.ui.click("menuitemcheckbox", "Attachments");
    app.ui.keys("escape");
    app.ui.click("treeitem", "closed");
    app.until_rows(&[
        "closed",
        "Ann",
        "Board, Canvas",
        "Dashin",
        "First",
        "old.zip, File",
    ]);
    let title = |app: &App| {
        let uuid = app.open().unwrap();
        app.ui.shell().objects().label(&uuid).to_owned()
    };
    // The archive opens in another program and the folder is closed.
    let steps = [
        ("shift+J", "Ann"),
        ("shift+J", "Board"),
        ("shift+J", "Dashin"),
        ("shift+J", "First"),
        ("shift+J", "Ann"),
        ("shift+K", "First"),
        ("shift+K", "Dashin"),
        ("shift+K", "Board"),
    ];
    for (key, wanted) in steps {
        app.ui.keys(key);
        let what = format!("{wanted} after {key}");
        app.until(&what, |ui| {
            let target = target(ui);
            let title = target.uuid().map(|u| ui.shell().objects().label(u));
            title == Some(wanted)
        });
        // The keys of the tree go on from there.
        let row = app.focused().unwrap_or_default();
        assert!(row.starts_with(wanted), "{row} after {key}");
    }
    // Not while typing.
    app.ui.click_key("viewers-field");
    app.ui.keys("shift+J");
    app.settle();
    assert_eq!(title(&app), "Board");

    // With nothing open: the first and the last.
    for (key, wanted) in [("shift+J", "Ann"), ("shift+K", "First")] {
        app.ui
            .rt
            .update(|s, tx| s.open(Target::Nothing, How::Push, tx));
        app.until("nothing", |ui| target(ui) == Target::Nothing);
        app.ui.keys(key);
        app.until(wanted, |ui| {
            let target = target(ui);
            let title = target.uuid().map(|u| ui.shell().objects().label(u));
            title == Some(wanted)
        });
    }
}

#[test]
fn the_filter_hides_types_and_folders_that_hold_nothing_else() {
    covers!("tree-39", "tree-25", "tree-113");
    let mut app = App::new(|vault| {
        attach(vault, "scan.png", "scans");
        vault.library();
        folder_create(vault.ctx(), "empty").unwrap();
        vault.page("First", "text")
    });
    let short = ["empty", "First", "Library, Database", "Reading"];
    app.until_rows(&short);
    let accent = |app: &App| {
        let elements = app.ui.rt.elements();
        let button = elements
            .iter()
            .position(|e| e.role == "button" && e.label.as_deref() == Some("Show types"));
        let mut inside = elements.iter().filter(|e| e.parent == button);
        inside.find_map(|e| e.text_color)
    };
    let filtering = accent(&app);
    app.ui.click("button", "Show types");
    app.ui.until_shown("menuitemcheckbox", "Attachments");
    // Only the types the vault has, in the order of all lists.
    assert_eq!(app.menu(), ["Notes", "Databases", "Attachments"]);
    app.ui.click("menuitemcheckbox", "Attachments");
    let long = [
        "empty",
        "scans",
        "scan.png, Image",
        "First",
        "Library, Database",
        "Reading",
    ];
    app.until_rows(&long);
    assert_ne!(accent(&app), filtering, "nothing is hidden now");
    // The menu stays open for the next choice.
    app.ui.click("menuitemcheckbox", "Databases");
    app.until("no database", |ui| !ui.has("treeitem", "Library, Database"));
    app.ui.click("menuitemcheckbox", "Databases");
    app.until_rows(&long);
    app.ui.keys("escape");
    let id = app.vault_id();
    app.until_saved(|s| s.tree_hidden_types.get(&id) == Some(&vec!["Memory".to_owned()]));

    let mut app = app.restart();
    app.until_rows(&long);
    app.ui.click("button", "Show types");
    app.ui.until_shown("menuitemcheckbox", "Attachments");
    app.ui.click("menuitemcheckbox", "Attachments");
    app.ui.keys("escape");
    app.until_rows(&short);
}

#[test]
fn a_type_hidden_under_an_older_name_stays_hidden() {
    covers!("tree-39");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.library();
    let first = vault.page("First", "text");
    let id = vault.entry().id.clone();
    for names in [vec!["Product"], vec!["Source"], vec!["Note", "Product"]] {
        let mut settings = load_ui_settings(home.dirs()).unwrap();
        let names = names.into_iter().map(str::to_owned).collect();
        settings.tree_hidden_types.insert(id.clone(), names);
        save_ui_settings(home.dirs(), &settings).unwrap();
        let mut ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN, &VIEWERS]);
        ui.until_shown("treeitem", "Library, Database");
        assert!(!ui.has("treeitem", "First"));
    }
    // The next choice stores the name of today, once.
    let mut ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN, &VIEWERS]);
    ui.until_shown("treeitem", "Library, Database");
    ui.click("button", "Show types");
    ui.until_shown("menuitemcheckbox", "Databases");
    ui.click("menuitemcheckbox", "Databases");
    let dirs = home.dirs().clone();
    ui.until("it is in the settings", |_| {
        load_ui_settings(&dirs).is_ok_and(|s| s.tree_hidden_types[&id] == ["Database", "Note"])
    });
}

#[test]
fn a_folder_of_hidden_objects_cannot_be_deleted() {
    covers!("tree-25", "tree-19");
    let mut app = App::new(|vault| {
        folder_create(vault.ctx(), "scans").unwrap();
        attach(vault, "scan.png", "scans");
        folder_create(vault.ctx(), "empty").unwrap();
        vault.page("First", "text")
    });
    app.until_rows(&["empty", "scans", "First"]);
    app.ui.right_click("treeitem", "scans");
    app.ui.until_shown("menuitem", "Rename folder");
    assert!(!app.menu().contains(&"Delete folder".to_owned()));
    app.ui.keys("escape");
    app.choose("empty", "Delete folder");
    app.until_rows(&["scans", "First"]);
    assert_eq!(app.pinned(), ["scans"]);
}

#[test]
fn the_hidden_sidebar_comes_out_at_the_left_edge() {
    covers!("tree-40");
    let mut app = App::with(&["First", "Second"]);
    assert!(app.ui.shows("tree"));
    let page = |app: &App| app.ui.look("viewers-field").rect;
    app.ui.click("button", "Page tree");
    app.until("it is hidden", |ui| !ui.shows("tree"));
    app.ui.frame(1.0);
    let wide = page(&app);

    app.ui.rt.pointer_move(9.0, 300.0);
    app.settle();
    assert!(!app.ui.shows("tree-revealed"), "not at 9 px");
    app.ui.rt.pointer_move(7.0, 300.0);
    app.ui.frame(0.0);
    app.until("it is out", |ui| ui.shows("tree-revealed"));
    app.ui.frame(1.0);
    let panel = app.ui.look("tree-revealed").rect;
    assert_eq!((panel[0], panel[1], panel[2]), (0.0, 43.0, 260.0));
    assert_eq!(page(&app), wide, "the page does not move");
    assert_eq!(app.rows(), ["First", "Second"]);
    app.ui.click("treeitem", "Second");
    let second = app.ui.shell().objects().by_title("Second")[0].uuid.clone();
    app.ui
        .until_at_once("it opens", |s| s.target().uuid() == Some(&second));
    // Still out until the pointer passes its right edge.
    app.ui.rt.pointer_move(250.0, 300.0);
    app.settle();
    assert!(app.ui.shows("tree-revealed"));
    app.ui.rt.pointer_move(270.0, 300.0);
    app.ui.frame(0.0);
    app.until("it is gone", |ui| !ui.shows("tree"));

    // Ctrl+\ puts it back beside the page.
    app.ui
        .key_at("ctrl", rune::PhysicalKeyCode::Backslash, '\\');
    app.until("it is back", |ui| ui.shows("tree"));
    app.ui.rt.pointer_move(600.0, 300.0);
    app.settle();
    assert!(app.ui.shows("tree") && !app.ui.shows("tree-revealed"));
    assert!(page(&app)[0] > wide[0]);
}

/// Press `button` in the row of the keys, which has lost the focus, and wait
/// for the `words` of its dialog.
fn first_click(button: &str, words: &str) {
    let mut app = App::new(garden);
    app.until_rows(&GARDEN);
    app.ui.click("treeitem", "Apple");
    app.ui.click_key("viewers-field");
    assert_eq!(app.focused(), None);
    app.ui.hover("treeitem", "Apple");
    app.ui.until_shown("button", button);
    let [x, y, w, h] = app.ui.rt.find_all_by_role("button", button)[0].rect;
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    app.ui.rt.pointer_move(x, y);
    app.ui.rt.pointer_down(x, y);
    // The row gets its ring here, while the button is held.
    app.ui.frame(0.0);
    assert_eq!(app.focused().as_deref(), Some("Apple"));
    app.ui.rt.pointer_up(x, y);
    app.ui.frame(0.0);
    app.ui.until_said(words);
}

#[test]
fn the_first_click_on_move_of_the_row_of_the_keys_presses_it() {
    first_click("Move to…", "Move Page");
}

#[test]
fn the_first_click_on_rename_of_the_row_of_the_keys_presses_it() {
    first_click("Rename", "Rename Page");
}

#[test]
fn the_first_click_on_delete_of_the_row_of_the_keys_presses_it() {
    first_click("Delete", "Delete note?");
}

/// Whether what has the focus is in the main area.
fn focus_in_main(ui: &Ui) -> bool {
    let elements = ui.rt.elements();
    let mut at = elements.iter().position(|e| e.focused);
    while let Some(i) = at {
        if elements[i].key.as_deref() == Some("main") {
            return true;
        }
        at = elements[i].parent;
    }
    false
}

#[test]
fn escape_leaves_a_tree_with_rows_and_tab_one_without() {
    let mut app = App::with(&["Only"]);
    let only = app.open().unwrap();
    app.ui.click("treeitem", "Only");
    app.ui.keys("tab");
    assert!(app.ui.look("tree").focused, "Tab stays in the rows");
    // Escape closes the menu of a row first.
    app.ui.right_click("treeitem", "Only");
    app.ui.until_shown("menuitem", "Rename");
    app.ui.keys("escape");
    app.until("the menu is closed", |ui| !ui.has("menuitem", "Rename"));
    assert!(app.ui.look("tree").focused);
    app.ui.keys("escape");
    app.ui.frame(0.0);
    assert!(focus_in_main(&app.ui));

    object_delete(app.vault.ctx(), &only).unwrap();
    app.ui.until_said("No pages yet.");
    app.ui.click_key("tree");
    assert!(app.ui.look("tree").focused);
    app.ui.keys("tab");
    app.ui.frame(0.0);
    assert!(!app.ui.look("tree").focused);
}

#[test]
fn escape_in_the_drawer_of_a_narrow_window_closes_it() {
    let mut app = App::with(&["First", "Second"]);
    app.ui.resize(400.0, 760.0);
    app.ui.click_key("toggle-tree");
    app.until("the drawer", |ui| ui.has("treeitem", "Second"));
    app.ui.frame(1.0);
    app.ui.rt.update(|_, tx| tx.focus("tree", true));
    app.ui.frame(0.0);
    app.ui.keys("escape");
    app.until("it is closed", |ui| !ui.shows("tree"));
}

#[test]
fn a_tree_that_cannot_be_read_says_so_and_is_read_again() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let first = vault.page("First", "text");
    vault.store_order(&[&first]);
    let file = layout_path(vault.ctx()).unwrap().unwrap();
    let good = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, "order = 137").unwrap();
    let mut ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN, &VIEWERS]);
    ui.until_said("Could not read the tree");
    assert!(ui.says("cannot parse"), "it says why");
    assert!(!ui.says("No pages yet."));
    std::fs::write(&file, good).unwrap();
    ui.click("button", "Try again");
    ui.until_shown("treeitem", "First");
    assert!(!ui.says("Could not read the tree"));
}

#[test]
fn the_tree_comes_back_scrolled_as_it_was() {
    let titles: Vec<String> = (0..60).map(|i| format!("Page {i:02}")).collect();
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    let mut app = App::with(&titles);
    app.until("the first rows", |ui| ui.has("treeitem", "Page 05"));
    let scrolled = |ui: &Ui| ui.rt.scroll_offset_f64("tree-rows").unwrap().1;
    app.ui.scroll("treeitem", "Page 05", -400.0);
    app.ui.frame(1.0);
    app.ui.frame(1.0);
    let place = scrolled(&app.ui);
    assert!(place > 100.0, "{place}");

    // Hidden and shown again.
    let toggle = |app: &mut App| {
        app.ui
            .key_at("ctrl", rune::PhysicalKeyCode::Backslash, '\\');
        app.ui.frame(1.0);
    };
    toggle(&mut app);
    app.until("it is hidden", |ui| !ui.shows("tree"));
    toggle(&mut app);
    app.until("it is back", |ui| ui.shows("tree"));
    app.ui.frame(1.0);
    assert_eq!(scrolled(&app.ui), place);

    // In the drawer of a narrow window, and beside the page again.
    app.ui.resize(400.0, 760.0);
    app.until("no room for it", |ui| !ui.shows("tree"));
    app.ui.click_key("toggle-tree");
    app.until("the drawer", |ui| ui.shows("tree"));
    app.ui.frame(1.0);
    assert_eq!(scrolled(&app.ui), place);
    app.ui.resize(1100.0, 760.0);
    app.until("it is beside the page", |ui| ui.shows("tree"));
    app.ui.frame(1.0);
    assert_eq!(scrolled(&app.ui), place);

    // What opens while it is hidden is in it later.
    toggle(&mut app);
    app.until("it is hidden", |ui| !ui.shows("tree"));
    let last = app.ui.shell().objects().by_title("Page 50")[0].uuid.clone();
    let target = Target::object(last.clone());
    app.ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    app.until("it opens", |ui| target_is(ui, &last));
    toggle(&mut app);
    app.until("its row", |ui| {
        ui.has("treeitem", "Page 50") && ui.look(&last).visible[3] == 28.0
    });
}

fn target_is(ui: &Ui, uuid: &str) -> bool {
    target(ui).uuid() == Some(uuid)
}
