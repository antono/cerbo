//! The views of the sidebar: choosing one, changing it and its special rows.

use cerbo_core::object::{ObjectType, object_delete};
use cerbo_core::semantic::{IndexOptions, SemanticIndex};
use cerbo_core::view::view_update;
use cerbruno_shell::Event;
use cerbruno_testkit::covers;
use rune::QuitReason;

use super::*;

/// Pages in folders of the vault, and a view that has its own folders.
struct Desk {
    work: String,
    ann: String,
    bob: String,
    cid: String,
}

fn desk() -> (App, Desk) {
    let mut made = None;
    let mut app = App::new(|vault| {
        let note = |title, folder| make(vault, ObjectType::Note, title, folder);
        let ann = note("Ann", Some("people"));
        let bob = note("Bob", None);
        let cid = note("Cid", None);
        let nodes = [
            folder("Now", vec![object(&bob), object(&ann)]),
            object(&cid),
        ];
        let work = view(vault, "Work", &nodes);
        view(vault, "home", &[]);
        made = Some(Desk {
            work,
            ann: ann.clone(),
            bob,
            cid,
        });
        ann
    });
    app.until_rows(&ALL);
    (app, made.unwrap())
}

const ALL: [&str; 4] = ["people", "Ann", "Bob", "Cid"];
const WORK: [&str; 4] = ["Now", "Bob", "Ann", "Cid"];

impl App {
    /// The choices of the list above the tree, which stays open.
    fn views(&mut self) -> Vec<String> {
        self.ui.click("combobox", "Sidebar view");
        self.until("the list is open", |ui| ui.has("option", "All notes"));
        let elements = self.ui.rt.elements().into_iter();
        elements
            .filter(|e| e.role == "option" && !e.exiting)
            .filter_map(|e| e.label.or(e.accessible_name))
            .collect()
    }

    fn show(&mut self, view: &str) {
        self.views();
        self.ui.click("option", view);
        self.ui.frame(1.0);
    }
}

#[test]
fn the_list_has_all_notes_first_and_is_read_again_when_it_opens() {
    covers!("tree-34");
    let (mut app, _) = desk();
    assert_eq!(app.views(), ["All notes", "home", "Work"]);
    app.ui.keys("escape");
    app.ui.frame(1.0);
    view(&app.vault, "Errands", &[]);
    app.views();
    app.ui.until_shown("option", "Errands");
    app.ui.keys("escape");
    app.ui.frame(1.0);

    app.show("Work");
    app.until_rows(&WORK);
    // The filter belongs to all notes, the menu to the person's own views.
    assert!(!app.ui.has("button", "Show types"));
    assert!(app.ui.has("button", "View menu: Work"));
    app.show("All notes");
    app.until_rows(&ALL);
    assert!(app.ui.has("button", "Show types"));
    assert!(!app.ui.has("button", "View menu: Work"));
}

#[test]
fn the_list_of_views_is_as_wide_as_its_field_and_under_it() {
    covers!("tree-34");
    let (mut app, _) = desk();
    app.views();
    app.ui.frame(1.0);
    let field = app.ui.look("tree-views-trigger").rect;
    let list = app.ui.look("tree-views-content").rect;
    for side in [0, 2] {
        let off = (field[side] - list[side]).abs();
        assert!(off < 0.5, "{list:?} under {field:?}");
    }
    assert!(list[1] >= field[1] + field[3]);
}

#[test]
fn the_choice_is_kept_over_a_restart_but_not_the_closed_folders() {
    covers!("tree-34", "tree-35");
    let (mut app, desk) = desk();
    let id = app.vault_id();
    app.show("Work");
    app.until_rows(&WORK);
    app.ui.click("treeitem", "Now");
    app.until_rows(&["Now", "Cid"]);
    app.until_saved(|s| s.active_views.get(&id) == Some(&desk.work));
    assert!(
        app.settings()
            .collapsed_folders
            .get(&id)
            .is_none_or(Vec::is_empty)
    );
    let mut app = app.restart();
    app.until_rows(&WORK);

    // A view that is gone gives all notes and is forgotten.
    object_delete(app.vault.ctx(), &desk.work).unwrap();
    let mut app = app.restart();
    app.until_rows(&ALL);
    app.until_saved(|s| !s.active_views.contains_key(&id));
    // So it does while it is shown.
    app.show("home");
    app.ui.until_shown("button", "View menu: home");
    let home = app.settings().active_views[&id].clone();
    object_delete(app.vault.ctx(), &home).unwrap();
    app.until_rows(&ALL);
    app.until_saved(|s| !s.active_views.contains_key(&id));
}

#[test]
fn each_vault_has_its_own_view() {
    covers!("tree-35");
    let (mut app, desk) = desk();
    app.show("Work");
    app.until_rows(&WORK);
    let other = app.home.vault("other");
    let there = other.page("There", "text");
    let plans = view(&other, "Plans", &[folder("Soon", vec![object(&there)])]);
    let [here, elsewhere] = [app.vault_id(), other.entry().id.clone()];
    let go = |app: &mut App, vault: &str| {
        let vault = vault.to_owned();
        app.ui.rt.update(move |s, tx| s.open_vault(vault, None, tx));
    };
    go(&mut app, &elsewhere);
    app.until_rows(&["There"]);
    assert!(app.ui.has("button", "Show types"), "all notes are shown");
    assert!(!app.ui.has("button", "View menu: Work"));
    assert_eq!(app.views(), ["All notes", "Plans"]);
    app.ui.click("option", "Plans");
    app.until_rows(&["Soon", "There"]);
    app.until_saved(|s| s.active_views.get(&elsewhere) == Some(&plans));
    assert_eq!(app.settings().active_views.get(&here), Some(&desk.work));

    go(&mut app, &here);
    app.until_rows(&WORK);
    app.ui.until_shown("button", "View menu: Work");
    go(&mut app, &elsewhere);
    app.until_rows(&["Soon", "There"]);
}

#[test]
fn a_view_that_cannot_be_read_says_so_above_all_notes() {
    covers!("tree-34");
    let (mut app, desk) = desk();
    let file = app.vault.object(&desk.work).join("view.toml");
    std::fs::write(&file, "node = 137").unwrap();
    app.show("Work");
    app.ui.until_said("This view could not be loaded.");
    app.until_rows(&ALL);
    let why = app.ui.look("tree-view-error").help.unwrap();
    assert!(!why.is_empty());
    // Mended by another program, it shows.
    std::fs::write(&file, "").unwrap();
    app.until("it is empty", |ui| rows(ui).is_empty());
    assert!(!app.ui.says("This view could not be loaded."));
}

#[test]
fn a_missing_object_has_a_row_that_opens_nothing() {
    covers!("tree-36", "tree-18", "tree-14");
    let mut work = String::new();
    let mut app = App::new(|vault| {
        let ann = vault.page("Ann", "text");
        let bob = vault.page("Bob", "text");
        let gone = vault.page("Gone", "text");
        let nodes = [object(&gone), object(&ann), object(&bob)];
        work = view(vault, "Work", &nodes);
        object_delete(vault.ctx(), &gone).unwrap();
        ann
    });
    app.show("Work");
    app.until_rows(&["Missing page", "Ann", "Bob"]);
    let elements = app.ui.rt.elements();
    let label = |of: &str| {
        let row = elements.iter().position(|e| e.label.as_deref() == Some(of));
        let mut inside = elements.iter().filter(|e| e.parent == row);
        let found = inside.find(|e| e.key.as_deref() == Some("label"));
        found.unwrap().clone()
    };
    assert_ne!(label("Missing page").text_color, label("Ann").text_color);

    let open = app.open();
    app.ui.click("treeitem", "Missing page");
    app.ui.keys("enter");
    app.settle();
    assert_eq!(app.open(), open);
    // The steps leave it out.
    app.ui.keys("shift+K");
    app.until("the last one", |ui| {
        let target = target(ui);
        target.uuid().map(|u| ui.shell().objects().label(u)) == Some("Bob")
    });
    app.ui.right_click("treeitem", "Missing page");
    app.ui.until_shown("menuitem", "Remove from view");
    assert_eq!(app.menu(), ["Move up", "Move down", "Remove from view"]);
    app.ui.click("menuitem", "Remove from view");
    app.until_rows(&["Ann", "Bob"]);
    assert_eq!(app.nodes(&work).len(), 2);
}

#[test]
fn a_query_shows_what_it_finds_in_its_order() {
    covers!("tree-37", "tree-36");
    let query = |name: &str, sparql: &str| ViewNode::Query {
        name: name.into(),
        sparql: sparql.into(),
    };
    let mut work = String::new();
    let mut app = App::new(|vault| {
        for title in ["Ann", "Bob"] {
            make(vault, ObjectType::Note, title, Some("people"));
        }
        for i in 0..140 {
            make(
                vault,
                ObjectType::Note,
                &format!("Page {i:03}"),
                Some("many"),
            );
        }
        let found = "SELECT ?page WHERE { ?page schema:name ?t \
                     FILTER(?t IN (\"Ann\", \"Bob\")) } ORDER BY DESC(?t)";
        let many = "SELECT ?page WHERE { ?page schema:name ?t \
                    FILTER(STRSTARTS(STR(?t), \"Page \")) } ORDER BY ?t";
        work = view(
            vault,
            "Work",
            &[
                query("Found", found),
                query("Broken", "SELECT ?page WHERE {"),
                query("Many", many),
            ],
        );
        vault.page("First", "text")
    });
    app.show("Work");
    app.until("the results", |ui| ui.has("treeitem", "Page 000"));
    assert_eq!(
        app.rows()[..6],
        ["Found", "Bob", "Ann", "Broken", "Many", "Page 000"]
    );
    // An error stays in its node; more than 137 are counted.
    assert!(app.ui.says("error: "));
    assert!(app.ui.says("137 of 140"));

    // It is evaluated on every read.
    let cid = make(&app.vault, ObjectType::Note, "Page 0", None);
    app.until("the new one is counted", |ui| ui.says("137 of 141"));
    assert!(app.ui.has("treeitem", "Page 0"), "{cid}");

    // What was found has no place of its own; the node has one.
    app.ui.right_click("treeitem", "Bob");
    app.ui.until_shown("menuitem", "Delete");
    for item in ["Move up", "Remove from view"] {
        assert!(!app.menu().contains(&item.to_owned()), "{item}");
    }
    app.ui.keys("escape");
    app.ui.frame(1.0);
    app.ui.right_click("treeitem", "Found");
    app.ui.until_shown("menuitem", "Remove from view");
    assert_eq!(app.menu(), ["Move up", "Move down", "Remove from view"]);
    app.ui.keys("escape");
    app.ui.frame(1.0);
    app.ui.click("treeitem", "Found");
    app.ui.click("treeitem", "Many");
    app.until_rows(&["Found", "Broken", "Many"]);
}

#[test]
fn the_keys_and_the_drag_change_only_the_view() {
    covers!("tree-13", "tree-14", "tree-16");
    let (mut app, desk) = desk();
    app.show("Work");
    app.until_rows(&WORK);
    let layout = app.order("");
    // The same keys: down, out, closed, in.
    app.ui.click("treeitem", "Cid");
    for (key, row) in [("j", "Now"), ("l", "Bob"), ("down", "Ann"), ("h", "Now")] {
        app.ui.keys(key);
        assert_eq!(app.focused().as_deref(), Some(row), "after {key}");
    }
    app.ui.keys("alt+down");
    app.until_rows(&["Cid", "Now", "Bob", "Ann"]);
    assert_eq!(app.focused().as_deref(), Some("Now"));
    let inside = |children| folder("Now", children);
    let (ann, bob, cid) = (object(&desk.ann), object(&desk.bob), object(&desk.cid));
    let now = inside(vec![bob.clone(), ann.clone()]);
    assert_eq!(app.nodes(&desk.work), [cid.clone(), now.clone()]);
    app.ui.keys("alt+up");
    app.until_rows(&WORK);

    // Into the folder, out of it, to the end.
    app.drag("Cid", "Ann", 0.2);
    app.until_rows(&["Now", "Bob", "Cid", "Ann"]);
    let all = inside(vec![bob.clone(), cid.clone(), ann.clone()]);
    assert_eq!(app.nodes(&desk.work), [all]);
    app.drag("Ann", "Now", 0.05);
    app.until_rows(&["Ann", "Now", "Bob", "Cid"]);
    let below = app.place("Cid", 2.0);
    app.hold("Ann", below);
    assert!(app.ui.says("Drop here to move to the end"));
    app.ui.rt.pointer_up(below.0, below.1);
    app.until_rows(&["Now", "Bob", "Cid", "Ann"]);
    let now = inside(vec![bob.clone(), cid.clone()]);
    assert_eq!(app.nodes(&desk.work), [now.clone(), ann.clone()]);
    // A folder goes with what is in it.
    app.drag("Now", "Ann", 0.9);
    app.until_rows(&["Ann", "Now", "Bob", "Cid"]);
    assert_eq!(app.nodes(&desk.work), [ann, now]);

    // The vault is as it was.
    assert_eq!(app.path(&desk.ann).as_deref(), Some("people"));
    assert_eq!(app.path(&desk.cid), None);
    assert_eq!(app.order(""), layout);
    app.show("All notes");
    app.until_rows(&ALL);
}

#[test]
fn a_row_leaves_a_view_without_a_question_and_the_object_stays() {
    covers!("tree-16", "tree-18", "tree-11");
    let (mut app, desk) = desk();
    app.show("Work");
    app.until_rows(&WORK);
    app.ui.click("treeitem", "Cid");
    // The rows of a view have no folder of the vault.
    app.ui.keys("m");
    assert!(!app.ui.shows("tree-dialog-field"));
    app.ui.keys("delete");
    app.until_rows(&["Now", "Bob", "Ann"]);
    assert!(!app.ui.shows("confirm-yes"));
    assert_eq!(app.nodes(&desk.work).len(), 1);
    assert!(app.vault.object(&desk.cid).exists());

    app.ui.right_click("treeitem", "Bob");
    app.ui.until_shown("menuitem", "Delete");
    assert_eq!(
        app.menu(),
        [
            "Open",
            "Move to…",
            "Rename",
            "Copy link",
            "Move up",
            "Move down",
            "Remove from view",
            "Add to view: home",
            "Delete",
        ]
    );
    app.ui.click("menuitem", "Add to view: home");
    app.choose("Bob", "Remove from view");
    app.until_rows(&["Now", "Ann"]);
    app.show("home");
    app.until_rows(&["Bob"]);
    // Delete in the menu is about the object.
    app.choose("Bob", "Delete");
    app.yes();
    app.until("it is gone", |ui| !ui.has("treeitem", "Bob"));
    assert_eq!(app.in_trash(&desk.bob), 1);
}

#[test]
fn steps_follow_the_rows_of_the_view() {
    covers!("tree-14", "editor-46", "editor-83");
    let (mut app, _) = desk();
    app.show("Work");
    app.until_rows(&WORK);
    for (key, title) in [("shift+J", "Cid"), ("shift+J", "Bob"), ("shift+K", "Cid")] {
        app.ui.keys(key);
        app.until(title, |ui| {
            let target = target(ui);
            target.uuid().map(|u| ui.shell().objects().label(u)) == Some(title)
        });
    }
}

#[test]
fn a_view_changed_by_another_program_shows_its_new_rows() {
    covers!("tree-05", "editor-60");
    let (mut app, desk) = desk();
    app.show("Work");
    app.until_rows(&WORK);
    app.settle();
    let run = |_: &str| Ok(Vec::new());
    let nodes = [object(&desk.cid)];
    view_update(app.vault.ctx(), &desk.work, None, &nodes, &run).unwrap();
    app.until_rows(&["Cid"]);
}

#[test]
fn a_view_is_renamed_and_deleted_from_its_menu_and_by_command() {
    covers!("tree-38");
    let (mut app, desk) = desk();
    let on = |app: &App, id: &str| {
        let action = PLUGIN.actions.iter().find(|a| a.id == id).unwrap();
        (action.when)(app.ui.shell())
    };
    assert!(!on(&app, "view.rename") && !on(&app, "view.delete"));
    let show = Event::ShowView(desk.work.clone());
    app.ui.rt.update(move |s, tx| s.emit(show, tx));
    app.until_rows(&WORK);
    assert!(on(&app, "view.rename") && on(&app, "view.delete"));

    app.ui.click("button", "View menu: Work");
    app.ui.until_shown("menuitem", "Rename view");
    assert_eq!(app.menu(), ["Rename view", "Delete view"]);
    app.ui.click("menuitem", "Rename view");
    assert!(app.ui.says("Rename View"));
    app.fill("Plans");
    app.ui.keys("enter");
    app.ui.until_shown("button", "View menu: Plans");
    assert_eq!(app.meta(&desk.work).title, "Plans");
    assert_eq!(app.nodes(&desk.work).len(), 2);
    app.until_rows(&WORK);

    let delete = PLUGIN.actions.iter().find(|a| a.id == "view.delete");
    let delete = delete.unwrap().run;
    app.ui.rt.update(delete);
    app.ui.frame(0.0);
    assert!(app.ui.says("Delete view?"));
    let words = "\"Plans\" goes to the trash. Its pages stay in the vault.";
    assert!(app.ui.says(words));
    app.yes();
    app.until_rows(&ALL);
    assert_eq!(app.in_trash(&desk.work), 1);
    assert!(app.vault.object(&desk.bob).exists());
    let id = app.vault_id();
    app.until_saved(|s| !s.active_views.contains_key(&id));
}

#[test]
fn a_view_can_be_shown_while_the_sidebar_is_hidden() {
    covers!("tree-34");
    let (mut app, desk) = desk();
    app.ui.click("button", "Page tree");
    app.until("it is hidden", |ui| !ui.shows("tree"));
    let show = Event::ShowView(desk.work);
    app.ui.rt.update(move |s, tx| s.emit(show, tx));
    app.until_rows(&WORK);
}

#[test]
fn a_change_of_a_view_does_not_wait_for_the_index() {
    covers!("tree-16");
    let (mut app, desk) = desk();
    app.show("Work");
    app.until_rows(&WORK);
    app.settle();
    let index = app.block(Lane::Index, 1);
    app.drag("Cid", "Ann", 0.2);
    app.ui.rt.request_quit(QuitReason::SessionEnd);
    let all = [&desk.bob, &desk.cid, &desk.ann].map(|uuid| object(uuid));
    assert_eq!(app.nodes(&desk.work), [folder("Now", all.to_vec())]);
    drop(index);
}

#[test]
fn a_move_in_old_rows_does_not_undo_what_another_program_wrote() {
    covers!("tree-16");
    let (mut app, desk) = desk();
    app.show("Work");
    app.until_rows(&WORK);
    app.settle();
    // While the index is at work the sidebar keeps the old rows.
    let index = app.block(Lane::Index, 1);
    let theirs = [object(&desk.cid), object(&desk.bob)];
    let run = |_: &str| Ok(Vec::new());
    view_update(app.vault.ctx(), &desk.work, None, &theirs, &run).unwrap();
    app.drag("Cid", "Ann", 0.2);
    app.ui.until_said("The view was changed meanwhile.");
    assert_eq!(app.nodes(&desk.work), theirs);
    drop(index);
    app.until_rows(&["Cid", "Bob"]);
    // The next one starts from the new rows.
    app.drag("Bob", "Cid", 0.1);
    app.until_rows(&["Bob", "Cid"]);
}

#[test]
fn leaving_says_that_a_change_of_a_view_failed() {
    let (mut app, desk) = desk();
    app.show("Work");
    app.until_rows(&WORK);
    app.settle();
    let index = app.block(Lane::Index, 1);
    let git = app.git_works();
    app.drag("Cid", "Ann", 0.2);
    let run = |_: &str| Ok(Vec::new());
    view_update(app.vault.ctx(), &desk.work, None, &[], &run).unwrap();
    assert!(!app.ui.close(), "it waits for the change");
    drop(git);
    app.ui.until_shown("button", "Quit anyway");
    let why = "Not everything is saved: The view was changed meanwhile.";
    assert!(app.ui.says(why));
    app.ui.click_key("confirm-no");
    // The person knows now, so nothing keeps them.
    drop(index);
    app.until("the new rows", |ui| rows(ui).is_empty());
    assert!(app.ui.close());
}

#[test]
fn a_query_is_asked_again_while_another_program_uses_the_index() {
    covers!("tree-37");
    let sparql = "SELECT ?page WHERE { ?page schema:name \"Ann\" }";
    let mut app = App::new(|vault| {
        let query = ViewNode::Query {
            name: "Found".into(),
            sparql: sparql.into(),
        };
        view(vault, "Work", &[query]);
        make(vault, ObjectType::Note, "Ann", None);
        vault.page("First", "text")
    });
    app.settle();
    let ctx = app.ui.shell().vault().unwrap().index_ctx();
    let held = SemanticIndex::open(&ctx, IndexOptions::default()).unwrap();
    app.show("Work");
    app.ui.until_said("The index is temporarily unavailable.");
    assert_eq!(app.rows(), ["Found"]);
    drop(held);
    app.until_rows(&["Found", "Ann"]);
    assert!(!app.ui.says("error: "));
}

#[test]
fn a_memory_in_a_view_has_its_type_in_its_name() {
    covers!("tree-03", "tree-18");
    let mut app = App::new(|vault| {
        let mixed = vault.mixed();
        view(vault, "Work", &[object(mixed.memory), object(mixed.trip)]);
        vault.page("First", "text")
    });
    app.show("Work");
    app.until_rows(&["Trip rule, Agent memory", "Trip"]);
}
