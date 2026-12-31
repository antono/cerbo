//! Where the caret and the view are, and pictures in the text.
mod editor;

use cerbo_gtk_e2e::*;
use editor::*;
use serde_json::json;

const PICTURE: &str = "11111111-1111-4111-8111-000000000137";
const FAR: &str = "11111111-1111-4111-8111-000000000138";

fn lines() -> String {
    let lines: String = (0..137).map(|n| format!("line {n} of the page\n\n")).collect();
    format!("# Trip\n\n{lines}")
}

fn scroll(app: &App) -> f64 {
    ed(app)["scroll"].as_f64().unwrap()
}

/// Go up from the end, and wait until the view rests.
fn walk(app: &App) -> (usize, f64) {
    app.key("ctrl+End");
    for _ in 0..30 {
        app.key("Up");
    }
    let (mut before, mut times) = (-1.0, 0);
    let rests = app.wait("the view to rest", || {
        let now = scroll(app);
        times = if now == before { times + 1 } else { 0 };
        before = now;
        app.settle();
        (times > 5).then_some(now)
    });
    (caret(app), rests)
}

fn expect_place(app: &App, (byte, offset): (usize, f64)) {
    ready(app);
    wait_caret(app, byte);
    app.wait("the old place", || ((scroll(app) - offset).abs() <= 2.0).then_some(()));
}

#[test]
fn a_page_comes_back_where_it_was_left() {
    let source = lines();
    let (app, uuid) = writing(&source);
    // Never edited: the second line, at the top.
    assert_eq!((caret(&app), scroll(&app)), (7, 0.0));
    let left = walk(&app);
    assert!(left.1 > 500.0);
    for _ in 0..2 {
        app.probe("open", json!(TEST_PAGE));
        app.wait_state("open", &json!(TEST_PAGE));
        ready(&app);
        app.probe("open", json!(uuid));
        app.wait_state("open", &json!(uuid));
        wait_text(&app, &source);
        expect_place(&app, left);
        assert!(app.get(PAGE).0["focus"] == true);
        // The same after the preview.
        app.key("ctrl+e");
        app.key("ctrl+e");
        expect_place(&app, left);
    }
    // The page got shorter: its end.
    app.probe("open", json!(TEST_PAGE));
    app.wait_state("open", &json!(TEST_PAGE));
    ready(&app);
    replace_file(&path(&app, &uuid), "# Trip\n\nshort\n");
    app.probe("open", json!(uuid));
    app.wait_state("open", &json!(uuid));
    wait_text(&app, "# Trip\n\nshort\n");
    ready(&app);
    wait_caret(&app, "# Trip\n\nshort\n".len());
}

#[test]
fn another_page_is_read_from_its_start() {
    let (app, uuid) = whole(&lines());
    let place = || app.probe("scroll.place", json!({ "widget": "page-preview" }))["value"].as_f64();
    app.wheel("page-preview", 20);
    app.wait("a place further down", || (place() > Some(500.0)).then_some(()));
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
    app.click(&format!("tree-row-{uuid}"));
    app.wait_state("open", &json!(uuid));
    app.get("page-preview");
    app.wait("the start", || (place() == Some(0.0)).then_some(()));
}

#[test]
fn the_place_is_there_after_a_restart() {
    let (mut app, uuid) = whole(&lines());
    write(&app);
    let left = walk(&app);
    app.key("ctrl+q");
    assert!(app.wait_exit());
    let kept = std::fs::read_to_string(app.root().join("config/cerbo/cursor.toml")).unwrap();
    assert!(kept.contains(&uuid) && !kept.contains(TEST_PAGE), "{kept}");
    app.reopen(&[]);
    app.wait_state("open", &json!(uuid));
    write(&app);
    expect_place(&app, left);
}

#[test]
fn the_outline_jumps_in_the_text() {
    let body: String = (1..=30).map(|n| format!("## Section {n}\n\n{}", "text of 137\n\n".repeat(6))).collect();
    let source = format!("# Trip\n\n{body}");
    let (app, _) = whole(&source);
    write(&app);
    app.click("header-right-panel");
    app.click("right-tab-outline");
    app.click_text("Section 7");
    let at = source.find("## Section 7\n").unwrap();
    wait_caret(&app, at);
    app.wait_state("heading", &json!(7));
    app.wait("the heading at the top", || {
        let [_, top, ..] = app.get("page-editor-scroller").bounds();
        (place(&app, at).1 < top + 50.0).then_some(())
    });
    app.wheel("page-editor-scroller", 20);
    app.wait("a later heading", || (app.state("heading").as_u64() > Some(7)).then_some(()));
}

fn image(app: &App, n: usize) -> Option<[f64; 4]> {
    app.tree().iter().filter(|n| n.name() == "editor-image" && n.visible()).nth(n).map(Node::bounds)
}

fn wait_images(app: &App, count: usize) {
    app.wait(&format!("{count} pictures"), || {
        (image(app, count - 1).is_some() && image(app, count).is_none()).then_some(())
    });
    app.settle();
}

#[test]
fn a_picture_stands_for_its_line_or_below_it() {
    let source = format!(
        "# Trip\n\nbefore\n\n![one](cerbo:///{PICTURE})\n\nin ![two](cerbo:///{PICTURE}) line\n\n![old](assets/river.png)\n\nend\n"
    );
    let (app, uuid) = writing_with(&source, |setup| {
        attach(&setup.vault_path(), PICTURE, "a.png", &png(137, 60));
        let old = setup.vault_path().join("trip/assets");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("river.png"), png(50, 50)).unwrap();
    });
    app.key("ctrl+End");
    wait_images(&app, 3);
    app.wait("the pictures", || {
        (app.tree().iter().filter(|n| n.name() == "page-image" && n.visible()).count() == 3).then_some(())
    });
    app.settle();
    let y = |what: &str| place(&app, source.find(what).unwrap()).1;
    // Alone on its line it is there instead of the text; in a line, below it.
    assert!(shown(&app).contains("before\n\n\n\nin "), "{}", shown(&app));
    let [_, top, _, height] = image(&app, 0).unwrap();
    assert!(height >= 40.0 && top > y("before") && top + height < y("in !["));
    let [_, top, _, height] = image(&app, 1).unwrap();
    assert!(top > y("in ![") && top + height < image(&app, 2).unwrap()[1]);
    shot(&app, "editor-pictures");

    // The caret on it: its Markdown, and the picture below that.
    let one = source.find("![one]").unwrap();
    click_at(&app, source.find("before").unwrap() + 2);
    app.key("Down");
    app.key("Down");
    app.wait("the Markdown", || shown(&app).contains("![one](cerbo:///").then_some(()));
    assert!((one..=one + 60).contains(&caret(&app)));
    app.wait("the picture below", || (image(&app, 0)?[1] > place(&app, one).1).then_some(()));
    app.as_phone();
    app.wait("a picture that fits", || {
        let [x, _, w, _] = image(&app, 0)?;
        (x >= 0.0 && x + w <= 390.0).then_some(())
    });
    assert_eq!(file(&app, &uuid), source);
}

#[test]
fn a_picture_that_is_not_downloaded_says_so_until_it_is() {
    let pointer = format!("version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 137\n", "a".repeat(64));
    let (app, _) = whole_with(&format!("# Trip\n\n![Far away](cerbo:///{FAR})\n\nend\n"), |setup| {
        attach(&setup.vault_path(), FAR, "far.png", pointer.as_bytes());
        commit_all(&setup.vault_path());
    });
    write(&app);
    app.key("ctrl+End");
    app.get("attachment-not-downloaded");
    app.get_text("Far away: not downloaded");
    std::fs::write(app.vault().join("vault").join(FAR).join("far.png"), png(40, 40)).unwrap();
    app.wait("the picture", || app.tree().iter().any(|n| n.name() == "page-image" && n.visible()).then_some(()));
    app.gone("attachment-not-downloaded");
}
