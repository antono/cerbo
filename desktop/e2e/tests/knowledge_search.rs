//! The search window: objects, text of pages and commands.
mod knowledge;
use cerbo_core::search_history::ranked;
use cerbo_core::semantic::model::MODEL_DIM;
use cerbo_core::semantic::{Embedder, IndexOptions, SemanticError, refresh_embeddings};
use cerbo_core::{CerboContext, VaultContext};
use knowledge::*;
use std::os::unix::fs::PermissionsExt;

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
    let is_marked = |n: &Node| {
        // The page tree has a marked row too.
        let here = n.0["path"].as_str().is_some_and(|p| p.contains("/search-results/"));
        here && n.visible() && n.0["selected"] == true && n.0["type"] == "GtkListItemWidget"
    };
    // A row's title comes after the row, before the next one.
    let row = tree.iter().position(is_marked)?;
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
fn the_marked_row_is_always_in_view() {
    let setup = setup();
    for i in 1..=20 {
        page(&setup, &format!("Berlin {i:02}"), "137\n");
    }
    let app = start(setup);
    search(&app, "ctrl+p");
    app.type_text("berlin");
    wait_marked(&app, "Berlin 01");
    app.key("Up");
    // Fifteen are listed.
    wait_marked(&app, "Berlin 15");
    let in_view = |title: &str| {
        app.wait(&format!("{title} in view"), || {
            let list = app.find("search-results")?.bounds();
            let row = app.tree().into_iter().find(|n| n.name().starts_with("search-title-") && n.text() == title)?;
            let [_, y, _, h] = row.bounds();
            (y >= list[1] && y + h <= list[1] + list[3]).then_some(())
        });
    };
    in_view("Berlin 15");
    app.key("Down");
    wait_marked(&app, "Berlin 01");
    in_view("Berlin 01");
    // The window is no wider than a line one can read.
    assert!(app.get("search-results").bounds()[2] <= 600.0);
}

#[test]
fn a_click_opens_and_a_click_outside_or_escape_closes() {
    let setup = setup();
    let berlin = page(&setup, "Berlin trip", "137\n");
    let app = start(setup);
    app.wait_state("open", &json!(TEST_PAGE));
    search(&app, "ctrl+p");
    app.press_at(1, (20.0, 740.0));
    wait_dialog(&app, None);
    app.gone(FIELD);
    assert_eq!(app.state("open"), json!(TEST_PAGE));
    search(&app, "ctrl+p");
    app.key("Escape");
    wait_dialog(&app, None);
    app.gone(FIELD);
    assert_eq!(app.get("header-search").0["tooltip"], json!("Search Pages (Ctrl+P)"));
    app.click("header-search");
    wait_focus(&app, FIELD);
    app.click(&format!("search-row-{berlin}"));
    wait_open(&app, &berlin);
}

#[test]
fn the_focus_goes_back_where_it_was() {
    let app = start(setup());
    app.wait_state("open", &json!(TEST_PAGE));
    app.key("ctrl+e");
    wait_focus(&app, "page-editor-input");
    let wait_words = |words: &str| {
        app.wait(words, || app.state("text").as_str().is_some_and(|t| t.contains(words)).then_some(()));
    };
    app.type_text("137 before");
    wait_words("137 before");
    search(&app, "ctrl+p");
    app.key("Escape");
    wait_dialog(&app, None);
    app.gone(FIELD);
    app.type_text(" and after");
    wait_words("137 before and after");
}

#[test]
fn a_question_keeps_every_hotkey_away() {
    let setup = setup();
    let gone = page(&setup, "Gone", "137\n");
    cerbo_core::page::page_delete(&vault_ctx(setup.root(), &setup.vault_path()), gone).unwrap();
    let app = start(setup);
    app.click("trash-button");
    app.click("trash-empty");
    wait_dialog(&app, Some("empty-trash-dialog"));
    for key in ["ctrl+p", "ctrl+shift+p", "ctrl+f", "ctrl+shift+e"] {
        app.key(key);
        wait_dialog(&app, Some("empty-trash-dialog"));
    }
    app.key("Escape");
    wait_dialog(&app, None);
}

#[test]
fn over_another_dialog_only_the_commands_open() {
    let app = start(setup());
    app.key("ctrl+,");
    wait_dialog(&app, Some("preferences-dialog"));
    app.key("ctrl+p");
    wait_dialog(&app, Some("preferences-dialog"));
    search(&app, "ctrl+shift+p");
    app.gone("preferences-dialog");
}

#[test]
fn the_field_and_the_keys_below_follow_the_mode() {
    let app = start(setup());
    search(&app, "ctrl+p");
    let hints = |expected: &[&str]| {
        app.wait(&format!("the hints {expected:?}"), || {
            let shown: Vec<_> = texts_in(&app, "search-hints")
                .into_iter()
                .filter(|t| t.starts_with("to ") || t.starts_with("for "))
                .collect();
            (shown == expected).then_some(())
        });
    };
    app.get_text("Search pages, databases, files…");
    hints(&["to navigate", "to open", "to create", "for text", "for commands", "to close"]);
    app.type_text("?");
    hints(&["to navigate", "to open", "for commands", "to close"]);
    app.key("BackSpace");
    app.type_text(">");
    hints(&["to navigate", "to run", "to close"]);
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
    app.wait("the history on disk", || std::fs::read_to_string(&file).is_ok_and(|t| t.contains(&beta)).then_some(()));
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
    // What the system would open a file with.
    let bin = setup.root().join("bin");
    std::fs::create_dir(&bin).unwrap();
    std::fs::write(bin.join("xdg-open"), "#!/bin/sh\necho \"$1\" >> \"$0.log\"\n").unwrap();
    std::fs::set_permissions(bin.join("xdg-open"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let app = start(setup.env("PATH", path));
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
    // What Cerbo has no viewer for opens in the system's program.
    search(&app, "ctrl+p");
    app.type_text("library-list");
    app.get(&format!("search-row-{list}"));
    app.key("Return");
    wait_dialog(&app, None);
    app.wait("the system's program", || {
        std::fs::read_to_string(bin.join("xdg-open.log")).is_ok_and(|t| t.contains(&list)).then_some(())
    });
    assert_eq!(app.state("open"), json!(paper));
}

#[test]
fn only_what_was_opened_from_the_search_is_history_and_often_comes_first() {
    let setup = setup();
    let alpha = page(&setup, "Alpha", "137\n");
    let beta = page(&setup, "Beta", "137\n");
    let gamma = page(&setup, "Gamma", "137\n");
    // A broken history is no history.
    let file = setup.root().join(format!("cache/cerbo/{VAULT_ID}/search-history.toml"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "137 = [[[").unwrap();
    let app = start(setup);
    app.click(&format!("tree-row-{gamma}"));
    app.wait_state("open", &json!(gamma));
    search(&app, "ctrl+p");
    wait_titles(&app, &["Alpha", "Beta", "Gamma", "Index"]);
    app.key("Escape");
    app.gone(FIELD);
    for (title, uuid) in [("beta", &beta), ("alpha", &alpha), ("beta", &beta), ("alpha", &alpha), ("beta", &beta)] {
        search(&app, "ctrl+p");
        app.type_text(title);
        app.get(&format!("search-row-{uuid}"));
        app.key("Return");
        wait_open(&app, uuid);
        app.gone(FIELD);
    }
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64;
    app.wait("five visits on disk", || {
        let kept: Vec<_> = ranked(&file, now).into_iter().map(|r| (r.uuid, r.rank)).collect();
        (kept == [(beta.clone(), 300), (alpha.clone(), 200)]).then_some(())
    });
    search(&app, "ctrl+p");
    wait_titles(&app, &["Beta", "Alpha", "Gamma", "Index"]);
    wait_marked(&app, "Beta");
    // It belongs to this computer, not to the vault.
    assert!(!app.vault().join("search-history.toml").exists());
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
fn text_of_pages_shows_words_in_bold_and_says_when_only_words_were_used() {
    let setup = setup();
    memory(&setup, "Boiler rules", "Never touch the boiler.\n");
    let shelf = database(&setup, "Boiler parts");
    let house = page(&setup, "House", "# House\n\n## Heating\n\nThe Boiler was serviced for 137 euro.\n");
    let app = start(setup);
    search(&app, "ctrl+f");
    assert_eq!(field_text(&app), "?");
    app.type_text("boiler");
    let snippet = format!("search-snippet-{house}");
    app.wait("the snippet", || app.find(&snippet).filter(|n| n.text().contains("Boiler was serviced")));
    // Neither the memory nor the database is a page.
    assert_eq!(titles(&app), ["House"]);
    assert!(app.find(&format!("search-row-{shelf}")).is_none());
    // The vault has no embeddings: only words were used, and it says so.
    assert!(app.get("search-text-note").text().starts_with("Search by meaning is off for this vault"));
    app.get("search-enable-meaning");
    picture(&app, "knowledge-search-text.png");

    app.key("ctrl+a");
    app.type_text("?zzz137");
    app.get_text("No page says “zzz137”");
    assert!(app.find("search-create").is_none());
    app.key("ctrl+Return");
    app.settle();
    wait_dialog(&app, Some("search-dialog"));
    assert_eq!(app.state("objects"), json!(4));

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
fn with_embeddings_a_hit_names_its_section() {
    let setup = setup();
    // Only a long page is searched by its sections.
    let text = format!(
        "# House\n\n## Heating\n\n{}\n\n## Garden\n\n{}\n",
        "The boiler was serviced for 137 euro. ".repeat(40),
        "Roses grow along the old wall. ".repeat(40)
    );
    let house = page(&setup, "House", &text);
    let app = start(setup);
    show_links(&app);
    enable_meaning(&app);
    search(&app, "ctrl+f");
    app.type_text("boiler serviced");
    let section = format!("search-section-{house}");
    app.wait("the section", || app.find(&section).filter(|n| n.text().contains("Heating")));
    app.wait("no note", || app.find("search-text-note").is_none().then_some(()));
    picture(&app, "knowledge-search-section.png");
}

#[test]
fn a_model_that_was_not_downloaded_is_never_downloaded_by_a_search() {
    let setup = setup();
    page(&setup, "House", "The boiler was serviced for 137 euro.\n");
    // Another program made the embeddings with the real model's width.
    let vault = VaultContext {
        vault_path: setup.vault_path(),
        global: CerboContext {
            config_dir: setup.root().join("config/cerbo"),
            cache_dir: setup.root().join("cache/cerbo"),
        },
    };
    refresh_embeddings(&vault, &mut Flat, IndexOptions::default()).unwrap();
    let models = setup.root().join("cache/cerbo/models");
    let app = start(setup.env("CERBO_TEST_MOCK_EMBEDDER", "").env("CERBO_MODEL_DIR", ""));
    search(&app, "ctrl+f");
    app.type_text("boiler");
    wait_titles(&app, &["House"]);
    let note = app.get("search-text-note");
    assert!(note.text().contains("it is not downloaded yet"), "{}", note.text());
    assert!(!models.exists());
}

/// The same vector for every text.
struct Flat;

impl Embedder for Flat {
    fn dim(&self) -> usize {
        MODEL_DIM
    }

    fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, SemanticError> {
        let even = 1.0 / (MODEL_DIM as f32).sqrt();
        Ok(texts.iter().map(|_| vec![even; MODEL_DIM]).collect())
    }
}

#[test]
fn search_by_meaning_is_turned_on_from_the_search() {
    let setup = setup();
    page(&setup, "House", "The boiler was serviced for 137 euro.\n");
    let app = start(setup);
    search(&app, "ctrl+f");
    app.type_text("boiler");
    wait_titles(&app, &["House"]);
    app.click("search-enable-meaning");
    app.gone("search-text-note");
    assert!(app.find("search-enable-meaning").is_none());
    app.wait("the hit", || titles(&app).contains(&"House".to_owned()).then_some(()));
    // The keys still go to the field, and to the window.
    wait_focus(&app, FIELD);
    app.key("Escape");
    wait_dialog(&app, None);
}

#[test]
fn a_busy_index_is_waited_for_and_named() {
    let setup = setup();
    page(&setup, "House", "The boiler was serviced for 137 euro.\n");
    let app = start(setup);
    search(&app, "ctrl+f");
    app.type_text("boiler");
    wait_titles(&app, &["House"]);
    let index = hold_index(app.root(), &app.vault());
    app.type_text(" serviced");
    app.get("search-text-busy");
    assert_eq!(titles(&app), ["House"], "the last hits stay");
    wait_long_text(&app, "search-text-note", "Search failed: The index is busy");
    assert_eq!(titles(&app), ["House"], "the last hits stay");
    app.gone("search-text-busy");
    picture(&app, "knowledge-search-busy.png");
    drop(index);
    app.key("BackSpace");
    app.wait("the answer", || {
        app.find("search-text-note").is_some_and(|n| n.text().starts_with("Search by meaning is off")).then_some(())
    });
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
