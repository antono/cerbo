//! Databases with fingers (spec `native-desktop-ui`). Canvases are in
//! `canvas.rs`, beside what these tests need.

use rune::TouchPhase;

use crate::{App, cell};

const FIELD: &str = "data-cell-input";
const SCHEMA: &str = "schema.toml";
const ROWS: &str = "tables/t.csv";
const PHONE: [f32; 2] = [360.0, 640.0];

/// The schema of a table `t` with these columns.
fn schema(columns: &[&str]) -> String {
    let columns = columns.iter().map(|c| format!("\n[[table.column]]\n{c}\n"));
    let id = "[[table]]\nname = \"t\"\n\n[[table.column]]\nname = \"id\"\n";
    id.to_owned() + &columns.collect::<String>()
}

/// Two narrow columns: all of the table is beside each other on a phone.
fn small() -> App {
    let schema = schema(&["name = \"what\"", "name = \"count\"\ntype = \"number\""]);
    App::mine(&schema, "id,what,count\nr1,apples,1\nr2,pears,2\n")
}

impl App {
    /// A finger on a large screen.
    fn touch_screen(&mut self) {
        self.ui.rt.set_touch_controls(true);
        self.ui.frame(0.5);
    }

    fn tap(&mut self, role: &str, name: &str) {
        self.ui.tap(role, name);
        // Longer than between the two taps of a double one.
        self.ui.frame(0.6);
    }

    fn tap_key(&mut self, key: &str) {
        self.ui.tap_key(key);
        self.ui.frame(0.6);
    }

    fn tap_menu(&mut self, button: &str, item: &str) {
        self.tap("button", button);
        self.ui.fits_fingers(button);
        self.tap("menuitem", item);
    }

    /// Nothing of this element is beside the window or cut off.
    fn is_whole(&self, key: &str) {
        let look = self.ui.look(key);
        let [x, y, w, h] = look.rect;
        let inside = x >= 0.0 && y >= 0.0 && x + w <= PHONE[0] && y + h <= PHONE[1];
        assert!(inside && look.visible == look.rect, "{key}: {look:?}");
    }

    /// The buttons of the open dialog are on the phone.
    fn can_finish(&self, place: &str) {
        self.ui.fits_fingers(place);
        self.is_whole("data-dialog-cancel");
        self.is_whole("data-dialog-save");
    }
}

#[test]
fn rows_are_changed_by_touch_on_a_phone() {
    let mut app = small();
    app.ui.phone();
    app.ui.fits_fingers("the table");
    let [_, _, _, height] = app.ui.look(&cell(0, 0)).rect;
    assert!(height >= 44.0, "a row is {height} high");

    app.tap_key(&cell(0, 0));
    assert!(app.ui.has("dialog", "Edit row · t"));
    app.can_finish("the form of a row");
    app.tap_key("data-field-0");
    app.rewrite("figs");
    app.tap("button", "Save");
    app.until_closed();
    app.until_stored(ROWS, "r1,figs,1");

    app.tap("button", "Add row");
    assert!(app.ui.has("dialog", "New row · t"));
    app.tap_key("data-field-0");
    app.write("plums");
    app.tap("button", "Save");
    app.until_closed();
    app.until_stored(ROWS, ",plums,");

    // The new row comes first: its id is the smallest.
    app.tap_menu("Row 3 actions", "Delete row");
    assert!(app.ui.says("Delete row?"));
    app.ui.fits_fingers("the question");
    app.tap_key("confirm-yes");
    app.until_file(ROWS, "no pears", |text| !text.contains("pears"));
}

#[test]
fn columns_are_changed_by_touch_on_a_phone() {
    let mut app = small();
    app.ui.phone();
    app.tap_menu("Column what actions", "Rename column");
    app.can_finish("the new name");
    app.rewrite("fruit");
    app.tap("button", "Rename");
    app.until_closed();
    app.until_stored(SCHEMA, "name = \"fruit\"");

    app.tap_menu("Column count actions", "Edit column");
    app.can_finish("a column of numbers");
    app.tap("button", "Cancel");
    app.until_closed();

    app.tap_key("data-add-column");
    app.can_finish("a new column");
    app.write("state");
    app.tap_key("data-column-meaning");
    app.can_finish("the meaning of a column");
    app.tap_key("data-term-property");
    app.is_whole("data-term-search");
    app.ui.keys("escape");
    app.ui.frame(0.5);
    app.tap_key("data-column-meaning");
    app.tap_key("data-column-type-trigger");
    app.is_whole("data-column-type-content");
    // "Choice" is further down.
    let [x, y, w, h] = app.ui.look("data-column-type-content").rect;
    let middle = x + w / 2.0;
    app.ui.swipe((middle, y + h - 30.0), (middle, y + 30.0));
    app.ui.frame(0.6);
    app.tap("option", "Choice");
    app.tap_key("data-option-add");
    app.write("new");
    app.can_finish("a column of choices");
    app.tap("button", "Add");
    app.until_closed();
    app.until_stored(SCHEMA, "value = \"new\"");

    app.tap_menu("Column count actions", "Delete column");
    app.tap_key("confirm-yes");
    app.until_file(SCHEMA, "no count", |text| !text.contains("\"count\""));
}

#[test]
fn tables_are_changed_by_touch_on_a_phone() {
    let mut app = small();
    app.ui.phone();
    app.tap_menu("Table t actions", "Set class");
    app.can_finish("the class of a table");
    app.tap_key("data-term-row");
    app.is_whole("data-term-search");
    app.ui.keys("escape");
    app.ui.frame(0.5);
    app.tap("button", "Cancel");
    app.until_closed();

    app.tap_menu("Table t actions", "Rename table");
    app.can_finish("the name of a table");
    app.rewrite("shops");
    app.tap("button", "Rename");
    app.until_closed();
    app.until_stored(SCHEMA, "name = \"shops\"");

    app.tap_key("data-add-table");
    app.ui.until_shown("tab", "Table");
    app.tap("tab", "shops");
    assert!(app.ui.has("grid", "Table shops"));
}

#[test]
fn every_kind_of_value_is_set_by_touch() {
    let options = "name = \"tags\"\ntype = \"enum\"\nmultiple = true\n\
                   [[table.column.options]]\nvalue = \"gpu\"\n\
                   [[table.column.options]]\nvalue = \"linux\"";
    let schema = schema(&[
        "name = \"what\"",
        options,
        "name = \"at\"\ntype = \"datetime\"",
        "name = \"done\"\ntype = \"bool\"",
    ]);
    let mut app = App::mine(&schema, "id,what,tags,at,done\nr1,apples,gpu,,\n");
    app.ui.phone();
    app.tap_key(&cell(0, 0));
    app.can_finish("the form");

    app.tap_key("data-field-1");
    app.ui.fits_fingers("the values that are chosen");
    app.is_whole("data-pick-done");
    app.tap_key("data-pick-add");
    app.ui.fits_fingers("the list of choices");
    app.is_whole("data-pick-search");
    app.tap("option", "linux");
    app.ui.fits_fingers("two values");
    app.tap("button", "Move linux earlier");
    app.tap_key("data-pick-done");

    // A phone shows its keyboard only for a text.
    app.tap_key("data-field-2");
    app.write("2026-03-01 09:30");
    app.tap_key("data-field-3");
    app.tap("button", "Save");
    app.until_closed();
    app.until_stored(ROWS, r"apples,linux\ngpu,2026-03-01T09:30,true");
}

#[test]
fn one_finger_scrolls_a_table_both_ways() {
    let names = ["a", "b", "c", "d"].map(|name| format!("name = \"{name}\""));
    let rows = (0..40).map(|i| format!("r{i},1,2,3,4\n"));
    let rows = "id,a,b,c,d\n".to_owned() + &rows.collect::<String>();
    let mut app = App::mine(&schema(&names.each_ref().map(String::as_str)), &rows);
    app.ui.phone();
    let at = (180.0, 420.0);
    for to in [(at.0 - 120.0, at.1), (at.0, at.1 - 120.0)] {
        let before = app.ui.look(&cell(4, 1)).rect;
        app.ui.finger(1, TouchPhase::Started, at);
        app.ui.move_fingers(&[(1, at, to)]);
        let after = app.ui.look(&cell(4, 1)).rect;
        app.ui.finger(1, TouchPhase::Ended, to);
        app.ui.frame(0.6);
        // A finger goes a little way before it scrolls.
        let moved = (before[0] - after[0]) + (before[1] - after[1]);
        assert!((80.0..=121.0).contains(&moved), "moved by {moved}");
        assert!(!app.in_dialog(), "a swipe is no tap");
    }
}

#[test]
fn a_second_tap_edits_a_cell() {
    let mut app = small();
    app.touch_screen();
    app.tap_key(&cell(0, 0));
    assert!(app.is_selected(0, 0) && !app.ui.shows(FIELD));
    // However late it comes.
    app.ui.frame(5.0);
    app.tap_key(&cell(0, 0));
    app.ui.fits_fingers("the editor of a cell");
    app.rewrite("figs");
    app.tap_key(&cell(1, 0));
    app.until_stored(ROWS, "r1,figs,1");

    app.ui.tap_key(&cell(1, 0));
    app.ui.tap_key(&cell(1, 0));
    app.ui.frame(0.5);
    assert!(app.ui.shows(FIELD), "two quick taps do it too");
}

#[test]
fn a_refused_value_is_given_up_by_touch() {
    let mut app = small();
    app.touch_screen();
    app.tap_key(&cell(0, 1));
    app.tap_key(&cell(0, 1));
    app.rewrite("many");
    app.tap_key(&cell(1, 0));
    assert!(app.ui.shows("data-cell-refusal"));
    app.ui.fits_fingers("a refused value");
    app.tap("button", "Discard");
    assert!(!app.ui.shows(FIELD));
    assert_eq!(app.cell(0, 1), "1");
}

#[test]
fn a_time_is_typed_into_its_cell() {
    let schema = schema(&["name = \"at\"\ntype = \"datetime\""]);
    let mut app = App::mine(&schema, "id,at\nr1,2026-03-01T09:30\n");
    app.touch_screen();
    app.tap_key(&cell(0, 0));
    app.tap_key(&cell(0, 0));
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("2026-03-01 09:30"));
    app.rewrite("2026-03-02 13:07");
    app.ui.keys("enter");
    app.until_stored(ROWS, "r1,2026-03-02T13:07");
}

#[test]
fn every_part_of_a_wide_table_is_large_enough() {
    let (mut app, _) = App::hardware();
    // All columns at once.
    app.ui.resize(3000.0, 760.0);
    app.touch_screen();
    app.ui.fits_fingers("a table with links and choices");
}
