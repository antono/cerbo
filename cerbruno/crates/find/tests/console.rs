//! The SPARQL console.

mod common;

use cerbo_core::uri;
use cerbruno_testkit::{TestHome, Ui, covers};
use common::{
    hold_index, open, open_page, settings, take_index, text_of, texts_in, until_open, write,
};
use rune::Key;

const EXAMPLE: &str = "SELECT ?page ?title\nWHERE { ?page schema:name ?title }\nORDER BY ?title";

fn is_open(ui: &Ui) -> bool {
    ui.has("dialog", "SPARQL Console")
}

/// Where its window is.
fn panel(ui: &Ui) -> [f32; 4] {
    let mut all = ui.rt.elements().into_iter();
    all.find(|e| e.role == "dialog").expect("a dialog").rect
}

fn console(ui: &mut Ui) {
    ui.keys("ctrl+shift+e");
    assert!(is_open(ui));
}

/// What is in the query field.
fn query(ui: &Ui) -> String {
    let tree = ui.rt.accessibility_tree();
    let mut nodes = tree.nodes.iter().map(|(_, node)| node);
    let field = nodes.find(|n| n.label() == Some("SPARQL query")).unwrap();
    field.value().unwrap_or_default().to_owned()
}

fn retype(ui: &mut Ui, text: &str) {
    ui.keys("ctrl+a");
    if text.is_empty() {
        ui.keys("backspace");
    } else {
        write(ui, text);
    }
}

/// Run a query and wait for its answer.
fn run(ui: &mut Ui, text: &str) {
    retype(ui, text);
    ui.keys("ctrl+enter");
    until_answered(ui);
}

fn until_answered(ui: &mut Ui) {
    assert!(ui.has("button", "Running…"));
    ui.until_shown("button", "Run");
}

/// The texts of the cells of a row.
fn cells(ui: &Ui, row: usize) -> Vec<String> {
    texts_in(ui, &format!("find-row-{row}"))
}

#[test]
fn the_console_opens_with_an_example_and_keeps_the_last_query() {
    covers!("shell-19", "shell-122");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let plan = vault.page("Plan", "");
    let mut ui = open_page(&home, &vault, &plan);
    ui.resize(1370.0, 1000.0);
    ui.click_key("around-text");
    console(&mut ui);
    assert_eq!(query(&ui), EXAMPLE);
    assert!(ui.look("find-query").focused);
    assert!(ui.says("Run a query to see results."));
    let [_, y, width, _] = panel(&ui);
    assert_eq!((y.round(), width), (80.0, 960.0));
    // Six lines of the same width each.
    let [_, _, _, field] = ui.look("find-query-box").rect;
    assert!(
        (6.0 * 20.0..7.0 * 20.0).contains(&(field - 18.0)),
        "{field}"
    );
    // It never gets taller than its part of the window.
    let many = "SELECT * WHERE { VALUES ?x { 1 2 3 4 5 6 7 8 9 } VALUES ?y { 1 2 3 4 5 6 7 8 9 } }";
    run(&mut ui, many);
    assert_eq!(panel(&ui)[3].round(), 840.0);
    // The same key closes it, and so do Escape, the mark and the backdrop.
    ui.keys("ctrl+shift+e");
    ui.frame(1.0);
    assert!(!is_open(&ui));
    console(&mut ui);
    assert_eq!(query(&ui), many);
    assert!(
        ui.says("Run a query to see results."),
        "the answer is not kept"
    );
    ui.keys("escape");
    ui.frame(1.0);
    assert!(!is_open(&ui));
    console(&mut ui);
    ui.click_key("find-console-close");
    ui.frame(1.0);
    assert!(!is_open(&ui));
    console(&mut ui);
    ui.click_at(20.0, 900.0);
    ui.frame(1.0);
    assert!(!is_open(&ui));
    // Not run, not remembered.
    console(&mut ui);
    retype(&mut ui, "ASK {}");
    ui.keys("escape");
    console(&mut ui);
    assert_eq!(query(&ui), many);
    ui.keys("escape");
    // It takes the place of another window, but not of a question.
    ui.keys("ctrl+p");
    ui.keys("ctrl+shift+e");
    ui.frame(1.0);
    assert!(is_open(&ui) && !ui.has("dialog", "Search"));
    ui.keys("escape");
    ui.keys("ctrl+q");
    ui.keys("ctrl+shift+e");
    assert!(!is_open(&ui) && ui.has("alertdialog", "Quit Application?"));
}

#[test]
fn a_query_runs_with_the_button_and_the_keys() {
    covers!("shell-123");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let plan = vault.page("Plan 137", "");
    let mut ui = open(&home, &vault);
    console(&mut ui);
    assert!(ui.says("Ctrl + ↵") && ui.says("to run · read-only, prefixes predeclared"));
    ui.click("button", "Run");
    assert!(ui.look("find-run").disabled);
    until_answered(&mut ui);
    assert_eq!(cells(&ui, 0), ["Plan 137", "Plan 137"]);
    assert_eq!(settings(&home).last_sparql_query.as_deref(), Some(EXAMPLE));

    // Enter alone is a new line.
    retype(&mut ui, "ASK {");
    press_enter(&mut ui);
    write(&mut ui, "}");
    assert_eq!(query(&ui), "ASK {\n}");
    ui.keys("ctrl+enter");
    until_answered(&mut ui);
    assert_eq!(text_of(&ui, "find-boolean"), "true");

    for empty in ["", "  \n "] {
        retype(&mut ui, empty);
        assert!(ui.look("find-run").disabled);
        ui.keys("ctrl+enter");
        assert!(ui.has("button", "Run"));
    }
    // A query that fails is remembered as well.
    let update = format!(
        "DELETE WHERE {{ <{}> ?p ?o }}",
        uri::absolute(&vault.entry().id, &plan)
    );
    run(&mut ui, &update);
    let refused = "Only read-only queries are allowed (SELECT, ASK, CONSTRUCT, DESCRIBE).";
    assert_eq!(text_of(&ui, "find-error"), refused);
    ui.until_at_once("it is on disk", |_| {
        settings(&home).last_sparql_query.as_deref() == Some(update.as_str())
    });
    assert!(vault.object(&plan).is_dir());

    run(&mut ui, "SELECT ?page\nWHERE { ?page schema:name }");
    let error = text_of(&ui, "find-error");
    assert!(error.contains("2:"), "where it stopped: {error}");

    let held = take_index(&ui);
    run(&mut ui, "ASK {}");
    let busy = "The index is busy: another Cerbo process is using it. Try again in a moment.";
    assert_eq!(text_of(&ui, "find-error"), busy);
    drop(held);
    run(&mut ui, "ASK {}");
    assert_eq!(text_of(&ui, "find-boolean"), "true");
}

fn press_enter(ui: &mut Ui) {
    common::press(ui, Key::Enter);
}

#[test]
fn every_form_of_query_has_its_result() {
    covers!("shell-124");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Plan", "");
    let mut ui = open(&home, &vault);
    console(&mut ui);
    run(
        &mut ui,
        "SELECT ?a ?b ?c ?d WHERE { VALUES (?a ?b ?c ?d) {
        (\"Haus\"@de 137 schema:name UNDEF) } }",
    );
    assert_eq!(text_of(&ui, "find-count"), "1 row");
    for name in ["a", "b", "c", "d"] {
        assert!(ui.has("columnheader", name), "{name}");
    }
    assert_eq!(
        cells(&ui, 0),
        ["Haus", "@de", "137", "^^xsd:integer", "schema:name"]
    );
    run(&mut ui, "SELECT ?x WHERE { BIND(BNODE() AS ?x) }");
    assert!(cells(&ui, 0)[0].starts_with("_:"));

    run(&mut ui, "SELECT ?x WHERE { ?x schema:nothing 137 }");
    assert_eq!(text_of(&ui, "find-quiet"), "No results.");
    run(&mut ui, "ASK { ?x schema:nothing 137 }");
    assert_eq!(text_of(&ui, "find-boolean"), "false");
    run(
        &mut ui,
        "CONSTRUCT { ?x schema:alternateName ?t } WHERE { ?x schema:name ?t }",
    );
    let turtle = text_of(&ui, "find-turtle");
    assert!(
        turtle.contains("alternateName") && turtle.contains("\"Plan\""),
        "{turtle}"
    );
    run(
        &mut ui,
        "CONSTRUCT { ?x ?p ?o } WHERE { ?x schema:nothing ?o . ?x ?p ?o }",
    );
    assert_eq!(text_of(&ui, "find-turtle"), "# Empty graph");

    // More than a thousand of either.
    let ten = "{ 0 1 2 3 4 5 6 7 8 9 }";
    let many = format!("VALUES ?a {ten} VALUES ?b {ten} VALUES ?c {ten}");
    run(&mut ui, &format!("SELECT * WHERE {{ {many} }}"));
    assert_eq!(text_of(&ui, "find-count"), "1000 rows");
    assert!(!ui.shows("find-cut"));
    run(
        &mut ui,
        &format!("SELECT * WHERE {{ {many} VALUES ?d {{ 1 2 }} }}"),
    );
    assert_eq!(text_of(&ui, "find-count"), "1000 rows");
    let cut = "The result was truncated: only the first 1000 rows are shown.";
    assert_eq!(text_of(&ui, "find-cut"), cut);
    // Only what is on screen is drawn, and the last row can be reached.
    assert!(ui.shows("find-row-0") && !ui.shows("find-row-999"));
    let [_, top, _, height] = ui.look("find-rows").rect;
    for _ in 0..40 {
        ui.scroll("table", "Results", -1000.0);
    }
    let [_, y, _, h] = ui.look("find-row-999").rect;
    assert!(y >= top && y + h <= top + height + 1.0);
    let graph = "CONSTRUCT { ?x schema:position ?d } WHERE { ";
    let node = "BIND(IRI(CONCAT(\"urn:x:\", STR(?a), STR(?b), STR(?c))) AS ?x)";
    run(
        &mut ui,
        &format!("{graph}{many} VALUES ?d {{ 1 2 }} {node} }}"),
    );
    let cut = "The result was truncated: only the first 1000 triples are shown.";
    assert_eq!(text_of(&ui, "find-cut"), cut);
}

#[test]
fn an_answer_for_a_closed_console_is_dropped() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Plan", "");
    let mut ui = open(&home, &vault);
    console(&mut ui);
    let go_on = hold_index(&mut ui);
    ui.keys("ctrl+enter");
    ui.keys("escape");
    console(&mut ui);
    drop(go_on);
    common::wait_a_little(&mut ui);
    assert!(ui.says("Run a query to see results."));
    assert!(!ui.look("find-run").disabled);
}

#[test]
fn an_object_in_a_result_is_a_link() {
    covers!("shell-125");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let plan = vault.page("Plan", "");
    let library = vault.library();
    let mut ui = open(&home, &vault);
    let id = &vault.entry().id;
    let gone = "b7000137-0000-4000-8000-000000000137";
    let iri = |uuid: &str| format!("<{}>", uri::absolute(id, uuid));
    let all = format!(
        "SELECT * WHERE {{ VALUES (?a ?b ?c) {{ ({} {} {}) }} }}",
        iri(&plan),
        iri(library.database),
        iri(gone)
    );
    console(&mut ui);
    run(&mut ui, &all);
    let shown = cells(&ui, 0);
    assert_eq!(shown[..2], ["Plan", "Library"]);
    assert!(shown[2].contains(gone) && !ui.shows("find-cell-0-2"));
    let link = ui.look("find-cell-0-0");
    assert_eq!(
        (link.role, link.help),
        ("link", Some(uri::absolute(id, &plan)))
    );
    ui.click("link", "Plan");
    ui.frame(1.0);
    assert!(!is_open(&ui));
    until_open(&mut ui, &plan);
    // Not only pages.
    console(&mut ui);
    assert_eq!(query(&ui), all);
    ui.keys("ctrl+enter");
    until_answered(&mut ui);
    ui.click("link", "Library");
    until_open(&mut ui, library.database);
}

/// How many marks over a selection are drawn: the translucent blue ones.
fn selections(ui: &Ui) -> usize {
    let is_one =
        |[red, _, blue, alpha]: [f32; 4]| (0.25..0.35).contains(&alpha) && blue > 1.2 * red;
    let drawn = ui.rt.instances.iter();
    drawn.filter(|drawn| is_one(drawn.fill)).count()
}

#[test]
fn selected_words_of_an_error_can_be_seen() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    console(&mut ui);
    run(&mut ui, "SELECT ?page\nWHERE { ?page schema:name }");
    ui.frame(1.0);
    let before = selections(&ui);
    let [x, y, _, _] = ui.look("find-error").rect;
    for _ in 0..2 {
        ui.click_at(x + 10.0, y + 8.0);
    }
    let selected = ui.rt.text_selection().map(|(_, range)| range.len());
    assert!(selected.is_some_and(|len| len > 0));
    ui.frame(0.0);
    assert!(selections(&ui) > before);
    ui.keys("ctrl+c");
    assert_eq!(ui.copied(), "SPARQL");
}
