//! The dialogs of columns and tables.

use cerbruno_testkit::covers;

use crate::App;

const SCHEMA: &str = "schema.toml";
const COMPUTERS: &str = "tables/computers.csv";
const SAVE: &str = "data-dialog-save";

impl App {
    fn choose_type(&mut self, name: &str) {
        self.choose("data-column-type", name);
    }

    /// Choose from the list that this field opens.
    fn choose(&mut self, field: &str, name: &str) {
        self.ui.click_key(&format!("{field}-trigger"));
        self.ui.frame(0.5);
        // Typing goes to the choice, which may be further down.
        for letter in name.chars() {
            self.press(&letter.to_string());
        }
        self.ui.frame(0.5);
        self.ui.keys("enter");
        self.ui.frame(0.5);
    }

    fn save(&mut self) {
        self.ui.click_key(SAVE);
    }

    fn add_column(&mut self) {
        self.scroll_sideways(-5000.0);
        self.ui.click_key("data-add-column");
        self.ui.frame(0.5);
    }

    /// Type into the focused search list and take the first match.
    fn find(&mut self, text: &str) {
        self.ui.frame(0.2);
        self.write(text);
        self.ui.keys("enter");
        self.ui.frame(0.2);
    }

    fn type_over(&mut self, field: &str, text: &str) {
        self.ui.click_key(field);
        self.rewrite(text);
    }
}

#[test]
fn a_column_is_added() {
    covers!("viewers-10", "viewers-16");
    let (mut app, _) = App::hardware();
    app.add_column();
    assert!(app.ui.has("dialog", "Add column"));
    // Its name has the focus. Without one nothing is saved.
    app.save();
    app.write("id");
    assert!(app.ui.says("\"id\" is reserved for the row ids"));
    app.save();
    app.let_time_pass();
    assert!(app.in_dialog());
    app.rewrite("memory");
    assert!(!app.ui.says("reserved"));
    app.choose_type("Number");
    app.type_over("data-column-unit", "GiB");
    app.save();
    app.until_closed();
    app.until_stored(
        SCHEMA,
        "name = \"memory\"\ntype = \"number\"\nunit = \"GiB\"",
    );
    assert!(
        app.file(COMPUTERS).starts_with(
            "id,name,price,status,tags,homepage,contact,assembled,uptime,gpu,memory\n"
        )
    );
    assert!(app.ui.has("columnheader", "memory Number"));
}

#[test]
fn a_column_core_refuses_stays_in_the_dialog() {
    covers!("viewers-10");
    let (mut app, _) = App::hardware();
    app.add_column();
    app.write("price");
    app.ui.keys("enter");
    app.ui.until_said("already");
    assert!(app.in_dialog());
    app.rewrite("weight");
    app.ui.keys("enter");
    app.until_closed();
    app.until_stored(SCHEMA, "name = \"weight\"");
}

#[test]
fn a_column_is_renamed_and_deleted() {
    covers!("viewers-10");
    let (mut app, _) = App::hardware();
    app.menu("Column status actions", "Rename column");
    assert!(app.ui.shows("data-rename-name"));
    app.rewrite("state");
    app.ui.keys("enter");
    app.until_closed();
    app.until_stored(SCHEMA, "name = \"state\"");
    app.until_stored(COMPUTERS, "id,name,price,state,");

    app.menu("Column state actions", "Delete column");
    assert!(
        app.ui
            .says("Column state and its values in every row of computers are deleted.")
    );
    app.answer(true);
    app.until_file(COMPUTERS, "no state", |t| {
        t.starts_with("id,name,price,tags,")
    });
    assert!(!app.file(SCHEMA).contains("\"state\""));
    assert!(app.file(COMPUTERS).contains("Workstation,1200,gpu"));
}

#[test]
fn a_column_points_to_a_table() {
    covers!("viewers-10", "viewers-14");
    let (mut app, _) = App::library();
    app.add_column();
    app.write("translators");
    app.choose_type("Row of a table");
    app.choose("data-column-table", "authors");
    app.ui.click_key("data-column-several");
    app.save();
    app.until_closed();
    app.until_stored(
        SCHEMA,
        "name = \"translators\"\ntype = \"ref\"\nref = \"authors\"\nmultiple = true",
    );
}

#[test]
fn a_table_is_added_renamed_and_deleted() {
    covers!("viewers-11");
    let (mut app, _) = App::library();
    app.ui.click("tab", "authors");
    assert!(app.ui.has("grid", "Table authors"));
    app.ui.click_key("data-add-table");
    app.ui.until_shown("grid", "Table Table");
    app.menu("Table Table actions", "Rename table");
    app.rewrite("books");
    app.ui.keys("enter");
    app.ui.until_said("already");
    app.rewrite("shops");
    app.ui.keys("enter");
    app.until_closed();
    app.until_stored(SCHEMA, "name = \"shops\"");
    assert!(app.path("tables/shops.csv").exists());
    assert!(app.ui.has("grid", "Table shops"));

    app.menu("Table shops actions", "Delete table");
    assert!(app.ui.says("Table shops and all its rows are deleted."));
    app.answer(true);
    app.until_file(SCHEMA, "no shops", |t| !t.contains("shops"));
    app.ui.until_shown("grid", "Table books");
    assert!(!app.path("tables/shops.csv").exists());

    // A table that others point to stays.
    app.ui.click("tab", "authors");
    app.ui.frame(0.5);
    app.menu("Table authors actions", "Delete table");
    app.answer(true);
    app.ui.until_said("table \"authors\" cannot be deleted");
    assert!(app.path("tables/authors.csv").exists());
}

#[test]
fn options_are_edited_with_their_cells() {
    covers!("viewers-13");
    let (mut app, _) = App::hardware();
    app.menu("Column status actions", "Edit column");
    assert!(app.ui.has("dialog", "Edit column status"));
    // The two change their names with each other.
    app.type_over("data-option-1", "built");
    assert!(app.ui.says("duplicate option \"built\""));
    app.save();
    app.type_over("data-option-2", "planned");
    // Enter adds a line and goes there.
    app.ui.keys("enter");
    app.ui.frame(0.1);
    app.write("sold");
    app.ui.click("button", "Move option 3 up");
    app.ui.click_key("data-column-meaning");
    app.type_over("data-option-3-iri", "hw:Sold");
    app.save();
    app.until_closed();
    let options = "options]]\nvalue = \"built\"\n\n[[table.column.options]]\nvalue = \"sold\"\niri = \"hw:Sold\"\n\n[[table.column.options]]\nvalue = \"planned\"";
    app.until_stored(SCHEMA, options);
    let rows = app.file(COMPUTERS);
    assert!(rows.contains("Workstation,1200,built,"), "{rows}");
    assert!(rows.contains("Laptop,850,planned,"), "{rows}");
}

#[test]
fn an_option_in_use_is_not_deleted() {
    covers!("viewers-13");
    let (mut app, _) = App::hardware();
    let (schema, rows) = (app.file(SCHEMA), app.file(COMPUTERS));
    app.menu("Column status actions", "Edit column");
    app.type_over("data-option-1", "wished");
    app.ui.click("button", "Remove option 2");
    app.save();
    app.ui.until_said("cannot be deleted");
    assert!(app.in_dialog());
    app.let_time_pass();
    // Nor is the column left half changed.
    assert_eq!(app.file(COMPUTERS), rows);
    assert!(!app.file(SCHEMA).contains("wished"));
    assert!(schema.contains("\"built\"") && app.file(SCHEMA).contains("\"built\""));
    app.ui.click_key("data-dialog-cancel");
    app.until_closed();
}

#[test]
fn a_type_that_loses_values_is_refused() {
    covers!("viewers-17");
    let (mut app, _) = App::hardware();
    let schema = app.file(SCHEMA);
    app.menu("Column name actions", "Edit column");
    app.choose_type("Number");
    app.save();
    app.ui.until_said("keeps its type");
    assert!(app.in_dialog());
    assert_eq!(app.file(SCHEMA), schema);

    // A choice takes the texts of the column as its options.
    app.choose_type("Choice");
    app.save();
    app.until_closed();
    app.until_stored(SCHEMA, "name = \"name\"\ntype = \"enum\"");
    let schema = app.file(SCHEMA);
    assert!(schema.contains("value = \"Workstation\"") && schema.contains("value = \"Laptop\""));
    assert!(app.file(COMPUTERS).contains("c1,Workstation,1200"));
}

#[test]
fn several_values_are_turned_on() {
    covers!("viewers-14");
    let (mut app, _) = App::hardware();
    app.menu("Column status actions", "Edit column");
    app.ui.click_key("data-column-several");
    app.save();
    app.until_closed();
    app.until_file(SCHEMA, "a second multiple", |t| {
        let status = t.split("name = \"status\"").nth(1).unwrap();
        status
            .split("[[table.column]]")
            .next()
            .unwrap()
            .contains("multiple = true")
    });
    // Two values in a cell cannot become one.
    app.menu("Column tags actions", "Edit column");
    app.ui.click_key("data-column-several");
    app.save();
    app.ui.until_said("stays multiple");
    assert!(app.in_dialog());
}

#[test]
fn a_column_gets_its_meaning() {
    covers!("viewers-20");
    let (mut app, _) = App::hardware();
    app.go(0, 8);
    app.ui.frame(0.5);
    app.menu("Column gpu actions", "Edit column");
    assert!(!app.ui.shows("data-term-property"), "it starts folded");
    app.ui.click_key("data-column-meaning");
    assert!(app.ui.has("button", "Property: hw:gpu"));
    app.ui.click_key("data-term-property");
    app.ui.until_shown("option", "hw:weight");
    app.find("weig");
    assert!(app.ui.has("button", "Property: hw:weight"));
    // A name nobody lists can be typed in full.
    app.ui.click_key("data-term-class");
    app.find("schema:Product");
    assert!(app.ui.has("button", "Class: schema:Product"));
    app.save();
    app.until_closed();
    app.until_stored(SCHEMA, "class = \"schema:Product\"");
    assert!(app.file(SCHEMA).contains("property = \"hw:weight\""));

    app.go(0, 1);
    app.menu("Column price actions", "Edit column");
    app.ui.click_key("data-column-meaning");
    app.type_over("data-column-unit-iri", "schema:EUR");
    app.ui.click_key("data-term-property");
    app.find("schema:price");
    app.save();
    app.until_closed();
    app.until_stored(SCHEMA, "unit_iri = \"schema:EUR\"");
}

#[test]
fn a_table_gets_a_class() {
    covers!("viewers-20");
    let (mut app, _) = App::hardware();
    app.menu("Table computers actions", "Set class");
    app.ui.click_key("data-term-row");
    app.ui.until_shown("option", "hw:GPU");
    app.find("gpu");
    app.save();
    app.until_closed();
    app.until_stored(SCHEMA, "name = \"computers\"\nclass = \"hw:GPU\"");
    app.menu("Table computers actions", "Set class");
    app.ui.click_key("data-term-row");
    app.ui.frame(0.2);
    app.ui.click("option", "None");
    app.save();
    app.until_closed();
    app.until_file(SCHEMA, "no class of rows", |t| {
        !t.contains("hw:GPU\"\n\n[[table.column]]\nname = \"id\"")
    });
    assert!(!app.file(SCHEMA).contains("name = \"computers\"\nclass"));
}

#[test]
fn a_name_that_does_not_resolve_only_warns() {
    covers!("viewers-21");
    let schema = "[[table]]\nname = \"t\"\nclass = \"zz:Thing\"\n\n[[table.column]]\nname = \"id\"\n\n[[table.column]]\nname = \"price\"\ntype = \"number\"\nproperty = \"zz:price\"\n";
    let mut app = App::mine(schema, "id,price\nr1,137\n");
    let warning = "table \"t\" column \"price\" property: unknown prefix";
    assert!(app.ui.says(warning), "under the grid");

    // The dialog shows what is about it, unfolded.
    app.menu("Column price actions", "Edit column");
    assert!(app.ui.shows("data-term-property"));
    let texts = app.ui.rt.elements().into_iter().filter_map(|e| e.text);
    let own = texts.filter(|t| t.starts_with("property: unknown prefix"));
    assert_eq!(own.count(), 1, "without the table and the column");
    app.type_over("data-column-unit", "EUR");
    app.save();
    app.until_closed();
    app.until_stored(SCHEMA, "unit = \"EUR\"");
    assert!(app.file(SCHEMA).contains("property = \"zz:price\""));
    assert!(app.ui.says(warning));

    app.edit(0, 0);
    app.rewrite("138");
    app.ui.keys("enter");
    app.until_stored("tables/t.csv", "r1,138");
}

#[test]
fn the_list_of_types_is_as_wide_as_its_field() {
    covers!("viewers-10");
    let (mut app, _) = App::hardware();
    app.add_column();
    app.ui.click_key("data-column-type-trigger");
    app.ui.frame(0.5);
    let [x, _, w, _] = app.ui.look("data-column-type-trigger").rect;
    let [lx, _, lw, _] = app.ui.look("data-column-type-content").rect;
    assert!((lx - x).abs() < 1.5 && (lw - w).abs() < 1.5, "{lx} {lw}");
}

#[test]
fn a_column_that_the_app_forgets_is_told() {
    covers!("viewers-10");
    let (mut app, _) = App::hardware();
    let schema = app.file(SCHEMA);
    app.add_column();
    app.write("memory");
    app.close_dialogs();
    assert!(app.ui.says("Not saved: column \"memory\""));
    app.let_time_pass();
    assert_eq!(app.file(SCHEMA), schema);
}
