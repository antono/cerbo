//! The canvas: what it shows, its editing, and that all of it is saved.
mod viewers;

use cerbo_core::canvas::{Canvas, Node as Card, NodeType, canvas_read};
use cerbo_core::canvas_edit::{CanvasOp, canvas_edit};
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use viewers::*;

const CANVAS: &str = "ca000137-0000-4000-8000-000000000001";
const DASHIN: &str = "ca000137-0000-4000-8000-000000000002";
const ANN: &str = "ca000137-0000-4000-8000-000000000003";

fn fill(vault: &Path) {
    let board = format!(
        r#"{{
"nodes": [
{{"id":"g1","type":"group","x":-40,"y":-60,"width":800,"height":360,"color":"1","label":"Plan"}},
{{"id":"t1","type":"text","x":0,"y":0,"width":250,"height":60,"text":"**Start** here"}},
{{"id":"f1","type":"file","x":400,"y":0,"width":320,"height":200,"file":"cerbo:///{DASHIN}"}},
{{"id":"f2","type":"file","x":0,"y":420,"width":320,"height":100,"file":"cerbo:///ca000137-0000-4000-8000-000000000137"}}
],
"edges": [
{{"id":"e1","fromNode":"t1","fromSide":"right","toNode":"f1","toSide":"left","label":"about"}},
{{"id":"e2","fromNode":"f2","toNode":"g1","label":"part of"}}
]
}}
"#
    );
    object(vault, CANVAS, "a cerbo:Canvas ;\n\tschema:name \"Board\"", &[("canvas.json", &board)]);
    note(vault, DASHIN, "Dashin", "# Dashin\n\nA town by the river.\n");
    note(vault, ANN, "Ann", "# Ann\n\nAnn writes the plan.\n");
}

fn board() -> App {
    let app = alone(fill, CANVAS);
    app.get("canvas-card-t1");
    app
}

fn writing() -> App {
    let app = board();
    write_mode(&app);
    app.get("canvas-add-text");
    app
}

fn saved(app: &App) -> Canvas {
    canvas_read(&ctx(app), CANVAS).unwrap().canvas
}

/// Wait until the file has it.
fn saves(app: &App, what: &str, ready: impl Fn(&Canvas) -> bool) -> Canvas {
    app.wait(what, || Some(saved(app)).filter(|c| ready(c)))
}

fn card<'a>(canvas: &'a Canvas, id: &str) -> &'a Card {
    canvas.node(id).unwrap_or_else(|| panic!("no card {id}"))
}

fn edit(app: &App, ops: Vec<CanvasOp>) {
    canvas_edit(&ctx(app), CANVAS, ops, None).unwrap();
}

fn text_op(text: &str) -> CanvasOp {
    let fields = json!({ "text": text }).as_object().unwrap().clone();
    CanvasOp::UpdateNode { id: "t1".into(), fields }
}

fn zoom(app: &App) -> f64 {
    app.get("canvas-card-t1").bounds()[2] / 250.0
}

/// The middle of a card's side.
fn side(app: &App, card: &str, side: &str) -> (f64, f64) {
    let [x, y, w, h] = app.get(&format!("canvas-card-{card}")).bounds();
    match side {
        "top" => (x + w / 2.0, y),
        "bottom" => (x + w / 2.0, y + h),
        "left" => (x, y + h / 2.0),
        _ => (x + w, y + h / 2.0),
    }
}

/// A place in the group where no card lies.
fn in_group(app: &App) -> (f64, f64) {
    let [x, y, _, h] = app.get("canvas-card-g1").bounds();
    (x + 30.0, y + h - 20.0)
}

#[test]
fn it_shows_cards_edges_and_labels() {
    let app = board();
    let area = app.get("canvas-board").bounds();
    for id in ["g1", "t1", "f1", "f2"] {
        let [x, y, w, h] = app.get(&format!("canvas-card-{id}")).bounds();
        let inside = x >= area[0] && y >= area[1] && x + w <= area[0] + area[2] && y + h <= area[1] + area[3];
        assert!(inside, "{id} at {x},{y} {w}x{h} in {area:?}");
    }
    assert!(app.get("canvas-card-g1").has_class("tinted"));
    assert_eq!(app.get("canvas-group-label-g1").text(), "Plan");
    assert_eq!(app.get("canvas-edge-label-e1").text(), "about");
    assert_eq!(app.get("canvas-edge-label-e2").text(), "part of");
    assert_eq!(app.get("canvas-file-title-f1").text(), "Dashin");
    app.wait("the excerpt", || app.get("canvas-file-excerpt-f1").text().contains("A town by the river").then_some(()));
    app.get("canvas-file-missing-f2");
    app.get_text("Start here");
    app.screenshot("canvas-preview.png");
}

#[test]
fn it_opens_to_read_only() {
    let app = board();
    assert!(app.find("canvas-add-text").is_none());
    let before = zoom(&app);
    app.click("canvas-zoom-in");
    app.wait("a larger board", || near(zoom(&app), before * 1.2, 0.02).then_some(()));
    app.click("canvas-fit");
    app.wait("the whole board", || near(zoom(&app), before, 0.02).then_some(()));
    app.double_click("canvas-card-t1");
    app.click("canvas-card-t1");
    app.key("Delete");
    assert!(app.find("canvas-text-dialog").is_none());
    assert!(!app.get("canvas-card-t1").has_class("selected"));
    let [x, y, ..] = app.get("canvas-card-f2").bounds();
    // A drag anywhere moves the view.
    app.drag((x + 20.0, y + 10.0), (x + 60.0, y - 20.0));
    let [now_x, now_y, ..] = app.get("canvas-card-f2").bounds();
    assert!(near(now_x, x + 40.0, 2.0) && near(now_y, y - 30.0, 2.0), "{x},{y} is at {now_x},{now_y}");
    assert_eq!(saved(&app).nodes.len(), 4);
}

#[test]
fn text_and_object_cards_are_added() {
    let app = writing();
    app.click("canvas-add-text");
    focused(&app, "canvas-text-dialog-input");
    app.type_text("From the test");
    app.screenshot("canvas-text-dialog.png");
    app.key("ctrl+Return");
    app.gone("canvas-text-dialog");
    let now = saves(&app, "the text card", |c| c.nodes.len() == 5);
    let new = now.nodes.iter().find(|n| n.text.as_deref() == Some("From the test")).unwrap();
    let area = app.get("canvas-board").center();
    let at = app.get(&format!("canvas-card-{}", new.id)).center();
    assert!(near(at.0, area.0, 3.0) && near(at.1, area.1, 3.0), "{at:?} is not {area:?}");

    app.click("canvas-add-object");
    focused(&app, "canvas-object-search");
    app.type_text("ann");
    app.get(&format!("canvas-object-option-{ANN}"));
    app.screenshot("canvas-object-dialog.png");
    app.key("Return");
    let now = saves(&app, "the object card", |c| c.nodes.len() == 6);
    let new = now.nodes.iter().find(|n| n.object_uuid().as_deref() == Some(ANN)).unwrap();
    assert_eq!(app.get(&format!("canvas-file-title-{}", new.id)).text(), "Ann");
    let group = card(&now, "g1");
    assert_eq!((group.color.as_deref(), group.label.as_deref(), now.edges.len()), (Some("1"), Some("Plan"), 2));
    app.screenshot("canvas-write.png");
}

#[test]
fn a_card_is_moved_and_connected() {
    let app = writing();
    let from = app.get("canvas-card-f2").center();
    let zoom = zoom(&app);
    app.drag(from, (from.0 + 40.0, from.1));
    let now = saves(&app, "the move", |c| card(c, "f2").x > 10.0);
    let moved = card(&now, "f2");
    // It follows the pointer from the first movement that the board takes for a drag.
    assert!(near(moved.y, 420.0, 2.0) && moved.x <= 40.0 / zoom + 2.0, "{moved:?}, zoom {zoom}");

    app.move_to(app.get("canvas-card-t1").center().0, app.get("canvas-card-t1").center().1);
    app.drag(side(&app, "t1", "bottom"), side(&app, "f2", "top"));
    let now = saves(&app, "the edge", |c| c.edges.len() == 3);
    let edge = now.edges.iter().find(|e| e.id != "e1" && e.id != "e2").unwrap();
    assert_eq!((edge.from_node.as_str(), edge.to_node.as_str()), ("t1", "f2"));
    let sides = serde_json::to_value(edge).unwrap();
    assert_eq!((&sides["fromSide"], &sides["toSide"]), (&json!("bottom"), &json!("top")));
}

#[test]
fn a_card_is_deleted_with_its_edges() {
    let app = writing();
    app.click("canvas-card-f1");
    app.get("canvas-card-f1");
    app.wait("the selection", || app.get("canvas-card-f1").has_class("selected").then_some(()));
    app.screenshot("canvas-selected.png");
    app.click("canvas-delete");
    let now = saves(&app, "the deletion", |c| c.nodes.len() == 3);
    assert_eq!(now.edges.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["e2"]);
    app.click("canvas-card-t1");
    app.key("BackSpace");
    saves(&app, "the second deletion", |c| c.nodes.len() == 2);
}

#[test]
fn a_link_card_takes_only_a_web_address() {
    let app = writing();
    app.click("canvas-add-link");
    focused(&app, "canvas-link-dialog-input");
    app.type_text("not an address");
    app.key("Return");
    app.get("canvas-link-dialog");
    app.screenshot("canvas-link-dialog.png");
    app.key("ctrl+a");
    app.type_text("example.org");
    app.key("Return");
    let now = saves(&app, "the link", |c| c.nodes.len() == 5);
    let new = now.nodes.iter().find(|n| n.node_type == NodeType::Link).unwrap();
    assert_eq!(new.url.as_deref(), Some("https://example.org"));
    assert_eq!(app.get(&format!("canvas-link-url-{}", new.id)).text(), "https://example.org");
}

#[test]
fn an_edge_label_is_edited() {
    let app = writing();
    app.double_click("canvas-edge-label-e1");
    focused(&app, "canvas-label-dialog-input");
    app.key("ctrl+a");
    app.type_text("schema:about");
    app.screenshot("canvas-label-dialog.png");
    app.key("Return");
    saves(&app, "the label", |c| c.edge("e1").unwrap().label.as_deref() == Some("schema:about"));
    app.wait("the property's look", || app.get("canvas-edge-label-e1").has_class("typed").then_some(()));
    app.screenshot("canvas-property.png");
}

#[test]
fn a_text_card_is_edited() {
    let app = writing();
    app.double_click("canvas-card-t1");
    focused(&app, "canvas-text-dialog-input");
    app.key("ctrl+a");
    app.type_text("Changed");
    app.click_text("Save");
    saves(&app, "the text", |c| card(c, "t1").text.as_deref() == Some("Changed"));
    app.get_text("Changed");
}

#[test]
fn changes_from_outside_show_by_themselves() {
    let app = writing();
    edit(&app, vec![text_op("By the agent")]);
    app.get_text("By the agent");
    // The same edit twice, with somebody else's change between them.
    let y = |c: &Canvas| card(c, "f2").y;
    app.click("canvas-card-f2");
    app.key("Down");
    saves(&app, "the first step", |c| y(c) == 425.0);
    let back = json!({ "y": 420 }).as_object().unwrap().clone();
    edit(&app, vec![CanvasOp::UpdateNode { id: "f2".into(), fields: back }]);
    let top = app.get("canvas-card-f2").bounds()[1];
    app.wait("the card to go back", || (app.get("canvas-card-f2").bounds()[1] < top - 1.0).then_some(()));
    app.key("Down");
    saves(&app, "the same step again", |c| y(c) == 425.0);
}

#[test]
fn a_newer_canvas_wins_over_a_late_change() {
    let app = writing();
    app.click("canvas-card-f2");
    app.key("Delete");
    // Within the half second before the save.
    edit(&app, vec![text_op("By the agent")]);
    app.wait("the message", || app.get("canvas-message").text().contains("changed elsewhere").then_some(()));
    app.get_text("By the agent");
    app.get("canvas-card-f2");
    app.screenshot("canvas-stale.png");
    assert_eq!(saved(&app).nodes.len(), 4);
}

/// The canvas in the whole program, with a deletion that comes too late.
fn stale() -> App {
    let app = whole(fill, CANVAS);
    app.get("canvas-card-t1");
    write_mode(&app);
    let vault = ctx(&app);
    app.click("canvas-card-f2");
    app.key("Delete");
    canvas_edit(&vault, CANVAS, vec![text_op("By the agent")], None).unwrap();
    app.wait("the message", || app.get("canvas-message").text().contains("changed elsewhere").then_some(()));
    app.get("canvas-card-f2");
    app.wait_state("unsaved", &json!(false));
    app
}

#[test]
fn a_refused_change_does_not_hold_the_canvas() {
    let app = stale();
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
    assert!(!said(&app, "Not everything is saved"));
}

#[test]
fn a_refused_change_does_not_hold_the_program() {
    let mut app = stale();
    app.key("ctrl+q");
    assert!(app.wait_exit());
}

fn said(app: &App, words: &str) -> bool {
    app.tree().iter().any(|n| n.visible() && n.text().contains(words))
}

#[test]
fn a_canvas_that_is_out_of_reach_warns_before_it_is_left() {
    let app = whole(fill, CANVAS);
    app.get("canvas-card-t1");
    write_mode(&app);
    let dir = app.vault().join("vault").join(CANVAS);
    let allow = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    allow(&dir.join("canvas.json"), 0o000);
    allow(&dir, 0o555);
    app.click("canvas-card-f2");
    app.key("Delete");
    app.wait("the message", || app.find("canvas-message").filter(|m| m.text().starts_with("Not saved: ")));
    app.settle();
    // It can neither be saved nor read again: the change is still only here.
    app.wait_state("unsaved", &json!(true));
    assert!(app.find("canvas-card-f2").is_none());

    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait("the warning", || said(&app, "Try once more to leave without the last changes.").then_some(()));
    assert_eq!(app.state("open"), json!(CANVAS));
    app.key("ctrl+q");
    app.get_text("Quit Without Saving?");
    app.click_text("Cancel");
    app.wait("the canvas again", || (!said(&app, "Quit Without Saving?")).then_some(()));
    app.settle();
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
    app.wait_state("unsaved", &json!(false));

    allow(&dir, 0o755);
    allow(&dir.join("canvas.json"), 0o644);
    assert_eq!(saved(&app).nodes.len(), 4);
}

#[test]
fn a_group_moves_with_its_cards() {
    let app = writing();
    let from = in_group(&app);
    app.drag(from, (from.0 + 50.0, from.1));
    let now = saves(&app, "the move", |c| card(c, "g1").x > 0.0);
    let by = card(&now, "g1").x + 40.0;
    assert_eq!((card(&now, "t1").x, card(&now, "f1").x), (by, 400.0 + by));
    assert_eq!(card(&now, "f2").x, 0.0);
}

#[test]
fn a_card_is_resized_at_its_corner() {
    let app = writing();
    app.click("canvas-card-f2");
    let ([x, y, w, h], zoom) = (app.get("canvas-card-f2").bounds(), zoom(&app));
    app.drag((x + w, y + h), (x + w + 60.0, y + h + 30.0));
    let now = saves(&app, "the size", |c| card(c, "f2").width > 330.0);
    let card = card(&now, "f2");
    let (wider, higher) = ((card.width - 320.0) * zoom, (card.height - 100.0) * zoom);
    assert!((30.0..=63.0).contains(&wider) && (15.0..=33.0).contains(&higher), "{wider} and {higher}");
    assert_eq!((card.x, card.y), (0.0, 420.0));
}

#[test]
fn several_cards_are_selected_with_a_box() {
    let app = writing();
    let [x, y, w, h] = app.get("canvas-card-g1").bounds();
    app.hold("shift", || app.drag((x - 8.0, y - 8.0), (x + w + 8.0, y + h + 8.0)));
    for id in ["g1", "t1", "f1"] {
        app.wait(id, || app.get(&format!("canvas-card-{id}")).has_class("selected").then_some(()));
    }
    assert!(!app.get("canvas-card-f2").has_class("selected"));
    let [left, top, ..] = app.get("canvas-board").bounds();
    app.press_at(1, (left + 6.0, top + 6.0));
    app.wait("no selection", || (!app.get("canvas-card-t1").has_class("selected")).then_some(()));
}

#[test]
fn the_wheel_moves_and_zooms_the_board_only() {
    let app = board();
    let (before, button) = (zoom(&app), app.get("canvas-fit").bounds());
    app.hold("ctrl", || app.wheel("canvas-card-t1", -2));
    assert!(zoom(&app) > before * 1.1, "{} after {before}", zoom(&app));
    assert_eq!(app.get("canvas-fit").bounds()[2], button[2]);
    let y = app.get("canvas-card-t1").bounds()[1];
    app.wheel("canvas-card-t1", 1);
    assert!(app.get("canvas-card-t1").bounds()[1] < y - 20.0);
}

#[test]
fn leaving_at_once_saves() {
    let app = whole(fill, CANVAS);
    app.get("canvas-card-t1");
    write_mode(&app);
    app.click("canvas-card-f2");
    app.key("Delete");
    app.key("alt+Left");
    saves(&app, "the deletion", |c| c.nodes.len() == 3);
}

#[test]
fn quitting_at_once_saves() {
    let mut app = whole(fill, CANVAS);
    app.get("canvas-card-t1");
    write_mode(&app);
    // The program tells the vault's place only while it runs.
    let vault = ctx(&app);
    app.click("canvas-card-f2");
    app.key("Delete");
    app.key("ctrl+q");
    assert!(app.wait_exit());
    assert_eq!(canvas_read(&vault, CANVAS).unwrap().canvas.nodes.len(), 3);
}

#[test]
fn another_vault_at_once_saves() {
    const OTHER: &str = "00000000-0000-4000-8000-000000000138";
    let setup = Setup::new().vault();
    setup.other_vault(OTHER, "Other");
    let app = whole_with(setup, fill, CANVAS);
    app.get("canvas-card-t1");
    write_mode(&app);
    let vault = ctx(&app);
    app.click("canvas-card-f2");
    app.key("Delete");
    app.key("ctrl+o");
    app.click_text("Other");
    app.wait_state("vault", &json!(OTHER));
    assert_eq!(canvas_read(&vault, CANVAS).unwrap().canvas.nodes.len(), 3);
}

#[test]
fn an_object_is_found_by_its_type() {
    const SHELF: &str = "ca000137-0000-4000-8000-000000000004";
    fn shelf(vault: &Path) {
        fill(vault);
        object(vault, SHELF, "a schema:Dataset ;\n\tschema:name \"Shelf\"", &[("schema.toml", "")]);
    }
    let app = alone(shelf, CANVAS);
    app.get("canvas-card-t1");
    write_mode(&app);
    app.click("canvas-add-object");
    focused(&app, "canvas-object-search");
    app.type_text("database");
    app.gone(&format!("canvas-object-option-{ANN}"));
    app.get(&format!("canvas-object-option-{SHELF}"));
    app.key("Return");
    saves(&app, "the card", |c| c.nodes.iter().any(|n| n.object_uuid().as_deref() == Some(SHELF)));
}

#[test]
fn a_card_opens_its_object_and_back_returns() {
    let app = whole(fill, CANVAS);
    app.click("canvas-file-title-f1");
    app.wait_state("open", &json!(DASHIN));
    app.key("alt+Left");
    app.wait_state("open", &json!(CANVAS));
    app.get("canvas-card-t1");
    app.key("alt+Right");
    app.wait_state("open", &json!(DASHIN));
}

#[test]
fn on_a_phone_everything_is_in_reach() {
    let app = whole(fill, CANVAS);
    app.get("canvas-card-t1");
    write_mode(&app);
    app.as_phone();
    for name in [
        "canvas-add-text",
        "canvas-add-object",
        "canvas-add-link",
        "canvas-edit",
        "canvas-delete",
        "canvas-zoom-in",
        "canvas-zoom-out",
        "canvas-fit",
        "canvas-board",
    ] {
        app.expect_on_screen(name);
    }
    let [_, y, _, h] = app.get("canvas-board").bounds();
    let [_, wy, _, wh] = app.get("canvas-viewer").bounds();
    assert!(near(y + h, wy + wh, 1.0), "the board fills the rest");
    app.click("canvas-fit");
    app.screenshot("canvas-phone.png");
    app.click("canvas-add-text");
    focused(&app, "canvas-text-dialog-input");
    app.type_text("On the phone");
    app.expect_on_screen("canvas-text-dialog-save");
    app.expect_on_screen("canvas-text-dialog-cancel");
    app.screenshot("canvas-phone-text.png");
    app.click("canvas-text-dialog-save");
    saves(&app, "the card", |c| c.nodes.len() == 5);
    app.click("canvas-add-link");
    app.expect_on_screen("canvas-link-dialog-save");
    app.key("Escape");
    app.gone("canvas-link-dialog");
    app.click("canvas-add-object");
    app.expect_on_screen("canvas-object-search");
    app.expect_on_screen(&format!("canvas-object-option-{ANN}"));
    app.screenshot("canvas-phone-object.png");
    app.key("Escape");
    app.gone("canvas-object-picker");
}

#[test]
fn an_empty_canvas_says_what_to_do() {
    fn empty(vault: &Path) {
        object(vault, CANVAS, "a cerbo:Canvas ;\n\tschema:name \"Board\"", &[]);
    }
    let app = alone(empty, CANVAS);
    assert_eq!(app.get("canvas-empty").text(), "An empty canvas.");
    assert!(!said(&app, "toolbar"), "nothing can be added to read");
    write_mode(&app);
    app.get_text("An empty canvas. Add a text, an object or a link card from the toolbar.");
    app.screenshot("canvas-empty.png");
}

#[test]
fn the_title_is_changed_in_place() {
    let app = board();
    app.click("viewer-title");
    focused(&app, "viewer-title-input");
    app.type_text("Map");
    app.key("Return");
    app.wait("the new title", || {
        (cerbo_core::object::object_list(&ctx(&app)).unwrap().iter().any(|o| o.title == "Map")).then_some(())
    });
    app.get_text("Map");
    app.click("viewer-title");
    focused(&app, "viewer-title-input");
    app.type_text("Dropped");
    app.key("Escape");
    app.get_text("Map");
}

#[test]
fn it_follows_the_dark_style() {
    let app = alone_with(Setup::new().vault().env("ADW_DEBUG_COLOR_SCHEME", "prefer-dark"), fill, CANVAS);
    app.get("canvas-card-t1");
    write_mode(&app);
    app.click("canvas-card-t1");
    app.screenshot("canvas-dark.png");
}

#[test]
fn a_panel_beside_the_board_does_not_cut_it() {
    let app = whole(fill, CANVAS);
    let width = app.get("canvas-board").bounds()[2];
    let inside = |app: &App| {
        let [x, _, w, _] = app.get("canvas-board").bounds();
        ["g1", "t1", "f1", "f2"].iter().all(|id| {
            let [left, _, wide, _] = app.get(&format!("canvas-card-{id}")).bounds();
            left >= x && left + wide <= x + w
        })
    };
    app.click("header-right-panel");
    app.wait("the panel", || (app.get("canvas-board").bounds()[2] < width - 100.0).then_some(()));
    app.wait("the whole board", || inside(&app).then_some(()));
    app.screenshot("canvas-panel.png");
    // A view the person chose stays.
    app.click("canvas-zoom-in");
    app.settle();
    let before = zoom(&app);
    app.click("header-right-panel");
    app.wait("the panel to go", || near(app.get("canvas-board").bounds()[2], width, 1.0).then_some(()));
    app.settle();
    assert!(zoom(&app) >= before);
}

#[test]
fn text_in_an_open_dialog_is_not_lost() {
    let app = whole(fill, CANVAS);
    app.get("canvas-card-t1");
    write_mode(&app);
    app.click("canvas-add-text");
    focused(&app, "canvas-text-dialog-input");
    app.type_text("Half a thought");
    app.wait_state("unsaved", &json!(true));
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait("the warning", || said(&app, "The text in the open dialog is not on the canvas yet").then_some(()));
    assert_eq!(app.state("open"), json!(CANVAS));
    assert_eq!(app.get("canvas-text-dialog-input").text(), "Half a thought");
    app.click("canvas-text-dialog-save");
    saves(&app, "the card", |c| c.nodes.len() == 5);
    app.wait_state("unsaved", &json!(false));
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
}

#[test]
fn a_page_that_stopped_starts_again() {
    let app = whole(fill, CANVAS);
    app.get("canvas-card-t1");
    app.probe("canvas.page", json!("crash"));
    app.get("canvas-failure");
    app.click("canvas-again");
    app.get("canvas-card-t1");
    app.probe("canvas.page", json!("crash"));
    app.get("canvas-failure");
    // Opening it anew is enough, too.
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
    app.key("alt+Left");
    app.get("canvas-card-t1");
}

#[test]
fn a_card_shows_the_new_text_of_its_note() {
    let app = whole(fill, CANVAS);
    let shows = |text: &str| {
        app.wait(text, || app.get("canvas-file-excerpt-f1").text().contains(text).then_some(()));
    };
    shows("A town by the river");
    std::fs::write(app.vault().join("vault").join(DASHIN).join("page.md"), "# Dashin\n\nA city now.\n").unwrap();
    shows("A city now");
}

#[test]
fn the_page_cannot_get_out() {
    let app = board();
    let tries = "const no = async f => { try { return String(await f()) } catch { return 'no' } };
        const picture = src => new Promise(r => { const i = new Image(); i.onload = () => r('yes');
            i.onerror = () => r('no'); i.src = src; });
        const call = (name, args) => webkit.messageHandlers.cerbo.postMessage(JSON.stringify({ name, args }));
        const answers = [
            await no(async () => (await fetch('http://127.0.0.1:9/')).status),
            await no(async () => (await fetch('file:///etc/passwd')).text()),
            await picture('file:///etc/passwd'),
            await picture('cerbo-page://file/%2Fetc%2Fpasswd'),
            await picture('cerbo-page://app/../../package.json'),
            'error' in JSON.parse(await call('vault_remove', {})) ? 'no' : 'yes',
            'error' in JSON.parse(await call('open_url', { url: 'file:///etc/passwd' })) ? 'no' : 'yes',
        ];
        location.href = 'https://example.org/';
        window.open('https://example.org/');
        await new Promise(r => setTimeout(r, 200));
        return [answers.join(), location.href];";
    let answer = app.probe("canvas.page", json!(tries));
    assert_eq!(answer, json!(["no,no,no,no,no,no,no", "cerbo-page://app/canvas/index.html"]));
    app.get("canvas-card-t1");
}

#[test]
fn a_change_that_cannot_be_saved_says_so() {
    let app = writing();
    let dir = folder(&app).join("vault").join(CANVAS);
    let allow = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    allow(0o555);
    app.click("canvas-card-f2");
    app.key("Delete");
    app.wait("the message", || app.find("canvas-message").filter(|m| m.text().starts_with("Not saved: ")));
    // The message slides in and pushes the board down: the card at its lower
    // end may be out of view then, until the board is fitted again.
    app.wait("the message in its place", || {
        let height = || app.find("canvas-message").map(|m| m.bounds()[3]);
        let before = height()?;
        app.settle();
        (before > 1.0 && height() == Some(before)).then_some(())
    });
    app.click("canvas-fit");
    app.expect_on_screen("canvas-card-f2");
    assert_eq!(saved(&app).nodes.len(), 4);
    allow(0o755);
    app.click("canvas-card-f2");
    app.key("Delete");
    saves(&app, "the deletion", |c| c.nodes.len() == 3);
    app.gone("canvas-message");
}
