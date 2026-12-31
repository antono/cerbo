//! Canvas and database in the whole program: made from the menu, found by the
//! search, with their tabs on the right, and what goes wrong with them.
mod preview_files;
mod viewers;

use cerbo_core::object::{ObjectType, object_list};
use cerbo_gtk_e2e::*;
use preview_files::{middle, opened_outside, with_opener};
use serde_json::{Value, json};
use std::path::Path;
use viewers::*;

const CANVAS: &str = "ee000137-0000-4000-8000-000000000001";
const LIBRARY: &str = "ee000137-0000-4000-8000-000000000002";
const READING: &str = "ee000137-0000-4000-8000-000000000003";
const BROKEN: &str = "ee000137-0000-4000-8000-000000000004";
const KITCHEN: &str = "ee000137-0000-4000-8000-000000000005";

fn fill(vault: &Path) {
    let board = r##"{
"nodes": [
{"id":"t1","type":"text","x":0,"y":0,"width":250,"height":60,"text":"[Web](https://example.org/137)","color":"#aa3355","owner":"another program"},
{"id":"l1","type":"link","x":0,"y":120,"width":250,"height":80,"url":"https://example.org/card"},
{"id":"f1","type":"file","x":0,"y":260,"width":250,"height":80,"file":"notes/elsewhere.md"}
],
"edges": [],
"zoomed": 137
}
"##;
    object(vault, CANVAS, "a cerbo:Canvas ;\n\tschema:name \"Board\"", &[("canvas.json", board)]);
    object(vault, BROKEN, "a cerbo:Canvas ;\n\tschema:name \"Broken\"", &[("canvas.json", "{ no board")]);
    let schema = "[[table]]\nname = \"books\"\n[[table.column]]\nname = \"id\"\n[[table.column]]\nname = \"title\"\n";
    let files = [("schema.toml", schema), ("tables/books.csv", "id,title\nb1,Solaris\n")];
    object(vault, LIBRARY, "a schema:Dataset ;\n\tschema:name \"Library\"", &files);
    let kitchen = format!(
        "@prefix my: <cerbo:///{KITCHEN}#> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\nmy:Dish a rdfs:Class .\n"
    );
    let meta = "a schema:DefinedTermSet ;\n\tschema:name \"Kitchen\" ;\n\tcerbo:vaultOwned \"true\"";
    object(vault, KITCHEN, meta, &[("ontology.ttl", &kitchen)]);
    let links = [CANVAS, LIBRARY, KITCHEN].map(|uuid| format!("- [there](cerbo:///{uuid})\n")).concat();
    note(vault, READING, "Reading", &format!("# Reading\n\n{links}"));
}

fn tabs(app: &App) -> Vec<String> {
    let of = |n: &Node| n.name().strip_prefix("right-tab-").filter(|t| !t.starts_with("badge")).map(str::to_owned);
    let mut found: Vec<(f64, String)> =
        app.tree().iter().filter(|n| n.visible()).filter_map(|n| Some((n.bounds()[0], of(n)?))).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, name)| name).collect()
}

/// Open an object from the search.
fn search(app: &App, title: &str, uuid: &str) {
    app.key("ctrl+p");
    focused(app, "search-input");
    app.type_text(title);
    app.click(&format!("search-row-{uuid}"));
    app.wait_state("open", &json!(uuid));
}

#[test]
fn viewers_have_links_agent_and_history_on_the_right() {
    let app = whole(fill, CANVAS);
    app.key("ctrl+shift+\\");
    for uuid in [CANVAS, LIBRARY, KITCHEN] {
        if app.state("open") != json!(uuid) {
            search(&app, if uuid == LIBRARY { "Library" } else { "Kitchen" }, uuid);
        }
        app.wait("the three tabs", || (tabs(&app) == ["links", "agent", "history"]).then_some(()));
        app.click("right-tab-links");
        app.wait("the page that links here", || app.find(&format!("backlink-{READING}")).filter(Node::visible));
        assert!(app.find("similar-section").is_none(), "only pages have similar notes");
    }
    app.screenshot("viewers-right-panel.png");
}

/// Make an object from the New menu; its title is typed at once.
fn made(app: &App, entry: &str, kind: ObjectType, title: &str) -> String {
    app.click("new-menu");
    app.click_text(entry);
    app.wait("the new object", || {
        let open = app.state("open");
        let all = object_list(&ctx(app)).unwrap();
        all.iter().any(|o| Value::from(o.uuid.as_str()) == open && o.object_type == kind).then_some(())
    });
    focused(app, "viewer-title-input");
    app.type_text(title);
    app.key("Return");
    app.wait("the new title", || {
        let all = object_list(&ctx(app)).unwrap();
        all.into_iter().find(|o| o.title == title && o.object_type == kind).map(|o| o.uuid)
    })
}

#[test]
fn a_new_canvas_is_named_at_once() {
    let app = whole(fill, READING);
    let canvas = made(&app, "New Canvas", ObjectType::Canvas, "Map");
    app.get("canvas-empty");
    app.wait("the row in the tree", || app.find(&format!("tree-row-{canvas}")).filter(Node::visible));
    app.key("alt+Left");
    app.wait_state("open", &json!(READING));
    app.key("alt+Right");
    app.wait_state("open", &json!(canvas));
    app.get("canvas-board");
}

#[test]
fn a_new_database_has_a_table_with_a_column() {
    let app = whole(fill, READING);
    made(&app, "New Database", ObjectType::Database, "Shelf");
    app.get("database-table-Table");
    app.get_text("Name");
    app.get("database-add-row");
    app.screenshot("database-new.png");
}

#[test]
fn a_canvas_that_cannot_be_read_says_why() {
    let app = alone(fill, BROKEN);
    app.get("canvas-failure");
    app.get_text("Could Not Open the Canvas");
    app.screenshot("canvas-failure.png");
    app.probe("open", json!(CANVAS));
    app.get("canvas-card-t1");
}

#[test]
fn what_other_programs_wrote_on_a_board_stays() {
    let app = alone(fill, CANVAS);
    app.get("canvas-file-missing-f1");
    shows(&app, "canvas-card-f1", "notes/elsewhere.md");
    assert!(app.get("canvas-card-t1").has_class("coloured"));
    assert_eq!(app.get("canvas-link-host-l1").text(), "example.org");
    app.screenshot("canvas-links.png");
    write_mode(&app);
    app.click("canvas-card-l1");
    app.key("Delete");
    let file = folder(&app).join("vault").join(CANVAS).join("canvas.json");
    let saved: Value = app.wait("the deletion", || {
        let board: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).ok()?;
        (board["nodes"].as_array()?.len() == 2).then_some(board)
    });
    assert_eq!((&saved["zoomed"], &saved["nodes"][0]["owner"]), (&json!(137), &json!("another program")));
}

#[test]
fn a_large_board_keeps_only_near_cards() {
    fn many(vault: &Path) {
        let card = |n: usize| {
            let (x, y) = (n % 20 * 400, n / 20 * 300);
            json!({ "id": format!("n{n}"), "type": "text", "x": x, "y": y, "width": 250, "height": 60, "text": n.to_string() })
        };
        let board = json!({ "nodes": (0..400).map(card).collect::<Vec<_>>(), "edges": [] });
        object(vault, CANVAS, "a cerbo:Canvas ;\n\tschema:name \"Board\"", &[("canvas.json", &board.to_string())]);
    }
    let app = alone(many, CANVAS);
    app.get("canvas-card-n210");
    let cards = |app: &App| app.tree().iter().filter(|n| n.name().starts_with("canvas-card-")).count();
    (0..12).for_each(|_| app.hold("ctrl", || app.wheel("canvas-card-n210", -2)));
    app.wait("the far cards to go", || (cards(&app) < 200).then_some(()));
    app.get("canvas-card-n210");
    app.click("canvas-fit");
    app.wait("all cards again", || (cards(&app) == 400).then_some(()));
}

#[test]
fn a_database_changed_elsewhere_shows_the_change() {
    let app = whole(fill, LIBRARY);
    shows(&app, "cell-b1-title", "Solaris");
    let dir = folder(&app).join("vault").join(LIBRARY);
    std::fs::write(dir.join("tables/books.csv"), "id,title\nb1,Solaris\nb2,Eden\n").unwrap();
    let meta = std::fs::read_to_string(dir.join("meta.ttl")).unwrap();
    std::fs::write(dir.join("meta.ttl"), meta.replace("\"Library\"", "\"Shelves\"")).unwrap();
    shows(&app, "cell-b2-title", "Eden");
    app.wait("the title", || app.window_title().starts_with("Shelves — ").then_some(()));
}

#[test]
fn on_a_phone_the_menus_and_dialogs_of_a_database_are_in_reach() {
    let app = whole(fill, LIBRARY);
    app.get("cell-b1-title");
    app.as_phone();
    app.click("database-table-menu");
    app.click_text("Rename Table…");
    focused(&app, "rename-table-name");
    app.expect_on_screen("rename-table-submit");
    app.expect_on_screen("rename-table-cancel");
    app.key("Escape");
    app.gone("rename-table-dialog");
    app.click("database-column-menu-title");
    app.click_text("Edit Column…");
    app.expect_on_screen("retype-column-submit");
    app.expect_on_screen("retype-column-cancel");
    app.key("Escape");
    app.gone("retype-column-dialog");
    app.click("database-add-row");
    app.get("row-form-dialog");
    app.expect_on_screen("row-form-submit");
    app.screenshot("database-phone-new-row.png");
}

#[test]
fn web_addresses_open_outside() {
    fn addresses(vault: &Path) {
        fill(vault);
        let schema = "[[table]]\nname = \"sites\"\n[[table.column]]\nname = \"id\"\n\
            [[table.column]]\nname = \"home\"\ntype = \"url\"\n";
        let files = [("schema.toml", schema), ("tables/sites.csv", "id,home\ns1,https://example.org/cell\n")];
        object(vault, LIBRARY, "a schema:Dataset ;\n\tschema:name \"Library\"", &files);
    }
    let setup = with_opener(Setup::new().vault());
    addresses(&setup.vault_path());
    let app = setup.arg(format!("cerbo:///{CANVAS}")).start();
    app.get("canvas-card-l1");
    app.settle();
    app.click("canvas-link-l1");
    opened_outside(&app, "https://example.org/card");
    let word = app.wait("the link in the text", || {
        let place = app.probe("text.place", json!({ "widget": "canvas-text-t1", "text": "Web" }));
        place.as_array().map(|p| std::array::from_fn(|i| p[i].as_f64().unwrap()))
    });
    let at = middle(word);
    app.press_at(1, at);
    opened_outside(&app, "https://example.org/137");

    search(&app, "Library", LIBRARY);
    app.get("cell-s1-home");
    app.click_text("https://example.org/cell");
    opened_outside(&app, "https://example.org/cell");
    assert!(app.find("database-cell-input").is_none(), "the link does not edit its cell");
}

#[test]
fn a_database_without_content_or_with_an_error_says_so() {
    fn bare(vault: &Path) {
        let kind = "a schema:Dataset ;\n\tschema:name \"Bare\"";
        object(vault, LIBRARY, kind, &[("schema.toml", "")]);
        let schema =
            "[[table]]\nname = \"books\"\n[[table.column]]\nname = \"id\"\n[[table.column]]\nname = \"title\"\n";
        object(vault, KITCHEN, kind, &[("schema.toml", schema), ("tables/books.csv", "id,title\n")]);
        object(vault, BROKEN, kind, &[("schema.toml", "[[table")]);
    }
    let app = alone(bare, LIBRARY);
    app.get_text("No Tables");
    for name in ["database-table-menu", "database-add-row", "database-filter", "database-add-column"] {
        assert!(app.find(name).is_none(), "{name} has no table to work on");
    }
    app.screenshot("database-empty.png");
    app.click("database-add-first-table");
    app.gone("database-none");
    app.get("database-add-row");
    app.get("database-table-menu");
    app.probe("open", json!(KITCHEN));
    app.get_text("No Rows");
    app.screenshot("database-no-rows.png");
    app.probe("open", json!(BROKEN));
    app.get("database-failure");
    app.get_text("Could Not Open the Database");
}

#[test]
fn the_page_keys_work_on_a_viewer() {
    let app = whole(fill, CANVAS);
    app.get("canvas-card-t1");
    app.key("shift+J");
    app.wait("the next object", || (app.state("open") != json!(CANVAS)).then_some(()));
    app.key("shift+K");
    app.wait_state("open", &json!(CANVAS));
    app.key("ctrl+e");
    app.wait_state("mode", &json!("Write"));
    app.key("ctrl+e");
    app.wait_state("mode", &json!("Preview"));

    // A database has no other mode.
    search(&app, "Library", LIBRARY);
    app.get("cell-b1-title");
    app.key("ctrl+e");
    app.settle();
    assert_eq!(app.state("mode"), json!("Preview"));
}
