//! What is drawn in the text: task boxes, pictures, tables.

mod common;

use cerbruno_shell::Event;
use cerbruno_testkit::{TestHome, Ui, covers};
use common::*;

const PICTURE: &str = "c7000137-0000-4000-8000-000000000001";
const MISSING: &str = "c7000137-0000-4000-8000-000000000002";

#[test]
fn a_task_box_is_ticked_with_a_click() {
    covers!("editor-05");
    let text_before = "# T\nfirst\n\n- [ ] open task 137\n- [x] done\n";
    let (_home, vault, id, mut ui) = page(text_before);
    caret_at(&mut ui, "rst");
    let caret_before = selection(&ui);
    let boxed = text_before.find("[ ]").unwrap();
    let (x, y) = place(&ui, boxed);
    ui.click_at(x, y);
    ui.frame(0.0);
    let after = text_before.replace("[ ]", "[x]");
    assert_eq!(text(&ui), after);
    assert_eq!(selection(&ui), caret_before);
    saved(&mut ui);
    assert_eq!(vault.read(&id), after);
    // One step back, and the other way round.
    ui.keys("ctrl+z");
    assert_eq!(text(&ui), text_before);
    let (x, y) = place(&ui, text_before.find("[x]").unwrap());
    ui.click_at(x, y);
    ui.frame(0.0);
    assert_eq!(text(&ui), text_before.replace("[x]", "[ ]"));
    // On the line of the caret the Markdown shows, and a click only moves it.
    caret_at(&mut ui, "pen task");
    let now = text(&ui).to_owned();
    let (x, y) = place(&ui, boxed + 1);
    ui.click_at(x, y);
    ui.frame(0.0);
    assert_eq!(text(&ui), now);
    assert!((boxed..=boxed + 3).contains(&selection(&ui).0));
}

/// The first element whose key starts so.
fn key(ui: &Ui, start: &str) -> Option<String> {
    let mut elements = ui.rt.elements().into_iter();
    elements.find_map(|e| e.key.filter(|k| k.starts_with(start)))
}

#[test]
fn a_picture_is_shown_in_the_place_of_its_line() {
    covers!("editor-08");
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, PICTURE, "plan.bmp", &picture(320, 137));
    attach(&vault, MISSING, "photo.png", POINTER);
    let line = format!("![The plan](cerbo:///{PICTURE})");
    let text_before = format!(
        "# T\nfirst\n\n{line}\n\nafter\n\n![Photo](cerbo:///{MISSING})\n\nend ![no](http://127.0.0.1/a.png)\n"
    );
    let id = vault.page("Page", &text_before);
    home.git_identity();
    vault.git_init();
    let mut ui = open(&home, &vault, &id);
    ui.until_shown("image", "The plan");
    ui.frame(0.0);
    let shown = key(&ui, "write-picture").unwrap();
    let [_, y, w, h] = ui.look(&shown).rect;
    assert_eq!([w, h], [320.0, 137.0]);
    assert_eq!(seen(&ui, &line), "");
    let after = |ui: &Ui| place(ui, text_before.find("after").unwrap()).1;
    assert!(after(&ui) > y + h);
    // Not downloaded: words in its place, as in the preview.
    assert!(ui.says("Photo: not downloaded"));
    assert_eq!(seen(&ui, "![Photo]"), "");
    // Pictures are not fetched without encryption.
    assert!(seen(&ui, "end").contains("![no](http://127.0.0.1/a.png)"));

    // A click leads to its Markdown, and the picture stays below that.
    let [x, y, _, _] = ui.look(&shown).rect;
    ui.click_at(x + 10.0, y + 10.0);
    ui.frame(0.0);
    ui.frame(0.0);
    assert_eq!(seen(&ui, &line), line);
    let row = place(&ui, text_before.find(&line).unwrap()).1;
    for _ in 0..4 {
        ui.frame(0.05);
    }
    let below = ui.look(&shown).rect;
    assert!(below[1] > row, "{below:?} {row} {:?}", selection(&ui));
}

const TABLE: &str = "# T\nfirst\n\n| Part | Price |\n|:-----|------:|\n| Sink | €137 |\n\
    | A \\| B | [site](https://example.com/137) |\n\nlast\n";

#[test]
fn a_table_is_a_grid_until_the_caret_is_in_it() {
    covers!("editor-09");
    let (_home, vault, id, mut ui) = page(TABLE);
    let table = key(&ui, "write-table").expect("a table");
    assert_eq!(seen(&ui, "| Part"), "");
    assert_eq!(seen(&ui, "|:--"), "");
    for words in ["Part", "Price", "Sink", "€137", "A | B", "site"] {
        assert!(ui.says(words), "{words}");
    }
    let cells: Vec<_> = ui.rt.elements().into_iter().collect();
    let cell = |words: &str| {
        let mut found = cells.iter().filter(|e| e.text.as_deref() == Some(words));
        found.next().unwrap().rect
    };
    // Columns: one starts at the same place, the other ends there.
    assert_eq!(cell("Part")[0], cell("Sink")[0]);
    let end = |r: [f32; 4]| (r[0] + r[2]).round();
    assert_eq!(end(cell("Price")), end(cell("€137")));

    // A link in it.
    let [x, y, w, h] = cell("site");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    ctrl_click(&mut ui, x, y);
    ui.frame(0.0);
    let followed = ui.heard().iter().any(|e| {
        matches!(e, Event::OpenLink { href, from }
            if href == "https://example.com/137" && from.as_deref() == Some(id.as_str()))
    });
    assert!(followed);
    assert!(ui.shows(&table));

    // A click leads to its Markdown.
    ui.click_at(x, y);
    ui.frame(0.0);
    ui.frame(0.0);
    assert!(!ui.shows(&table));
    assert_eq!(seen(&ui, "| Part"), "| Part | Price |");
    assert_eq!(seen(&ui, "|:--"), "|:-----|------:|");
    caret_at(&mut ui, "last");
    assert!(ui.shows(&table));
    assert_eq!(vault.read(&id), TABLE);
}

#[test]
fn arrow_keys_lead_into_a_table() {
    covers!("editor-09");
    let (_home, _vault, _id, mut ui) = page(TABLE);
    let (start, end) = (
        TABLE.find("| Part").unwrap(),
        TABLE.find("\n\nlast").unwrap(),
    );
    let inside = |ui: &Ui| (start..=end).contains(&selection(ui).0);
    caret(&mut ui, start - 1);
    ui.keys("down");
    ui.frame(0.0);
    assert!(inside(&ui), "{:?}", selection(&ui));
    caret(&mut ui, start - 1);
    ui.keys("right");
    ui.frame(0.0);
    assert_eq!(selection(&ui).0, start);
    caret(&mut ui, end + 1);
    ui.keys("up");
    ui.frame(0.0);
    assert!(inside(&ui), "{:?}", selection(&ui));
    caret(&mut ui, end + 1);
    ui.keys("left");
    ui.frame(0.0);
    assert_eq!(selection(&ui).0, end);
}

/// Click to the right of what has this key, in the text.
fn click_beside(ui: &mut Ui, key: &str) {
    ui.rt.update(|_, tx| tx.blur());
    ui.frame(0.0);
    assert!(!ui.look(FIELD).focused);
    let [x, y, w, _] = ui.look(key).rect;
    let [left, _, width, _] = ui.look(FIELD).rect;
    let end = left + width;
    assert!(x + w + 20.0 < end, "there is room beside it");
    ui.click_at(f32::midpoint(x + w, end), y + 10.0);
    ui.frame(0.0);
}

#[test]
fn a_click_beside_a_picture_or_a_table_goes_on_after_it() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, PICTURE, "plan.bmp", &picture(320, 137));
    let line = format!("![The plan](cerbo:///{PICTURE})");
    let text_before = format!("{TABLE}\n{line}\n\nend\n");
    let id = vault.page("Page", &text_before);
    let mut ui = open(&home, &vault, &id);
    ui.until_shown("image", "The plan");
    ui.frame(0.0);
    for (start, last) in [("write-picture", line.as_str()), ("write-table", "137) |")] {
        caret_at(&mut ui, "first");
        let shown = key(&ui, start).unwrap();
        click_beside(&mut ui, &shown);
        assert!(ui.look(FIELD).focused, "{start}");
        let end = text_before.find(last).unwrap() + last.len();
        assert_eq!(selection(&ui), (end, end), "{start}");
    }
}

#[test]
fn what_is_drawn_keeps_its_height_when_the_page_gets_another_width() {
    covers!("editor-09");
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, PICTURE, "plan.bmp", &picture(1370, 1370));
    let words = "many words that need a line of their own ".repeat(6);
    let table = format!("| Part | Why |\n|---|---|\n| Tap | {words}|\n| Sink | short |\n");
    let text = format!("first\n\n{table}\n![Plan](cerbo:///{PICTURE})\n\n{table}\nlast\n");
    let id = vault.page("Page", &text);
    // Where the last line is, and how high everything drawn above it is.
    let places = |ui: &mut Ui| {
        for _ in 0..3 {
            ui.frame(0.0);
        }
        let elements = ui.rt.elements().into_iter();
        let drawn = elements.filter(|e| {
            let key = e.key.as_deref().unwrap_or_default();
            ["write-row", "write-table", "write-picture"]
                .iter()
                .any(|k| key.starts_with(k))
        });
        let mut heights: Vec<f32> = drawn.map(|e| e.rect[3]).collect();
        let last = common::text(ui).find("last").unwrap();
        heights.push(place(ui, last).1 - ui.look(FIELD).rect[1]);
        heights
    };
    let sized = |width: f32| {
        let mut ui = open(&home, &vault, &id);
        ui.until_shown("image", "Plan");
        ui.resize(width, 2600.0);
        caret_at(&mut ui, "first");
        ui
    };
    let mut ui = sized(1370.0);
    let wide = places(&mut ui);
    ui.resize(700.0, 2600.0);
    let narrow = places(&mut ui);
    assert_eq!(narrow.len(), 7, "{narrow:?}");
    assert_ne!(narrow, wide);
    assert_eq!(narrow, places(&mut sized(700.0)), "as if it had opened so");
    ui.resize(1370.0, 2600.0);
    assert_eq!(places(&mut ui), wide, "and back");
    // A key changes none of it.
    typed(&mut ui, "137 ");
    let after = places(&mut ui);
    assert_eq!(after[..6], wide[..6]);
}
