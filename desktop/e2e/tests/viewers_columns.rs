//! What the columns of a database mean: their types, options, units, classes
//! and properties, in the grid and in the dialogs.
mod viewers;

use cerbo_core::database::{Column, Database, database_read};
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::path::Path;
use viewers::*;

const VOCABULARY: &str = "b7000137-0000-4000-8000-000000000001";
const HARDWARE: &str = "b7000137-0000-4000-8000-000000000002";
const GPU: &str = "b7000137-0000-4000-8000-000000000004";
const CPU: &str = "b7000137-0000-4000-8000-000000000005";

const SCHEMA: &str = r#"[[table]]
name = "computers"
class = "hw:Computer"
[[table.column]]
name = "id"
[[table.column]]
name = "name"
[[table.column]]
name = "price"
type = "number"
unit = "EUR"
[[table.column]]
name = "status"
type = "enum"
[[table.column.options]]
value = "planned"
[[table.column.options]]
value = "built"
[[table.column]]
name = "tags"
type = "enum"
multiple = true
[[table.column.options]]
value = "gpu"
[[table.column.options]]
value = "linux"
[[table.column.options]]
value = "portable"
[[table.column]]
name = "homepage"
type = "url"
[[table.column]]
name = "contact"
type = "email"
[[table.column]]
name = "assembled"
type = "datetime"
[[table.column]]
name = "uptime"
type = "duration"
[[table.column]]
name = "gpu"
type = "page"
class = "hw:GPU"
property = "hw:gpu"
multiple = true
[[table.column]]
name = "manual"
type = "file"
[[table.column]]
name = "ready"
type = "bool"
"#;

fn fill(vault: &Path) {
    let space = format!("cerbo:///{VOCABULARY}#");
    let turtle = format!(
        "@prefix hw: <{space}> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
         @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
         hw:Computer a rdfs:Class ; rdfs:label \"Computer\" .\nhw:GPU a rdfs:Class ; rdfs:label \"GPU\" .\n\
         hw:CPU a rdfs:Class ; rdfs:label \"CPU\" .\nhw:gpu a owl:ObjectProperty ; rdfs:label \"gpu\" .\n\
         hw:weight a owl:DatatypeProperty ; rdfs:label \"weight\" .\n"
    );
    let meta = "a schema:DefinedTermSet ;\n\tschema:name \"Hardware words\" ;\n\tcerbo:vaultOwned \"true\"";
    object(vault, VOCABULARY, meta, &[("ontology.ttl", &turtle)]);
    let rows = format!(
        "id,name,price,status,tags,homepage,contact,assembled,uptime,gpu,manual,ready\n\
         c1,Workstation,1200,planned,gpu\\nlinux,https://example.org/ws,ops@example.org,2026-03-01T09:30,PT2H30M,cerbo:///{GPU},,true\n\
         c2,Laptop,850,built,portable,,,,,cerbo:///{CPU},,\n"
    );
    let files = [("schema.toml", SCHEMA), ("tables/computers.csv", &rows)];
    object(vault, HARDWARE, "a schema:Dataset ;\n\tschema:name \"Hardware\"", &files);
    for (uuid, class, title) in [(GPU, "GPU", "RTX 4090"), (CPU, "CPU", "Ryzen 9")] {
        let slug = title.to_lowercase().replace(' ', "-");
        let types = format!(
            "a schema:NoteDigitalDocument, <{space}{class}> ;\n\tschema:name \"{title}\" ;\n\tcerbo:slug \"{slug}\""
        );
        object(vault, uuid, &types, &[("page.md", &format!("# {title}\n"))]);
    }
    let toml = vault.join("cerbo.toml");
    let before = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(toml, format!("{before}\n[prefixes.hw]\nnamespace = \"{space}\"\nontology = \"{VOCABULARY}\"\n"))
        .unwrap();
}

fn hardware() -> App {
    wide(Setup::new())
}

/// Room for all columns.
fn wide(setup: Setup) -> App {
    let app = alone_with(setup.vault(), fill, HARDWARE);
    app.resize((1900, 760));
    app.get("cell-c1-name");
    app
}

fn read(app: &App) -> Database {
    database_read(&ctx(app), HARDWARE).unwrap()
}

fn cell(app: &App, row: usize, column: &str) -> String {
    let table = read(app).tables.remove(0);
    let col = table.columns.iter().position(|c| c.name == column).unwrap();
    table.rows[row][col].clone()
}

fn saves(app: &App, row: usize, column: &str, value: &str) {
    app.wait(&format!("{column} to be saved as {value:?}"), || (cell(app, row, column) == value).then_some(()));
}

fn column(app: &App, name: &str) -> Option<Column> {
    read(app).tables.remove(0).columns.into_iter().find(|c| c.name == name)
}

fn options(app: &App, name: &str) -> Vec<String> {
    column(app, name).unwrap().options.into_iter().map(|o| o.value).collect()
}

fn type_in(app: &App, cell: &str, text: &str) {
    app.double_click(cell);
    app.get("database-cell-input");
    app.key("ctrl+a");
    app.type_text(text);
    app.key("Return");
}

fn column_menu(app: &App, column: &str, entry: &str) {
    app.click(&format!("database-column-menu-{column}"));
    app.click_text(entry);
}

fn choose_type(app: &App, dialog: &str, label: &str) {
    app.click(&format!("{dialog}-type"));
    app.click_text(label);
    app.settle();
}

#[test]
fn every_type_shows_in_its_form() {
    let app = hardware();
    shows(&app, "database-table-computers", "hw:Computer");
    shows(&app, "cell-c1-price", "1200 EUR");
    shows(&app, "cell-c1-tags", "gpu linux");
    shows(&app, "cell-c1-assembled", "2026-03-01 09:30");
    shows(&app, "cell-c1-uptime", "2 h 30 min");
    shows(&app, "cell-c1-gpu", "RTX 4090");
    app.wait("the page of another class", || app.get("cell-c2-gpu").has_class("not-of-class").then_some(()));
    assert!(!app.get("cell-c1-gpu").has_class("not-of-class"));
    let tip = app.get("cell-c2-gpu").0["tooltip"].as_str().unwrap_or("").to_owned();
    assert!(tip.contains("hw:GPU"), "{tip}");
    app.screenshot("columns-light.png");
}

#[test]
fn a_unit_a_time_and_a_duration_are_typed() {
    let app = hardware();
    type_in(&app, "cell-c1-price", "137 EUR");
    saves(&app, 0, "price", "137");
    type_in(&app, "cell-c2-uptime", "3:15");
    saves(&app, 1, "uptime", "PT3H15M");
    type_in(&app, "cell-c2-assembled", "2026-12-30 13:37");
    saves(&app, 1, "assembled", "2026-12-30T13:37");
    type_in(&app, "cell-c1-assembled", "someday");
    app.get("database-message");
    app.key("Escape");
    app.gone("database-message");
    assert_eq!(cell(&app, 0, "assembled"), "2026-03-01T09:30");
}

#[test]
fn a_yes_no_cell_toggles() {
    let app = hardware();
    app.click("cell-c1-ready");
    saves(&app, 0, "ready", "false");
    app.key(" ");
    saves(&app, 0, "ready", "true");
}

#[test]
fn a_click_beside_an_edited_cell_only_ends_the_edit() {
    let app = hardware();
    app.double_click("cell-c1-name");
    app.get("database-cell-input");
    app.key("ctrl+a");
    app.type_text("Tower");
    app.click("cell-c2-ready");
    saves(&app, 0, "name", "Tower");
    app.gone("database-cell-input");
    app.settle();
    assert_eq!(cell(&app, 1, "ready"), "");

    app.double_click("cell-c1-price");
    app.get("database-cell-input");
    app.key("ctrl+a");
    app.type_text("many");
    app.click("cell-c2-ready");
    app.get("database-message");
    app.settle();
    app.get("database-message");
    assert_eq!((cell(&app, 0, "price").as_str(), cell(&app, 1, "ready").as_str()), ("1200", ""));
}

/// A note with a class, or the same one with another class.
fn typed_note(vault: &Path, uuid: &str, class: &str, title: &str) {
    let slug = title.to_lowercase().replace(' ', "-");
    let types = format!(
        "a schema:NoteDigitalDocument, <cerbo:///{VOCABULARY}#{class}> ;\n\tschema:name \"{title}\" ;\n\tcerbo:slug \"{slug}\""
    );
    object(vault, uuid, &types, &[("page.md", &format!("# {title}\n"))]);
}

#[test]
fn an_open_list_follows_the_vault() {
    const NEWER: &str = "b7000137-0000-4000-8000-000000000006";
    let app = whole(fill, HARDWARE);
    app.resize((1900, 760));
    app.wait("the class to be known", || app.get("cell-c2-gpu").has_class("not-of-class").then_some(()));
    // Beside the link, which would open its page.
    let [x, y, w, h] = app.get("cell-c2-gpu").bounds();
    app.press_at(1, (x + w - 4.0, y + h / 2.0));
    app.key("F2");
    app.get(&format!("ref-picker-row-cerbo:///{GPU}"));
    typed_note(&app.vault(), NEWER, "GPU", "RTX 137");
    app.get(&format!("ref-picker-row-cerbo:///{NEWER}"));
    app.get(&format!("multi-chip-cerbo:///{CPU}"));
}

#[test]
fn a_page_that_changes_its_class_is_marked_anew() {
    let app = whole(fill, HARDWARE);
    app.resize((1900, 760));
    app.wait("the class to be known", || app.get("cell-c2-gpu").has_class("not-of-class").then_some(()));
    typed_note(&app.vault(), CPU, "GPU", "Ryzen graphics");
    shows(&app, "cell-c2-gpu", "Ryzen graphics");
    app.wait("the page to be of the class", || (!app.get("cell-c2-gpu").has_class("not-of-class")).then_some(()));
}

#[test]
fn several_values_are_taken_out_and_added() {
    let app = hardware();
    app.double_click("cell-c1-tags");
    app.get("multi-chip-gpu");
    app.get("multi-chip-linux");
    app.screenshot("columns-several.png");
    app.click("multi-chip-remove-gpu");
    app.gone("multi-chip-gpu");
    app.click("ref-picker-row-portable");
    app.get("multi-chip-portable");
    app.click("multi-chip-up-portable");
    app.wait("the other order", || {
        (app.find("multi-chip-portable")?.bounds()[1] < app.find("multi-chip-linux")?.bounds()[1]).then_some(())
    });
    app.click("multi-done");
    saves(&app, 0, "tags", "portable\nlinux");
    app.double_click("cell-c1-status");
    app.click("ref-picker-row-built");
    saves(&app, 0, "status", "built");
}

#[test]
fn a_page_of_the_class_is_chosen_or_made() {
    let app = hardware();
    app.wait("the class to be known", || app.get("cell-c2-gpu").has_class("not-of-class").then_some(()));
    app.double_click("cell-c2-gpu");
    app.get(&format!("ref-picker-row-cerbo:///{GPU}"));
    assert!(app.find(&format!("ref-picker-row-cerbo:///{CPU}")).is_none());
    app.type_text("Brand new GPU");
    app.wait("the offer", || app.find("ref-picker-create").filter(|b| b.visible() && b.text().contains("hw:GPU")));
    app.screenshot("columns-create.png");
    app.click("ref-picker-create");
    app.wait("the page in the cell", || {
        let of = |name: &str| name.strip_prefix("multi-chip-cerbo:///").map(str::to_owned);
        let chips: Vec<String> = app.tree().iter().filter_map(|n| of(n.name())).collect();
        chips.into_iter().find(|uuid| uuid != CPU)
    });
    app.click("multi-done");
    app.wait("both pages", || (cell(&app, 1, "gpu").lines().count() == 2).then_some(()));
    shows(&app, "cell-c2-gpu", "Brand new GPU");
}

#[test]
fn a_file_is_added_to_its_cell() {
    let setup = Setup::new();
    let file = setup.root().join("manual.txt");
    std::fs::write(&file, "Read me 137 times").unwrap();
    let app = wide(setup.picks(&[file.to_str().unwrap()]));
    app.double_click("cell-c1-manual");
    app.click("ref-picker-add-file");
    app.wait("the file", || cell(&app, 0, "manual").starts_with("cerbo:///").then_some(()));
    shows(&app, "cell-c1-manual", "manual.txt");
}

#[test]
fn a_column_gets_options_and_a_meaning() {
    let app = hardware();
    app.click("database-add-column");
    app.get("add-column-dialog");
    app.click("add-column-name");
    app.type_text("mood");
    choose_type(&app, "add-column", "Choice");
    app.click("add-column-option-add");
    app.type_text("calm");
    app.key("Return");
    app.type_text("loud");
    reveal(&app, "add-column-meaning");
    app.click("add-column-meaning");
    reveal(&app, "add-column-property");
    app.click("add-column-property");
    app.type_text("hw:weight");
    app.screenshot("columns-add.png");
    app.click("add-column-submit");
    app.gone("add-column-dialog");
    let made = app.wait("the column", || column(&app, "mood"));
    assert_eq!(made.column_type, "enum");
    app.wait("its settings", || column(&app, "mood").filter(|c| c.property.as_deref() == Some("hw:weight")));
    assert_eq!(options(&app, "mood"), ["calm", "loud"]);
}

#[test]
fn text_becomes_a_choice_of_its_values() {
    let app = hardware();
    column_menu(&app, "name", "Edit Column…");
    app.get("retype-column-dialog");
    choose_type(&app, "retype-column", "Choice");
    app.click("retype-column-submit");
    app.gone("retype-column-dialog");
    app.wait("the type", || column(&app, "name").filter(|c| c.column_type == "enum"));
    let mut found = options(&app, "name");
    found.sort();
    assert_eq!(found, ["Laptop", "Workstation"]);
}

#[test]
fn a_type_that_the_cells_do_not_fit_is_refused() {
    let app = hardware();
    column_menu(&app, "name", "Edit Column…");
    app.get("retype-column-dialog");
    choose_type(&app, "retype-column", "Number");
    app.click("retype-column-submit");
    let refusal =
        app.wait("the refusal", || app.find("retype-column-message").filter(|m| m.visible() && !m.text().is_empty()));
    assert!(refusal.text().starts_with("Column “name” keeps its type: 2 cells do not fit"), "{}", refusal.text());
    assert!(refusal.text().ends_with('.'), "{}", refusal.text());
    assert_eq!(column(&app, "name").unwrap().column_type, "string");
    assert_eq!((cell(&app, 0, "name").as_str(), cell(&app, 1, "name").as_str()), ("Workstation", "Laptop"));
}

#[test]
fn an_option_is_renamed_in_its_cells_and_a_used_one_stays() {
    let app = hardware();
    column_menu(&app, "status", "Edit Column…");
    app.get("retype-column-dialog");
    let first = app.wait("the options", || {
        app.tree().into_iter().find(|n| n.name() == "retype-column-option-value" && n.visible())
    });
    app.press_at(1, first.center());
    app.key("ctrl+a");
    app.type_text("wanted");
    app.click("retype-column-submit");
    app.gone("retype-column-dialog");
    saves(&app, 0, "status", "wanted");
    assert_eq!(options(&app, "status"), ["wanted", "built"]);

    column_menu(&app, "status", "Edit Column…");
    app.get("retype-column-dialog");
    app.click("retype-column-option-remove");
    app.click("retype-column-submit");
    let refusal =
        app.wait("the refusal", || app.find("retype-column-message").filter(|m| m.visible() && !m.text().is_empty()));
    assert_eq!(refusal.text(), "Option “wanted” cannot be deleted: 1 cell uses it.");
    app.screenshot("columns-refused.png");
    assert_eq!(options(&app, "status"), ["wanted", "built"]);
}

#[test]
fn an_unknown_prefix_is_kept_and_reported() {
    let app = hardware();
    column_menu(&app, "price", "Edit Column…");
    app.get("retype-column-dialog");
    reveal(&app, "retype-column-meaning");
    app.click("retype-column-meaning");
    reveal(&app, "retype-column-property");
    app.click("retype-column-property");
    app.type_text("nope:price");
    app.click("retype-column-submit");
    app.gone("retype-column-dialog");
    app.wait("the report", || app.find("database-warnings").filter(|w| w.visible() && w.text().contains("nope")));
    assert_eq!(column(&app, "price").unwrap().property.as_deref(), Some("nope:price"));
    column_menu(&app, "price", "Edit Column…");
    app.get("retype-column-warnings");
    app.screenshot("columns-warning.png");
}

#[test]
fn the_meaning_of_a_column_shows() {
    let app = hardware();
    column_menu(&app, "gpu", "Edit Column…");
    app.get("retype-column-dialog");
    reveal(&app, "retype-column-meaning");
    app.click("retype-column-meaning");
    app.wait("the property", || app.find("retype-column-property").filter(|r| r.visible()));
    shows(&app, "retype-column-dialog", "hw:gpu");
    shows(&app, "retype-column-dialog", "hw:GPU");
}

#[test]
fn the_class_of_a_table_changes() {
    let app = hardware();
    app.click("database-table-menu");
    app.click_text("Set Class…");
    app.get("table-class-dialog");
    app.click("table-class-name-choose");
    app.get("table-class-name-picker-search");
    app.type_text("GPU");
    app.key("Return");
    app.screenshot("columns-class.png");
    app.click("table-class-submit");
    app.gone("table-class-dialog");
    shows(&app, "database-table-computers", "hw:GPU");
    assert_eq!(read(&app).tables[0].class.as_deref(), Some("hw:GPU"));
}

#[test]
fn it_reads_well_in_the_dark() {
    let app = wide(Setup::new().env("ADW_DEBUG_COLOR_SCHEME", "prefer-dark"));
    app.wait("the class to be known", || app.get("cell-c2-gpu").has_class("not-of-class").then_some(()));
    app.screenshot("columns-dark.png");
}

#[test]
fn on_a_phone_the_row_form_has_every_type() {
    let app = whole(fill, HARDWARE);
    app.get("cell-c1-name");
    app.as_phone();
    app.click("cell-c1-name");
    app.get("row-form-dialog");
    app.expect_on_screen("row-form-submit");
    app.expect_on_screen("row-form-cancel");
    app.click("row-field-status");
    app.click("ref-picker-row-built");
    app.gone("ref-picker-search");
    app.screenshot("columns-phone-row.png");
    app.click("row-form-submit");
    app.gone("row-form-dialog");
    saves(&app, 0, "status", "built");

    app.click("database-table-menu");
    app.click_text("Set Class…");
    app.get("table-class-dialog");
    app.expect_on_screen("table-class-submit");
    app.click("table-class-cancel");
    app.gone("table-class-dialog");
    assert_eq!(app.state("open"), json!(HARDWARE));
}

#[test]
fn a_column_with_several_values_in_a_cell_stays_so() {
    let app = hardware();
    column_menu(&app, "tags", "Edit Column…");
    app.get("retype-column-dialog");
    reveal(&app, "retype-column-multiple");
    turn(&app, "retype-column-multiple", false);
    app.click("retype-column-submit");
    app.wait("the refusal", || app.find("retype-column-message").filter(|m| m.visible() && !m.text().is_empty()));
    assert!(column(&app, "tags").unwrap().multiple);
    assert_eq!(cell(&app, 0, "tags"), "gpu\nlinux");
}
