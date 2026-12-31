//! How a page looks in reading mode: Markdown and what Cerbo adds to it.

mod common;

use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::{
    attach, draws, draws_near, follow, in_dark, link, picture, reading, scrolled, settle, top_of,
};

const IMAGE: &str = "b7000137-0000-4000-8000-000000000001";
const PDF: &str = "b7000137-0000-4000-8000-000000000002";

const BROKEN: u32 = 0xdc_2626;
const BROKEN_IN_DARK: u32 = 0xf8_7171;

fn page_key(ui: &Ui) -> String {
    format!("read-page-{}", ui.shell().target().uuid().unwrap())
}

/// Whether this colour is on the page.
fn has_color(ui: &mut Ui, color: u32) -> bool {
    let key = page_key(ui);
    draws(ui, &key, color)
}

/// The weight, whether it slants and the size of the text with these words.
fn style(ui: &Ui, words: &str) -> (f32, bool, f32) {
    let mut all = ui.rt.elements().into_iter();
    let found = all.find(|e| !e.exiting && e.text.as_deref() == Some(words));
    let style = found.and_then(|e| e.text_style);
    let style = style.unwrap_or_else(|| panic!("no {words:?} in {:?}", common::texts(ui)));
    (style.weight, style.italic, style.size)
}

fn shown(vault: &TestVault, home: &TestHome, text: &str) -> Ui {
    let page = vault.page("Start", text);
    let ui = reading(home, vault, &page);
    assert_eq!(vault.read(&page), text, "reading changes nothing");
    ui
}

#[test]
fn markdown_is_drawn_and_not_its_marks() {
    covers!("editor-36");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = "# Head 137\n\nSome **bold** and ~~gone~~ words :rocket: www.example.org/137 \
        and https://example.org/bare.\n\n- [x] Done\n- [ ] Open\n\n> A quote\n\n\
        | Name | Age |\n|---|---|\n| Ann | 137 |\n\n<div onclick=\"x()\">Raw</div>\n\n\
        A <b>tag</b>, a <script>alert(137)</script>.\n";
    let ui = shown(&vault, &home, text);
    assert!(
        ui.says("Some bold and gone words \u{1f680}"),
        "{:?}",
        common::texts(&ui)
    );
    for marks in ["**", "~~", "# Head", "- [", "> A", "|--", ":rocket:"] {
        assert!(!ui.says(marks), "{marks}");
    }
    let (weight, _, size) = style(&ui, "Head 137");
    assert!(weight >= 700.0 && size > 30.0);
    assert!(ui.has("checkbox", "Done") && ui.has("checkbox", "Open"));
    for cell in ["Name", "Age", "Ann", "137"] {
        style(&ui, cell);
    }
    link(&ui, "http://www.example.org/137");
    link(&ui, "https://example.org/bare");
    // Never a tag: what stands in the page is read as text.
    assert!(ui.says("<div onclick=\"x()\">Raw</div>") && ui.says("<b>tag</b>"));
}

#[test]
fn a_page_opens_at_its_top() {
    covers!("editor-36");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let long = "A line of words.\n\n".repeat(100);
    let far = vault.page("Far", &format!("# Top of far\n\n{long}"));
    let text = format!("[Far](cerbo:///{far})\n\n{long}[Down here](cerbo:///{far})");
    let mut ui = shown(&vault, &home, &text);
    for _ in 0..60 {
        ui.scroll("document", "Start", -500.0);
        ui.frame(0.2);
    }
    settle(&mut ui);
    assert!(scrolled(&ui) > 1000.0);
    follow(&mut ui, &format!("cerbo:///{far}"));
    common::until_open(&mut ui, &far);
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 0.0);
    assert!(top_of(&ui, "Top of far").is_some_and(|y| y < 80.0));
}

#[test]
fn links_to_nothing_look_broken() {
    covers!("editor-31", "editor-37");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let plans = vault.page("Plans", "");
    let text = format!("[Plans](cerbo:///{plans}) and [web](https://example.org/137)");
    let mut ui = shown(&vault, &home, &text);
    in_dark(&mut ui, false);
    link(&ui, &format!("cerbo:///{plans}"));
    assert!(!has_color(&mut ui, BROKEN));
    drop(ui);

    let later = "00000137-0000-4000-8000-000000000137";
    let mut ui = shown(&vault, &home, &format!("[Nowhere](cerbo:///{later})"));
    in_dark(&mut ui, false);
    assert!(has_color(&mut ui, BROKEN));
    in_dark(&mut ui, true);
    assert!(has_color(&mut ui, BROKEN_IN_DARK) && !has_color(&mut ui, BROKEN));

    // Made by another program, it is found.
    let meta = "a schema:Article ;\n\tschema:name \"Later\"";
    vault.write_object(later, meta, &[("page.md", b"Here.")]);
    ui.until("it is listed", |s| s.objects().entry(later).is_some());
    ui.frame(0.1);
    assert!(!has_color(&mut ui, BROKEN_IN_DARK));
}

/// The only link to an object is `[Text](cerbo:///<uuid>)`.
#[test]
fn double_brackets_are_plain_text() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Plans", "Here.");
    attach(&vault, IMAGE, "house.png", &picture(137, 100));
    let text = "[[Plans]] or [[Nowhere]] or ![[house.png]] or ![[notes.txt]]";
    let mut ui = shown(&vault, &home, text);
    settle(&mut ui);
    assert!(ui.says(text), "{:?}", common::texts(&ui));
    assert!(ui.rt.links("").is_empty());
    assert!(!ui.has("image", "house.png"));
    let page = ui.shell().target().clone();
    let mut all = ui.rt.elements().into_iter();
    let words = all.find(|e| e.text.as_deref() == Some(text)).unwrap();
    let [x, y, w, h] = words.rect;
    for part in [0.05, 0.25, 0.6] {
        ui.frame(1.0);
        ui.click_at(x + w * part, y + h / 2.0);
    }
    settle(&mut ui);
    assert_eq!(ui.shell().target(), &page);
    assert!(
        ui.shell().objects().by_title("Nowhere").is_empty(),
        "none is made"
    );
}

#[test]
fn escaped_brackets_and_code_stay_text() {
    covers!("editor-37", "editor-42");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = "\\[\\[Plans]] and \\[Berlin]{schema:Place} and `[[Code]]` `[a]{schema:Place}`";
    let ui = shown(&vault, &home, text);
    for words in [
        "[[Plans]]",
        "[Berlin]{schema:Place}",
        "[[Code]]",
        "[a]{schema:Place}",
    ] {
        assert!(ui.says(words), "{words} in {:?}", common::texts(&ui));
    }
    assert!(ui.rt.links("").is_empty());
}

#[test]
fn pictures_of_the_vault_are_drawn() {
    covers!("editor-37", "editor-52");
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, IMAGE, "house.png", &picture(137, 100));
    attach(&vault, PDF, "Guide.pdf", b"%PDF-1.4");
    let own = "c7000137-0000-4000-8000-000000000001";
    let text = format!(
        "![By id](cerbo:///{IMAGE})\n\n![house.png](assets/house.png)\n\n\
         [notes](assets/notes.txt)\n\n![Own](assets/own.png)\n\n\
         [Download PDF](cerbo:///{PDF})\n"
    );
    let meta = "a schema:Article ;\n\tschema:name \"Start\" ;\n\tcerbo:virtualPath \"\"";
    vault.write_object(own, meta, &[("page.md", text.as_bytes())]);
    let assets = vault.object(own).join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("own.png"), picture(60, 30)).unwrap();
    let mut ui = reading(&home, &vault, own);
    settle(&mut ui);
    let size = |name: &str| {
        let found = ui.rt.find_all_by_role("image", name);
        let found = found.first().unwrap_or_else(|| panic!("no picture {name}"));
        [found.rect[2].round(), found.rect[3].round()]
    };
    assert_eq!(size("By id"), [137.0, 100.0]);
    assert_eq!(size("house.png"), [137.0, 100.0]);
    assert_eq!(size("Own"), [60.0, 30.0]);
    // A link to any other file.
    link(&ui, "assets/notes.txt");
    // Red on the left, blue on the right.
    assert!(has_color(&mut ui, 0xdc_2828) && has_color(&mut ui, 0x28_5ac8));

    follow(&mut ui, &format!("cerbo:///{PDF}"));
    let path = vault.object(PDF).join("Guide.pdf");
    ui.until_outside("the PDF opened", |o| o.opened.contains(&path));
}

#[test]
fn a_diagram_is_drawn_in_the_colours_of_the_theme() {
    covers!("editor-37");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = "```mermaid\nflowchart LR\n  A[Start137] --> B[End137]\n```\n";
    let mut ui = shown(&vault, &home, text);
    settle(&mut ui);
    assert!(!ui.says("flowchart LR") && !ui.says("-->"));
    // The words, the arrow, the nodes and the page behind them.
    let light = [0x1a_1a1a, 0x64_748b, 0xf1_f5f9, 0xff_ffff];
    let in_the_dark = [0xe8_eaed, 0x94_a3b8, 0x1e_2535, 0x00_0000];
    for (dark, colors) in [(false, light), (true, in_the_dark)] {
        in_dark(&mut ui, dark);
        let all = ui.rt.elements().into_iter();
        let drawn = all.filter(|e| e.role == "figure" && !e.exiting);
        let figures: Vec<_> = drawn.collect();
        let [diagram] = figures.as_slice() else {
            panic!("one diagram, not {}", figures.len());
        };
        let [_, _, w, h] = diagram.rect;
        assert!(w > 150.0 && h > 30.0, "{w} x {h}");
        // The letters are thin, so no point has quite their colour.
        for (color, off) in colors.into_iter().zip([40, 12, 4, 4]) {
            assert!(
                draws_near(&mut ui, &diagram.path, color, off),
                "no {color:06x} with dark {dark}"
            );
        }
    }
}

#[test]
fn a_broken_diagram_shows_why_and_its_source() {
    covers!("editor-37");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let ui = shown(
        &vault,
        &home,
        "```mermaid\nnotADiagram137\n  A -->\n```\n\nAfter it.",
    );
    let texts = common::texts(&ui);
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("Mermaid: ") && t.len() > 12),
        "{texts:?}"
    );
    assert!(ui.says("notADiagram137\n  A -->") && ui.says("After it."));
}

#[test]
fn one_sees_what_is_selected_in_the_source_of_a_broken_diagram() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = "```mermaid\nnotADiagram137\n  A -->\n```\n";
    let mut ui = shown(&vault, &home, text);
    common::in_dark(&mut ui, false);
    let colors = common::select_line(&mut ui, "notADiagram137");
    assert!(common::are_blue(&colors), "{colors:?}");
}

#[test]
fn a_formula_is_drawn_when_it_is_ready() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = shown(&vault, &home, "Before\n\n```math\nx^{137}\n```\n");
    // Nobody touches anything: only the finished formula draws the page anew.
    ui.until_shown("img", "x^{137}");
    // The other theme needs it in another colour.
    let dark = ui.shell().is_dark();
    common::in_dark(&mut ui, !dark);
    ui.until_shown("img", "x^{137}");
}

#[test]
fn a_mention_tells_its_type() {
    covers!("editor-42");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let made = vault.ontologies();
    let text =
        "To [Berlin]{schema:Place} now.\n\nA [Pie]{my:Soup} there.\n\nOf [Zed]{zz:Widget} no.";
    let mut ui = shown(&vault, &home, text);
    in_dark(&mut ui, false);
    assert!(ui.rt.links("").is_empty(), "no links");
    let tooltip = |ui: &mut Ui, words: &str| {
        let mut all = ui.rt.elements().into_iter();
        let found = all
            .find(|e| e.text.as_deref() == Some(words))
            .expect(words)
            .rect;
        ui.rt
            .pointer_move(found[0] + found[2] / 2.0, found[1] + found[3] / 2.0);
        for _ in 0..40 {
            ui.frame(0.05);
        }
        ui.rt.help_tooltip().map(|(words, _)| words.to_owned())
    };
    let known = tooltip(&mut ui, "Berlin");
    assert_eq!(
        known.as_deref(),
        Some("schema:Place\nhttps://schema.org/Place")
    );
    let own = tooltip(&mut ui, "Pie");
    let iri = format!(
        "my:Soup\ncerbo://{}/{}#Soup",
        vault.entry().id,
        made.kitchen
    );
    assert_eq!(own.as_deref(), Some(iri.as_str()));
    let unknown = tooltip(&mut ui, "Zed");
    assert_eq!(
        unknown.as_deref(),
        Some("zz:Widget\nUnknown prefix \"zz\" in this vault")
    );

    // The warning is seen without the pointer too.
    assert!(has_color(&mut ui, BROKEN));
    let mut ui = shown(&vault, &home, "To [Berlin]{schema:Place} now.");
    in_dark(&mut ui, false);
    assert!(!has_color(&mut ui, BROKEN));
    // The line is as long as one with the word alone.
    let marked = ink(&mut ui);
    let plain = ink(&mut shown(&vault, &home, "To Berlin now."));
    assert!(
        marked >= plain && marked < plain + 10,
        "{marked} and {plain}"
    );
}

/// How far to the right something is drawn on the page.
fn ink(ui: &mut Ui) -> usize {
    in_dark(ui, false);
    let pixels = ui.rt.capture_subtree_pixels(&page_key(ui)).unwrap();
    let (width, all) = (pixels.size().0 as usize, pixels.rgba());
    let dark = |p: &[u8]| p[3] > 100 && p[..3].iter().all(|c| *c < 110);
    let drawn = all.chunks(4).enumerate().filter(|(_, p)| dark(p));
    drawn.map(|(i, _)| i % width).max().expect("some ink")
}

#[test]
fn code_gets_its_colours_near_the_view() {
    covers!("editor-43");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let long = "A line of words.\n\n".repeat(100);
    let text = format!("{long}```rust\nfn answer() -> u32 {{ 137 }}\n```\n");
    let mut ui = shown(&vault, &home, &text);
    in_dark(&mut ui, false);
    assert!(!ui.says("fn answer"));
    for _ in 0..60 {
        ui.scroll("document", "Start", -500.0);
        ui.frame(0.02);
    }
    ui.until_said("fn answer() -> u32 { 137 }");
    for _ in 0..10 {
        ui.frame(0.1);
    }
    let (keyword, number) = (0x7c_4dff, 0xf7_6d47);
    assert!(has_color(&mut ui, keyword) && has_color(&mut ui, number));
    in_dark(&mut ui, true);
    assert!(has_color(&mut ui, 0xc7_92ea) && !has_color(&mut ui, keyword));
}

const TABLE: &str =
    "| Name | Price |\n|---|---|\n| b10 | $1,137 |\n| b9 | |\n| a | 12 % |\n| c | €200 |\n";

/// The words of a column from the top down.
fn column(ui: &Ui, nth: usize) -> Vec<String> {
    let of = |words: &str| top_of(ui, words).unwrap_or_else(|| panic!("no {words}"));
    let rows = [["b10", "$1,137"], ["b9", ""], ["a", "12 %"], ["c", "€200"]];
    let mut rows: Vec<_> = rows.iter().map(|r| (of(r[0]), r[nth])).collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter()
        .map(|(_, words)| words.to_owned())
        .collect()
}

#[test]
fn a_header_sorts_the_rows_it_shows() {
    covers!("editor-81");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Start", TABLE);
    let mut ui = reading(&home, &vault, &page);
    assert_eq!(column(&ui, 0), ["b10", "b9", "a", "c"]);
    ui.click("button", "Sort by Price");
    ui.frame(1.0);
    assert_eq!(column(&ui, 1), ["12 %", "€200", "$1,137", ""]);
    ui.click("button", "Sort by Price, ascending");
    ui.frame(1.0);
    assert_eq!(
        column(&ui, 1),
        ["$1,137", "€200", "12 %", ""],
        "empty ones stay last"
    );
    ui.click("button", "Sort by Name");
    ui.frame(1.0);
    assert_eq!(column(&ui, 0), ["a", "b9", "b10", "c"]);
    // The header has the focus now.
    ui.keys("enter");
    ui.frame(1.0);
    assert_eq!(column(&ui, 0), ["c", "b10", "b9", "a"]);
    assert_eq!(ui.shell().doc().unwrap().text(), TABLE);
    assert_eq!(vault.read(&page), TABLE);

    ui.keys("alt+w");
    ui.frame(1.0);
    ui.keys("alt+r");
    ui.frame(1.0);
    assert_eq!(
        column(&ui, 0),
        ["b10", "b9", "a", "c"],
        "the order is not kept"
    );
}

/// How many empty points are between the mark for the order and the words of
/// this header, which is at the right.
fn before_the_mark(ui: &mut Ui, name: &str) -> usize {
    let key = page_key(ui);
    let [left, top, ..] = ui.look(&key).rect;
    let header = ui.rt.find_all_by_role("button", &format!("Sort by {name}"));
    let [x, y, w, h] = header[0].rect;
    let (x, y) = ((x - left) as usize, (y - top) as usize);
    let (w, h) = (w as usize, h as usize);
    let pixels = ui.rt.capture_subtree_pixels(&key).expect("pixels");
    let (width, bytes) = (pixels.size().0 as usize, pixels.rgba());
    let at = |x: usize, y: usize| &bytes[4 * (y * width + x)..][..4];
    // Without the lines around the cell.
    let (right, rows) = (x + w - 3, y + h / 4..y + 3 * h / 4);
    let back = at(right, rows.start);
    let is_empty = |x: usize| rows.clone().all(|y| at(x, y) == back);
    let columns: Vec<bool> = (x + 3..=right).rev().map(is_empty).collect();
    let next = |from: usize, empty: bool| {
        let found = columns[from..].iter().position(|e| *e == empty);
        from + found.unwrap_or_else(|| panic!("nothing more in {name}"))
    };
    let mark = next(0, false);
    let gap = next(mark, true);
    next(gap, false) - gap
}

#[test]
fn the_mark_of_a_header_keeps_off_its_words() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let table = "| Item | Price |\n|---|---:|\n| a | 1 |\n| b | 137 |\n";
    let mut ui = shown(&vault, &home, table);
    settle(&mut ui);
    let gap = before_the_mark(&mut ui, "Price");
    assert!((3..16).contains(&gap), "{gap} points");
}

#[test]
fn a_double_click_on_a_header_selects_nothing() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = shown(&vault, &home, TABLE);
    ui.frame(1.0);
    let [x, y, w, h] = ui.rt.find_all_by_role("button", "Sort by Name")[0].rect;
    // On the words, not in the middle of a wide cell.
    let words = ui.rt.elements().into_iter();
    let mut words = words.filter(|e| e.text.as_deref() == Some("Name"));
    let at = words.next().expect("the words of the header").rect;
    assert!(at[0] >= x && at[0] + 10.0 < x + w && at[1] >= y && at[1] < y + h);
    for _ in 0..2 {
        ui.click_at(at[0] + 10.0, at[1] + at[3] / 2.0);
    }
    ui.frame(0.0);
    let selected = ui.rt.text_selection().map(|(_, range)| range.len());
    assert_eq!(selected.unwrap_or(0), 0);
    ui.frame(1.0);
    assert_eq!(column(&ui, 0), ["c", "b10", "b9", "a"], "two clicks");
}

#[test]
fn only_the_table_that_does_not_fit_scrolls() {
    covers!("editor-81");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let row = |cell: &str| format!("|{}\n", format!(" {cell} |").repeat(20));
    let wide = [row("Column137"), row("---"), row("value")].concat();
    let page = vault.page("Start", &format!("{wide}\n{TABLE}"));
    let mut ui = reading(&home, &vault, &page);
    settle(&mut ui);
    let sideways = |ui: &Ui| -> Vec<_> {
        let all = ui.rt.elements().into_iter();
        all.filter(|e| e.scroll_axes[0]).collect()
    };
    let boxes = sideways(&ui);
    let page = ui.look(&page_key(&ui)).rect;
    for one in &boxes {
        assert!(
            one.rect[0] + one.rect[2] <= page[0] + page[2],
            "inside the page"
        );
    }
    let last = |ui: &Ui| {
        let all = ui.rt.elements().into_iter();
        let cells = all.filter(|e| e.text.as_deref() == Some("value"));
        cells.map(|e| e.rect[0]).fold(0.0, f32::max)
    };
    let (narrow, before) = (
        ui.rt.find_all_by_role("button", "Sort by Name")[0].rect,
        last(&ui),
    );
    let [x, y, _, h] = boxes[0].rect;
    ui.rt.pointer_move(x + 100.0, y + h / 2.0);
    ui.rt.wheel_xy(x + 100.0, y + h / 2.0, -300.0, 0.0);
    settle(&mut ui);
    assert!(last(&ui) < before - 200.0, "it moved sideways");
    assert_eq!(
        ui.rt.find_all_by_role("button", "Sort by Name")[0].rect,
        narrow
    );
    assert_eq!(scrolled(&ui), 0.0);
}
