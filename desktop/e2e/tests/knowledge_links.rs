//! The Links tab: backlinks, outgoing links and similar notes.
mod knowledge;
use knowledge::*;

const OFF: &str = "Semantic search is off for this vault.";

fn link(title: &str, uuid: &str) -> String {
    format!("[{title}](cerbo:///{uuid})")
}

fn start(setup: Setup) -> App {
    let app = setup.start();
    ready(&app);
    app.wait_state("open", &json!(TEST_PAGE));
    app
}

fn open(app: &App, uuid: &str) {
    app.click(&format!("tree-row-{uuid}"));
    app.wait_state("open", &json!(uuid));
}

fn wait_list(app: &App, name: &str, expected: &[&str]) {
    app.wait(&format!("{expected:?} in {name}"), || (texts_in(app, name) == expected).then_some(()));
}

fn tooltip(app: &App, name: &str) -> String {
    app.get(name).0["tooltip"].as_str().unwrap_or_default().to_owned()
}

fn asked(app: &App) -> [u64; 3] {
    let asked = app.probe("knowledge.requests", Value::Null);
    ["backlinks", "outgoing", "similar"].map(|kind| asked[kind].as_u64().unwrap())
}

#[test]
fn both_directions_are_listed_and_open_what_they_name() {
    for (style, scheme) in STYLES {
        let setup = setup().env("ADW_DEBUG_COLOR_SCHEME", scheme);
        let rome = page(&setup, "Rome", "137\n");
        let home = link("home", TEST_PAGE);
        // Two links to one page are one entry.
        let berlin = page(&setup, "Berlin", &format!("{home} and {home}, then {}\n", link("Rome", &rome)));
        page(&setup, "Athens", &format!("{home}\n"));
        let app = start(setup);
        show_links(&app);
        let titles: Vec<String> = texts_in(&app, "area-knowledge-links")
            .into_iter()
            .filter(|t| ["Backlinks", "Outgoing Links", "Similar Notes"].contains(&t.as_str()))
            .collect();
        assert_eq!(titles, ["Backlinks", "Outgoing Links", "Similar Notes"]);
        wait_list(&app, "backlinks-list", &["Athens", "Berlin"]);
        wait_text(&app, "outgoing-message", "This page links to no pages.");
        assert_eq!(tooltip(&app, &format!("backlink-{berlin}")), "Berlin");
        picture(&app, &format!("knowledge-links-{style}.png"));

        app.click(&format!("backlink-{berlin}"));
        app.wait_state("open", &json!(berlin));
        wait_list(&app, "outgoing-list", &["Index", "Rome"]);
        wait_text(&app, "backlinks-message", "No pages link here.");
        app.click(&format!("outgoing-{rome}"));
        app.wait_state("open", &json!(rome));
        wait_list(&app, "backlinks-list", &["Berlin"]);
    }
}

#[test]
fn a_view_is_shown_and_the_page_stays() {
    let setup = setup();
    let listed = page(&setup, "Listed", "137\n");
    let shelf = view(&setup, "Shelf", &[&listed]);
    let app = start(setup);
    show_links(&app);
    // A page that no view lists has none among its backlinks.
    wait_text(&app, "backlinks-message", "No pages link here.");
    open(&app, &listed);
    wait_list(&app, "backlinks-list", &["Shelf"]);
    let entry = format!("backlink-{shelf}");
    assert_eq!(tooltip(&app, &entry), "View: Shelf");
    app.click(&entry);
    app.wait_state("activeView", &json!(shelf));
    assert_eq!(app.state("open"), json!(listed));
    let settings = app.root().join("config/cerbo/ui.toml");
    app.wait("the view to be saved", || {
        std::fs::read_to_string(&settings).is_ok_and(|t| t.contains(&shelf)).then_some(())
    });
}

#[test]
fn every_kind_of_object_opens_from_a_link_and_has_links_itself() {
    let setup = setup();
    let library = database(&setup, "Library");
    let rules = memory(&setup, "Rules", &format!("Look at {} first.\n", link("Index", TEST_PAGE)));
    let books = page(&setup, "Books", &format!("All of them are in the {}.\n", link("library", &library)));
    let app = start(setup);
    show_links(&app);
    wait_list(&app, "backlinks-list", &["Rules"]);
    picture(&app, "knowledge-links-memory.png");
    app.click(&format!("backlink-{rules}"));
    app.wait_state("open", &json!(rules));
    wait_list(&app, "outgoing-list", &["Index"]);

    open(&app, &books);
    app.click(&format!("outgoing-{library}"));
    app.wait_state("open", &json!(library));
    app.wait_state("mainView", &json!("database"));
    // A database has links but no text to compare.
    wait_list(&app, "backlinks-list", &["Books"]);
    app.gone("similar-section");
    app.click(&format!("backlink-{books}"));
    app.wait_state("open", &json!(books));
    app.get("similar-section");
}

#[test]
fn a_hidden_tab_asks_nothing_and_a_shown_one_once_for_each_page() {
    let setup = setup();
    let berlin = page(&setup, "Berlin", &link("home", TEST_PAGE));
    let rome = page(&setup, "Rome", &link("home", TEST_PAGE));
    let app = start(setup);
    open(&app, &berlin);
    open(&app, &rome);
    assert_eq!(asked(&app), [0; 3], "the panel is hidden");
    app.key("ctrl+alt+3");
    app.wait_state("panel", &json!("outline"));
    open(&app, &berlin);
    assert_eq!(asked(&app), [0; 3], "another tab is shown");

    show_links(&app);
    wait_list(&app, "outgoing-list", &["Index"]);
    let first = asked(&app);
    open(&app, &rome);
    wait_text(&app, "backlinks-message", "No pages link here.");
    let once_more = first.map(|n| n + 1);
    assert_eq!(asked(&app), once_more);
    // A page that another program makes is no reason to ask again.
    let objects = app.state("objects").as_u64().unwrap();
    add_page(app.root(), &app.vault(), "From outside", None, "137\n");
    app.wait_state("objects", &json!(objects + 1));
    assert_eq!(asked(&app), once_more);

    // The hotkey of the shown tab hides the panel.
    app.key("ctrl+alt+2");
    app.wait_state("rightShown", &json!(false));
    open(&app, &berlin);
    assert_eq!(asked(&app), once_more);
}

#[test]
fn links_made_outside_are_there_the_next_time_the_tab_is_shown() {
    let app = start(setup());
    show_links(&app);
    wait_text(&app, "backlinks-message", "No pages link here.");
    let berlin = add_page(app.root(), &app.vault(), "Berlin", None, &link("home", TEST_PAGE));
    let entry = format!("backlink-{berlin}");
    // The index follows a moment after the file.
    app.wait("the new backlink", || {
        app.key("ctrl+alt+3");
        app.wait_state("panel", &json!("outline"));
        app.key("ctrl+alt+2");
        app.wait_state("panel", &json!("links"));
        app.find(&entry)
    });
}

#[test]
fn the_place_in_the_list_is_kept_while_another_tab_is_shown() {
    let setup = setup();
    for i in 1..=40 {
        page(&setup, &format!("Page {i:02}"), &link("home", TEST_PAGE));
    }
    let app = start(setup);
    show_links(&app);
    app.wait("the backlinks", || (texts_in(&app, "backlinks-list").len() == 40).then_some(()));
    let place =
        || app.probe("scroll.place", json!({ "widget": "area-knowledge-links" }))["value"].as_f64().unwrap_or(-1.0);
    app.wheel("area-knowledge-links", 5);
    let at = app.wait("the list to stand still", || {
        let before = place();
        app.settle();
        (before > 0.0 && place() == before).then_some(before)
    });
    app.key("ctrl+alt+3");
    app.wait_state("panel", &json!("outline"));
    app.gone("backlinks-section");
    app.key("ctrl+alt+2");
    app.get("backlinks-section");
    app.settle();
    assert_eq!(place(), at);
}

#[test]
fn similar_notes_are_turned_on_here_and_listed_with_how_similar_they_are() {
    let setup = setup();
    let berlin = page(&setup, "Berlin", "A city with museums and trains.\n");
    let rome = page(&setup, "Rome", "A city with museums and trains.\n");
    let app = start(setup);
    open(&app, &rome);
    show_links(&app);
    wait_long_text(&app, "similar-message", OFF);
    assert_eq!(app.get("similar-enable").text(), "Enable");
    picture(&app, "knowledge-similar-off.png");
    // While the index is in use the work waits, and says so.
    let index = hold_index(app.root(), &app.vault());
    app.click("similar-enable");
    wait_text(&app, "similar-step", "Starting…");
    app.get("similar-progress");
    app.gone("similar-enable");
    // It goes on when another page is opened, and that page's list comes.
    open(&app, &berlin);
    app.get("similar-progress");
    app.screenshot("knowledge-similar-progress.png");
    drop(index);
    let row = format!("similar-{rome}");
    wait_long("the similar note", || app.find(&row));
    app.gone("similar-progress");
    let texts = texts_in(&app, &row);
    let [title, score] = texts.as_slice() else { panic!("a title and a score: {texts:?}") };
    assert_eq!(title, "Rome");
    let percent: u32 = score.strip_suffix('%').and_then(|n| n.parse().ok()).expect("a percentage");
    assert!((1..=100).contains(&percent), "{score}");
    assert_eq!(tooltip(&app, &row), format!("Rome ({score} similar)"));
    // The best one is first, and the page itself is not in the list.
    assert_eq!(texts_in(&app, "similar-list")[0], "Rome");
    assert!(app.find(&format!("similar-{berlin}")).is_none());
    picture(&app, "knowledge-similar-list.png");
    app.click(&row);
    app.wait_state("open", &json!(rome));
    app.get(&format!("similar-{berlin}"));
}

#[test]
fn a_page_alone_has_no_similar_notes() {
    let app = start(setup());
    show_links(&app);
    enable_meaning(&app);
    wait_text(&app, "similar-message", "No similar notes yet.");
}

#[test]
fn a_model_that_does_not_load_can_be_tried_again() {
    let setup = setup().env("CERBO_TEST_MOCK_EMBEDDER", "").env("CERBO_MODEL_DIR", "/nonexistent/model-137");
    let app = start(setup);
    show_links(&app);
    app.click("similar-enable");
    let why = wait_long_text(&app, "similar-message", "The embedding model is unavailable. ");
    assert!(why.contains("model-137"), "{why}");
    assert_eq!(app.get("similar-retry").text(), "Retry");
    // It is the whole work again: it waits for the index as the first time.
    let index = hold_index(app.root(), &app.vault());
    app.click("similar-retry");
    wait_text(&app, "similar-step", "Starting…");
    drop(index);
    wait_long_text(&app, "similar-message", "The embedding model is unavailable. ");
}

#[test]
fn a_busy_index_is_named_everywhere_and_the_lists_come_by_themselves() {
    let setup = setup();
    let berlin = page(&setup, "Berlin", &link("home", TEST_PAGE));
    let index = hold_index(setup.root(), &setup.vault_path());
    let app = start(setup);
    show_links(&app);
    wait_text(&app, "backlinks-message", "Loading backlinks…");
    wait_text(&app, "outgoing-message", "Loading outgoing links…");
    wait_text(&app, "similar-message", "Loading similar notes…");
    for (name, what) in [("backlinks", "Backlinks"), ("outgoing", "Outgoing links"), ("similar", "Similar notes")] {
        let text = format!("{what} are temporarily unavailable: another Cerbo process is using the index.");
        wait_long_text(&app, &format!("{name}-message"), &text);
    }
    assert_eq!(app.get("similar-retry").text(), "Retry");
    app.click("similar-retry");
    wait_text(&app, "similar-message", "Loading similar notes…");
    picture(&app, "knowledge-links-busy.png");

    app.key("ctrl+shift+e");
    wait_focus(&app, "sparql-query");
    app.key("ctrl+Return");
    wait_text(&app, "sparql-run", "Running…");
    assert!(!app.get("sparql-run").enabled());
    wait_long_text(&app, "sparql-error", "The index is busy: another Cerbo process is using it.");
    app.key("Escape");
    wait_dialog(&app, None);

    drop(index);
    wait_long("the backlink", || app.find(&format!("backlink-{berlin}")));
    wait_text(&app, "outgoing-message", "This page links to no pages.");
    wait_long_text(&app, "similar-message", OFF);
}

#[test]
fn on_a_phone_the_links_cover_the_page_until_one_is_chosen() {
    let setup = setup();
    let title = "A very long title that does not fit in one line of a small phone at all, 137";
    let berlin = page(&setup, title, &link("home", TEST_PAGE));
    let app = start(setup);
    for (size, name) in [(PHONE, "phone"), (SMALLEST, "smallest")] {
        app.resize(size);
        app.click("header-right-panel");
        // It is the tab that is shown first.
        app.wait_state("panel", &json!("links"));
        let entry = format!("backlink-{berlin}");
        app.expect_on_screen(&entry);
        picture(&app, &format!("knowledge-links-{name}.png"));
        app.click(&entry);
        app.wait_state("open", &json!(berlin));
        app.wait_state("rightShown", &json!(false));
        // While it slides out, a press beside it only closes it.
        app.gone("right-panel");
        app.key("alt+Left");
        app.wait_state("open", &json!(TEST_PAGE));
    }
}
