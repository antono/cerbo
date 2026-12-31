//! The Links tab: links to and from an object, and notes close in meaning.

mod common;

use cerbo_core::object::ObjectType;
use cerbruno_backend::index::similar;
use cerbruno_shell::{Event, icons};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::{
    go_to, hold_index, new_view, open, open_page, tab_key, take_index, target, until_open,
    wait_a_little, write,
};

const BUSY: &str = "are temporarily unavailable: another Cerbo process is using the index.";
const OFF: &str = "Semantic search is off for this vault. Enable it to compute embeddings and see \
                   notes close in meaning. The first time, this downloads the embedding model.";

/// The names of the entries of a list, in their order.
fn list(ui: &Ui, id: &str) -> Vec<String> {
    let key = |i: usize| format!("find-{id}-{i}");
    let shown = (0..).take_while(|i| ui.shows(&key(*i)));
    shown.map(|i| ui.look(&key(i)).label.unwrap()).collect()
}

fn link(title: &str, uuid: &str) -> String {
    format!("[{title}](cerbo:///{uuid})")
}

fn until_loaded(ui: &mut Ui) {
    for _ in 0..500 {
        if !ui.says("Loading") {
            return;
        }
        ui.frame(0.0);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the links did not load");
}

#[test]
fn the_tab_shows_links_both_ways_with_their_icons() {
    covers!("shell-94", "shell-97", "shell-178");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mixed = vault.mixed();
    let house = vault.page(
        "House",
        &format!("See {}.", link("Trip rule", mixed.memory)),
    );
    vault.page("Boiler", &format!("Of the {}.", link("House", &house)));
    let mut ui = open_page(&home, &vault, &house);
    until_loaded(&mut ui);
    for name in ["Backlinks", "Outgoing links", "Similar notes"] {
        assert!(ui.has("region", name) && ui.has("heading", name), "{name}");
    }
    assert_eq!(list(&ui, "to"), ["Boiler"]);
    assert_eq!(list(&ui, "from"), ["Trip rule"]);
    // What is not a note shows what it is.
    assert!(!ui.shows("find-to-0-icon"));
    assert!(ui.shows("find-from-0-icon"));
    let icon = ui.shell().objects().icon(mixed.memory);
    assert!(std::ptr::eq(icon, icons::of(ObjectType::Memory)));
    ui.click("button", "Trip rule");
    until_open(&mut ui, mixed.memory);
    until_loaded(&mut ui);
    assert_eq!(list(&ui, "to"), ["House"]);
    // A page alone.
    let alone = vault.page("Alone", "");
    go_to(&mut ui, &alone);
    until_loaded(&mut ui);
    assert!(ui.says("No pages link here."));
    assert!(ui.says("This page links to no pages."));
}

#[test]
fn the_index_is_asked_once_and_only_when_the_tab_shows() {
    covers!("shell-94");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let house = vault.page("House", "");
    let garden = vault.page("Garden", &link("House", &house));
    let mut ui = open_page(&home, &vault, &garden);
    tab_key(&mut ui, 3);
    // While another tab shows, nobody notices that the index is taken.
    let held = take_index_when_free(&mut ui);
    go_to(&mut ui, &house);
    ui.frame(3.0);
    wait_a_little(&mut ui);
    tab_key(&mut ui, 2);
    // This text is there until the first answer came.
    assert!(ui.says("Loading backlinks…"));
    assert!(ui.says("Loading outgoing links…"));
    ui.until_said(&format!("Backlinks {BUSY}"));
    assert!(ui.says(&format!("Outgoing links {BUSY}")));
    // The page is as good as ever.
    ui.click_key("around-text");
    write(&mut ui, "typed");
    assert_eq!(ui.shell().doc().unwrap().text(), "typed");
    // It asks again by itself.
    drop(held);
    ui.frame(2.0);
    ui.until_shown("button", "Garden");
    assert!(!ui.says("temporarily"));
    // Loaded once: coming back to the tab shows the lists at once.
    let _go_on = hold_index(&mut ui);
    tab_key(&mut ui, 3);
    ui.frame(3.0);
    tab_key(&mut ui, 2);
    assert_eq!(list(&ui, "to"), ["Garden"]);
}

/// The app itself reads the index after the start.
fn take_index_when_free(ui: &mut Ui) -> cerbo_core::semantic::SemanticIndex {
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let set = done.clone();
    ui.rt.update(move |s, _| {
        let free = move |_: &mut _, _: (), _: &mut _| {
            set.store(true, std::sync::atomic::Ordering::Relaxed);
        };
        s.spawn(cerbruno_shell::Lane::Index, |_| (), free);
    });
    ui.until("the index is free", |_| {
        done.load(std::sync::atomic::Ordering::Relaxed)
    });
    take_index(ui)
}

#[test]
fn a_failure_says_why() {
    covers!("shell-94");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let house = vault.page("House", "");
    let garden = vault.page("Garden", "");
    let mut ui = open_page(&home, &vault, &garden);
    tab_key(&mut ui, 3);
    drop(take_index_when_free(&mut ui));
    // A file where the index has its folder.
    let indexes = home.dirs().cache_dir.join("index");
    std::fs::remove_dir_all(&indexes).unwrap();
    std::fs::write(&indexes, "in the way").unwrap();
    go_to(&mut ui, &house);
    tab_key(&mut ui, 2);
    ui.until_said("Backlinks are unavailable: ");
    assert!(ui.says("Outgoing links are unavailable: "));
    assert!(ui.says("Similar notes are unavailable: "));
    ui.click_key("around-text");
    write(&mut ui, "typed");
    assert_eq!(ui.shell().doc().unwrap().text(), "typed");
}

#[test]
fn a_link_added_elsewhere_appears() {
    covers!("shell-95");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let house = vault.page("House", "");
    let boiler = vault.page("Boiler", "");
    let mut ui = open(&home, &vault);
    // The first build of the index still runs.
    let go_on = hold_index(&mut ui);
    go_to(&mut ui, &house);
    wait_a_little(&mut ui);
    assert!(ui.says("Loading backlinks…"));
    drop(go_on);
    ui.until_said("No pages link here.");
    vault.write(&boiler, &link("House", &house));
    ui.until_shown("button", "Boiler");
    assert_eq!(list(&ui, "to"), ["Boiler"]);
    // And goes away again.
    vault.write(&boiler, "Nothing.");
    ui.until_said("No pages link here.");
}

#[test]
fn an_entry_opens_the_object_and_a_view_shows_in_the_sidebar() {
    covers!("shell-96");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let library = vault.library();
    // Two pages of one name: the link knows which.
    let first = vault.page("Same", "one");
    let house = vault.page("House", &link("Library", library.database));
    let second = vault.page("Same", &link("House", &house));
    let mut ui = open_page(&home, &vault, &house);
    until_loaded(&mut ui);
    ui.click_key("find-to-0");
    until_open(&mut ui, &second);
    assert_ne!(target(&ui), Some(first.as_str()));
    assert!(ui.shell().can_go_back());
    go_to(&mut ui, &house);
    until_loaded(&mut ui);
    ui.click_key("find-from-0");
    until_open(&mut ui, library.database);
    assert!(ui.shows("around-data"));

    let view = view_with(&vault, "Winter", &house);
    go_to(&mut ui, &house);
    ui.until_shown("button", "View Winter");
    let at = list(&ui, "to").iter().position(|n| n == "View Winter");
    let key = format!("find-to-{}", at.unwrap());
    assert_eq!(ui.look(&key).help.as_deref(), Some("View: Winter"));
    assert!(ui.shows(&format!("{key}-icon")));
    ui.click_key(&key);
    let shown = |e: &Event| matches!(e, Event::ShowView(uuid) if *uuid == view);
    assert!(ui.heard().iter().any(shown));
    assert_eq!(target(&ui), Some(house.as_str()));
}

/// A view that shows one page.
fn view_with(vault: &TestVault, title: &str, page: &str) -> String {
    use cerbo_core::view::{ViewNode, view_update};
    let uuid = new_view(vault, title);
    let node = ViewNode::Object { uuid: page.into() };
    let none = |_: &str| Ok(Vec::new());
    view_update(vault.ctx(), &uuid, None, &[node], &none).unwrap();
    uuid
}

#[test]
fn similar_notes_are_offered_made_and_opened() {
    covers!("shell-102", "shell-103", "shell-105");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mixed = vault.mixed();
    let house = vault.page("House", "The boiler was serviced in May.");
    for i in 0..13 {
        vault.page(
            &format!("Boiler {i}"),
            &format!("The boiler number {i} was serviced."),
        );
    }
    let mut ui = open_page(&home, &vault, &house);
    until_loaded(&mut ui);
    ui.until_said(OFF);

    // Every step of making them has its words over a thin bar.
    let go_on = hold_index(&mut ui);
    ui.click("button", "Enable");
    assert!(ui.says("Starting…"));
    let bar = ui.look("find-embedding");
    assert_eq!((bar.rect[3], bar.role), (4.0, "progressbar"));
    drop(go_on);
    ui.until_shown("list", "Similar notes");
    assert!(!ui.shows("find-embedding"));

    let asked = {
        let vault = ui.shell().vault().unwrap().clone();
        similar(&vault, &house, 10).unwrap()
    };
    let line = |hit: &cerbo_core::semantic::SearchHit| {
        format!("{} {}%", hit.title, (hit.score * 100.0).round())
    };
    let shown = list(&ui, "similar");
    assert_eq!(shown, asked.iter().map(line).collect::<Vec<_>>());
    assert_eq!(shown.len(), 10);
    assert!(asked.windows(2).all(|two| two[0].score >= two[1].score));
    assert!(
        shown
            .iter()
            .all(|n| !n.starts_with("Library") && !n.starts_with("map.png"))
    );
    ui.click_key("find-similar-0");
    until_open(&mut ui, &asked[0].uuid);
    // What is no text has nothing to compare.
    go_to(&mut ui, mixed.ontology);
    until_loaded(&mut ui);
    assert!(ui.has("region", "Backlinks") && !ui.has("region", "Similar notes"));
}

#[test]
fn an_answer_for_a_page_that_was_left_is_dropped() {
    covers!("shell-102");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let house = vault.page("House", "The boiler was serviced in May.");
    let garden = vault.page("Garden", "Tomatoes grow near the boiler.");
    let mut ui = open_page(&home, &vault, &house);
    until_loaded(&mut ui);
    ui.click("button", "Enable");
    ui.until_shown("list", "Similar notes");
    assert!(list(&ui, "similar")[0].starts_with("Garden"));
    let go_on = hold_index(&mut ui);
    go_to(&mut ui, &garden);
    ui.frame(0.0);
    assert!(ui.says("Loading similar notes…"));
    go_to(&mut ui, &house);
    drop(go_on);
    ui.until_shown("list", "Similar notes");
    for _ in 0..50 {
        ui.frame(0.0);
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(list(&ui, "similar")[0].starts_with("Garden"));
    }
}

#[test]
fn a_page_alone_has_no_similar_notes() {
    covers!("shell-105");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let house = vault.page("House", "The boiler was serviced in May.");
    let mut ui = open_page(&home, &vault, &house);
    until_loaded(&mut ui);
    ui.until_shown("button", "Enable");
    ui.click("button", "Enable");
    ui.until_said("No similar notes yet.");
}

#[test]
fn a_missing_model_is_reported_with_a_retry() {
    covers!("shell-103");
    let env = [
        ("CERBO_TEST_MOCK_EMBEDDER", ""),
        ("CERBO_MODEL_DIR", "/nonexistent/model"),
    ];
    let home = TestHome::with_env(&env);
    let vault = home.vault("notes");
    let house = vault.page("House", "The boiler was serviced in May.");
    let mut ui = open_page(&home, &vault, &house);
    until_loaded(&mut ui);
    ui.until_shown("button", "Enable");
    ui.click("button", "Enable");
    ui.until_said("The embedding model is unavailable. ");
    let go_on = hold_index(&mut ui);
    ui.click("button", "Retry");
    assert!(ui.says("Starting…"));
    drop(go_on);
    ui.until_said("The embedding model is unavailable. ");
}

#[test]
fn a_busy_index_can_be_asked_again() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let house = vault.page("House", "The boiler was serviced in May.");
    let garden = vault.page("Garden", "Tomatoes grow near the boiler.");
    let mut ui = open_page(&home, &vault, &garden);
    until_loaded(&mut ui);
    let held = take_index_when_free(&mut ui);
    go_to(&mut ui, &house);
    ui.until_said(&format!("Similar notes {BUSY}"));
    drop(held);
    ui.click("button", "Retry");
    ui.until_said(OFF);
}

#[test]
fn typing_and_saving_go_on_while_notes_are_compared() {
    covers!("shell-104");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let house = vault.page("House", "");
    let mut ui = open_page(&home, &vault, &house);
    until_loaded(&mut ui);
    ui.until_shown("button", "Enable");
    // The work of the index does not end before the page is on disk.
    let go_on = hold_index(&mut ui);
    ui.click("button", "Enable");
    ui.click_key("around-text");
    write(&mut ui, "typed");
    assert_eq!(ui.shell().doc().unwrap().text(), "typed");
    assert!(ui.shows("find-embedding"));
    ui.until("the page is saved", |_| {
        vault.read(&house).contains("typed")
    });
    assert!(ui.says("Starting…"));
    drop(go_on);
    ui.until_said("No similar notes yet.");
}
