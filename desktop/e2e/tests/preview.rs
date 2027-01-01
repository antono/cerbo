//! Read mode, with the area alone. What needs the editor is in
//! `preview_app.rs`; how each block is drawn is tested in
//! `desktop/markdown/tests/view.rs`.

mod preview_files;

use cerbo_gtk_e2e::*;
use preview_files::*;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

const SAMPLE: &str = "\
# Preview Sample

Berlin is [a city](cerbo:///ba079793-b2ff-4ca6-ba88-8764ce6668c3) and [far away](cerbo://00000000-0000-4000-8000-0000000000ff/ba079793-b2ff-4ca6-ba88-8764ce6668c3).
See [[Index]] (plain text) and [the end](#the-end), but not [old](old/page.md). Double click here.

| City | People |
|---|--:|
| Berlin | 137 |
| Rome | 20 |
| Oslo | 9 |

```rust
fn main() { println!(\"137\"); }
```

![A blue half](cerbo:///a7000137-0000-4000-8000-000000000001)

```mermaid
flowchart LR
  A[Write] --> B[Read]
```

## The End

Last words.
";

fn long(lines: usize) -> String {
    let mut text = "# Long\n\n".to_string();
    (1..=lines).for_each(|i| text.push_str(&format!("Paragraph {i} of the page.\n\n")));
    text
}

#[test]
fn a_page_is_drawn_with_all_its_blocks() {
    let it = alone(&[("Preview Sample", SAMPLE)]);
    it.open_page(0);
    let app = &it.app;
    for widget in ["page-image", "mermaid-diagram"] {
        app.wait(widget, || app.tree().into_iter().any(|n| n.name() == widget).then_some(()));
    }
    app.as_desktop();
    app.screenshot("preview-light.png");
    text_at(app, "Preview Sample");
    app.as_phone();
    text_at(app, "Preview Sample");
    let page = app.get("page-preview").bounds();
    assert!(page[2] <= f64::from(PHONE.0), "nothing makes the page wider than the phone: {page:?}");
    app.screenshot("preview-phone.png");
}

#[test]
fn links_go_where_they_say() {
    let it = alone(&[("Preview Sample", SAMPLE)]);
    let app = &it.app;
    it.open_page(0);
    click_word(app, "far away");
    app.get_text("Links to other vaults cannot be opened yet.");
    app.wait_state("open", &json!(it.pages[0]));
    click_word(app, "old");
    app.wait_state("open", &json!(it.pages[0]));
    click_word(app, "a city");
    app.wait_state("open", &json!(TEST_PAGE));
    it.open_page(0);
    // Double brackets are text, like the words around them.
    click_word(app, "Index");
    click_word(app, "plain text");
    app.settle();
    assert_eq!(app.state("open"), json!(it.pages[0]));
    assert_eq!(app.state("mode"), json!("Preview"));
}

#[test]
fn a_link_in_the_page_and_the_keys_move_it() {
    let text = format!("[Down](#bottom)\n\n{}\n## Bottom\n\n{}", long(60), long(60));
    let it = alone(&[("Jumps", &text)]);
    let app = &it.app;
    it.open_page(0);
    assert_eq!(scrolled(app, "page-preview"), 0.0);
    click_word(app, "Down");
    wait_at_top(app, "Bottom");
    let here = scrolled(app, "page-preview");
    app.key("j");
    assert!((scrolled(app, "page-preview") - here - 100.0).abs() <= 1.0);
    app.key("Down");
    assert!((scrolled(app, "page-preview") - here - 200.0).abs() <= 1.0);
    app.key("k");
    app.key("Up");
    assert!((scrolled(app, "page-preview") - here).abs() <= 1.0);
    // Another page starts at its top.
    it.open(TEST_PAGE);
    it.open_page(0);
    assert_eq!(scrolled(app, "page-preview"), 0.0);
}

#[test]
fn keys_scroll_on_a_layout_without_latin_letters() {
    let it = alone(&[("Long", &long(100))]);
    let app = &it.app;
    it.open_page(0);
    text_at(app, "Paragraph 1 ");
    app.relabel_key('j', 'о');
    app.key("о");
    app.wait("the page to move", || (scrolled(app, "page-preview") > 90.0).then_some(()));
}

#[test]
fn a_double_click_selects_the_word() {
    let it = alone(&[("Preview Sample", SAMPLE)]);
    let app = &it.app;
    it.open_page(0);
    let selects = |line: &str, word: &str| {
        let [x, y, _, h] = text_at(app, line);
        double_click_at(app, (x + 6.0, y + h / 2.0));
        app.screenshot("preview-double-click.png");
        app.key("ctrl+c");
        app.wait(word, || (app.copied().trim() == word).then_some(()));
        assert_eq!(app.state("mode"), json!("Preview"));
    };
    selects("Double click", "Double");
    app.as_phone();
    // The page is laid out anew.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    app.copy("text/plain", b"nothing");
    selects("Double click", "Double");
}

#[test]
fn a_change_on_disk_is_shown_and_the_place_stays() {
    let it = alone(&[("Long", &long(100))]);
    let app = &it.app;
    it.open_page(0);
    text_at(app, "Paragraph 1 ");
    for _ in 0..8 {
        app.key("j");
    }
    scrolled(app, "page-preview");
    let before = text_at(app, "Paragraph 35 ");
    let file = it.vault().join("vault").join(&it.pages[0]).join("page.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("Paragraph 2 of the page.", "Two\n\nnew\n\nparagraphs")).unwrap();
    app.wait("the new text", || app.state("text").as_str().unwrap().contains("paragraphs").then_some(()));
    app.settle();
    let after = text_at(app, "Paragraph 35 ");
    assert!((after[1] - before[1]).abs() <= 1.0, "{before:?} {after:?}");
}

#[test]
fn a_picture_that_comes_later_takes_its_place() {
    const LATE: &str = "a7000137-0000-4000-8000-000000000009";
    let it = alone(&[("Late", &format!("![Late](cerbo:///{LATE})\n"))]);
    let app = &it.app;
    it.open_page(0);
    app.get_text("Late");
    assert!(app.find("page-image").is_none());
    attach(&it.vault(), LATE, "late.png", "image/png", &png(40, 40));
    app.get("page-image");
}

#[test]
fn a_large_page_opens_soon_and_reading_writes_nothing() {
    let mut text = "# Large Page\n\n".to_string();
    for i in 1.. {
        if text.len() >= 137 * 1024 {
            break;
        }
        text.push_str(&format!(
            "## Section {i}\n\nParagraph {i} has **bold**, _italic_, `code` and a [link](https://example.com/{i}).\n\n\
             - item {i}.1\n  - nested\n\n- [ ] open task {i}\n\n> Quote {i}.\n\n| key | value |\n| --- | --- |\n| row | {i} |\n\n\
             ```ts\nconst answer{i} = {i} * 137;\n```\n\n"
        ));
    }
    let it = alone(&[("Large Page", &text)]);
    let app = &it.app;
    let folder = it.vault().join("vault").join(&it.pages[0]);
    let stamps = || {
        let files = std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap());
        let mut all: Vec<_> = files.map(|f| (f.file_name(), f.metadata().unwrap().modified().unwrap())).collect();
        all.sort();
        all
    };
    let before = stamps();
    let start = std::time::Instant::now();
    it.open(&it.pages[0].clone());
    text_at(app, "Large Page");
    // A generous limit for a debug build on a busy machine.
    assert!(start.elapsed().as_secs() < 5, "it took {:?}", start.elapsed());
    app.key("j");
    app.wait("the page to move", || (scrolled(app, "page-preview") > 0.0).then_some(()));
    assert_eq!(stamps(), before);
}

#[test]
fn annotations_name_their_type() {
    let text = "In [Berlin]{schema:Place} and [Bonn]{nope:Thing}, \\[Not]{schema:Place} and `[code]{schema:Place}`.\n";
    let it = alone(&[("Places", text)]);
    let app = &it.app;
    it.open_page(0);
    text_at(app, "Berlin");
    assert_eq!(app.get("page-preview").text(), "In Berlin and Bonn, [Not]{schema:Place} and [code]{schema:Place}.");
    for (word, tip) in [
        ("Berlin", "schema:Place\nhttps://schema.org/Place"),
        ("Bonn", "nope:Thing\nUnknown prefix \"nope\" in this vault"),
    ] {
        point_at(app, word);
        app.get_text(tip);
        app.screenshot(&format!("preview-annotation-{word}.png"));
        app.move_to(5.0, 5.0);
        app.wait("the tip to go", || app.find_text(tip).is_none().then_some(()));
    }
    click_word(app, "Berlin");
    assert_eq!(app.state("open"), json!(it.pages[0]), "it is no link");
}

/// A web server with one picture, `/dot.png`; answers its address.
fn picture_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let found = lines.next().unwrap_or_default().starts_with("GET /dot.png ");
            lines.take_while(|l| !l.is_empty()).for_each(drop);
            let (status, body) = if found { ("200 OK", png(40, 40)) } else { ("404 Not Found", Vec::new()) };
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = (&stream).write_all(&[head.into_bytes(), body].concat());
        }
    });
    format!("http://{address}")
}

#[test]
fn a_picture_comes_from_the_web() {
    let server = picture_server();
    let it = alone(&[("Web", &format!("![Web]({server}/dot.png)\n\n![No such picture]({server}/none.png)\n"))]);
    let app = &it.app;
    it.open_page(0);
    // It has no size until the page is laid out with it.
    app.wait("the picture in its own size", || {
        let [.., width, _] = app.find("page-image")?.bounds();
        (40.0..60.0).contains(&width).then_some(())
    });
    app.get_text("No such picture");
    assert_eq!(app.tree().iter().filter(|n| n.name() == "page-image").count(), 1);
}

#[test]
fn an_attachment_that_is_not_downloaded_says_so_until_it_is() {
    let pointer = format!("version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 137\n", "a".repeat(64));
    let text = format!("# Far\n\nA [link](cerbo:///{FAR}) to it.\n\n![Far away](cerbo:///{FAR})\n");
    let it = alone_with(&[("Far", &text)], |vault| {
        attach(vault, FAR, "far.png", "image/png", pointer.as_bytes());
        commit_all(vault);
    });
    let app = &it.app;
    it.open_page(0);
    app.get("attachment-not-downloaded");
    app.get_text("Far away: not downloaded");
    point_at(app, "link");
    app.get("link-href-popover");
    app.wait("the reason", || {
        app.tree().iter().any(|n| n.visible() && n.text().ends_with("the next sync downloads it")).then_some(())
    });
    app.screenshot("preview-not-downloaded.png");
    app.move_to(5.0, 5.0);

    app.click_text("Attachments");
    app.get("attachment-tag");
    assert!(!app.get("attachment-open").enabled());
    it.open(FAR);
    app.wait("the reason", || {
        app.tree().iter().any(|n| n.visible() && n.text().starts_with("far.png is not downloaded: ")).then_some(())
    });

    std::fs::write(it.vault().join("vault").join(FAR).join("far.png"), png(40, 40)).unwrap();
    app.wait("the picture", || (app.get("image-size").text() == "40 × 40").then_some(()));
    it.open_page(0);
    app.get("page-image");
    assert!(app.find("attachment-not-downloaded").is_none());
    app.click_text("Attachments");
    app.gone("attachment-tag");
    assert!(app.get("attachment-open").enabled());
}

#[test]
fn a_placeholder_turns_into_the_picture_on_the_open_page() {
    let pointer = format!("version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 137\n", "a".repeat(64));
    let it = alone_with(&[("Far", &format!("# Far\n\n![Far away](cerbo:///{FAR})\n"))], |vault| {
        attach(vault, FAR, "far.png", "image/png", pointer.as_bytes());
        commit_all(vault);
    });
    let app = &it.app;
    it.open_page(0);
    app.get("attachment-not-downloaded");
    assert!(app.find("page-image").is_none());
    std::fs::write(it.vault().join("vault").join(FAR).join("far.png"), png(40, 40)).unwrap();
    app.get("page-image");
    app.gone("attachment-not-downloaded");
    assert_eq!(app.state("open"), json!(it.pages[0]));
}

#[test]
fn a_link_in_a_table_shows_its_address() {
    let it = alone(&[("Table", "| Far | None |\n|---|---|\n| [website](https://example.com/137) | [empty](#) |\n")]);
    let app = &it.app;
    it.open_page(0);
    let point = |text: &str| {
        app.settle();
        let (x, y) = app.get_text(text).center();
        app.move_to(x, y);
        app.move_to(x + 1.0, y);
    };
    at_rest(app, "website");
    point("website");
    app.get("link-href-popover");
    app.get_text("https://example.com/137");
    app.screenshot("preview-table-address.png");
    app.move_to(5.0, 5.0);
    app.gone("link-href-popover");
    point("empty");
    app.settle();
    assert!(app.find("link-href-popover").is_none());
}

#[test]
fn a_table_sorts_and_scrolls_alone() {
    let wide = |cell: &str| (1..=20).map(|n| format!("| {cell} {n} of the row ")).collect::<String>() + "|\n";
    let text = format!(
        "| Town | People |\n|---|--:|\n| Rome | 20 |\n| Berlin | 137 |\n| Oslo | 9 |\n\n{}{}|\n{}",
        wide("Head"),
        "|---".repeat(20),
        wide("Cell"),
    );
    let it = alone(&[("Tables", &text)]);
    let app = &it.app;
    it.open_page(0);
    let order = || {
        let mut all: Vec<_> = ["Rome", "Berlin", "Oslo"].map(|t| (app.get_text(t).bounds()[1], t)).to_vec();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|(_, t)| t).collect::<Vec<_>>()
    };
    assert_eq!(order(), ["Rome", "Berlin", "Oslo"]);
    app.click_text("People");
    app.wait("the order by number", || (order() == ["Oslo", "Rome", "Berlin"]).then_some(()));
    app.key("Return");
    app.wait("the other way", || (order() == ["Berlin", "Rome", "Oslo"]).then_some(()));
    app.screenshot("preview-table-sorted.png");
    app.wait_state("mode", &json!("Preview"));

    let at = |text: &str| app.get_text(text).bounds()[0];
    // A shadow is on each edge that hides something: whether the pixels just
    // inside the left and right edge differ from the ground of the row.
    let shadows = |cell: &str, name: &str| {
        let row = app.get_text(cell).bounds()[1] + 3.0;
        let tables = app.tree().into_iter().filter(|n| n.name() == "markdown-table" && n.visible());
        let table = tables.map(|n| n.bounds()).find(|b| b[1] < row && row < b[1] + b[3]).expect("its table");
        let shot = app.screenshot(name);
        let at = |x: f64| pixel(&shot, (x, row));
        // At most one of the three is a line between columns.
        let [a, b, c] = [0.0, 4.0, 8.0].map(|x| at(table[0] + table[2] / 2.0 + x));
        let ground = if a == b || a == c { a } else { b };
        let (left, right) = (table[0], table[0] + table[2]);
        [[left + 2.0, left + 3.0, left + 5.0], [right - 3.0, right - 4.0, right - 6.0]]
            .map(|edge| edge.into_iter().any(|x| at(x) != ground))
    };
    let wide = |name: &str| shadows("Cell 1 of the row", name);
    // The tooltip of the header must not cover the table.
    app.move_to(450.0, 500.0);
    app.settle();
    assert_eq!(shadows("Rome", "preview-table-start.png"), [false, false], "all of it is there");
    assert_eq!(wide("preview-table-start.png"), [false, true]);

    // The arrows move the wide one when it has the focus, to its ends.
    let start = at("Cell 1 of the row");
    app.click_text("Head 1 of the row");
    app.key("Right");
    app.wait("the arrow to move it", || (at("Cell 1 of the row") < start - 20.0).then_some(()));
    assert_eq!(wide("preview-table-middle.png"), [true, true]);
    app.key("Left");
    app.key("Left");
    app.wait("it to move back", || (at("Cell 1 of the row") == start).then_some(()));
    let before = at("Cell 20 of the row");
    (0..80).for_each(|_| app.key("Right"));
    app.wait("it to move to its end", || (at("Cell 20 of the row") < before - 300.0).then_some(()));
    assert_eq!(wide("preview-table-end.png"), [true, false]);
    (0..80).for_each(|_| app.key("Left"));
    app.wait("it to move back", || (at("Cell 1 of the row") == start).then_some(()));

    // The wheel to the side moves the wide one only.
    let (town, cell) = (at("Town"), at("Cell 1 of the row"));
    let (x, y) = app.get_text("Cell 2 of the row").center();
    app.move_to(x, y);
    for _ in 0..3 {
        app.button(7, true);
        app.button(7, false);
    }
    app.wait("the table to move", || (at("Cell 1 of the row") < cell - 50.0).then_some(()));
    assert_eq!(at("Town"), town);
    app.screenshot("preview-table-scrolled.png");
}
