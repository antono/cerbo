//! The search window: objects, text of pages and commands.
mod knowledge;
use knowledge::*;

const FIELD: &str = "search-input";

fn start(setup: Setup) -> App {
    let app = setup.start();
    ready(&app);
    app
}

/// Open the window with a hotkey.
fn search(app: &App, key: &str) {
    app.key(key);
    wait_dialog(app, Some("search-dialog"));
    wait_focus(app, FIELD);
}

fn titles(app: &App) -> Vec<String> {
    column(app, "search-title-")
}

fn wait_titles(app: &App, expected: &[&str]) {
    app.wait(&format!("the rows {expected:?}"), || (titles(app) == expected).then_some(()));
}

fn field_text(app: &App) -> String {
    app.get(FIELD).text().to_owned()
}

/// The title of the row that Enter takes.
fn marked(app: &App) -> Option<String> {
    let tree = app.tree();
    // A row's title comes after the row, before the next one.
    let row = tree.iter().position(|n| n.visible() && n.0["selected"] == true && n.0["type"] == "GtkListItemWidget")?;
    let title = tree[row..].iter().find(|n| n.name().starts_with("search-title-"))?;
    Some(title.text().to_owned())
}

fn wait_marked(app: &App, title: &str) {
    app.wait(&format!("the mark on {title}"), || (marked(app).as_deref() == Some(title)).then_some(()));
}

fn wait_open(app: &App, uuid: &str) {
    wait_dialog(app, None);
    app.wait_state("open", &json!(uuid));
}

#[test]
fn it_opens_empty_with_every_object_and_finds_by_title() {
    let setup = setup();
    page(&setup, "Berlin trip", "137\n");
    page(&setup, "Boiler", "137\n");
    let app = start(setup);
    search(&app, "ctrl+p");
    wait_titles(&app, &["Berlin trip", "Boiler", "Index"]);
    wait_marked(&app, "Berlin trip");
    assert_eq!(field_text(&app), "");
    app.type_text("BOI");
    wait_titles(&app, &["Boiler"]);
    // A second press does nothing: the hotkey is not one for dialogs.
    app.key("ctrl+p");
    wait_dialog(&app, Some("search-dialog"));
    assert_eq!(field_text(&app), "BOI");
}

#[test]
fn arrows_go_round_and_enter_opens() {
    let setup = setup();
    let berlin = page(&setup, "Berlin trip", "137\n");
    page(&setup, "Boiler", "137\n");
    let app = start(setup);
    search(&app, "ctrl+p");
    wait_marked(&app, "Berlin trip");
    app.key("Down");
    wait_marked(&app, "Boiler");
    app.key("Up");
    app.key("Up");
    wait_marked(&app, "Index");
    assert!(has_focus(&app, FIELD));
    app.key("Down");
    wait_marked(&app, "Berlin trip");
    app.key("Return");
    wait_open(&app, &berlin);
}

#[test]
fn a_click_opens_and_a_click_outside_or_escape_closes() {
    let app = start(setup());
    search(&app, "ctrl+p");
    app.press_at(1, (20.0, 740.0));
    wait_dialog(&app, None);
    app.gone(FIELD);
    assert_eq!(app.state("open"), Value::Null);
    search(&app, "ctrl+p");
    app.key("Escape");
    wait_dialog(&app, None);
    app.gone(FIELD);
    app.click("header-search");
    wait_focus(&app, FIELD);
    app.click(&format!("search-row-{TEST_PAGE}"));
    wait_open(&app, TEST_PAGE);
}

#[test]
fn a_page_is_made_from_the_typed_title_but_never_twice() {
    let app = start(setup());
    search(&app, "ctrl+p");
    app.type_text(" Search Omega ");
    app.get_text("Nothing found matching “Search Omega”");
    picture(&app, "knowledge-search-nothing.png");
    app.click("search-create");
    wait_dialog(&app, None);
    app.wait("the new page", || app.state("open").is_string().then_some(()));
    let made = app.state("open");
    app.wait_state("mode", &json!("Write"));
    app.wait_state("objects", &json!(2));

    // Ctrl+Enter opens the page of that title, in any case.
    search(&app, "ctrl+p");
    app.type_text("index");
    app.key("ctrl+Return");
    wait_open(&app, TEST_PAGE);
    assert_eq!(app.state("objects"), json!(2));

    // Ctrl+Enter makes one also when there are results.
    search(&app, "ctrl+p");
    app.type_text("Search");
    wait_titles(&app, &["Search Omega"]);
    app.key("ctrl+Return");
    wait_dialog(&app, None);
    app.wait_state("objects", &json!(3));
    app.wait("the page", || (app.state("open") != json!(TEST_PAGE)).then_some(()));
    assert_ne!(app.state("open"), made);
}

#[test]
fn a_failed_create_says_so_and_keeps_the_title() {
    let app = start(setup());
    search(&app, "ctrl+p");
    app.type_text("Omega");
    app.get("search-create");
    let objects = app.vault().join("vault");
    std::fs::rename(&objects, app.vault().join("vault-away")).unwrap();
    std::fs::write(&objects, "in the way").unwrap();
    app.key("Return");
    let note = app.get("search-text-note");
    assert!(note.text().starts_with("Could not create the page: "), "{}", note.text());
    assert_eq!(field_text(&app), "Omega");
}

#[test]
fn a_better_match_comes_first_and_yo_is_ye() {
    let setup = setup();
    page(&setup, "A note on Berlin", "137\n");
    page(&setup, "Berlin", "137\n");
    page(&setup, "Oberlin", "137\n");
    page(&setup, "Ёлка", "137\n");
    let app = start(setup);
    search(&app, "ctrl+p");
    app.type_text("berlin");
    wait_titles(&app, &["Berlin", "A note on Berlin", "Oberlin"]);
    app.key("ctrl+a");
    app.type_text("елк");
    wait_titles(&app, &["Ёлка"]);
}

#[test]
fn the_history_comes_first_until_it_is_cleared() {
    let setup = setup();
    page(&setup, "Alpha", "137\n");
    let beta = page(&setup, "Beta", "137\n");
    let app = start(setup);
    search(&app, "ctrl+p");
    wait_titles(&app, &["Alpha", "Beta", "Index"]);
    app.type_text("beta");
    wait_titles(&app, &["Beta"]);
    app.key("Return");
    wait_open(&app, &beta);
    let file = app.root().join(format!("cache/cerbo/{VAULT_ID}/search-history.toml"));
    app.wait("the history on disk", || {
        std::fs::read_to_string(&file).is_ok_and(|t| t.contains(&beta)).then_some(())
    });
    search(&app, "ctrl+p");
    wait_titles(&app, &["Beta", "Alpha", "Index"]);
    wait_marked(&app, "Beta");
    // The empty text search lists the visited pages too.
    app.type_text("?");
    wait_titles(&app, &["Beta"]);
    app.key("BackSpace");
    app.type_text(">clear search");
    app.get_text("Clear Search History");
    app.key("Return");
    wait_dialog(&app, None);
    app.get_text("Search history cleared");
    search(&app, "ctrl+p");
    wait_titles(&app, &["Alpha", "Beta", "Index"]);
    app.type_text("?");
    app.get_text("Type to search the text of pages");
}

#[test]
fn every_type_is_found_and_named() {
    let setup = setup();
    let library = database(&setup, "Library");
    let ctx = vault_ctx(setup.root(), &setup.vault_path());
    let canvas = cerbo_core::canvas::canvas_create(&ctx, "Library map", None).unwrap();
    let ontology = cerbo_core::ontology::create(&ctx, "lib", Some("Library words")).unwrap();
    let ontology = ontology["uuid"].as_str().unwrap().to_owned();
    let remembered = memory(&setup, "Library rules", "Return books after 137 days.\n");
    let shelf = view(&setup, "Library shelf", &[TEST_PAGE]);
    let cover = attachment(&setup, "library-cover.png", b"not really a picture");
    let paper = attachment(&setup, "library-paper.pdf", b"%PDF-1.4");
    let list = attachment(&setup, "library-list.docx", b"137");
    let app = start(setup);
    search(&app, "ctrl+p");
    app.type_text("libr");
    for (uuid, name) in [
        (&library, "Database"),
        (&canvas, "Canvas"),
        (&ontology, "Ontology"),
        (&remembered, "Agent memory"),
        (&shelf, "View"),
        (&cover, "Image"),
        (&paper, "PDF"),
        (&list, "File"),
    ] {
        wait_text(&app, &format!("search-type-{uuid}"), name);
    }
    picture(&app, "knowledge-search-types.png");

    // Each opens where it belongs.
    app.click(&format!("search-row-{library}"));
    wait_open(&app, &library);
    app.wait_state("mainView", &json!("database"));
    for (title, uuid, shown) in [
        ("Library words", &ontology, "ontology"),
        ("Library map", &canvas, "canvas"),
        ("Library rules", &remembered, "preview"),
        ("library-cover", &cover, "image"),
        ("library-paper", &paper, "pdf"),
    ] {
        search(&app, "ctrl+p");
        app.type_text(title);
        app.get(&format!("search-row-{uuid}"));
        app.key("Return");
        wait_open(&app, uuid);
        app.wait_state("mainView", &json!(shown));
    }
    // A view is chosen in the sidebar; what is open stays.
    search(&app, "ctrl+p");
    app.type_text("Library shelf");
    app.get(&format!("search-row-{shelf}"));
    app.key("Return");
    wait_dialog(&app, None);
    app.wait_state("activeView", &json!(shelf));
    assert_eq!(app.state("open"), json!(paper));
}

#[test]
fn an_object_made_by_another_program_appears() {
    let app = start(setup());
    search(&app, "ctrl+p");
    wait_titles(&app, &["Index"]);
    add_page(app.root(), &app.vault(), "From outside", None, "137\n");
    wait_titles(&app, &["From outside", "Index"]);
}

#[test]
fn text_of_pages_shows_section_and_words_in_bold() {
    let setup = setup();
    let house = page(&setup, "House", "# House\n\n## Heating\n\nThe Boiler was serviced for 137 euro.\n");
    let app = start(setup);
    search(&app, "ctrl+f");
    assert_eq!(field_text(&app), "?");
    app.type_text("boiler");
    let snippet = format!("search-snippet-{house}");
    app.wait("the snippet", || app.find(&snippet).filter(|n| n.text().contains("Boiler was serviced")));
    assert!(app.get(&format!("search-section-{house}")).text().contains("Heating"));
    // The vault has no embeddings: only words were used, and it says so.
    assert!(!app.get("search-text-note").text().is_empty());
    picture(&app, "knowledge-search-text.png");

    app.key("ctrl+a");
    app.type_text("?zzz137");
    app.get_text("No page says “zzz137”");
    assert!(app.find("search-create").is_none());
    app.key("ctrl+Return");
    app.settle();
    wait_dialog(&app, Some("search-dialog"));
    assert_eq!(app.state("objects"), json!(2));

    // An exact text, in quotes.
    app.key("ctrl+a");
    app.type_text("?\"serviced boiler\"");
    app.get_text("No page says “\"serviced boiler\"”");
    app.key("ctrl+a");
    app.type_text("?\"was serviced\"");
    app.get(&snippet);
    app.key("Return");
    wait_open(&app, &house);
}

#[test]
fn the_buttons_change_what_is_searched_and_keep_the_text() {
    let app = start(setup());
    search(&app, "ctrl+p");
    app.type_text("137");
    for (button, text) in [("Commands", ">137"), ("Text", "?137"), ("Objects", "137")] {
        app.click_text(button);
        app.wait(text, || (field_text(&app) == text).then_some(()));
        wait_focus(&app, FIELD);
    }
    // The caret is after the text, and nothing is selected.
    app.click_text("Commands");
    app.type_text("8");
    app.wait("the text", || (field_text(&app) == ">1378").then_some(()));
    app.get_text("No commands match “1378”");
}

#[test]
fn commands_open_with_their_prefix_and_close_with_the_same_key() {
    let app = start(setup());
    search(&app, "ctrl+shift+p");
    assert_eq!(field_text(&app), ">");
    app.type_text("sparql");
    wait_titles(&app, &["SPARQL Console"]);
    wait_text(&app, "search-hotkey-sparql.console", "Ctrl+Shift+E");
    app.key("ctrl+shift+p");
    wait_dialog(&app, None);
    app.gone(FIELD);

    search(&app, "ctrl+shift+p");
    app.key("BackSpace");
    wait_titles(&app, &["Index"]);
    app.type_text(">search pages");
    app.get("search-row-search.pages");
    app.key("Return");
    // The window stays and searches objects.
    wait_titles(&app, &["Index"]);
    assert_eq!(field_text(&app), "");
    wait_focus(&app, FIELD);
}

#[test]
fn a_command_runs_after_the_window_closed_and_is_first_next_time() {
    let app = start(setup());
    search(&app, "ctrl+shift+p");
    let listed = titles(&app);
    assert!(!listed.iter().any(|t| t == "Go Back"), "nowhere to go back to: {listed:?}");
    app.type_text("sparql");
    wait_titles(&app, &["SPARQL Console"]);
    app.key("Return");
    wait_dialog(&app, Some("sparql-dialog"));
    wait_focus(&app, "sparql-query");
    // Over another dialog: that one closes.
    search(&app, "ctrl+shift+p");
    app.gone("sparql-query");
    app.wait("the last command first", || {
        (titles(&app).first().map(String::as_str) == Some("SPARQL Console")).then_some(())
    });
}

#[test]
fn the_primary_menu_opens_the_commands() {
    let app = start(setup());
    app.click("primary-menu");
    app.click_text("Show All Commands");
    wait_dialog(&app, Some("search-dialog"));
    wait_focus(&app, FIELD);
    assert_eq!(field_text(&app), ">");
}

#[test]
fn keys_do_not_reach_the_page_below() {
    let app = start(setup());
    search(&app, "ctrl+p");
    app.type_text("index");
    app.key("Return");
    wait_open(&app, TEST_PAGE);
    let before = app.state("mode");
    search(&app, "ctrl+p");
    app.type_text("x137");
    app.key("ctrl+e");
    app.key("ctrl+z");
    app.key("Escape");
    wait_dialog(&app, None);
    assert_eq!(app.state("mode"), before);
    assert_eq!(app.state("unsaved"), json!(false));
}

#[test]
fn the_hotkey_works_on_a_layout_without_latin_letters() {
    let app = start(setup());
    app.relabel_key('p', 'з');
    app.key("ctrl+з");
    wait_dialog(&app, Some("search-dialog"));
}

#[test]
fn on_a_phone_everything_is_reachable() {
    let setup = setup();
    page(&setup, "A very long title that does not fit in one line of a small phone at all, 137", "137\n");
    let app = start(setup);
    for (size, name) in [(PHONE, "phone"), (SMALLEST, "smallest")] {
        app.resize(size);
        search(&app, "ctrl+p");
        for widget in ["search-modes", FIELD, &format!("search-row-{TEST_PAGE}")] {
            app.expect_on_screen(widget);
        }
        assert!(app.find("search-hints").is_none(), "no key hints on a phone");
        picture(&app, &format!("knowledge-search-{name}.png"));
        app.type_text("Omega");
        app.expect_on_screen("search-create");
        picture(&app, &format!("knowledge-search-create-{name}.png"));
        app.key("Escape");
        wait_dialog(&app, None);
        app.gone(FIELD);
    }
    app.as_phone();
    search(&app, "ctrl+shift+p");
    picture(&app, "knowledge-commands-phone.png");
}

#[test]
fn it_looks_right_in_light_and_dark() {
    for (name, scheme) in STYLES {
        let setup = setup().env("ADW_DEBUG_COLOR_SCHEME", scheme);
        page(&setup, "Berlin trip", "# Berlin\n\n## Hotel\n\nThe boiler of the hotel was broken for 137 minutes.\n");
        database(&setup, "Library");
        let app = start(setup);
        search(&app, "ctrl+p");
        picture(&app, &format!("knowledge-search-{name}.png"));
        app.type_text("?boiler");
        app.wait("a snippet", || (!column(&app, "search-snippet-").is_empty()).then_some(()));
        picture(&app, &format!("knowledge-text-{name}.png"));
        app.key("ctrl+a");
        app.type_text(">");
        picture(&app, &format!("knowledge-commands-{name}.png"));
    }
}
