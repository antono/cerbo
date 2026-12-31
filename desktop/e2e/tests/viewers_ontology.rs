//! The ontology: its tree, its card, its schema, and adding a class.
mod viewers;

use cerbo_core::ontology;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::path::Path;
use viewers::*;

const KITCHEN: &str = "a7000137-0000-4000-8000-000000000001";
const PETS: &str = "a7000137-0000-4000-8000-000000000002";
const PIE: &str = "a7000137-0000-4000-8000-000000000003";

const SPACES: &str = "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
    @prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix schema: <https://schema.org/> .\n";
const OWNED: &str = "a schema:DefinedTermSet ;\n\tschema:name \"Kitchen\" ;\n\tcerbo:vaultOwned \"true\"";

fn prefix(vault: &Path, prefix: &str, namespace: &str, uuid: &str) {
    let toml = vault.join("cerbo.toml");
    let before = std::fs::read_to_string(&toml).unwrap();
    let more = format!("\n[prefixes.{prefix}]\nnamespace = \"{namespace}\"\nontology = \"{uuid}\"\n");
    std::fs::write(toml, before + &more).unwrap();
}

/// "Kitchen" is the vault's own, "Pets" is imported and in the old shape, with
/// its Turtle in the page. "Pie" is annotated as a soup.
fn fill(vault: &Path) {
    let kitchen = format!(
        "@prefix my: <cerbo:///{KITCHEN}#> .\n{SPACES}\
         my:Dish a rdfs:Class ; rdfs:label \"Dish\" ; rdfs:comment \"Something cooked to be eaten\" .\n\
         my:Soup a rdfs:Class ; rdfs:label \"Hot soup\" ; rdfs:subClassOf my:Dish .\n\
         my:Food a rdfs:Class ; rdfs:label \"Food\" .\n\
         my:Idea a rdfs:Class ; rdfs:label \"Idea\" ; rdfs:subClassOf schema:CreativeWork .\n\
         my:ingredient a owl:ObjectProperty ; rdfs:label \"ingredient\" ; rdfs:domain my:Dish ; rdfs:range my:Food .\n"
    );
    object(vault, KITCHEN, OWNED, &[("ontology.ttl", &kitchen)]);
    let pets = format!(
        "@prefix pet: <https://example.org/pets#> .\n{SPACES}\
         <https://example.org/pets> a owl:Ontology ; rdfs:comment \"Animals people keep\" .\n\
         pet:Animal a owl:Class ; rdfs:label \"Animal\" .\npet:Cat a owl:Class ; rdfs:subClassOf pet:Animal .\n\
         pet:Dog a owl:Class ; rdfs:subClassOf pet:Animal .\n"
    );
    let meta = "a schema:DefinedTermSet ;\n\tschema:name \"Pets\" ;\n\tschema:url <https://example.org/pets.ttl>";
    object(vault, PETS, meta, &[("page.md", &pets)]);
    let page = format!("# Pie\n\n[Pie]{{my:Soup}} for the winter.\n\nSee [Kitchen](cerbo:///{KITCHEN}).\n");
    let notes = format!(
        "@prefix schema: <https://schema.org/> .\n\
         <cerbo:///{PIE}> schema:mentions [ a <cerbo:///{KITCHEN}#Soup> ; schema:name \"Pie\" ] .\n"
    );
    let meta = "a schema:NoteDigitalDocument ;\n\tschema:name \"Pie\" ;\n\tcerbo:slug \"pie\"";
    object(vault, PIE, meta, &[("page.md", &page), ("annotations.ttl", &notes)]);
    prefix(vault, "my", &format!("cerbo:///{KITCHEN}#"), KITCHEN);
    prefix(vault, "pet", "https://example.org/pets#", PETS);
}

/// 160 classes, each under the one before.
fn large(vault: &Path) {
    let mut turtle = format!("@prefix my: <cerbo:///{KITCHEN}#> .\n{SPACES}my:C0 a rdfs:Class .\n");
    for n in 1..160 {
        turtle += &format!("my:C{n} a rdfs:Class ; rdfs:subClassOf my:C{} .\n", n - 1);
    }
    object(vault, KITCHEN, OWNED, &[("ontology.ttl", &turtle)]);
    prefix(vault, "my", &format!("cerbo:///{KITCHEN}#"), KITCHEN);
}

fn kitchen() -> App {
    let app = alone(fill, KITCHEN);
    app.get("ontology-class-my:Dish");
    app
}

/// What the widgets with this start of their name are called, top down.
fn named(app: &App, start: &str) -> Vec<String> {
    let mut found: Vec<Node> = app.tree().into_iter().filter(|n| n.visible() && n.name().starts_with(start)).collect();
    found.sort_by(|a, b| a.bounds()[1].total_cmp(&b.bounds()[1]));
    found.iter().map(|n| n.name()[start.len()..].to_owned()).collect()
}

fn classes(app: &App, expected: &[&str]) {
    app.wait(&format!("the classes {expected:?}"), || (named(app, "ontology-class-") == expected).then_some(()));
}

fn title(app: &App, text: &str) {
    app.wait(&format!("the card of {text}"), || {
        app.find("ontology-card-title").filter(|t| t.visible() && t.text() == text)
    });
}

fn schema(app: &App) {
    app.click("ontology-view-schema");
    app.wait("the graph", || (!named(app, "ontology-node-").is_empty()).then_some(()));
    app.settle();
}

fn is_selected(app: &App, node: &str) {
    app.wait(&format!("{node} to be selected"), || {
        app.find(&format!("ontology-node-{node}")).filter(|n| n.has_class("selected"))
    });
}

#[test]
fn an_imported_ontology_in_the_old_shape_is_read_only() {
    let app = alone(fill, PETS);
    classes(&app, &["pet:Animal", "pet:Animal>pet:Cat", "pet:Animal>pet:Dog"]);
    assert!(app.find("ontology-add-type").is_none());
    assert_eq!(app.get("ontology-meta").text(), "3 classes · 0 properties · from https://example.org/pets.ttl");
    assert_eq!(app.get("ontology-prefix").text(), "pet: https://example.org/pets#");
    assert_eq!(app.get("ontology-description").text(), "Animals people keep");
    app.get_text("Select a class or property to see it here.");
    app.click("ontology-class-pet:Animal>pet:Cat");
    title(&app, "pet:Cat");
    assert_eq!(app.get("ontology-card-kind").text(), "Class");
    app.get("ontology-link-pet:Animal");
    let moved = folder(&app).join("vault").join(PETS).join("ontology.ttl");
    assert!(moved.exists(), "the vault keeps its Turtle in a file of its own now");
}

#[test]
fn the_tree_nests_groups_counts_and_folds() {
    let app = kitchen();
    let all = ["my:Dish", "my:Dish>my:Soup", "my:Food", "schema:CreativeWork", "schema:CreativeWork>my:Idea"];
    classes(&app, &all);
    let count = app.wait("the count of pages", || app.find("ontology-usage-my:Soup").filter(Node::visible));
    assert_eq!((count.text(), &count.0["tooltip"]), ("1", &json!("Pages annotated with it")));
    assert!(app.find("ontology-usage-my:Dish").is_none());
    // Only a label that says more than the name is shown.
    shows(&app, "ontology-class-my:Dish>my:Soup", "Hot soup");
    app.get_text("Properties (1)");
    app.screenshot("ontology-tree.png");
    app.click("ontology-properties");
    app.gone("ontology-property-my:ingredient");
    app.click("ontology-properties");
    app.get("ontology-property-my:ingredient");

    app.click("ontology-twisty-my:Dish");
    classes(&app, &["my:Dish", "my:Food", "schema:CreativeWork", "schema:CreativeWork>my:Idea"]);
    app.click("ontology-class-my:Dish");
    app.key("Right");
    classes(&app, &all);
    app.key("Down");
    title(&app, "Hot soup");
    app.key("Up");
    app.key("Left");
    classes(&app, &["my:Dish", "my:Food", "schema:CreativeWork", "schema:CreativeWork>my:Idea"]);
}

#[test]
fn a_search_keeps_what_is_above() {
    let app = kitchen();
    app.click("ontology-search");
    focused(&app, "ontology-search");
    app.type_text("sou");
    classes(&app, &["my:Dish", "my:Dish>my:Soup"]);
    app.gone("ontology-property-my:ingredient");
    app.key("ctrl+a");
    app.type_text("ingr");
    app.get_text("No class matches.");
    app.get("ontology-property-my:ingredient");
    app.key("Escape");
    app.wait("the whole tree", || (named(&app, "ontology-class-").len() == 5).then_some(()));
}

#[test]
fn the_card_leads_on() {
    let app = kitchen();
    app.click("ontology-class-my:Dish");
    title(&app, "my:Dish");
    assert_eq!(app.get("ontology-card-comment").text(), "Something cooked to be eaten");
    assert_eq!(app.get("ontology-card-iri").text(), format!("cerbo:///{KITCHEN}#Dish"));
    shows(&app, "ontology-card-properties", "my:ingredient");
    app.get_text("No page of this vault is annotated with it.");
    app.screenshot("ontology-card.png");
    app.click("ontology-copy-iri");
    app.wait("the answer", || (app.get("ontology-copy-iri").text() == "Copied").then_some(()));
    app.wait("the button again", || (app.get("ontology-copy-iri").text() == "Copy IRI").then_some(()));

    app.click("ontology-link-my:Soup");
    title(&app, "Hot soup");
    app.wait("the page", || app.find(&format!("ontology-page-{PIE}")).filter(Node::visible));
    app.click("ontology-link-my:Dish");
    title(&app, "my:Dish");
    app.click("ontology-link-my:ingredient");
    title(&app, "my:ingredient");
    assert_eq!(app.get("ontology-card-kind").text(), "Property");
    app.get("ontology-card-domain");
    app.click("ontology-link-my:Food");
    title(&app, "my:Food");

    // A closed part of the tree opens for what a link leads to.
    app.click("ontology-class-schema:CreativeWork");
    title(&app, "schema:CreativeWork");
    assert_eq!(app.get("ontology-card-kind").text(), "Not in This Vocabulary");
    app.click("ontology-twisty-schema:CreativeWork");
    app.gone("ontology-class-schema:CreativeWork>my:Idea");
    app.click("ontology-link-my:Idea");
    title(&app, "my:Idea");
    app.get("ontology-class-schema:CreativeWork>my:Idea");
}

#[test]
fn the_schema_shows_the_same_selection() {
    let app = kitchen();
    app.click("ontology-class-my:Food");
    title(&app, "my:Food");
    schema(&app);
    let mut nodes = named(&app, "ontology-node-");
    nodes.sort();
    assert_eq!(nodes, ["my:Dish", "my:Food", "my:Idea", "my:Soup", "schema:CreativeWork"]);
    assert_eq!(named(&app, "ontology-edge-"), ["ingredient"]);
    assert_eq!(app.get("ontology-node-my:Soup").text(), "Soup");
    assert!(app.get("ontology-node-schema:CreativeWork").has_class("external"));
    is_selected(&app, "my:Food");
    let top = |name: &str| app.get(&format!("ontology-node-{name}")).bounds()[1];
    assert!(top("my:Soup") > top("my:Dish"), "a subclass stands below its parent");
    let wide = |name: &str| app.get(name).bounds()[2];
    assert!(wide("ontology-graph") > wide("ontology-card"), "the graph has most of the room");
    app.screenshot("ontology-schema.png");
    app.click("ontology-node-my:Soup");
    is_selected(&app, "my:Soup");
    title(&app, "Hot soup");
    app.click("ontology-view-tree");
    app.wait("the row to be selected", || {
        let inside = |n: &Node| n.0["path"].as_str().unwrap_or("").to_owned();
        let row = app.find("ontology-class-my:Dish>my:Soup")?;
        let path = inside(&row);
        app.tree().iter().any(|n| n.0["selected"] == true && path.starts_with(&inside(n))).then_some(())
    });
}

#[test]
fn the_schema_moves_and_zooms() {
    let app = kitchen();
    schema(&app);
    let node = |app: &App| app.get("ontology-node-my:Dish").bounds();
    let [x, y, w, h] = node(&app);
    let empty = {
        let [gx, gy, _, gh] = app.get("ontology-graph").bounds();
        (gx + 12.0, gy + gh - 12.0)
    };
    app.drag(empty, (empty.0 + 60.0, empty.1 - 40.0));
    app.wait("the schema to move", || {
        let now = node(&app);
        (near(now[0], x + 60.0, 2.0) && near(now[1], y - 40.0, 2.0)).then_some(())
    });
    app.click("ontology-zoom-in");
    app.wait("a larger schema", || near(node(&app)[2], w * 1.2, 2.0).then_some(()));
    app.click("ontology-zoom-out");
    app.click("ontology-zoom-fit");
    app.wait("all of it again", || {
        let now = node(&app);
        (near(now[0], x, 2.0) && near(now[1], y, 2.0) && near(now[3], h, 2.0)).then_some(())
    });
    let button = app.get("ontology-zoom-fit").bounds()[2];
    app.hold("ctrl", || app.wheel("ontology-node-my:Dish", -1));
    app.wait("a zoom with the wheel", || (node(&app)[2] > w + 1.0).then_some(()));
    assert_eq!(app.get("ontology-zoom-fit").bounds()[2], button, "not of the whole interface");
}

#[test]
fn a_large_vocabulary_starts_small() {
    let app = alone(large, KITCHEN);
    classes(&app, &["my:C0"]);
    schema(&app);
    // C1 is the first of those with the most edges.
    title(&app, "my:C1");
    let shown = |expected: &[&str]| {
        app.wait(&format!("the classes {expected:?}"), || {
            let mut nodes = named(&app, "ontology-node-");
            nodes.sort();
            (nodes == expected).then_some(())
        });
    };
    shown(&["my:C0", "my:C1", "my:C2", "my:C3"]);
    app.settle();
    app.click("ontology-node-my:C3");
    shown(&["my:C1", "my:C2", "my:C3", "my:C4", "my:C5"]);
    assert_eq!(app.get("ontology-schema-scope").text(), "Show All 160 Classes");
    app.screenshot("ontology-neighbourhood.png");
    app.click("ontology-schema-scope");
    app.wait("all classes", || (named(&app, "ontology-node-").len() > 20).then_some(()));
    assert_eq!(app.get("ontology-schema-scope").text(), "Show Neighbourhood");
    app.screenshot("ontology-large.png");
}

#[test]
fn a_class_is_added_under_the_selected_one() {
    let app = kitchen();
    app.click("ontology-class-my:Dish");
    title(&app, "my:Dish");
    app.click("ontology-add-type");
    focused(&app, "add-type-name");
    assert!(!app.get("add-type-submit").enabled());
    assert_eq!(app.get("add-type-parent-choose").text(), "my:Dish");
    app.type_text("two words");
    app.get_text("Use letters, digits, _ and -, starting with a letter.");
    assert!(!app.get("add-type-submit").enabled());
    app.screenshot("ontology-add.png");
    app.key("ctrl+a");
    app.type_text("Stew");
    app.click("add-type-comment");
    focused(&app, "add-type-comment");
    app.type_text("Cooked slowly");
    app.click("add-type-submit");
    app.gone("add-type-dialog");
    title(&app, "my:Stew");
    app.get("ontology-class-my:Dish>my:Stew");
    assert_eq!(app.get("ontology-card-comment").text(), "Cooked slowly");
    let data = ontology::read(&ctx(&app), KITCHEN).unwrap();
    let stew = data.vocabulary.classes.iter().find(|c| c.name == "my:Stew").unwrap();
    assert_eq!(stew.parents, [format!("cerbo:///{KITCHEN}#Dish")]);

    // The parent can be another one, or none.
    app.click("ontology-add-type");
    focused(&app, "add-type-name");
    app.type_text("Tool");
    app.click("add-type-parent-choose");
    focused(&app, "add-type-parent-search");
    app.click("add-type-parent-row-");
    app.wait("no parent", || (app.get("add-type-parent-choose").text() == "None").then_some(()));
    app.click("add-type-submit");
    title(&app, "my:Tool");
    app.get("ontology-class-my:Tool");
}

#[test]
fn a_vocabulary_that_cannot_be_read_says_so() {
    fn broken(vault: &Path) {
        object(vault, KITCHEN, OWNED, &[("ontology.ttl", "this is no Turtle")]);
        let imported = "a schema:DefinedTermSet ;\n\tschema:name \"Pets\"";
        object(vault, PETS, imported, &[("page.md", "this is no Turtle")]);
    }
    let app = alone(broken, PETS);
    app.wait("the warning", || {
        let starts = |n: &Node| n.text().starts_with("This ontology has no readable vocabulary.");
        app.find("ontology-warning").filter(|w| w.visible() && starts(w))
    });
    app.get_text("No classes.");
    app.screenshot("ontology-warning.png");
    app.probe("open", json!(KITCHEN));
    app.get("ontology-failure");
    app.get_text("Could Not Open the Ontology");
    app.screenshot("ontology-failure.png");
}

#[test]
fn a_page_opens_from_the_card_and_changes_show() {
    let app = whole(fill, KITCHEN);
    app.get("ontology-class-my:Dish");
    app.wait("the title", || app.window_title().starts_with("Kitchen — ").then_some(()));
    app.click("ontology-class-my:Food");
    title(&app, "my:Food");
    // Another program adds a class and takes away the selected one.
    let kitchen = folder(&app).join("vault").join(KITCHEN);
    let file = kitchen.join("ontology.ttl");
    let turtle = std::fs::read_to_string(&file).unwrap();
    let line = turtle.lines().find(|l| l.starts_with("my:Food")).unwrap();
    let other = turtle.replace(line, "my:Bread a rdfs:Class .").replace("rdfs:range my:Food", "rdfs:range my:Bread");
    std::fs::write(&file, other).unwrap();
    let meta = std::fs::read_to_string(kitchen.join("meta.ttl")).unwrap();
    std::fs::write(kitchen.join("meta.ttl"), meta.replace("\"Kitchen\"", "\"Cookery\"")).unwrap();
    app.get("ontology-class-my:Bread");
    app.get("ontology-card-none");
    app.get_text("Cookery");

    app.click("ontology-class-my:Dish>my:Soup");
    app.wait("the page", || app.find(&format!("ontology-page-{PIE}")).filter(Node::visible));
    app.click(&format!("ontology-page-{PIE}"));
    app.wait_state("open", &json!(PIE));
    app.gone("ontology-viewer");
}

#[test]
fn it_reads_well_in_the_dark() {
    let app = alone_with(Setup::new().vault().env("ADW_DEBUG_COLOR_SCHEME", "prefer-dark"), fill, KITCHEN);
    app.click("ontology-class-my:Dish");
    title(&app, "my:Dish");
    app.screenshot("ontology-dark.png");
    schema(&app);
    app.screenshot("ontology-schema-dark.png");
}

#[test]
fn on_a_phone_the_card_covers_the_view() {
    let app = whole(fill, KITCHEN);
    app.get("ontology-class-my:Dish");
    app.as_phone();
    for name in ["viewer-title", "ontology-view-tree", "ontology-view-schema", "ontology-add-type", "ontology-search"] {
        app.expect_on_screen(name);
    }
    app.screenshot("ontology-phone.png");
    app.click("ontology-class-my:Dish");
    title(&app, "my:Dish");
    app.gone("ontology-tree");
    app.expect_on_screen("ontology-card-back");
    app.screenshot("ontology-phone-card.png");
    app.click("ontology-card-back");
    app.get("ontology-tree");
    // The same class again: its card comes back.
    app.settle();
    app.click("ontology-class-my:Dish");
    app.expect_on_screen("ontology-card-back");
    app.click("ontology-card-back");
    app.get("ontology-tree");

    app.click("ontology-add-type");
    focused(&app, "add-type-name");
    app.expect_on_screen("add-type-cancel");
    app.expect_on_screen("add-type-submit");
    app.screenshot("ontology-phone-add.png");
    app.click("add-type-cancel");
    app.gone("add-type-dialog");

    schema(&app);
    app.expect_on_screen("ontology-zoom-fit");
    app.click("ontology-node-my:Food");
    title(&app, "my:Food");
    app.expect_on_screen("ontology-card-close");
    app.screenshot("ontology-phone-schema.png");
    app.click("ontology-card-close");
    app.gone("ontology-card-title");
    app.get("ontology-graph");
}
