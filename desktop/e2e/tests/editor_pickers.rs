//! The pickers that open while one types.
mod editor;

use cerbo_gtk_e2e::*;
use editor::*;
use serde_json::json;

const LINKS: &str = "page-link-picker";
const SOURCE: &str = "# Trip\n\nsee \n\nend\n";

/// The page with this in its third line.
fn with(line: &str) -> String {
    SOURCE.replace("see \n", &format!("see {line}\n"))
}

fn rows(app: &App) -> Vec<String> {
    let all = app.tree();
    all.iter()
        .filter(|n| n.visible())
        .filter_map(|n| n.name().strip_prefix("page-picker-row-"))
        .map(String::from)
        .collect()
}

fn index() -> String {
    format!("[Index](cerbo:///{TEST_PAGE})")
}

#[test]
fn a_bracket_offers_the_objects() {
    let (app, uuid) = writing(SOURCE);
    third_line(&app);
    // The caret next to a bracket opens nothing; typing it does.
    app.type_text("[");
    app.get(LINKS);
    assert_eq!(app.get("page-picker-query").text(), "");
    let all = rows(&app);
    assert!(all.contains(&TEST_PAGE.to_owned()) && all.contains(&uuid), "{all:?}");
    app.type_text("IND");
    app.wait("one row", || (rows(&app) == [TEST_PAGE]).then_some(()));
    assert_eq!(app.get("page-picker-query").text(), "IND");
    assert_eq!(text(&app), with("[IND"));
    assert!(app.get(PAGE).0["focus"] == true, "the text keeps the focus");
    app.get_text("Note");

    // Below the caret and in the window.
    let (x, y) = place(&app, caret(&app));
    let [left, top, width, _] = app.get(LINKS).bounds();
    assert!(top >= y && top < y + 40.0, "the list is at {top}, the caret at {y}");
    assert!(left <= x + 40.0 && width >= 240.0 && width <= 420.0);
    app.expect_on_screen(LINKS);
    shot(&app, "editor-link-picker");

    // The pointer learns which one it is: at the top of the vault by the uuid.
    let (x, y) = app.get(&format!("page-picker-row-{TEST_PAGE}")).center();
    app.move_to(x, y);
    app.move_to(x + 1.0, y);
    app.get_text(TEST_PAGE);
    app.move_to(5.0, 5.0);

    app.key("Return");
    wait_text(&app, &with(&index()));
    app.gone(LINKS);
    assert_eq!(caret(&app), SOURCE.find("\n\nend").unwrap() + index().len());
    app.key("ctrl+z");
    wait_text(&app, &with("[IND"));
    app.key("ctrl+shift+z");
    wait_text(&app, &with(&index()));
    wait_file(&app, &uuid, &with(&index()));

    // Two brackets give the same link, never `[[Title]]`.
    app.type_text(" [[ind");
    app.get(LINKS);
    app.key("Tab");
    wait_text(&app, &with(&format!("{0} {0}", index())));
}

#[test]
fn arrows_choose_and_the_mouse_too() {
    let (app, uuid) = writing(SOURCE);
    third_line(&app);
    app.type_text("[");
    app.get(LINKS);
    let before = caret(&app);
    let marked = || app.tree().into_iter().filter(|n| n.0["selected"] == true && n.visible()).count();
    assert!(marked() >= 1);
    // Two rows: twice down is round to the first again.
    let order = rows(&app);
    assert_eq!(order, [TEST_PAGE, uuid.as_str()]);
    app.key("Down");
    app.key("Down");
    app.key("Up");
    assert_eq!(caret(&app), before);
    app.key("Return");
    wait_text(&app, &with(&format!("[Trip](cerbo:///{uuid})")));

    app.type_text(" [");
    app.get(LINKS);
    app.click(&format!("page-picker-row-{TEST_PAGE}"));
    wait_text(&app, &with(&format!("[Trip](cerbo:///{uuid}) {}", index())));
    assert!(app.get(PAGE).0["focus"] == true);
    app.type_text("!");
    wait_text(&app, &with(&format!("[Trip](cerbo:///{uuid}) {}!", index())));
}

#[test]
fn escape_closes_the_picker_only_and_it_stays_closed() {
    let (app, _) = writing(SOURCE);
    third_line(&app);
    app.type_text("[in");
    app.get(LINKS);
    app.key("Escape");
    app.gone(LINKS);
    assert_eq!(app.state("mode"), "Write");
    app.type_text("d");
    app.settle();
    assert!(app.find(LINKS).is_none(), "closed for this bracket");
    app.type_text(" [in");
    app.get(LINKS);
    app.key("Escape");
    app.gone(LINKS);
    app.key("Escape");
    app.wait_state("mode", &json!("Preview"));
}

#[test]
fn other_ways_to_close_it() {
    let (app, _) = writing(SOURCE);
    third_line(&app);
    let opened = |typed: &str| {
        app.type_text(typed);
        app.get(LINKS);
    };
    opened("[in");
    app.type_text("]");
    app.gone(LINKS);
    opened(" [");
    app.type_text(" ");
    app.gone(LINKS);
    opened("x [in");
    app.key("Left");
    app.gone(LINKS);
    app.key("End");
    app.settle();
    assert!(app.find(LINKS).is_none(), "moving there opens nothing");
    opened(" [in");
    app.key("ctrl+Home");
    app.gone(LINKS);
    third_line(&app);
    opened(" [in");
    app.key("ctrl+f");
    app.get("page-find-entry");
    app.gone(LINKS);
}

#[test]
fn it_says_that_nothing_fits_and_leaves_enter_to_the_text() {
    let (app, _) = writing(SOURCE);
    third_line(&app);
    app.type_text("[zzz");
    app.get(LINKS);
    app.get_text("No Objects Found");
    app.key("Return");
    wait_text(&app, &with("[zzz\n"));
    app.gone(LINKS);
}

#[test]
fn it_stays_closed_where_no_link_goes() {
    let (app, _) = writing("# Trip\n\n\n\n`` code\n\n```\nlist\n```\n\nend\n");
    for line in ["- [", "1. [", "> - [", "![", "\\[", "`a [", "[ "] {
        third_line(&app);
        app.key("shift+Home");
        app.key("Delete");
        app.type_text(line);
        app.settle();
        assert!(app.find(LINKS).is_none(), "{line:?} opens it");
    }
    let code = text(&app).find("list").unwrap() + 4;
    click_at(&app, code);
    app.type_text("[in");
    app.settle();
    assert!(app.find(LINKS).is_none(), "it opens in code");
}

#[test]
fn an_address_is_completed_and_keeps_its_label() {
    let (app, _) = writing(SOURCE);
    third_line(&app);
    app.type_text("[my label](cerbo://ind");
    app.get(LINKS);
    app.key("Return");
    wait_text(&app, &with(&format!("[my label](cerbo:///{TEST_PAGE})")));
}

#[test]
fn a_colon_offers_emoji() {
    let picker = "page-emoji-picker";
    let (app, _) = writing(SOURCE);
    third_line(&app);
    for quiet in ["10:30 ", "https://exa ", ":s ", ":zzzzq "] {
        app.type_text(quiet);
        app.settle();
        assert!(app.find(picker).is_none(), "{quiet:?} opens it");
    }
    app.type_text(":smile");
    app.get(picker);
    let all = rows(&app);
    assert!(all.len() > 1 && all.len() <= 40 && all[0].starts_with("smile"), "{all:?}");
    shot(&app, "editor-emoji-picker");
    app.key("Return");
    app.gone(picker);
    wait_text(&app, &with(&format!("10:30 https://exa :s :zzzzq :{}:", all[0])));
}

#[test]
fn a_brace_offers_the_types_of_the_vault() {
    let picker = "page-mention-picker";
    let (app, uuid) = writing(SOURCE);
    third_line(&app);
    app.type_text("[Berlin]{");
    app.get(picker);
    assert!(rows(&app).len() > 1);
    app.type_text("sch");
    app.wait("schema", || (rows(&app) == ["schema"]).then_some(()));
    app.key("Tab");
    wait_text(&app, &with("[Berlin]{schema:"));
    app.type_text("Place}");
    app.gone(picker);
    wait_file(&app, &uuid, &with("[Berlin]{schema:Place}"));
    // Saving stores what is mentioned.
    let annotations = path(&app, &uuid).with_file_name("annotations.ttl");
    let stored = || std::fs::read_to_string(&annotations).unwrap_or_default();
    app.wait("the mention", || stored().contains("Berlin").then_some(()));
    app.key("shift+Home");
    app.key("Delete");
    app.wait("no mention", || (!stored().contains("Berlin")).then_some(()));
}

/// The view scrolls to what is typed only after the list was asked for.
#[test]
fn it_follows_the_caret_to_the_end_of_a_long_page() {
    let (app, _) = writing(&format!("# Trip\n\n{}", "line\n\n".repeat(60)));
    let at_the_caret = || {
        app.wait("the list below the caret", || {
            let [_, top, ..] = app.find(LINKS).filter(Node::visible)?.bounds();
            let (_, y) = place(&app, caret(&app));
            let [_, first, _, height] = app.get("page-editor-scroller").bounds();
            (y > first && y < first + height && top > y && top < y + 40.0).then_some(())
        });
    };
    app.key("ctrl+End");
    app.type_text("x [");
    at_the_caret();
    app.key("Escape");
    app.gone(LINKS);
    app.type_text("\n\n\n\n[");
    at_the_caret();
    app.key("Escape");
    app.wheel("page-editor-scroller", -100);
    app.wait("the top", || (ed(&app)["scroll"].as_f64() == Some(0.0)).then_some(()));
    app.type_text(" [");
    at_the_caret();
    app.type_text("ind");
    app.key("Return");
    app.wait("the link", || text(&app).ends_with(&index()).then_some(()));
}

#[test]
fn on_a_phone_the_list_is_in_reach() {
    let (app, _) = writing(SOURCE);
    app.as_phone();
    third_line(&app);
    app.type_text("[");
    app.expect_on_screen(LINKS);
    app.expect_on_screen("page-picker-query");
    shot(&app, "editor-link-picker-phone");
    app.click(&format!("page-picker-row-{TEST_PAGE}"));
    wait_text(&app, &with(&index()));
}
