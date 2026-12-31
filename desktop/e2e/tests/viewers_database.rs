//! The database: its grid, typed cells, rows, tables and columns, and that all
//! of it is in the files.
mod viewers;

use cerbo_core::database::{Database, database_read};
use cerbo_core::database_edit::{DatabaseEdit, database_edit};
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::path::Path;
use viewers::*;

const LIBRARY: &str = "db000137-0000-4000-8000-000000000137";
const READING: &str = "db000137-0000-4000-8000-000000000138";

const SCHEMA: &str = r#"[[table]]
name = "books"
[[table.column]]
name = "id"
[[table.column]]
name = "title"
[[table.column]]
name = "author"
type = "ref"
ref = "authors"
[[table.column]]
name = "pages"
type = "number"
[[table.column]]
name = "notes"
type = "page"

[[table]]
name = "authors"
[[table.column]]
name = "id"
[[table.column]]
name = "name"
"#;

fn fill(vault: &Path) {
    let books = format!(
        "id,title,author,pages,notes\nb1,\"Solaris, a novel\",a1,137,cerbo:///{READING}\nb2,The Cyberiad,a1,295,\n"
    );
    let files = [
        ("schema.toml", SCHEMA),
        ("tables/books.csv", &books),
        ("tables/authors.csv", "id,name\na1,Stanisław Lem\na2,Italo Calvino\n"),
    ];
    object(vault, LIBRARY, "a schema:Dataset ;\n\tschema:name \"Library\"", &files);
    note(vault, READING, "Reading", &format!("# Reading\n\nMy books: [Library](cerbo:///{LIBRARY}).\n"));
}

/// The same without ids, as a person writes it by hand.
fn by_hand(vault: &Path) {
    let schema = "[[table]]\nname = \"plants\"\n[[table.column]]\nname = \"name\"\n[[table.column]]\nname = \"height\"\ntype = \"number\"\n";
    let files = [("schema.toml", schema), ("tables/plants.csv", "name,height\nFern,137\nIvy,42\n")];
    object(vault, LIBRARY, "a schema:Dataset ;\n\tschema:name \"Garden\"", &files);
}

fn library() -> App {
    let app = alone(fill, LIBRARY);
    app.get("cell-b1-title");
    app
}

fn read(app: &App) -> Database {
    database_read(&ctx(app), LIBRARY).unwrap()
}

/// A cell as it is in the file.
fn stored(app: &App, table: &str, row: usize, column: &str) -> Option<String> {
    let data = read(app);
    let table = data.tables.iter().find(|t| t.name == table)?;
    let col = table.columns.iter().position(|c| c.name == column)?;
    table.rows.get(row).map(|r| r[col].clone())
}

fn saves(app: &App, (table, row, column): (&str, usize, &str), value: &str) {
    app.wait(&format!("{column} to be saved as {value:?}"), || {
        (stored(app, table, row, column).as_deref() == Some(value)).then_some(())
    });
}

fn table(app: &App, name: &str) -> Option<cerbo_core::database::Table> {
    read(app).tables.into_iter().find(|t| t.name == name)
}

fn retype(app: &App, text: &str) {
    app.get("database-cell-input");
    app.key("ctrl+a");
    app.type_text(text);
}

fn column_menu(app: &App, column: &str, entry: &str) {
    app.click(&format!("database-column-menu-{column}"));
    app.click_text(entry);
}

#[test]
fn rows_and_cells_show_by_name() {
    let app = library();
    shows(&app, "database-table-books", "books 2");
    shows(&app, "database-table-authors", "authors 2");
    shows(&app, "cell-b1-title", "Solaris, a novel");
    shows(&app, "cell-b1-author", "Stanisław Lem");
    shows(&app, "cell-b1-notes", "Reading");
    shows(&app, "cell-b1-pages", "137");
    assert!(app.find("database-column-id").is_none(), "the id column is hidden");
    app.screenshot("database-light.png");
}

#[test]
fn the_tables_switch() {
    let app = library();
    app.click("database-table-authors");
    shows(&app, "cell-a1-name", "Stanisław Lem");
    app.gone("cell-b1-title");
    app.click("database-table-books");
    app.get("cell-b1-title");
}

#[test]
fn an_edited_cell_is_in_the_file() {
    let app = library();
    app.double_click("cell-b2-title");
    retype(&app, "Fables for Robots");
    app.key("Return");
    saves(&app, ("books", 1, "title"), "Fables for Robots");
    app.gone("database-cell-input");
    shows(&app, "cell-b2-title", "Fables for Robots");
    assert_eq!(table(&app, "books").unwrap().ids, ["b1", "b2"]);
}

#[test]
fn a_word_in_a_number_cell_is_refused() {
    let app = library();
    app.double_click("cell-b1-pages");
    retype(&app, "many");
    app.key("Return");
    app.get("database-message");
    assert!(app.get("database-cell-input").has_class("error"));
    app.screenshot("database-refused.png");
    app.key("Escape");
    app.gone("database-cell-input");
    app.gone("database-message");
    shows(&app, "cell-b1-pages", "137");
    assert_eq!(stored(&app, "books", 0, "pages").unwrap(), "137");
}

#[test]
fn keys_move_edit_and_save() {
    let app = library();
    app.click("cell-b1-title");
    app.key("Down");
    app.key("Right");
    app.key("Right");
    app.wait("the cursor", || app.get("cell-b2-pages").has_class("selected").then_some(()));
    app.type_text("310");
    app.key("Tab");
    saves(&app, ("books", 1, "pages"), "310");
    app.wait("the next cell", || app.get("cell-b2-notes").has_class("selected").then_some(()));
    app.key("Left");
    app.key("Delete");
    saves(&app, ("books", 1, "pages"), "");
}

#[test]
fn leaving_the_entry_saves_it() {
    let app = library();
    app.double_click("cell-b1-title");
    retype(&app, "Solaris");
    app.click("cell-b2-pages");
    saves(&app, ("books", 0, "title"), "Solaris");
}

#[test]
fn a_reference_is_cleared_and_chosen() {
    let app = library();
    app.double_click("cell-b1-author");
    app.get("ref-picker-row-a1");
    app.screenshot("database-picker.png");
    app.click("ref-picker-none");
    saves(&app, ("books", 0, "author"), "");
    app.gone("ref-picker-search");
    app.wait("the empty cell", || (!text_in(&app, "cell-b1-author").contains("Lem")).then_some(()));
    app.key("Return");
    app.get("ref-picker-search");
    app.type_text("calv");
    app.gone("ref-picker-row-a1");
    app.key("Return");
    saves(&app, ("books", 0, "author"), "a2");
    shows(&app, "cell-b1-author", "Italo Calvino");
}

#[test]
fn a_new_row_is_edited_at_once_and_deleting_asks() {
    let app = library();
    app.click("database-add-row");
    app.get("database-cell-input");
    app.type_text("Eden");
    app.key("Return");
    let id = app.wait("the row to be saved", || {
        let books = table(&app, "books")?;
        let row = books.rows.iter().position(|r| r[0] == "Eden")?;
        Some(books.ids[row].clone())
    });
    assert_eq!((id.len(), id.as_bytes()[14]), (36, b'7'), "{id} is a UUIDv7");

    app.click(&format!("database-row-menu-{id}"));
    app.click_text("Delete Row…");
    app.get("database-delete-dialog");
    app.screenshot("database-delete.png");
    // Enter does not delete.
    app.key("Return");
    app.gone("database-delete-dialog");
    assert_eq!(table(&app, "books").unwrap().rows.len(), 3);
    app.right_click(&format!("cell-{id}-title"));
    app.click_text("Delete Row…");
    app.get("database-delete-dialog");
    app.click_text("Delete");
    app.wait("the row to go", || (table(&app, "books")?.rows.len() == 2).then_some(()));
    app.gone(&format!("cell-{id}-title"));
}

#[test]
fn rows_sort_and_filter_only_on_screen() {
    let app = library();
    let above = |a: &str, b: &str| {
        app.wait(&format!("{a} above {b}"), || (app.find(a)?.bounds()[1] < app.find(b)?.bounds()[1]).then_some(()))
    };
    above("cell-b1-pages", "cell-b2-pages");
    column_menu(&app, "pages", "Sort Descending");
    above("cell-b2-pages", "cell-b1-pages");
    column_menu(&app, "pages", "Unsorted");
    above("cell-b1-pages", "cell-b2-pages");

    app.click("database-filter");
    app.get("database-filter-text");
    app.type_text("cyber");
    app.gone("cell-b1-title");
    app.get("cell-b2-title");
    app.screenshot("database-filter.png");
    app.key("ctrl+a");
    app.type_text("nothing like it");
    app.get_text("No Results Found");
    app.get_text("No row contains “nothing like it”.");
    app.screenshot("database-filter-none.png");
    app.key("Escape");
    app.get("cell-b1-title");
    assert_eq!(table(&app, "books").unwrap().ids, ["b1", "b2"]);
}

#[test]
fn a_column_is_added_changed_renamed_and_deleted() {
    let app = library();
    app.click("database-add-column");
    app.get("add-column-dialog");
    assert!(!app.get("add-column-submit").enabled());
    app.click("add-column-name");
    app.type_text("year");
    app.screenshot("database-add-column.png");
    app.click("add-column-submit");
    app.gone("add-column-dialog");
    app.wait("the column", || table(&app, "books")?.columns.iter().any(|c| c.name == "year").then_some(()));

    column_menu(&app, "year", "Rename Column…");
    app.get("rename-column-dialog");
    app.type_text("printed");
    app.click("rename-column-submit");
    app.get("database-column-printed");
    app.gone("rename-column-dialog");

    column_menu(&app, "printed", "Delete Column…");
    app.get("database-delete-dialog");
    app.click_text("Delete");
    app.gone("database-column-printed");
    assert!(table(&app, "books").unwrap().columns.iter().all(|c| c.name != "printed"));
}

#[test]
fn a_table_is_added_renamed_and_deleted() {
    let app = library();
    app.click("database-add-table");
    app.wait("the table", || (read(&app).tables.len() == 3).then_some(()));
    let made = read(&app).tables[2].name.clone();
    app.get(&format!("database-table-{made}"));
    app.click("database-table-menu");
    app.click_text("Rename Table…");
    app.get("rename-table-dialog");
    app.type_text("shelves");
    app.click("rename-table-submit");
    app.get("database-table-shelves");
    app.gone("rename-table-dialog");

    app.click("database-table-menu");
    app.click_text("Delete Table…");
    app.get("database-delete-dialog");
    app.click_text("Delete");
    app.gone("database-table-shelves");

    // Books point to the authors.
    app.click("database-table-authors");
    app.get("cell-a1-name");
    app.click("database-table-menu");
    app.click_text("Delete Table…");
    app.get("database-delete-dialog");
    app.click_text("Delete");
    app.get("database-message");
    assert!(table(&app, "authors").is_some());
}

#[test]
fn a_table_without_ids_gets_them_with_the_first_edit() {
    let app = alone(by_hand, LIBRARY);
    app.double_click("cell-0-name");
    retype(&app, "Bracken");
    app.key("Return");
    saves(&app, ("plants", 0, "name"), "Bracken");
    let plants = table(&app, "plants").unwrap();
    assert!(plants.ids.iter().all(|id| id.len() == 36), "{:?}", plants.ids);
    assert_eq!(stored(&app, "plants", 1, "name").unwrap(), "Ivy");
    shows(&app, &format!("cell-{}-name", plants.ids[0]), "Bracken");
}

#[test]
fn a_row_deleted_elsewhere_is_said_and_goes() {
    let app = library();
    app.double_click("cell-b2-title");
    app.get("database-cell-input");
    let gone = DatabaseEdit::DeleteRow { table: "books".into(), id: "b2".into() };
    database_edit(&ctx(&app), LIBRARY, gone).unwrap();
    retype(&app, "Too late");
    app.key("Return");
    app.get("database-message");
    app.gone("cell-b2-title");
    app.get("cell-b1-title");
}

#[test]
fn it_reads_well_in_the_dark() {
    let app = alone_with(Setup::new().vault().env("ADW_DEBUG_COLOR_SCHEME", "prefer-dark"), fill, LIBRARY);
    app.get("cell-b1-title");
    app.click("cell-b1-pages");
    app.screenshot("database-dark.png");
}

#[test]
fn a_page_cell_opens_its_page() {
    let app = whole(fill, LIBRARY);
    shows(&app, "cell-b1-notes", "Reading");
    app.click_text("Reading");
    app.wait_state("open", &json!(READING));
}

#[test]
fn on_a_phone_a_row_is_a_form() {
    let app = whole(fill, LIBRARY);
    app.get("cell-b1-title");
    app.as_phone();
    for name in
        ["database-table-menu", "database-add-table", "database-add-column", "database-filter", "database-add-row"]
    {
        app.expect_on_screen(name);
    }
    app.screenshot("database-phone.png");
    app.click("cell-b1-title");
    app.get("row-form-dialog");
    app.expect_on_screen("row-form-submit");
    app.screenshot("database-phone-row.png");
    app.click("row-field-pages");
    app.key("ctrl+a");
    app.type_text("many");
    app.wait("the refusal", || (!app.get("row-form-submit").enabled()).then_some(()));
    app.key("ctrl+a");
    app.type_text("204");
    app.click("row-form-submit");
    saves(&app, ("books", 0, "pages"), "204");
    app.gone("row-form-dialog");

    app.click("database-add-column");
    app.get("add-column-dialog");
    app.expect_on_screen("add-column-submit");
    app.expect_on_screen("add-column-cancel");
    app.screenshot("database-phone-column.png");
    app.key("Escape");
    app.gone("add-column-dialog");

    // The title is in one row with the buttons, and gets their room.
    let row = |name: &str| app.get(name).center().1;
    assert!(near(row("viewer-title"), row("database-add-column"), 1.0));
    app.click("viewer-title");
    focused(&app, "viewer-title-input");
    assert!(app.find("database-add-column").is_none());
    app.key("Escape");
    app.get("database-add-column");
}

#[test]
fn the_form_of_a_row_saves_that_row() {
    let app = library();
    app.click("database-row-menu-b2");
    app.click_text("Edit Row…");
    app.get("row-form-dialog");
    // Another program takes away the row above it.
    let gone = DatabaseEdit::DeleteRow { table: "books".into(), id: "b1".into() };
    database_edit(&ctx(&app), LIBRARY, gone).unwrap();
    app.click("row-field-title");
    app.key("ctrl+a");
    app.type_text("Fables");
    app.screenshot("database-row-form.png");
    app.click("row-form-submit");
    app.gone("row-form-dialog");
    saves(&app, ("books", 0, "title"), "Fables");
    assert_eq!(table(&app, "books").unwrap().ids, ["b2"]);
    app.gone("cell-b1-title");
}
