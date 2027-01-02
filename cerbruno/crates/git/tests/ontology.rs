//! The viewer of an ontology.

mod common;

use cerbruno_git::PLUGIN;
use cerbruno_shell::{Event, How, Target};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::{in_reach, settle, tap_and_type, typed, until, until_said};

const LIST: &str = "ontology-list";
/// The page that mentions a soup.
const PIE: &str = "a7000137-0000-4000-8000-000000000003";
const NAME: &str = "ontology-type-name";

fn open(home: &TestHome, vault: &TestVault, ontology: &str) -> Ui {
    let mut ui = Ui::open(home, vault, &[&PLUGIN]);
    show(&mut ui, ontology);
    ui
}

fn show(ui: &mut Ui, object: &str) {
    let there = object.to_owned();
    ui.until("the object", |s| s.objects().entry(&there).is_some());
    let target = Target::object(object);
    ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    ui.frame(0.0);
}

/// The open ontology of the vault's kitchen, with the pages that use it.
fn kitchen(home: &TestHome) -> (TestVault, Ui, &'static str) {
    let vault = home.vault("notes");
    let made = vault.ontologies();
    let mut ui = open(home, &vault, made.kitchen);
    until_said(&mut ui, "Properties (1)");
    (vault, ui, made.kitchen)
}

fn iri(ontology: &str, name: &str) -> String {
    format!("cerbo:///{ontology}#{name}")
}

/// The names in the list, from the top.
fn listed(ui: &Ui) -> Vec<String> {
    let list = ui.look(LIST).path;
    let elements = ui.rt.elements().into_iter();
    elements
        .filter(|e| !e.exiting && e.key.as_deref() == Some("term") && e.path.starts_with(&list))
        .filter_map(|e| e.label)
        .collect()
}

/// The names of the buttons in a part of the card, such as "Subclasses".
fn part(ui: &Ui, name: &str) -> Option<Vec<String>> {
    // The card that was there before still fades out.
    let elements = ui.rt.elements().into_iter();
    let elements: Vec<_> = elements.filter(|e| !e.exiting).collect();
    let group = elements
        .iter()
        .find(|e| e.role == "group" && e.label.as_deref() == Some(name))?;
    let inside = elements
        .iter()
        .filter(|e| e.role == "button" && e.path.starts_with(&group.path));
    Some(inside.filter_map(|e| e.label.clone()).collect())
}

/// The key of the line of a class: the IRIs from the root down.
fn line(ontology: &str, path: &[&str]) -> String {
    let path = path.iter().map(|name| match name.split_once("://") {
        Some(_) => format!("ext:{name}"),
        None => iri(ontology, name),
    });
    format!("class-{}", path.collect::<Vec<_>>().join(">"))
}

/// Press Expand or Collapse in a line.
fn turn(ui: &mut Ui, line: &str) {
    let path = ui.look(line).path;
    let elements = ui.rt.elements().into_iter();
    let mut marks = elements
        .filter(|e| !e.exiting && e.key.as_deref() == Some("mark") && e.path.starts_with(&path));
    let mark = marks.next().expect("something is below it");
    let [x, y, w, h] = mark.visible;
    ui.click_at(x + w / 2.0, y + h / 2.0);
    ui.frame(0.0);
}

fn article(ui: &Ui) -> Option<String> {
    let elements = ui.rt.elements().into_iter();
    elements
        .filter(|e| e.role == "article" && !e.exiting)
        .find_map(|e| e.label)
}

#[test]
fn an_ontology_says_what_it_is() {
    covers!("viewers-57");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let made = vault.ontologies();
    let mut ui = open(&home, &vault, made.pets);
    until_said(&mut ui, "from https://example.org/pets.ttl");
    assert_eq!(ui.look("object-title").label.as_deref(), Some("Pets"));
    assert!(ui.says("pet:"));
    assert!(ui.says("https://example.org/pets#"));
    assert!(ui.says("3 classes · 0 properties"));
    assert!(ui.says("Animals people keep"));
    // It was imported, so the vault adds nothing to it.
    assert!(!ui.has("button", "Add type"));
    assert_eq!(listed(&ui), ["pet:Animal", "pet:Cat", "pet:Dog"]);

    show(&mut ui, made.kitchen);
    until_said(&mut ui, "4 classes · 1 property");
    assert!(ui.says("my:") && ui.says(&format!("cerbo:///{}#", made.kitchen)));
    assert!(ui.has("button", "Add type"));

    // Another program changes the file.
    let file = vault.object(made.kitchen).join("ontology.ttl");
    let text = std::fs::read_to_string(&file).unwrap();
    let more = "my:Pan a rdfs:Class .\n";
    std::fs::write(&file, format!("{text}{more}")).unwrap();
    until_said(&mut ui, "5 classes · 1 property");
}

#[test]
fn an_ontology_without_a_vocabulary_says_why() {
    covers!("viewers-57");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let empty = "a7000137-0000-4000-8000-000000000009";
    let meta = "a schema:DefinedTermSet ;\n\tschema:name \"Old\"";
    vault.write_object(empty, meta, &[("page.md", b"not a vocabulary <<<\n")]);
    let mut ui = open(&home, &vault, empty);
    until_said(
        &mut ui,
        "This ontology has no readable vocabulary. Its page.md could not be read",
    );
    assert!(ui.says("0 classes · 0 properties"));
    assert!(ui.says("No classes."));
}

#[test]
fn an_unreadable_ontology_shows_the_error() {
    covers!("viewers-57");
    let home = TestHome::new();
    let (vault, mut ui, kitchen) = kitchen(&home);
    show(&mut ui, PIE);
    std::fs::write(vault.object(kitchen).join("ontology.ttl"), "<<<").unwrap();
    ui.rt.update(|s, _| s.reload_objects());
    show(&mut ui, kitchen);
    until(&mut ui, "the error", |ui| common::alert(ui).is_some());
    assert!(!ui.says("Classes"));
}

const WORK: &str = "https://schema.org/CreativeWork";

#[test]
fn classes_stand_below_their_parents() {
    covers!("viewers-58");
    let home = TestHome::new();
    let (_vault, mut ui, id) = kitchen(&home);
    let all = [
        "my:Dish",
        "my:Soup",
        "my:Food",
        "schema:CreativeWork",
        "my:Idea",
        "my:ingredient",
    ];
    assert_eq!(listed(&ui), all);
    let left = |ui: &Ui, path: &[&str]| {
        let row = ui.look(&line(id, path)).path;
        let elements = ui.rt.elements();
        let term = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("term") && e.path.starts_with(&row));
        term.unwrap().visible[0]
    };
    assert!(left(&ui, &["Dish", "Soup"]) > left(&ui, &["Dish"]));
    assert_eq!(left(&ui, &["Food"]), left(&ui, &["Dish"]));

    turn(&mut ui, &line(id, &["Dish"]));
    assert!(!listed(&ui).contains(&"my:Soup".to_owned()));
    turn(&mut ui, &line(id, &["Dish"]));
    assert_eq!(listed(&ui), all);
    ui.click("button", "Properties (1)");
    assert!(!listed(&ui).contains(&"my:ingredient".to_owned()));
    assert!(ui.says("Properties (1)"));

    // A page has a soup in it.
    let count = |ui: &Ui| {
        let row = ui.look(&line(id, &["Dish", "Soup"])).path;
        let elements = ui.rt.elements().into_iter();
        let mut inside = elements.filter(|e| e.path.starts_with(&row));
        inside.any(|e| e.help.as_deref() == Some("Pages annotated with it"))
    };
    until(&mut ui, "the count", count);
}

#[test]
fn a_large_vocabulary_starts_closed() {
    covers!("viewers-58");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let made = vault.ontologies();
    let mut text = String::from(
        "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n@prefix a: <https://example.org/a#> .\n\
         a:Top a rdfs:Class .\n",
    );
    for i in 0..150 {
        text +=
            &format!("a:C{i} a rdfs:Class ; rdfs:label \"Number {i}\" ; rdfs:subClassOf a:Top .\n");
    }
    std::fs::write(vault.object(made.kitchen).join("ontology.ttl"), text).unwrap();
    let mut ui = open(&home, &vault, made.kitchen);
    until_said(&mut ui, "151 classes · 0 properties");
    assert_eq!(listed(&ui).len(), 1);
    ui.type_text("ontology-search", "number 137");
    assert_eq!(listed(&ui).len(), 2);
    assert!(ui.says("Number 137"));
}

#[test]
fn a_card_shows_what_is_around_a_term() {
    covers!("viewers-59");
    let home = TestHome::new();
    let (_vault, mut ui, id) = kitchen(&home);
    assert!(ui.says("Select a class or property to see it here."));
    ui.click_key(&line(id, &["Dish"]));
    assert_eq!(article(&ui).as_deref(), Some("my:Dish"));
    assert!(ui.says("Class") && ui.has("heading", "Dish"));
    assert!(ui.says("Something cooked to be eaten"));
    assert_eq!(part(&ui, "Subclasses").unwrap(), ["my:Soup"]);
    assert_eq!(
        part(&ui, "Properties").unwrap(),
        ["my:ingredient", "my:Food"]
    );
    assert_eq!(part(&ui, "Parents"), None);
    assert!(ui.says("No page of this vault is annotated with it."));

    ui.click("button", "Copy IRI");
    ui.frame(0.0);
    assert_eq!(ui.copied(), iri(id, "Dish"));
    assert!(ui.says("Copied"));
    for _ in 0..16 {
        ui.frame(0.1);
    }
    assert!(!ui.says("Copied"));

    // A term of the card is selected in the tree, and shown there.
    turn(&mut ui, &line(id, &["Dish"]));
    let inside = |ui: &mut Ui, name: &str| {
        ui.click_key(name);
        settle(ui);
    };
    inside(&mut ui, &iri(id, "Soup"));
    assert_eq!(article(&ui).as_deref(), Some("my:Soup"));
    assert!(listed(&ui).contains(&"my:Soup".to_owned()));
    assert_eq!(part(&ui, "Parents").unwrap(), ["my:Dish"]);

    ui.click_key(&format!("property-{}", iri(id, "ingredient")));
    assert!(ui.says("Property"));
    assert_eq!(part(&ui, "Domain").unwrap(), ["my:Dish"]);
    assert_eq!(part(&ui, "Range").unwrap(), ["my:Food"]);
    assert_eq!(part(&ui, "Pages using it"), None);

    ui.click_key(&line(id, &["Food"]));
    ui.click_key(&line(id, &[WORK]));
    assert!(ui.says("Not in this vocabulary"));
    assert_eq!(part(&ui, "Subclasses").unwrap(), ["my:Idea"]);
}

#[test]
fn a_card_leads_to_the_pages_that_use_a_class() {
    covers!("viewers-59");
    let home = TestHome::new();
    let (_vault, mut ui, id) = kitchen(&home);
    ui.click_key(&line(id, &["Dish", "Soup"]));
    until(&mut ui, "the page", |ui| {
        part(ui, "Pages using it").is_some_and(|pages| pages == ["Pie"])
    });
    ui.click_key(&format!("ontology-page-{PIE}"));
    ui.until("the page", |s| s.target().uuid() == Some(PIE));
}

#[test]
fn the_view_ends_with_the_window() {
    let home = TestHome::new();
    let (_vault, mut ui, _) = kitchen(&home);
    ui.resize(1100.0, 400.0);
    ui.frame(0.3);
    let [_, y, _, height] = ui.look("ontology").rect;
    assert!(y > 0.0, "the title is above it");
    assert!((y + height - 400.0).abs() < 1.0, "{y} + {height}");
}

#[test]
fn a_narrow_window_shows_the_card_alone() {
    covers!("viewers-59");
    let home = TestHome::new();
    let (_vault, mut ui, id) = kitchen(&home);
    ui.resize(375.0, 700.0);
    settle(&mut ui);
    assert!(ui.shows(LIST) && !ui.says("Select a class or property"));
    ui.click_key(&line(id, &["Dish"]));
    assert_eq!(article(&ui).as_deref(), Some("my:Dish"));
    assert!(!ui.shows(LIST));
    ui.click("button", "Back");
    ui.frame(0.0);
    assert!(ui.shows(LIST) && article(&ui).is_none());
    // The button is only an icon here.
    assert!(ui.has("button", "Add type"));
}

#[test]
fn the_panels_leave_the_list_room_beside_the_card() {
    let home = TestHome::new();
    let (_vault, mut ui, id) = kitchen(&home);
    let dish = line(id, &["Dish"]);
    // The page tree stays beside the viewer in such a window.
    ui.resize(760.0, 700.0);
    settle(&mut ui);
    assert!(ui.shows(LIST) && !ui.says("Select a class or property"));
    assert!(ui.look(LIST).rect[2] > 400.0, "{:?}", ui.look(LIST).rect);
    ui.click_key(&dish);
    assert_eq!(article(&ui).as_deref(), Some("my:Dish"));
    assert!(!ui.shows(LIST));
    ui.click("button", "Back");
    settle(&mut ui);

    // And so does the panel on the right in this one.
    ui.resize(1020.0, 700.0);
    ui.rt.update(|s, _| s.show_tab(Some("history")));
    settle(&mut ui);
    ui.click_key(&dish);
    assert!(!ui.shows(LIST));
    ui.rt.update(|s, _| s.show_tab(None));
    settle(&mut ui);
    assert!(ui.shows(LIST) && article(&ui).is_some(), "side by side");
    assert!(ui.look(LIST).rect[2] >= 200.0, "{:?}", ui.look(LIST).rect);
}

#[test]
fn a_search_finds_classes_and_properties() {
    covers!("viewers-60");
    let home = TestHome::new();
    let (_vault, mut ui, id) = kitchen(&home);
    turn(&mut ui, &line(id, &["Dish"]));
    ui.type_text("ontology-search", "SOU");
    // It is found below its closed parent.
    assert_eq!(listed(&ui), ["my:Dish", "my:Soup"]);
    assert!(ui.says("Properties (0)"));
    ui.click("button", "Clear search");
    ui.frame(0.0);
    assert_eq!(typed(&ui, "ontology-search"), "");
    assert_eq!(listed(&ui).len(), 5, "Dish is still closed");
    ui.type_text("ontology-search", "ingred");
    assert!(ui.says("No class matches."));
    assert_eq!(listed(&ui), ["my:ingredient"]);
}

/// Open the dialog and wait until it takes clicks.
fn add_type(ui: &mut Ui) {
    ui.click("button", "Add type");
    settle(ui);
    assert!(ui.has("dialog", "Add type"));
}

#[test]
fn a_type_is_added_below_the_selected_class() {
    covers!("viewers-61");
    let home = TestHome::new();
    let (vault, mut ui, id) = kitchen(&home);
    ui.click_key(&line(id, &["Dish"]));
    turn(&mut ui, &line(id, &["Dish"]));
    add_type(&mut ui);
    assert!(ui.look("ontology-type-add").disabled);
    assert!(!ui.says("name must not be empty"));
    // The selected class is the parent.
    let parent = ui.look("ontology-type-parent-trigger").path;
    let elements = ui.rt.elements().into_iter();
    let mut inside = elements.filter(|e| e.path.starts_with(&parent));
    assert!(inside.any(|e| e.text.as_deref() == Some("my:Dish")));

    ui.type_text(NAME, "1");
    assert!(ui.says("use letters, digits, _ and -, starting with a letter"));
    assert!(ui.look("ontology-type-add").disabled);
    ui.keys("backspace");
    ui.type_text(NAME, "Stew");
    ui.type_text("ontology-type-label", "A stew");
    ui.type_text("ontology-type-comment", "Cooked for long");
    ui.click_key("ontology-type-add");
    until(&mut ui, "the card", |ui| {
        article(ui).as_deref() == Some("my:Stew")
    });
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());
    assert!(ui.has("heading", "A stew") && ui.says("Cooked for long"));
    assert_eq!(part(&ui, "Parents").unwrap(), ["my:Dish"]);
    assert_eq!(
        listed(&ui)[..3],
        ["my:Dish", "my:Soup", "my:Stew"],
        "it is revealed"
    );
    let file = vault.object(id).join("ontology.ttl");
    let text = std::fs::read_to_string(file).unwrap();
    assert!(
        text.contains("Stew") && text.contains("Cooked for long"),
        "{text}"
    );
}

#[test]
fn a_type_waits_until_git_is_done() {
    let home = TestHome::new();
    let (vault, mut ui, id) = kitchen(&home);
    let file = vault.object(id).join("ontology.ttl");
    let before = std::fs::read_to_string(&file).unwrap();
    let hold = ui.rt.state.hold_saves("test");
    add_type(&mut ui);
    ui.type_text(NAME, "Pan");
    ui.click_key("ontology-type-add");
    // Even when something else closes the dialog meanwhile, it is not lost.
    ui.rt.update(|s, tx| s.close_dialogs(tx));
    for _ in 0..30 {
        ui.frame(0.1);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    drop(hold);
    until(&mut ui, "the class", |ui| {
        listed(ui).contains(&"my:Pan".to_owned())
    });
    assert_ne!(std::fs::read_to_string(&file).unwrap(), before);
    let written = |e: &Event| matches!(e, Event::VaultWritten);
    assert!(ui.heard().iter().any(written), "git looks again");
}

#[test]
fn a_refused_type_stays_in_the_dialog() {
    covers!("viewers-61");
    let home = TestHome::new();
    let (vault, mut ui, id) = kitchen(&home);
    let file = vault.object(id).join("ontology.ttl");
    let before = std::fs::read_to_string(&file).unwrap();
    add_type(&mut ui);
    ui.type_text(NAME, "Soup");
    ui.keys("enter");
    until_said(&mut ui, "Soup is already a type of this vocabulary");
    assert!(ui.has("dialog", "Add type"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    ui.keys("escape");
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());

    // Without a selection it has no parent, and one can be chosen.
    add_type(&mut ui);
    ui.type_text(NAME, "Pan");
    ui.click_key("ontology-type-parent-trigger");
    settle(&mut ui);
    let [x, _, width, _] = ui.look("ontology-type-parent-trigger").rect;
    let [list_x, _, list_width, _] = ui.look("ontology-type-parent-content").rect;
    assert!(
        (list_x - x).abs() < 0.5 && (list_width - width).abs() < 0.5,
        "the list is as wide as its field: {list_x} {list_width}, not {x} {width}"
    );
    ui.click("option", "my:Food");
    settle(&mut ui);
    ui.click_key("ontology-type-add");
    until(&mut ui, "the card", |ui| {
        article(ui).as_deref() == Some("my:Pan")
    });
    assert_eq!(part(&ui, "Parents").unwrap(), ["my:Food"]);
}

#[test]
fn a_finger_finds_its_way_in_an_ontology() {
    let home = TestHome::new();
    let (_vault, mut ui, id) = kitchen(&home);
    let dish = line(id, &["Dish"]);
    ui.phone();
    settle(&mut ui);
    ui.fits_fingers("the tree");
    // The list counts with the height the rows have.
    let top = |ui: &Ui, path: &[&str]| ui.look(&line(id, path)).rect[1];
    assert_eq!(top(&ui, &["Dish", "Soup"]) - top(&ui, &["Dish"]), 44.0);

    ui.tap("button", "Collapse");
    settle(&mut ui);
    assert!(!listed(&ui).contains(&"my:Soup".to_owned()));
    ui.tap_key(&dish);
    settle(&mut ui);
    assert_eq!(article(&ui).as_deref(), Some("my:Dish"));
    ui.fits_fingers("the card");
    ui.tap("button", "Back");
    settle(&mut ui);
    tap_and_type(&mut ui, "ontology-search", "soup");
    settle(&mut ui);
    ui.fits_fingers("the search");
    ui.tap("button", "Clear search");
    settle(&mut ui);

    ui.tap("button", "Add type");
    settle(&mut ui);
    ui.fits_fingers("the dialog");
    in_reach(&ui, "ontology-type-cancel", 640.0);
    tap_and_type(&mut ui, NAME, "Stew");
    ui.tap_key("ontology-type-parent-trigger");
    settle(&mut ui);
    ui.fits_fingers("the parents");
    ui.tap("option", "my:Food");
    settle(&mut ui);
    ui.tap_key("ontology-type-add");
    until(&mut ui, "the card", |ui| {
        article(ui).as_deref() == Some("my:Stew")
    });
    assert_eq!(part(&ui, "Parents").unwrap(), ["my:Food"]);
}
