//! Read mode, with the area alone. What needs the editor is in
//! `preview_app.rs`; how each block is drawn is tested in
//! `desktop/markdown/tests/view.rs`.

mod preview_files;

use cerbo_gtk_e2e::*;
use preview_files::*;
use serde_json::json;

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
    click_word(app, "Index");
    app.wait_state("open", &json!(TEST_PAGE));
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
fn a_double_click_on_text_starts_writing() {
    let it = alone(&[("Preview Sample", SAMPLE)]);
    let app = &it.app;
    it.open_page(0);
    let at = middle(text_at(app, "a city"));
    app.press_at(1, at);
    app.wait_state("open", &json!(TEST_PAGE));
    app.wait_state("mode", &json!("Preview"));
    it.open_page(0);
    let at = middle(text_at(app, "Double"));
    double_click_at(app, at);
    app.wait_state("mode", &json!("Write"));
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
