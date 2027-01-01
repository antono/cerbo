//! Values: how they are shown, typed and chosen.

use cerbo_core::VaultContext;
use cerbo_core::semantic::{IndexOptions, SemanticIndex};
use cerbruno_testkit::{TestHome, covers};
use rune::{FileDialogKind, Key};

use crate::{App, cell};

const BOOKS: &str = "tables/books.csv";
const COMPUTERS: &str = "tables/computers.csv";
/// The field of the cell being edited.
const FIELD: &str = "data-cell-input";

// The columns of "computers".
const PRICE: usize = 1;
const STATUS: usize = 2;
const TAGS: usize = 3;
const HOMEPAGE: usize = 4;
const CONTACT: usize = 5;
const ASSEMBLED: usize = 6;
const UPTIME: usize = 7;
const GPU: usize = 8;

/// One table `t` with a column of these lines in `schema.toml`.
fn column(lines: &str) -> String {
    format!(
        "[[table]]\nname = \"t\"\n\n[[table.column]]\nname = \"id\"\n\n[[table.column]]\n{lines}"
    )
}

#[test]
fn keys_and_mouse_edit_like_in_a_spreadsheet() {
    covers!("viewers-06");
    let (mut app, _) = App::library();
    assert!(app.ui.has("grid", "Table books"));
    assert_eq!(app.cell(0, 0), "Solaris, a novel");

    // A click selects, the arrows move and stop at the edges.
    app.click_cell(0, 0);
    assert!(app.is_selected(0, 0) && !app.ui.shows(FIELD));
    app.ui.keys("up");
    app.ui.keys("left");
    assert!(app.is_selected(0, 0));
    app.ui.keys("down");
    app.ui.keys("right");
    assert!(app.is_selected(1, 1));
    app.ui.keys("end");
    assert!(app.is_selected(1, 3));
    app.ui.keys("home");
    assert!(app.is_selected(1, 0));
    app.ui.keys("shift+tab");
    assert!(app.is_selected(0, 3), "Tab goes back over the row's start");

    // A double click edits what is there; Enter saves and stays.
    app.click_cell(0, 0);
    app.click_cell(0, 0);
    assert!(app.ui.shows(FIELD));
    app.ui.keys("end");
    app.write(", 1961");
    app.ui.keys("enter");
    assert!(!app.ui.shows(FIELD) && app.is_selected(0, 0));
    app.until_stored(BOOKS, "b1,\"Solaris, a novel, 1961\",a1,137");

    // Typing replaces the value; Tab saves and goes on.
    app.press("S");
    app.write("olaris");
    app.ui.keys("tab");
    assert!(app.is_selected(0, 1));
    app.until_stored(BOOKS, "b1,Solaris,a1,137");

    // F2 edits too; Escape keeps what was there.
    app.click_cell(1, 0);
    app.press_key(Key::Function(2));
    assert!(app.ui.shows(FIELD));
    app.write("?");
    app.ui.keys("escape");
    assert!(!app.ui.shows(FIELD));
    assert_eq!(app.cell(1, 0), "The Cyberiad");
    app.press("x");
    assert!(app.ui.shows(FIELD), "the grid has the focus again");
    app.ui.keys("escape");

    // Leaving the field saves it.
    app.edit(1, 2);
    app.rewrite("300");
    app.click_cell(0, 0);
    app.until_stored(BOOKS, "The Cyberiad,a1,300");
    let books = app.file(BOOKS);
    assert!(!books.contains('?') && !books.contains(",x"));
}

#[test]
fn yes_and_no_turn_with_a_click_or_space() {
    covers!("viewers-06");
    let rows = "id,read\nr1,\nr2,true\n";
    let mut app = App::mine(&column("name = \"read\"\ntype = \"bool\"\n"), rows);
    assert_eq!(
        (app.cell(0, 0), app.cell(1, 0)),
        ("no".into(), "yes".into())
    );
    app.click_cell(0, 0);
    assert_eq!(app.cell(0, 0), "yes");
    app.until_stored("tables/t.csv", "r1,true");
    app.ui.keys("space");
    app.until_stored("tables/t.csv", "r1,false");
    app.ui.keys("enter");
    app.until_stored("tables/t.csv", "r1,true");
    app.press("x");
    assert!(!app.ui.shows(FIELD));
    assert_eq!(app.cell(0, 0), "yes");
}

#[test]
fn what_does_not_fit_stays_in_the_field() {
    covers!("viewers-07");
    let (mut app, _) = App::library();
    let before = app.file(BOOKS);
    app.edit(0, 2);
    app.rewrite("many");
    app.ui.keys("enter");
    assert!(app.ui.says("pages: expected a number"));
    app.ui.frame(0.5);
    assert!(app.ui.shows(FIELD) && app.is_marked(&cell(0, 2)));
    // Leaving does not write it either.
    app.click_cell(1, 0);
    app.let_time_pass();
    assert_eq!(app.file(BOOKS), before);
    assert!(app.ui.shows(FIELD), "it can still be corrected");

    app.ui.click_key(FIELD);
    app.rewrite("138");
    app.ui.keys("enter");
    assert!(!app.ui.says("expected a number"));
    app.until_stored(BOOKS, "a1,138");
    assert!(app.file(BOOKS).contains("The Cyberiad,a1,295"));
}

#[test]
fn every_type_has_its_own_check() {
    covers!("viewers-07");
    let (mut app, _) = App::hardware();
    let before = app.file(COMPUTERS);
    for (column, wrong, why) in [
        (HOMEPAGE, "example", "homepage: expected"),
        (CONTACT, "nobody", "contact: expected"),
        (UPTIME, "soon", "uptime: expected"),
    ] {
        app.edit(1, column);
        app.rewrite(wrong);
        app.ui.keys("enter");
        assert!(app.ui.says(why), "{why}");
        app.ui.keys("escape");
        assert!(!app.ui.says(why));
    }
    app.let_time_pass();
    assert_eq!(app.file(COMPUTERS), before);
}

#[test]
fn a_row_of_another_table_is_chosen() {
    covers!("viewers-09");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let made = vault.library();
    let authors = vault.object(made.database).join("tables/authors.csv");
    let three = "id,name\na1,Stanisław Lem\na2,Ursula K. Le Guin\na3,\n";
    std::fs::write(authors, three).unwrap();
    let mut app = App::open(home, vault, made.database);
    assert_eq!(app.cell(0, 1), "Stanisław Lem");

    app.edit(0, 1);
    let all = ["None", "Stanisław Lem", "Ursula K. Le Guin", "(empty row)"];
    assert_eq!(app.choices(), all);
    // It starts on the row the cell has now.
    app.ui.keys("down");
    app.ui.keys("enter");
    assert_eq!(app.cell(0, 1), "Ursula K. Le Guin");
    app.until_stored(BOOKS, "\"Solaris, a novel\",a2,137");

    // Typing narrows the list, whatever the case.
    app.edit(1, 1);
    app.write("guin");
    assert_eq!(app.choices(), ["None", "Ursula K. Le Guin"]);
    app.ui.keys("enter");
    app.until_stored(BOOKS, "The Cyberiad,a2,295");

    // Escape keeps the row, "None" clears it.
    app.edit(1, 1);
    app.ui.keys("up");
    app.ui.keys("escape");
    assert_eq!(app.cell(1, 1), "Ursula K. Le Guin");
    app.edit(1, 1);
    app.ui.click("option", "None");
    app.until_stored(BOOKS, "The Cyberiad,,295");
}

#[test]
fn a_page_is_chosen_and_opened() {
    covers!("viewers-09");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let made = vault.library();
    let other = vault.page("Robots", "Trurl and Klapaucius.");
    let mut app = App::open(home, vault, made.database);
    app.edit(1, 3);
    assert_eq!(app.choices(), ["None", "Reading", "Robots"]);
    app.ui.click("option", "Robots");
    app.until_stored(BOOKS, &format!("The Cyberiad,a1,295,cerbo:///{other}"));

    // A click on the page opens it, it does not edit.
    app.ui.click("link", "Robots");
    app.ui
        .until("the page is open", |s| s.target().uuid() == Some(&other));
}

#[test]
fn what_a_cell_points_to_may_be_gone() {
    covers!("viewers-09");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let made = vault.library();
    let books = vault.object(made.database).join(BOOKS);
    let rows = "id,title,author,pages,notes\nb1,Solaris,a137,137,cerbo:///dead0137-0000-4000-8000-000000000137\n";
    std::fs::write(books, rows).unwrap();
    let app = App::open(home, vault, made.database);
    assert_eq!(app.cell(0, 1), "a137 (row not found)");
    assert!(app.cell(0, 3).ends_with("(page not found)"));
}

#[test]
fn only_pages_of_the_class_are_offered() {
    covers!("viewers-09");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let made = vault.hardware();
    let place = VaultContext {
        vault_path: vault.path().to_owned(),
        global: home.dirs().clone(),
    };
    let index = SemanticIndex::open(&place, IndexOptions::default());
    index.unwrap().catch_up(None).unwrap();
    let mut app = App::open(home, vault, made.database);
    // The processor is no hw:GPU.
    app.ui.until_shown("gridcell", "Ryzen 9 (not a hw:GPU)");
    assert!(app.is_marked(&cell(1, GPU)));
    app.edit(1, GPU);
    app.ui.click("button", "Remove Ryzen 9");
    app.ui.click("button", "Add");
    app.ui.frame(0.5);
    assert_eq!(app.choices(), ["RTX 4090"]);

    // A new one gets the class.
    app.write("RTX 5090");
    assert_eq!(app.choices(), ["Create «RTX 5090» as hw:GPU"]);
    app.ui.keys("enter");
    app.ui.until_shown("button", "Remove RTX 5090");
    app.ui.click("button", "Done");
    app.until_file(COMPUTERS, "the new page", |text| {
        let laptop = text.lines().nth(2).unwrap_or_default();
        laptop.contains("cerbo:///") && !laptop.contains(made.cpu) && !laptop.contains(made.gpu)
    });
    let text = app.file(COMPUTERS);
    let link = text.lines().nth(2).unwrap().rsplit("cerbo:///").next();
    let meta = app.vault.object(link.unwrap().trim_end()).join("meta.ttl");
    let meta = std::fs::read_to_string(meta).unwrap();
    assert!(meta.contains("RTX 5090") && meta.contains("GPU"), "{meta}");
    app.ui.until_shown("gridcell", "RTX 5090");
}

#[test]
fn without_an_index_all_pages_are_offered_with_the_reason() {
    covers!("viewers-09");
    let schema = column("name = \"part\"\ntype = \"page\"\nclass = \"zz:Part\"\n");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Anything", "It has no class.");
    let mut app = App::mine_in(home, vault, &schema, "id,part\nr1,\n");
    app.edit(0, 0);
    app.ui.until_said("unknown prefix");
    assert_eq!(app.choices(), ["None", "Anything"]);
}

#[test]
fn a_file_is_added_from_the_cell() {
    covers!("viewers-09");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let files = vault.attachments();
    let schema = column("name = \"scan\"\ntype = \"file\"\n");
    let rows = format!("id,scan\nr1,cerbo:///{}\nr2,\n", files.image);
    let mut app = App::mine_in(home, vault, &schema, &rows);
    assert_eq!(app.cell(0, 0), "dot.png");

    let file = app.home.path().join("bill 137.txt");
    std::fs::write(&file, "137 EUR").unwrap();
    app.edit(1, 0);
    assert_eq!(app.choices().last().unwrap(), "Add a file…");
    app.ui.click("option", "Add a file…");
    app.ui.answer_file_dialog(FileDialogKind::Open, &[file]);
    app.ui.until_shown("gridcell", "bill 137.txt");
    app.until_stored("tables/t.csv", "r2,cerbo:///");
    let text = app.file("tables/t.csv");
    let uuid = text.trim_end().rsplit("cerbo:///").next().unwrap();
    let folder = std::fs::read_dir(app.vault.object(uuid)).unwrap();
    let names: Vec<_> = folder.map(|f| f.unwrap().file_name()).collect();
    assert!(names.iter().any(|n| n == "bill 137.txt"), "{names:?}");
}

#[test]
fn a_new_file_waits_while_git_works() {
    covers!("viewers-09");
    let schema = column("name = \"scan\"\ntype = \"file\"\n");
    let mut app = App::mine(&schema, "id,scan\nr1,\n");
    let file = app.home.path().join("bill 137.txt");
    std::fs::write(&file, "137 EUR").unwrap();
    let folder = app.vault.path().join("vault");
    let objects = || std::fs::read_dir(&folder).unwrap().count();
    let before = objects();
    app.edit(0, 0);
    app.ui.click("option", "Add a file…");
    let hold = app.ui.rt.state.hold_saves("a test");
    app.ui.answer_file_dialog(FileDialogKind::Open, &[file]);
    app.let_time_pass();
    assert_eq!(objects(), before);
    drop(hold);
    app.until_stored("tables/t.csv", "r1,cerbo:///");
    assert_eq!(objects(), before + 1);
}

#[test]
fn several_values_are_chips_in_an_order() {
    covers!("viewers-14");
    let (mut app, _) = App::hardware();
    assert_eq!(app.cell(0, TAGS), "gpu, linux");
    app.edit(0, TAGS);
    app.ui.click("button", "Move linux earlier");
    app.ui.click("button", "Add");
    app.ui.frame(0.5);
    assert_eq!(app.choices(), ["portable"], "only what is not there yet");
    app.ui.keys("enter");
    // "Done" has the focus after a choice.
    app.ui.frame(0.1);
    app.ui.keys("enter");
    app.until_stored(COMPUTERS, r"planned,linux\ngpu\nportable,");
    assert_eq!(app.cell(0, TAGS), "linux, gpu, portable");

    app.edit(0, TAGS);
    app.ui.click("button", "Remove gpu");
    app.ui.click("button", "Done");
    app.until_stored(COMPUTERS, r"planned,linux\nportable,");

    // Escape in the list goes back to the chips, there it drops the change.
    app.edit(0, TAGS);
    app.ui.click("button", "Remove linux");
    app.ui.click("button", "Add");
    app.ui.frame(0.1);
    app.ui.keys("escape");
    assert!(app.ui.has("button", "Remove portable"));
    app.ui.frame(0.1);
    app.ui.keys("escape");
    assert!(!app.ui.has("button", "Remove portable"));
    assert_eq!(app.cell(0, TAGS), "linux, portable");

    // An emptied cell starts with the list.
    app.edit(1, TAGS);
    app.ui.click("button", "Remove portable");
    app.ui.click("button", "Done");
    app.until_stored(COMPUTERS, "850,built,,");
    app.edit(1, TAGS);
    assert_eq!(app.choices(), ["gpu", "linux", "portable"]);
}

#[test]
fn addresses_open_with_a_click() {
    covers!("viewers-15");
    let (mut app, _) = App::hardware();
    app.ui.click("link", "https://example.org/ws");
    assert_eq!(app.ui.outside().addresses, ["https://example.org/ws"]);
    app.ui.click_key(&cell(1, CONTACT));
    app.ui.click("link", "ops@example.org");
    assert_eq!(
        app.ui.outside().addresses.last().unwrap(),
        "mailto:ops@example.org"
    );
    assert!(!app.ui.shows(FIELD));

    app.edit(1, HOMEPAGE);
    app.write("https://example.org/137");
    app.ui.keys("enter");
    app.until_stored(COMPUTERS, "portable,https://example.org/137,");
}

#[test]
fn the_address_of_an_object_opens_it() {
    covers!("viewers-15");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Robots", "Trurl and Klapaucius.");
    let address = format!("cerbo:///{page}");
    let schema = column("name = \"site\"\ntype = \"url\"\n");
    let mut app = App::mine_in(home, vault, &schema, &format!("id,site\nr1,{address}\n"));
    app.ui.click("link", &address);
    app.ui
        .until("the page is open", |s| s.target().uuid() == Some(&page));
    assert!(app.ui.outside().addresses.is_empty());
}

#[test]
fn a_date_and_time_is_edited_in_its_parts() {
    covers!("viewers-15", "viewers-06");
    let (mut app, _) = App::hardware();
    app.go(0, ASSEMBLED);
    assert_eq!(app.cell(0, ASSEMBLED), "2026-03-01 09:30");
    app.ui.keys("enter");
    app.ui.frame(0.1);
    // Tab walks the parts; year, month, day, hour.
    for _ in 0..3 {
        app.ui.keys("tab");
    }
    assert!(app.ui.look("data-cell-time-hour").focused);
    app.press("1");
    app.press("1");
    app.ui.keys("enter");
    app.until_stored(COMPUTERS, "2026-03-01T11:30,");
    assert!(app.is_selected(0, ASSEMBLED));
}

#[test]
fn a_time_with_more_than_minutes_is_kept() {
    covers!("viewers-15");
    let schema = column("name = \"at\"\ntype = \"datetime\"\n");
    let rows = "id,at\nr1,2026-03-01T09:30:07.5\n";
    let mut app = App::mine(&schema, rows);
    app.edit(0, 0);
    app.ui.keys("enter");
    app.let_time_pass();
    assert_eq!(app.file("tables/t.csv"), rows);
}

#[test]
fn a_duration_is_typed_as_hours_and_minutes() {
    covers!("viewers-15");
    let (mut app, _) = App::hardware();
    assert_eq!(app.cell(0, UPTIME), "2 h 30 min");
    app.edit(0, UPTIME);
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("2:30"));
    app.rewrite("0:45");
    app.ui.keys("enter");
    app.until_stored(COMPUTERS, ",PT45M,");
    assert_eq!(app.cell(0, UPTIME), "45 min");
    app.edit(0, UPTIME);
    app.rewrite("p1dt137m");
    app.ui.keys("enter");
    app.until_stored(COMPUTERS, ",P1DT137M,");
}

#[test]
fn a_unit_is_shown_but_not_stored() {
    covers!("viewers-16");
    let (mut app, _) = App::hardware();
    assert_eq!(app.cell(0, PRICE), "1200 EUR");
    app.edit(0, PRICE);
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("1200"));
    app.rewrite("137 eur");
    app.ui.keys("enter");
    app.until_stored(COMPUTERS, "Workstation,137,planned");
    assert_eq!(app.cell(0, PRICE), "137 EUR");
    app.edit(0, PRICE);
    app.rewrite("");
    app.ui.keys("enter");
    app.until_stored(COMPUTERS, "Workstation,,planned");
    assert_eq!(app.cell(0, PRICE), "", "no unit without a number");
}

#[test]
fn a_stored_value_that_does_not_fit_is_marked() {
    covers!("viewers-18");
    let schema = column(
        "name = \"count\"\ntype = \"number\"\n\n[[table.column]]\nname = \"what\"\n\n[[table.column]]\nname = \"at\"\ntype = \"datetime\"\n",
    );
    let rows = "id,count,what,at\nr1,many,apples,soon\n";
    let mut app = App::mine(&schema, rows);
    let why = "does not fit: expected a number, such as 137 or -1.5e3";
    assert_eq!(app.cell(0, 0), format!("many ({why})"));
    assert_eq!(app.ui.look(&cell(0, 0)).help.as_deref(), Some(why));
    assert!(app.is_marked(&cell(0, 0)) && !app.is_marked(&cell(0, 1)));

    // The other cells of the row can be edited, and it stays as it is.
    app.edit(0, 1);
    app.rewrite("pears");
    app.ui.keys("enter");
    app.until_stored("tables/t.csv", "r1,many,pears,soon");
    // Leaving its own editor unchanged writes nothing and is no error.
    for column in [0, 2] {
        app.edit(0, column);
        app.ui.keys("enter");
        assert!(!app.ui.says("t: expected"));
    }
    app.edit(0, 0);
    app.rewrite("137");
    app.ui.keys("enter");
    app.until_stored("tables/t.csv", "r1,137,pears,soon");
    assert!(!app.is_marked(&cell(0, 0)));
}

#[test]
fn an_option_is_chosen() {
    covers!("viewers-13");
    let (mut app, _) = App::hardware();
    app.edit(0, STATUS);
    assert_eq!(app.choices(), ["None", "planned", "built"]);
    app.ui.click("option", "built");
    app.until_stored(COMPUTERS, "Workstation,1200,built,");
}

#[test]
fn typing_on_a_list_cell_searches_from_the_first_letter() {
    covers!("viewers-13", "viewers-09", "viewers-14");
    let (mut app, _) = App::hardware();
    app.go(0, STATUS);
    app.press("b");
    app.ui.frame(0.5);
    assert_eq!(app.choices(), ["None", "built"]);
    app.write("uilt");
    assert_eq!(app.choices(), ["None", "built"]);
    app.ui.keys("enter");
    app.until_stored(COMPUTERS, "Workstation,1200,built,");
    // One letter is enough.
    app.press("p");
    app.ui.frame(0.5);
    app.ui.keys("enter");
    app.until_stored(COMPUTERS, "Workstation,1200,planned,");
    // Space only opens the list, on the value the cell has.
    app.press(" ");
    app.ui.frame(0.5);
    assert_eq!(app.choices(), ["None", "planned", "built"]);
    app.ui.keys("enter");
    assert_eq!(app.cell(0, STATUS), "planned");
    // A letter that nothing has does not empty the cell.
    app.press("x");
    app.ui.frame(0.5);
    assert_eq!(app.choices(), ["None"]);
    app.ui.keys("enter");
    app.ui.frame(0.5);
    app.ui.keys("escape");
    assert_eq!(app.cell(0, STATUS), "planned");
    // With several values it goes past the chips to the list.
    app.go(0, TAGS);
    app.press("p");
    app.ui.frame(0.5);
    assert_eq!(app.choices(), ["portable"]);
}

#[test]
fn delete_empties_the_selected_cell_and_not_the_vault() {
    covers!("viewers-06");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let made = vault.library();
    let mut app = App::open_with_commands(home, vault, made.database);
    // With nothing selected the key is about the database.
    app.ui.keys("delete");
    assert_eq!(app.commands(), ["page.delete"]);

    app.click_cell(0, 0);
    app.ui.keys("delete");
    assert_eq!(app.cell(0, 0), "");
    assert!(app.is_selected(0, 0) && !app.ui.shows(FIELD));
    app.until_stored(BOOKS, "b1,,a1,137");
    // A chosen value too, and once more is nothing.
    app.ui.keys("right");
    app.ui.keys("backspace");
    app.ui.keys("backspace");
    app.until_stored(BOOKS, "b1,,,137");
    // Also when the focus went away meanwhile.
    app.click_cell(1, 0);
    app.lose_focus();
    app.ui.keys("delete");
    app.until_stored(BOOKS, ",,a1,295");

    // A letter that is a command elsewhere is typed here.
    app.press("r");
    assert_eq!(app.ui.look(FIELD).text.as_deref(), Some("r"));
    app.ui.keys("backspace");
    app.ui.keys("escape");
    assert_eq!(app.commands().len(), 1, "{:?}", app.commands());
}

#[test]
fn delete_in_an_editor_stays_in_it() {
    covers!("viewers-06");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let made = vault.hardware();
    let mut app = App::open_with_commands(home, vault, made.database);
    let before = app.file(COMPUTERS);
    // A part of a date and time.
    app.edit(0, ASSEMBLED);
    app.ui.keys("backspace");
    app.ui.keys("escape");
    // The buttons beside several values.
    app.edit(0, TAGS);
    app.ui.keys("delete");
    app.ui.keys("backspace");
    assert!(app.ui.has("button", "Remove linux"));
    app.ui.keys("escape");
    app.let_time_pass();
    assert!(app.commands().is_empty(), "{:?}", app.commands());
    assert_eq!(app.file(COMPUTERS), before);
}

#[test]
fn a_new_page_waits_while_git_works() {
    covers!("viewers-09");
    let schema = column("name = \"about\"\ntype = \"page\"\nclass = \"schema:Book\"\n");
    let mut app = App::mine(&schema, "id,about\nr1,\n");
    let folder = app.vault.path().join("vault");
    let objects = || std::fs::read_dir(&folder).unwrap().count();
    let before = objects();
    app.edit(0, 0);
    app.write("Fiasco");
    let hold = app.ui.rt.state.hold_saves("a test");
    app.ui.click("option", "Create «Fiasco» as schema:Book");
    app.let_time_pass();
    assert_eq!(objects(), before);
    drop(hold);
    app.until_stored("tables/t.csv", "r1,cerbo:///");
    assert_eq!(objects(), before + 1);
}

#[test]
fn a_refused_value_keeps_the_focus_until_escape() {
    covers!("viewers-07");
    let (mut app, _) = App::library();
    let before = app.file(BOOKS);
    app.edit(0, 2);
    app.rewrite("many");
    app.ui.keys("enter");
    // The reason is in the cell, where the person looks.
    app.ui.frame(0.5);
    let [x, y, w, h] = app.ui.look(&cell(0, 2)).rect;
    let [rx, ry, rw, rh] = app.ui.look("data-cell-refusal").rect;
    assert!(rx >= x && rx + rw <= x + w && ry >= y && ry + rh <= y + h);
    // A click elsewhere does not take the way out away.
    app.click_cell(1, 0);
    app.ui.frame(0.1);
    assert!(app.ui.look(FIELD).focused);
    app.ui.keys("escape");
    assert!(!app.ui.shows(FIELD) && !app.ui.says("expected a number"));
    app.click_cell(1, 0);
    assert!(app.is_selected(1, 0));
    app.let_time_pass();
    assert_eq!(app.file(BOOKS), before);
}

#[test]
fn a_long_word_stays_in_its_cell() {
    covers!("viewers-06");
    let long = "x".repeat(137);
    let schema = column("name = \"what\"\n\n[[table.column]]\nname = \"more\"\n");
    let app = App::mine(&schema, &format!("id,what,more\nr1,{long},y\n"));
    let [x, _, w, _] = app.ui.look(&cell(0, 0)).rect;
    let mut elements = app.ui.rt.elements().into_iter();
    let shown = elements.find(|e| e.text.as_ref() == Some(&long)).unwrap();
    assert!(shown.rect[0] + shown.rect[2] <= x + w, "{:?}", shown.rect);
}

#[test]
fn editors_fit_their_cells() {
    covers!("viewers-15");
    let names = [("day", "date"), ("time", "duration"), ("at", "datetime")];
    let lines = names.map(|(name, kind)| format!("name = \"{name}\"\ntype = \"{kind}\"\n"));
    let schema = column(&lines.join("\n[[table.column]]\n"));
    let mut app = App::mine(&schema, "id,day,time,at\nr1,,,\n");
    let closed = app.ui.look(&cell(0, 0)).rect[3];
    for column in [0, 1] {
        app.edit(0, column);
        let open = app.ui.look(&cell(0, column)).rect[3];
        assert!(open < closed + 10.0, "the hint is on one line: {open}");
        app.ui.keys("escape");
    }
    app.edit(0, 2);
    let [x, _, w, _] = app.ui.look(&cell(0, 2)).rect;
    let [mx, _, mw, _] = app.ui.look("data-cell-time-minute").rect;
    assert!(mx + mw <= x + w - 8.0, "the minutes end at {}", mx + mw);
}
