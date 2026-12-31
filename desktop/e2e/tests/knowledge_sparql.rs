//! The SPARQL console.
mod knowledge;
use knowledge::*;

const QUERY: &str = "sparql-query";
const EXAMPLE: &str = "SELECT ?page ?title\nWHERE { ?page schema:name ?title }\nORDER BY ?title";
const TITLES: &str = "SELECT ?t WHERE { ?p schema:name ?t }";

fn start(setup: Setup) -> App {
    let app = setup.start();
    ready(&app);
    app.wait_state("open", &json!(TEST_PAGE));
    app
}

fn console(app: &App) {
    app.key("ctrl+shift+e");
    wait_dialog(app, Some("sparql-dialog"));
    wait_focus(app, QUERY);
}

fn write(app: &App, query: &str) {
    wait_focus(app, QUERY);
    app.key("ctrl+a");
    app.type_text(query);
    wait_text(app, QUERY, query);
}

fn run(app: &App, query: &str) {
    write(app, query);
    app.key("ctrl+Return");
}

/// Press the link in a cell: it starts where the cell does.
fn press_link(app: &App, uuid: &str) {
    let [x, y, _, h] = app.get(&format!("sparql-link-{uuid}")).bounds();
    app.press_at(1, (x + 8.0, y + h / 2.0));
}

#[test]
fn it_opens_with_an_example_that_runs() {
    let app = start(setup());
    console(&app);
    app.get_text("SPARQL Console");
    assert_eq!(app.get(QUERY).text(), EXAMPLE);
    wait_text(&app, "sparql-message", "Run a query to see results.");
    app.get_text("Ctrl + ↵ to run · read-only, prefixes predeclared");
    app.click("sparql-run");
    wait_text(&app, "sparql-status", "1 row");
    let link = app.get(&format!("sparql-link-{TEST_PAGE}"));
    assert_eq!(link.text(), "Index");
    assert_eq!(link.0["tooltip"], json!(format!("cerbo://{VAULT_ID}/{TEST_PAGE}")));
    let [page, title] = ["page", "title"].map(|name| app.get_text(name).bounds());
    assert!(page[0] < title[0] && page[1] == title[1], "the columns are in the order of the query");
    wait_text(&app, "sparql-cell", "Index");

    press_link(&app, TEST_PAGE);
    wait_dialog(&app, None);
    app.gone(QUERY);
    assert_eq!(app.state("open"), json!(TEST_PAGE));
}

#[test]
fn a_link_opens_a_page_and_only_pages_are_links() {
    let setup = setup();
    let berlin = page(&setup, "Berlin", "137\n");
    let rules = memory(&setup, "Rules", "137\n");
    let app = start(setup);
    console(&app);
    app.key("ctrl+Return");
    app.get(&format!("sparql-link-{berlin}"));
    assert!(app.find(&format!("sparql-link-{rules}")).is_none());
    press_link(&app, &berlin);
    wait_dialog(&app, None);
    app.wait_state("open", &json!(berlin));
}

#[test]
fn terms_are_short_and_say_what_they_are() {
    let app = start(setup());
    console(&app);
    run(&app, "SELECT ?a ?b ?c ?d WHERE { VALUES (?a ?b ?c ?d) { (schema:Place \"Ort\"@de 137 UNDEF) } }");
    wait_text(&app, "sparql-status", "1 row");
    let cells: Vec<Node> = app.tree().into_iter().filter(|n| n.name() == "sparql-cell" && n.visible()).collect();
    let texts: Vec<&str> = cells.iter().map(Node::text).collect();
    assert_eq!(texts, ["schema:Place", "Ort @de", "137 ^^xsd:integer", ""]);
    assert_eq!(cells[0].0["tooltip"], json!("https://schema.org/Place"));
    picture(&app, "knowledge-sparql-terms.png");
}

#[test]
fn each_form_of_answer_takes_the_place_of_the_one_before() {
    let app = start(setup());
    console(&app);
    run(&app, "SELECT ?s WHERE { ?s schema:name \"No such page 137\" }");
    wait_text(&app, "sparql-status", "0 rows");
    wait_text(&app, "sparql-message", "No results.");
    run(&app, "ASK { ?s schema:name \"Index\" }");
    wait_text(&app, "sparql-boolean", "true");
    run(&app, "ASK { ?s schema:name \"No such page 137\" }");
    wait_text(&app, "sparql-boolean", "false");
    run(&app, "CONSTRUCT { ?s schema:name ?n } WHERE { ?s schema:name ?n }");
    app.wait("the Turtle", || app.find("sparql-turtle").filter(|n| n.text().contains("\"Index\"")));
    assert!(app.find("sparql-boolean").is_none());
    picture(&app, "knowledge-sparql-turtle.png");
    run(&app, "CONSTRUCT { ?s schema:name ?n } WHERE { ?s schema:name ?n . FILTER(false) }");
    wait_text(&app, "sparql-turtle", "# Empty graph");

    run(&app, "SELECT WHERE {");
    let error = app.get("sparql-error");
    assert!(error.text().starts_with("SPARQL syntax error: "), "{}", error.text());
    assert!(error.text().contains("1:"), "it says where: {}", error.text());
    assert!(app.find("sparql-turtle").is_none());
    assert!(app.find("sparql-status").is_none(), "there is nothing to count");
    picture(&app, "knowledge-sparql-error.png");
    run(&app, "INSERT DATA { <cerbo:///x> schema:name \"x\" }");
    wait_text(&app, "sparql-error", "Only read-only queries are allowed (SELECT, ASK, CONSTRUCT, DESCRIBE).");

    write(&app, "   ");
    app.wait("no button to press", || (!app.get("sparql-run").enabled()).then_some(()));
    app.key("ctrl+Return");
    app.settle();
    app.get("sparql-error");
}

#[test]
fn a_long_answer_is_cut_and_its_header_stays() {
    let app = start(setup());
    console(&app);
    let digits = "{ 0 1 2 3 4 5 6 7 8 9 10 }";
    run(
        &app,
        &format!(
            "SELECT ?alpha ?beta ?gamma WHERE {{ VALUES ?alpha {digits} VALUES ?beta {digits} VALUES ?gamma {digits} }}"
        ),
    );
    wait_text(&app, "sparql-status", "1000 rows");
    wait_text(&app, "sparql-truncated", "The result was truncated: only the first 1000 rows are shown.");
    let header = app.get_text("alpha").bounds();
    app.wheel("sparql-result", 10);
    app.wait("the rows to move", || {
        let place = app.probe("scroll.place", json!({ "widget": "sparql-result" }));
        place["value"].as_f64().is_some_and(|v| v > 0.0).then_some(())
    });
    assert_eq!(app.get_text("alpha").bounds(), header);
    picture(&app, "knowledge-sparql-long.png");
}

#[test]
fn the_last_query_is_kept_and_each_way_out_closes() {
    let app = start(setup());
    console(&app);
    run(&app, TITLES);
    wait_text(&app, "sparql-status", "1 row");
    let settings = app.root().join("config/cerbo/ui.toml");
    app.wait("the query on disk", || {
        std::fs::read_to_string(&settings).is_ok_and(|t| t.contains(TITLES)).then_some(())
    });
    // Only what was run is kept.
    app.type_text(" LIMIT 137");
    app.key("ctrl+shift+e");
    wait_dialog(&app, None);
    app.gone(QUERY);
    console(&app);
    assert_eq!(app.get(QUERY).text(), TITLES);
    app.key("Escape");
    wait_dialog(&app, None);
    app.gone(QUERY);
    console(&app);
    app.press_at(1, (20.0, 740.0));
    wait_dialog(&app, None);
    app.gone(QUERY);

    app.click("primary-menu");
    app.click_text("SPARQL Console");
    wait_dialog(&app, Some("sparql-dialog"));
    // The menu gives the focus back first; only then the dialog hears keys.
    wait_focus(&app, QUERY);
    app.key("Escape");
    wait_dialog(&app, None);
    app.gone(QUERY);
    // It closes another dialog.
    app.key("ctrl+,");
    wait_dialog(&app, Some("preferences-dialog"));
    console(&app);
    app.gone("preferences-dialog");
}

#[test]
fn the_last_query_is_there_at_the_next_start() {
    let setup = setup();
    setup.config(
        "ui.toml",
        &format!("lastSparqlQuery = \"{TITLES}\"\n[windowBounds]\nwidth = 1200.0\nheight = 760.0\n"),
    );
    let app = start(setup);
    console(&app);
    assert_eq!(app.get(QUERY).text(), TITLES);
}

#[test]
fn on_a_phone_everything_is_reachable() {
    let app = start(setup());
    for (size, name) in [(PHONE, "phone"), (SMALLEST, "smallest")] {
        app.resize(size);
        console(&app);
        app.expect_on_screen(QUERY);
        app.expect_on_screen("sparql-run");
        assert!(app.find("sparql-hint").is_none(), "no key hints on a phone");
        app.click("sparql-run");
        wait_text(&app, "sparql-status", "1 row");
        app.expect_on_screen("sparql-status");
        app.expect_on_screen(&format!("sparql-link-{TEST_PAGE}"));
        picture(&app, &format!("knowledge-sparql-{name}.png"));
        app.key("Escape");
        wait_dialog(&app, None);
        app.gone(QUERY);
    }
}

#[test]
fn it_looks_right_in_light_and_dark() {
    for (name, scheme) in STYLES {
        let setup = setup().env("ADW_DEBUG_COLOR_SCHEME", scheme);
        for title in ["Athens", "Berlin", "Rome"] {
            page(&setup, title, "137\n");
        }
        let app = start(setup);
        console(&app);
        app.key("ctrl+Return");
        wait_text(&app, "sparql-status", "4 rows");
        picture(&app, &format!("knowledge-sparql-{name}.png"));
    }
}
