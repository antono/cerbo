//! Rows and tables.

use cerbo_core::object::ObjectType;
use cerbruno_data::PLUGIN;
use cerbruno_shell::Width;
use cerbruno_testkit::{TestHome, Ui, covers};
use rune::Ime;

use crate::{App, cell, new_object};

const FIELD: &str = "data-cell-input";
const BOOKS: &str = "tables/books.csv";
const ROWS: &str = "tables/t.csv";
const TWO: &str = "[[table]]\nname = \"t\"\n\n[[table.column]]\nname = \"id\"\n\n[[table.column]]\nname = \"what\"\n\n[[table.column]]\nname = \"count\"\ntype = \"number\"\n";

#[test]
fn a_row_is_added_and_deleted() {
    covers!("viewers-08");
    let (mut app, _) = App::library();
    app.ui.click("button", "Add row");
    app.until_file(BOOKS, "a third row", |text| text.lines().count() == 4);
    app.ui.until_shown("textbox", "title");
    // Its first cell is being edited.
    app.write("Fiasco");
    app.ui.keys("tab");
    app.until_stored(BOOKS, ",Fiasco,,,");
    let line = app.file(BOOKS);
    let line = line.lines().find(|l| l.contains("Fiasco")).unwrap();
    let id = line.split(',').next().unwrap();
    assert_eq!(id.len(), 36, "it has an id of its own: {line}");

    let row = (0..3).find(|r| app.cell(*r, 0) == "Fiasco").unwrap();
    app.menu(&format!("Row {} actions", row + 1), "Delete row");
    assert!(app.ui.says("Delete row?"));
    assert!(app.ui.says("\"Fiasco\" is removed from table books."));
    app.answer(false);
    app.let_time_pass();
    assert!(app.file(BOOKS).contains("Fiasco"));
    app.menu(&format!("Row {} actions", row + 1), "Delete row");
    app.answer(true);
    app.until_file(BOOKS, "no Fiasco", |text| !text.contains("Fiasco"));
    assert_eq!(app.file(BOOKS).lines().count(), 3);
}

#[test]
fn a_row_somebody_deleted_is_not_written_back() {
    covers!("viewers-08");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\nr2,pears,2\n");
    app.edit(1, 0);
    app.rewrite("plums");
    std::fs::write(app.path(ROWS), "id,what,count\nr1,apples,1\n").unwrap();
    app.ui.keys("enter");
    app.ui.until_said("no longer exists");
    app.let_time_pass();
    assert!(!app.ui.shows(&cell(1, 0)));
    assert!(app.ui.says("no longer exists"), "the reason stays");
    assert_eq!(app.file(ROWS), "id,what,count\nr1,apples,1\n");
}

#[test]
fn an_outside_change_is_shown() {
    covers!("viewers-08", "viewers-97");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\n");
    app.click_cell(0, 0);
    std::fs::write(app.path(ROWS), "id,what,count\nr0,figs,3\nr1,apples,137\n").unwrap();
    app.ui.until_shown("gridcell", "137");
    assert!(app.is_selected(1, 0), "the selection stays on its row");
}

#[test]
fn rows_without_ids_get_them_first() {
    covers!("viewers-19");
    let mut app = App::mine(TWO, "id,what,count\n,apples,1\n,pears,2\n");
    app.edit(1, 1);
    app.rewrite("137");
    app.ui.keys("enter");
    app.until_stored(ROWS, "pears,137");
    let text = app.file(ROWS);
    for line in text.lines().skip(1) {
        assert_eq!(line.split(',').next().unwrap().len(), 36, "{text}");
    }
    assert!(text.contains(",apples,1"));
}

#[test]
fn a_row_without_an_id_is_deleted() {
    covers!("viewers-19");
    let mut app = App::mine(TWO, "id,what,count\n,apples,1\n,pears,2\n");
    app.menu("Row 1 actions", "Delete row");
    app.answer(true);
    app.until_file(ROWS, "no apples", |text| !text.contains("apples"));
    assert!(app.file(ROWS).contains(",pears,2"));
}

#[test]
fn rows_with_one_id_are_not_edited() {
    covers!("viewers-19");
    let rows = "id,what,count\n7,apples,1\n7,pears,2\n";
    let mut app = App::mine(TWO, rows);
    app.edit(1, 0);
    app.rewrite("plums");
    app.ui.keys("enter");
    app.ui.until_said("repeated id 7");
    assert_eq!(app.file(ROWS), rows);
    // What was typed is still there.
    let field = app.ui.look(FIELD);
    assert_eq!(field.text.as_deref(), Some("plums"));
}

#[test]
fn a_row_is_edited_in_a_form() {
    covers!("viewers-08", "viewers-16", "viewers-15", "viewers-96");
    let (mut app, _) = App::hardware();
    app.menu("Row 1 actions", "Edit row");
    assert!(app.ui.has("dialog", "Edit row · computers"));
    app.ui.click_key("data-field-1");
    app.rewrite("many");
    assert!(app.ui.says("price: expected a number"));
    app.ui.click("button", "Save");
    app.let_time_pass();
    assert!(app.ui.has("dialog", "Edit row · computers"));
    app.ui.click_key("data-field-1");
    app.rewrite("137");
    assert!(app.ui.says("2 h 30 min"));
    app.ui.click("button", "status: planned");
    app.ui.frame(0.5);
    app.ui.click("option", "built");
    app.ui.frame(0.5);
    app.ui.click("button", "Save");
    app.until_stored("tables/computers.csv", r"Workstation,137,built,gpu\nlinux,");
    app.ui.frame(0.5);
    assert!(!app.ui.has("dialog", "Edit row · computers"));
}

#[test]
fn a_narrow_window_edits_rows_in_the_form() {
    covers!("viewers-08");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\n");
    app.ui.resize(400.0, 760.0);
    app.ui.until("it is narrow", |s| s.width() == Width::Narrow);
    app.click_cell(0, 0);
    app.ui.frame(0.5);
    app.ui.click_key("data-field-0");
    app.rewrite("figs");
    app.ui.click("button", "Save");
    app.until_closed();
    app.until_stored(ROWS, "r1,figs,1");
    app.ui.click("button", "Add row");
    app.ui.frame(0.5);
    assert!(app.ui.has("dialog", "New row · t"));
    app.ui.click_key("data-field-0");
    app.write("plums");
    app.ui.click("button", "Cancel");
    app.until_closed();
    app.let_time_pass();
    assert!(!app.file(ROWS).contains("plums"));
    app.ui.click("button", "Add row");
    app.ui.frame(0.5);
    app.ui.click_key("data-field-0");
    app.write("plums");
    app.ui.click("button", "Save");
    app.until_stored(ROWS, ",plums,");
}

#[test]
fn a_new_database_is_named_and_filled() {
    covers!("viewers-12");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = Ui::open(&home, &vault, &[&PLUGIN]);
    let uuid = new_object(&mut ui, ObjectType::Database, "Untitled database");
    // Its title is being edited, with a table to start with under it.
    ui.rt.ime(Ime::Commit("Films".into()));
    ui.keys("enter");
    ui.until_shown("grid", "Table Table");
    assert!(ui.says("No rows."));
    let meta = vault.object(&uuid).join("meta.ttl");
    ui.until("the title is saved", |_| {
        let meta = std::fs::read_to_string(&meta).unwrap();
        meta.contains("\"Films\"") && !meta.contains("Untitled")
    });
    ui.until_said("Films");

    ui.click("button", "Add row");
    ui.until_shown("textbox", "Name");
    ui.rt.ime(Ime::Commit("Stalker".into()));
    ui.keys("enter");
    let rows = vault.object(&uuid).join("tables/Table.csv");
    ui.until("the row is saved", |_| {
        std::fs::read_to_string(&rows).unwrap().contains(",Stalker")
    });
}

#[test]
fn an_edit_is_saved_when_the_window_closes() {
    covers!("viewers-06");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\n");
    app.edit(0, 0);
    app.rewrite("figs");
    app.close_window();
    // It is there when the window is gone, not some time after.
    assert_eq!(app.file(ROWS), "id,what,count\nr1,figs,1\n");
}

#[test]
fn an_editor_stays_in_its_cell_when_rows_come_from_outside() {
    covers!("viewers-06");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\nr2,pears,2\n");
    let hold = app.ui.rt.state.hold_saves("a test");
    app.edit(0, 0);
    app.rewrite("figs");
    app.ui.keys("enter");
    // The person is in the next cell when the answer brings a new first row.
    app.edit(1, 0);
    app.rewrite("plums");
    std::fs::write(
        app.path(ROWS),
        "id,what,count\nr0,nuts,3\nr1,apples,1\nr2,pears,2\n",
    )
    .unwrap();
    drop(hold);
    app.until_stored(ROWS, "r1,figs,1");
    app.ui.until_shown("gridcell", "nuts");
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("plums"));
    assert!(app.is_selected(2, 0));
    // It also kept the focus.
    app.write("!");
    app.ui.keys("enter");
    app.until_stored(ROWS, "plums!");
    let rows = "id,what,count\nr0,nuts,3\nr1,figs,1\nr2,plums!,2\n";
    assert_eq!(app.file(ROWS), rows);
}

#[test]
fn what_was_typed_into_a_cell_that_is_gone_is_told() {
    covers!("viewers-06");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\n");
    let hold = app.ui.rt.state.hold_saves("a test");
    app.edit(0, 0);
    app.rewrite("figs");
    app.ui.keys("enter");
    app.edit(0, 1);
    app.rewrite("137");
    // Somebody deletes the column.
    let count = TWO.find("[[table.column]]\nname = \"count\"").unwrap();
    std::fs::write(app.path("schema.toml"), &TWO[..count]).unwrap();
    std::fs::write(app.path(ROWS), "id,what\nr1,apples\n").unwrap();
    drop(hold);
    app.ui.until_said("Not saved: \"137\"");
    assert!(!app.ui.shows(FIELD));
    assert_eq!(app.file(ROWS), "id,what\nr1,figs\n");
}

#[test]
fn a_new_row_or_table_does_not_take_the_editor_away() {
    covers!("viewers-08");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\n");
    let hold = app.ui.rt.state.hold_saves("a test");
    app.ui.click("button", "Add row");
    app.ui.click("button", "Add table");
    app.edit(0, 0);
    app.rewrite("figs");
    drop(hold);
    app.until_stored("schema.toml", "name = \"Table\"");
    app.ui.until_shown("tab", "Table");
    app.let_time_pass();
    assert!(app.ui.shows(&cell(1, 0)), "the new row is there");
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("figs"));
    app.ui.keys("enter");
    app.until_stored(ROWS, "r1,figs,1");
}

#[test]
fn a_refused_edit_stops_leaving() {
    covers!("viewers-06");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let next = vault.page("Next", "137");
    let rows = "id,what,count\nr1,apples,1\n";
    let mut app = App::mine_in(home, vault, TWO, rows);
    app.edit(0, 0);
    app.rewrite("figs");
    app.allow_writes("tables", false);
    app.leave_for(&next);
    app.ui.until_said("Not everything is saved");
    app.let_time_pass();
    assert_eq!(app.ui.shell().target().uuid(), Some(app.object.as_str()));
    assert_eq!(app.file(ROWS), rows);
    // What was typed is there to be tried again.
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("figs"));

    // The same when the window closes, but here the person may insist.
    assert!(!app.ui.close());
    app.ui.until_said("Quit without saving?");
    app.answer(false);
    app.allow_writes("tables", true);
    app.leave_for(&next);
    app.ui.until("the page is open", |s| {
        s.target().uuid() == Some(next.as_str())
    });
    assert_eq!(app.file(ROWS), "id,what,count\nr1,figs,1\n");
}

#[test]
fn a_refused_yes_or_no_stops_leaving_once() {
    covers!("viewers-06");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let next = vault.page("Next", "137");
    let schema = format!("{TWO}\n[[table.column]]\nname = \"done\"\ntype = \"bool\"\n");
    let rows = "id,what,count,done\nr1,apples,1,\n";
    let mut app = App::mine_in(home, vault, &schema, rows);
    let hold = app.ui.rt.state.hold_saves("a test");
    app.click_cell(0, 2);
    assert_eq!(app.cell(0, 2), "yes");
    app.allow_writes("tables", false);
    app.leave_for(&next);
    drop(hold);
    app.ui.until_said("Not everything is saved");
    assert_eq!(app.ui.shell().target().uuid(), Some(app.object.as_str()));
    // It shows what is saved, so nothing keeps the person here any more.
    assert_eq!(app.cell(0, 2), "no");
    app.leave_for(&next);
    app.ui.until("the page is open", |s| {
        s.target().uuid() == Some(next.as_str())
    });
    app.allow_writes("tables", true);
    assert_eq!(app.file(ROWS), rows);
}

#[test]
fn a_refusal_nobody_waited_for_does_not_stop_leaving_later() {
    covers!("viewers-06");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let next = vault.page("Next", "137");
    let schema = format!("{TWO}\n[[table.column]]\nname = \"done\"\ntype = \"bool\"\n");
    let mut app = App::mine_in(home, vault, &schema, "id,what,count,done\nr1,apples,1,\n");
    let hold = app.ui.rt.state.hold_saves("a test");
    app.click_cell(0, 2);
    app.allow_writes("tables", false);
    app.ask_once();
    app.let_time_pass();
    drop(hold);
    // The edit itself says why it was refused.
    app.until_cell(0, 2, "no");
    assert!(app.ui.shows("data-message"));
    app.allow_writes("tables", true);
    app.leave_for(&next);
    app.ui.until("the page is open", |s| {
        s.target().uuid() == Some(next.as_str())
    });
}

#[test]
fn a_text_that_does_not_fit_stops_leaving() {
    covers!("viewers-06");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let next = vault.page("Next", "137");
    let rows = "id,what,count\nr1,apples,1\n";
    let mut app = App::mine_in(home, vault, TWO, rows);
    app.edit(0, 1);
    app.rewrite("many");
    app.leave_for(&next);
    app.ui.until_said("Not everything is saved");
    assert!(app.ui.says("expected a number"));
    assert_eq!(app.ui.shell().target().uuid(), Some(app.object.as_str()));
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("many"));
    // The person gives it up.
    app.ui.keys("escape");
    app.leave_for(&next);
    app.ui.until("the page is open", |s| {
        s.target().uuid() == Some(next.as_str())
    });
    assert_eq!(app.file(ROWS), rows);
}

#[test]
fn two_refused_edits_are_both_told() {
    covers!("viewers-06");
    let rows = "id,what,count\nr1,apples,1\nr2,pears,2\n";
    let mut app = App::mine(TWO, rows);
    let hold = app.ui.rt.state.hold_saves("a test");
    for (row, what) in [(0, "figs"), (1, "plums")] {
        app.edit(row, 0);
        app.rewrite(what);
        app.ui.keys("enter");
    }
    app.allow_writes("tables", false);
    drop(hold);
    // One can be corrected in its cell, the other one is told.
    app.ui.until_said("Not saved: \"plums\"");
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("figs"));
    assert_eq!(app.cell(1, 0), "pears");
    app.allow_writes("tables", true);
    app.ui.keys("enter");
    app.until_stored(ROWS, "r1,figs,1");
    assert!(app.file(ROWS).contains("r2,pears,2"));
}

#[test]
fn the_form_deletes_its_own_row() {
    covers!("viewers-08");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\nr2,pears,2\n");
    app.menu("Row 2 actions", "Edit row");
    std::fs::write(
        app.path(ROWS),
        "id,what,count\nr0,nuts,3\nr1,apples,1\nr2,pears,2\n",
    )
    .unwrap();
    app.until_cell(0, 0, "nuts");
    app.ui.click_key("data-form-delete");
    app.ui.frame(0.5);
    assert!(app.ui.says("\"pears\" is removed from table t."));
    app.answer(true);
    app.until_file(ROWS, "no pears", |text| !text.contains("pears"));
    assert_eq!(app.file(ROWS), "id,what,count\nr0,nuts,3\nr1,apples,1\n");
}

#[test]
fn an_edit_is_told_to_the_others() {
    covers!("viewers-06");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\n");
    app.let_time_pass();
    assert!(!app.told_of_a_write());
    app.edit(0, 0);
    app.rewrite("figs");
    app.ui.keys("enter");
    app.until_stored(ROWS, "r1,figs,1");
    app.let_time_pass();
    assert!(app.told_of_a_write());
}

#[test]
fn a_database_that_cannot_be_read_says_so() {
    covers!("viewers-06");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let app = App::mine_in(home, vault, "this is no toml [", "id\n");
    assert!(app.ui.says("schema.toml"));
    assert!(!app.ui.shows("data-grid"));
    assert_eq!(app.file("schema.toml"), "this is no toml [");
}

#[test]
fn the_end_of_a_long_table_can_be_reached() {
    covers!("viewers-08");
    let rows: String = (1..=60).map(|i| format!("r{i},item {i},{i}\n")).collect();
    let mut app = App::mine(TWO, &format!("id,what,count\n{rows}"));
    // The bars are drawn at the edges of this area.
    let bottom = app.bottom("main");
    assert!((app.bottom("data-grid-area") - bottom).abs() < 1.5);
    app.ui.rt.wheel(600.0, 400.0, -5000.0);
    app.ui.frame(0.5);
    assert!(app.ui.shows(&cell(59, 0)));
    let add = app.ui.look("data-add-row");
    assert!(app.bottom("data-add-row") <= bottom);
    let mut sides = add.rect.iter().zip(add.visible);
    assert!(sides.all(|(a, b)| (a - b).abs() < 1.5), "all of it shows");
    app.ui.click("button", "Add row");
    app.until_file(ROWS, "one more row", |text| text.lines().count() == 62);
}

#[test]
fn the_menu_of_a_row_that_moved_closes() {
    covers!("viewers-08");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\nr2,pears,2\n");
    app.ui.click("button", "Row 2 actions");
    app.ui.frame(0.5);
    assert!(app.ui.has("menuitem", "Delete row"));
    let rows = "id,what,count\nr0,nuts,3\nr1,apples,1\nr2,pears,2\n";
    std::fs::write(app.path(ROWS), rows).unwrap();
    app.until_cell(0, 0, "nuts");
    app.ui.frame(0.5);
    assert!(!app.ui.has("menuitem", "Delete row"));
}

#[test]
fn deleting_a_table_does_not_take_the_editor_away() {
    covers!("viewers-08");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\n");
    app.ui.click("button", "Add table");
    app.ui.until_shown("grid", "Table Table");
    let hold = app.ui.rt.state.hold_saves("a test");
    app.menu("Table Table actions", "Delete table");
    app.answer(true);
    app.ui.click("tab", "t");
    app.edit(0, 0);
    app.rewrite("figs");
    drop(hold);
    app.until_file("schema.toml", "no other table", |text| {
        !text.contains("name = \"Table\"")
    });
    app.let_time_pass();
    assert!(!app.ui.has("tab", "Table"));
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("figs"));
    app.ui.keys("enter");
    app.until_stored(ROWS, "r1,figs,1");
}

#[test]
fn a_row_without_an_id_is_found_again() {
    covers!("viewers-19");
    let mut app = App::mine(TWO, "id,what,count\n,apples,1\n,pears,2\n");
    app.menu("Row 1 actions", "Delete row");
    // Another program adds a row above it while the question is open.
    let rows = "id,what,count\n,nuts,3\n,apples,1\n,pears,2\n";
    std::fs::write(app.path(ROWS), rows).unwrap();
    app.until_cell(0, 0, "nuts");
    app.answer(true);
    app.until_file(ROWS, "no apples", |text| !text.contains("apples"));
    let text = app.file(ROWS);
    assert!(
        text.contains(",nuts,3") && text.contains(",pears,2"),
        "{text}"
    );
}

#[test]
fn a_row_without_an_id_that_changed_is_left_alone() {
    covers!("viewers-19");
    let mut app = App::mine(TWO, "id,what,count\n,apples,1\n,pears,2\n");
    app.menu("Row 1 actions", "Delete row");
    let rows = "id,what,count\n,figs,1\n,pears,2\n";
    std::fs::write(app.path(ROWS), rows).unwrap();
    app.until_cell(0, 0, "figs");
    app.answer(true);
    app.ui.until_said("this row changed elsewhere");
    assert_eq!(app.file(ROWS), rows);
}

#[test]
fn held_edits_of_a_row_without_an_id_reach_it() {
    covers!("viewers-19");
    let mut app = App::mine(TWO, "id,what,count\n,apples,1\n,pears,2\n");
    let hold = app.ui.rt.state.hold_saves("a test");
    for (column, value) in [(0, "figs"), (1, "137")] {
        app.edit(0, column);
        app.rewrite(value);
        app.ui.keys("enter");
    }
    let rows = "id,what,count\n,nuts,3\n,apples,1\n,pears,2\n";
    std::fs::write(app.path(ROWS), rows).unwrap();
    drop(hold);
    app.until_stored(ROWS, ",figs,137");
    let text = app.file(ROWS);
    assert!(
        text.contains(",nuts,3") && text.contains(",pears,2"),
        "{text}"
    );
}

#[test]
fn a_row_with_too_many_cells_is_not_cut_off() {
    covers!("viewers-19");
    let rows = "id,what,count\nr1,apples,1\nr2,pears,2,extra,137\n";
    let why = "table \"t\" cannot be edited: row 2 has more cells than the header";
    let mut app = App::mine(TWO, rows);
    app.edit(0, 0);
    app.rewrite("figs");
    app.ui.keys("enter");
    app.ui.until_said(why);
    // What was typed is still there, until the person gives it up.
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("figs"));
    app.ui.keys("escape");
    assert!(!app.ui.shows(FIELD) && !app.ui.says(why));
    assert_eq!(app.cell(0, 0), "apples");
    // Nor do the other edits write the file.
    app.ui.click("button", "Add row");
    app.ui.until_said(why);
    app.let_time_pass();
    assert_eq!(app.file(ROWS), rows);
}

#[test]
fn another_table_does_not_drop_a_refused_value() {
    covers!("viewers-07");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\n");
    app.ui.click("button", "Add table");
    app.ui.until_shown("grid", "Table Table");
    app.ui.click("tab", "t");
    app.edit(0, 1);
    app.rewrite("many");
    app.ui.click("tab", "Table");
    assert!(app.ui.has("grid", "Table t"));
    assert!(app.ui.says("count: expected a number"));
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("many"));
    // It has the focus, so it can be corrected at once.
    app.rewrite("137");
    app.ui.click("tab", "Table");
    assert!(app.ui.has("grid", "Table Table"));
    app.until_stored(ROWS, "r1,apples,137");
}

#[test]
fn a_form_that_the_app_closes_saves_the_row() {
    covers!("viewers-08");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\n");
    app.menu("Row 1 actions", "Edit row");
    app.ui.click_key("data-field-0");
    app.rewrite("figs");
    app.close_dialogs();
    assert!(!app.in_dialog());
    app.until_stored(ROWS, "r1,figs,1");

    // What does not fit is told, to be copied.
    app.menu("Row 1 actions", "Edit row");
    app.ui.click_key("data-field-1");
    app.rewrite("many");
    app.close_dialogs();
    assert!(app.ui.says("Not saved: count \"many\""));
    app.let_time_pass();
    assert_eq!(app.file(ROWS), "id,what,count\nr1,figs,1\n");
}

#[test]
fn the_window_does_not_close_over_a_filled_form() {
    covers!("viewers-08");
    let rows = "id,what,count\nr1,apples,1\n";
    let mut app = App::mine(TWO, rows);
    app.menu("Row 1 actions", "Edit row");
    app.ui.click_key("data-field-0");
    app.rewrite("figs");
    assert!(!app.ui.close());
    app.ui.until_said("Quit without saving?");
    assert!(app.ui.says("what \"figs\" is still in the open dialog"));
    app.answer(false);
    assert!(app.in_dialog());
    assert_eq!(app.file(ROWS), rows);
    app.ui.click("button", "Save");
    app.until_closed();
    app.close_window();
    assert_eq!(app.file(ROWS), "id,what,count\nr1,figs,1\n");
}

#[test]
fn a_form_tells_once_what_does_not_fit() {
    covers!("viewers-08");
    let mut app = App::mine(TWO, "id,what,count\nr1,apples,1\n");
    app.menu("Row 1 actions", "Edit row");
    app.ui.click_key("data-field-1");
    app.rewrite("many");
    app.ui.click("button", "Save");
    let texts = app.ui.rt.elements().into_iter().filter_map(|e| e.text);
    let told = texts.filter(|t| t.starts_with("count: expected a number"));
    assert_eq!(told.count(), 1);
    // The field has the focus again.
    app.ui.frame(0.1);
    app.rewrite("137");
    app.ui.keys("enter");
    app.until_stored(ROWS, "r1,apples,137");
}
