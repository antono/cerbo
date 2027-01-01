//! The syntax is hidden except where the caret is.

mod common;

use cerbruno_shell::Mode;
use cerbruno_testkit::{TestHome, covers};
use common::*;
use rune::DecorationStyle;

const PAGE: &str = "# Title\nplain\n\n## Section 137\n\nSome **bold**, *it*, ~~old~~, `code` and \
    [a link](https://example.com/137) here.\n\nNext words.\n\n- one\n\n> said\n\n```rust\nlet x;\n```\nend\n";

#[test]
fn syntax_is_hidden_away_from_the_caret() {
    covers!("editor-02");
    let (_home, vault, id, mut ui) = page(PAGE);
    assert_eq!(seen(&ui, "Section"), "Section 137");
    assert_eq!(
        seen(&ui, "bold"),
        "Some bold, it, old, code and a link here."
    );
    // A bullet is drawn in the place of the mark.
    assert_eq!(seen(&ui, "said"), "said");
    assert_eq!(seen(&ui, "```rust"), "");
    let height = |ui: &cerbruno_testkit::Ui, part: &str| {
        let at = text(ui).find(part).unwrap();
        ui.rt.text_line(FIELD, at).unwrap().rect[3]
    };
    assert!(height(&ui, "Section") > height(&ui, "plain"));

    caret_at(&mut ui, "old~~");
    let line = "Some bold, it, ~~old~~, code and a link here.";
    assert_eq!(seen(&ui, "bold"), line);
    caret_at(&mut ui, "tion 137");
    assert_eq!(seen(&ui, "Section"), "## Section 137");
    assert_eq!(
        seen(&ui, "bold"),
        "Some bold, it, old, code and a link here."
    );
    caret_at(&mut ui, "aid");
    assert_eq!(seen(&ui, "said"), "> said");
    caret_at(&mut ui, "let x");
    assert_eq!(seen(&ui, "```rust"), "```rust");

    // From within the link to the next paragraph.
    let from = PAGE.find("link]").unwrap();
    let to = PAGE.find("Next").unwrap() + 2;
    select(&mut ui, from, to);
    let line = "Some bold, it, old, code and [a link](https://example.com/137) here.";
    assert_eq!(seen(&ui, "bold"), line);
    assert_eq!(vault.read(&id), PAGE);
}

#[test]
fn the_text_is_never_changed_by_what_is_shown() {
    covers!("editor-01");
    let page_text = "# T\r\n\n*  odd   list\n+ [ ]  x\n\n| a|b |\n|-|:-:|\n|1 | 2|\n\n\
        ```rust\nlet  x ;\n```\nA word here.\n\n\n";
    let (_home, vault, id, mut ui) = page(page_text);
    let before = vault.modified(&id);
    ui.keys("ctrl+home");
    for _ in 0..page_text.len() {
        ui.keys("right");
    }
    for _ in 0..page_text.lines().count() {
        ui.keys("up");
    }
    for mode in [Mode::Read, Mode::Write] {
        ui.keys("ctrl+e");
        settle(&mut ui);
        assert_eq!(ui.shell().mode(), mode);
    }
    assert_eq!(vault.read(&id), page_text);
    assert_eq!(vault.modified(&id), before, "it was written");

    let word = page_text.find("word").unwrap();
    select(&mut ui, word, word + 4);
    typed(&mut ui, "137 words");
    saved(&mut ui);
    assert_eq!(vault.read(&id), page_text.replace("word", "137 words"));
}

#[test]
fn the_caret_skips_what_is_hidden() {
    covers!("editor-03");
    let (_home, _vault, _id, mut ui) = page(PAGE);
    // Into the link: it opens, and the caret walks through it.
    let link = PAGE.find("[a link]").unwrap();
    caret(&mut ui, link - 1);
    assert!(!seen(&ui, "bold").contains("https"));
    let mut at = link - 1;
    for _ in 0.."[a link](https://".len() {
        ui.keys("right");
        at += 1;
        assert_eq!(selection(&ui), (at, at));
        assert!(seen(&ui, "bold").contains("[a link](https://example.com/137)"));
    }
    // The fourth character one sees of the heading.
    let c = PAGE.find("tion 137").unwrap();
    let (x, y) = place(&ui, c);
    ui.click_at(x - 2.0, y);
    ui.frame(0.0);
    assert_eq!(selection(&ui), (c, c));
    assert_eq!(seen(&ui, "Section"), "## Section 137");
    ui.keys("home");
    assert_eq!(selection(&ui).0, PAGE.find("## Sec").unwrap());
    ui.keys("end");
    assert_eq!(selection(&ui).0, PAGE.find(" 137\n").unwrap() + 4);
    // Past the hidden end of the bold word with one key each.
    caret_at(&mut ui, "Some");
    for _ in 0.."Some **bold**, ".len() {
        ui.keys("right");
    }
    assert_eq!(selection(&ui).0, PAGE.find("*it*").unwrap());
}

#[test]
fn code_has_the_colours_of_its_language() {
    covers!("editor-06");
    let text = "Words above.\n\n```ts\nconst answer = 137;\nconst said = 'hello';\n```\n\n\
        ```nolanguage\nconst other = 5;\n```\n\n```\nconst bare = 6;\n```\n";
    let (_home, vault, id, mut ui) = page(text);
    let dark = [("const", 0xc792ea), ("137", 0xf78c6c), ("hello", 0xc3e88d)];
    for (part, color) in dark {
        until_ink(&mut ui, part, color);
    }
    let plain = ink(&mut ui, "above").0;
    assert_eq!(ink(&mut ui, "other").0, plain, "a language nobody knows");
    assert_eq!(ink(&mut ui, "bare").0, plain, "no language");

    // With the caret in it, and while one types there.
    caret_at(&mut ui, "37;");
    assert_eq!(seen(&ui, "```ts"), "```ts");
    typed(&mut ui, "2");
    assert!(is_color(ink(&mut ui, "const").0, 0xc792ea));
    assert!(is_color(ink(&mut ui, "hello").0, 0xc3e88d));
    until_ink(&mut ui, "1237", 0xf78c6c);

    ui.keys("ctrl+t");
    ui.frame(1.0);
    let light = [("const", 0x7c4dff), ("1237", 0xf76d47), ("hello", 0x91b859)];
    for (part, color) in light {
        until_ink(&mut ui, part, color);
    }
    saved(&mut ui);
    assert_eq!(vault.read(&id), text.replace("137", "1237"));
}

#[test]
fn a_link_shows_whether_it_leads_somewhere() {
    covers!("editor-07");
    const ACCENT: u32 = 0x60a5fa;
    const RED: u32 = 0xdc2626;
    let home = TestHome::new();
    let vault = home.vault("notes");
    let town = vault.page("Town", "# Town\n");
    let gone = "99999999-0000-4000-8000-000000000137";
    let text = format!(
        "Words above.\n\n[Harbour](cerbo:///{town})\n\n[Ghost](cerbo:///{gone})\n\n\
         [Web](https://example.com/137)\n\n[Abroad](cerbo://{gone}/{town})\n\n[[Town]]\n"
    );
    let id = vault.page("Links", &text);
    let mut ui = open(&home, &vault, &id);
    assert_eq!(seen(&ui, "Harbour"), "Harbour");
    assert_eq!(seen(&ui, "Ghost"), "Ghost");
    let (color, line) = ink(&mut ui, "Harbour");
    assert!(is_color(color, ACCENT), "{color:?}");
    assert_eq!(line, Some(DecorationStyle::Solid));
    let (color, line) = ink(&mut ui, "Ghost");
    assert!(is_color(color, RED), "{color:?}");
    assert_eq!(line, Some(DecorationStyle::Dashed));
    // A link to another vault looks like any other.
    let web = ink(&mut ui, "Web");
    assert_eq!(web.1, None);
    assert_eq!(ink(&mut ui, "Abroad"), web);
    // Not a link at all.
    assert_eq!(seen(&ui, "[[Town"), "[[Town]]");
    assert_eq!(ink(&mut ui, "[[Town"), ink(&mut ui, "above"));

    // Somebody deletes the page: the link changes without a key.
    std::fs::remove_dir_all(vault.object(&town)).unwrap();
    ui.rt.update(|s, _| s.reload_objects());
    ui.until_at_once("the page is gone", |s| s.objects().entry(&town).is_none());
    let (color, line) = ink(&mut ui, "Harbour");
    assert!(is_color(color, RED), "{color:?}");
    assert_eq!(line, Some(DecorationStyle::Dashed));

    caret_at(&mut ui, "arbour");
    let whole = format!("[Harbour](cerbo:///{town})");
    assert_eq!(seen(&ui, "Harbour"), whole);
}
