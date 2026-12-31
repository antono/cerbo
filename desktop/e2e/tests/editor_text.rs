//! Markdown shown as it will read while it is edited.
mod editor;

use cerbo_gtk_e2e::*;
use editor::*;
use serde_json::json;
use std::time::Duration;

fn find(text: &str, what: &str) -> usize {
    text.find(what).unwrap_or_else(|| panic!("no {what:?}"))
}

#[test]
fn marks_are_hidden_until_the_caret_touches_them() {
    let source = "# Title\n\nSome **bold** and *it* here, ~~old~~ `code`.\n\n## Two\n\nend\n";
    let (app, uuid) = writing(source);
    assert_eq!(text(&app), source, "the buffer is the file");
    assert_eq!(shown(&app), "Title\n\nSome bold and it here, old code.\n\nTwo\n\nend\n");

    // A click behind the third letter of what is shown.
    let bold = find(source, "bold");
    click_at(&app, bold + 2);
    wait_caret(&app, bold + 2);
    assert!(shown(&app).contains("Some **bold** and it here"), "{}", shown(&app));
    // Boundaries touch as well.
    app.key("Home");
    let line = find(source, "Some");
    wait_caret(&app, line);
    assert!(shown(&app).contains("Some bold and"));

    // A selection over several shows all of them, a heading too.
    app.key("ctrl+Home");
    app.key("ctrl+shift+End");
    app.settle();
    assert_eq!(shown(&app), source);
    app.key("ctrl+Home");
    app.key("Down");
    assert!(!shown(&app).contains('#'), "{}", shown(&app));
    assert_eq!(file(&app, &uuid), source);
}

#[test]
fn arrow_keys_visit_every_hidden_character() {
    let source = "# T\n\nsee [map](https://example.com) now\n\nend\n";
    let (app, _) = writing(source);
    let open = find(source, "[");
    click_at(&app, open - 1);
    wait_caret(&app, open - 1);
    assert!(!shown(&app).contains('['));
    app.key("Right");
    assert_eq!(caret(&app), open);
    assert!(shown(&app).contains("[map](https://example.com)"));
    let close = find(source, " now");
    for byte in open + 1..=close {
        app.key("Right");
        assert_eq!(caret(&app), byte);
        assert!(shown(&app).contains("[map]("));
    }
    app.key("Right");
    assert_eq!(caret(&app), close + 1);
    assert!(!shown(&app).contains('['));
    app.key("Left");
    app.key("Left");
    assert_eq!(caret(&app), close - 1);
}

#[test]
fn home_and_end_go_to_the_real_ends_of_the_line() {
    let source = "# T\n\n**bold** middle *end*\n\nlast\n";
    let (app, _) = writing(source);
    let start = find(source, "**bold");
    click_at(&app, find(source, "middle") + 2);
    app.key("Home");
    wait_caret(&app, start);
    assert!(shown(&app).contains("**bold**"));
    app.key("End");
    wait_caret(&app, start + "**bold** middle *end*".len());
    assert!(shown(&app).contains("*end*"));
    app.key("shift+Home");
    app.settle();
    assert_eq!(ed(&app)["selection"], json!([start, start + 21]));
}

#[test]
fn a_click_lands_on_the_character_that_is_shown() {
    let source = "# T\n\n## Section 137\n\nend\n";
    let (app, _) = writing(source);
    let heading = find(source, "## Section");
    // Behind the fourth shown letter.
    click_at(&app, heading + 3 + 4);
    wait_caret(&app, heading + 7);
    assert!(shown(&app).contains("## Section"));
    app.settle();
    assert_eq!(caret(&app), heading + 7, "showing the marks does not move it");
    assert!(looks(&app, heading + 5).contains("Heading(2)"));
}

#[test]
fn each_construct_has_its_look() {
    let source = "# T\n\n**b** *i* ~~s~~ `c` ***both*** [w](https://example.com) \
[own](cerbo:///ba079793-b2ff-4ca6-ba88-8764ce6668c3) [gone](cerbo:///00000000-0000-4000-8000-00000000dead) \
[Berlin]{schema:Place} [Bonn]{nope:Thing} [plain] and \\[Not]{schema:Place}\n\n> quoted\n> > deeper\n\nend\n";
    let (app, _) = writing(source);
    app.key("ctrl+End");
    let has = |what: &str, offset: usize, look: &str| {
        let byte = find(source, what) + offset;
        app.wait(&format!("{look} at {what}, not {}", looks(&app, byte)), || {
            looks(&app, byte).contains(look).then_some(())
        });
    };
    has("**b**", 2, "Bold");
    has("*i*", 1, "Italic");
    has("~~s~~", 2, "Strike");
    has("`c`", 1, "Code");
    has("***both***", 4, "Bold");
    has("***both***", 4, "Italic");
    has("[w](", 1, "\"Link\"");
    has("[own](", 1, "\"Link\"");
    has("[gone](", 1, "BrokenLink");
    has("[Berlin]", 1, "\"Mention\"");
    has("[Bonn]", 1, "UnknownMention");
    has("quoted", 1, "Quote(1)");
    has("deeper", 1, "Quote(2)");
    let text = shown(&app);
    assert!(text.contains("b i s c both w own gone Berlin Bonn [plain] and \\[Not]{schema:Place}\n"), "{text}");
    assert!(text.contains("quoted\ndeeper\n"), "{text}");
}

#[test]
fn a_task_box_flips_one_character_and_leaves_the_caret() {
    let source = "# T\n\n- [ ] open\n- [x] done\n\n```ts\n- [ ] code\n```\n\n> - [ ] quoted\n\nend\n";
    let (app, uuid) = writing(source);
    app.key("ctrl+End");
    let before = caret(&app);
    let boxes: Vec<Node> = app.tree().into_iter().filter(|n| n.name() == "task-box" && n.visible()).collect();
    assert_eq!(boxes.len(), 3, "none in the code");
    app.press_at(1, boxes[0].center());
    let first = source.replacen("[ ]", "[x]", 1);
    wait_text(&app, &first);
    assert_eq!(caret(&app), before);
    wait_file(&app, &uuid, &first);
    app.press_at(1, boxes[2].center());
    let second = first.replace("[ ] quoted", "[x] quoted");
    wait_text(&app, &second);
    app.key("ctrl+z");
    wait_text(&app, &first);
    // On its line the Markdown shows.
    click_at(&app, find(source, "open") + 1);
    assert_eq!(app.tree().iter().filter(|n| n.name() == "task-box" && n.visible()).count(), 2);
}

#[test]
fn code_is_coloured_and_shows_its_fences_when_touched() {
    let source = "# T\n\n```rust\nlet a = 137;\n```\n\n```nolang\nlet b = 137;\n```\n\nend\n";
    let (app, _) = writing(source);
    app.key("ctrl+End");
    assert!(!shown(&app).contains("```"), "{}", shown(&app));
    let code = find(source, "let a");
    app.wait("the colours", || looks(&app, code).contains("Color").then_some(()));
    assert!(!looks(&app, find(source, "let b")).contains("Color"));
    click_at(&app, code + 2);
    let text = shown(&app);
    assert!(text.contains("```rust\nlet a = 137;\n```"), "{text}");
    assert!(!text.contains("nolang"));
}

const TABLE: &str =
    "# T\n\nbefore\n\n| Day | Way |\n|-----|----:|\n| Mon | 137 |\n| Tue | [b](https://example.com) |\n\nafter\n";

#[test]
fn a_table_is_a_grid_until_it_is_clicked() {
    let (app, uuid) = writing(TABLE);
    let grid = app.get("editor-table");
    assert!(!shown(&app).contains('|'), "{}", shown(&app));
    let after = place(&app, find(TABLE, "after")).1;
    let [_, y, _, h] = grid.bounds();
    assert!(y + h <= after && after < y + h + 60.0, "grid ends at {}, the text goes on at {after}", y + h);
    app.get_text("Mon");
    app.press_at(1, app.get_text("Mon").center());
    wait_caret(&app, find(TABLE, "| Day"));
    app.gone("editor-table");
    assert!(shown(&app).contains("|-----|----:|"));
    // Down from the line above goes to its first line.
    click_at(&app, find(TABLE, "before") + 2);
    app.get("editor-table");
    app.key("Down");
    app.key("Down");
    wait_caret(&app, find(TABLE, "| Day"));
    app.key("ctrl+End");
    app.get("editor-table");
    assert_eq!(file(&app, &uuid), TABLE);
}

#[test]
fn links_of_a_grid_open_only_with_control() {
    let (app, _) = writing(TABLE);
    // The column is as wide as its head, and its text is at the right.
    let link = || {
        let [x, y, w, h] = app.get_text("b").bounds();
        (x + w - 16.0, y + h / 2.0)
    };
    app.press_at(1, link());
    app.gone("editor-table");
    assert!(!app.log().contains("OpenHref"), "{}", app.log());
    app.key("ctrl+End");
    app.get("editor-table");
    let at = link();
    app.hold("ctrl", || app.press_at(1, at));
    app.wait("the link", || app.log().contains("OpenHref(\"https://example.com").then_some(()));
    app.get("editor-table");
}

/// GTK ends the program when it looks for the text below a last line with
/// invisible text in it, which it does with every frame.
#[test]
fn the_last_line_may_hide_its_marks() {
    let lines = [
        "**bold** y",
        "[map](https://example.com/137) and `code`",
        "## Section *137*",
        "| a |\n|---|\n| 137 |",
        "> [x]{schema:Place}",
    ];
    for line in lines {
        let source = format!("# T\n\nabove\n\n{line}");
        let (app, uuid) = writing(&source);
        app.key("ctrl+Home");
        app.key("Down");
        assert_ne!(shown(&app), source, "nothing is hidden");
        let [x, y, w, h] = app.get("page-editor-scroller").bounds();
        for part in [0.3, 0.5, 0.7] {
            app.move_to(x + w * part, y + h - 20.0);
            app.settle();
        }
        let above = place(&app, find(&source, "above") + 1);
        app.drag(above, (x + w / 2.0, y + h - 20.0));
        app.key("ctrl+Home");
        app.press_at(1, (x + w / 2.0, y + h - 20.0));
        app.key("ctrl+End");
        wait_caret(&app, source.len());
        // A line after it, and none again.
        app.key("shift+Return");
        app.key("BackSpace");
        app.key("ctrl+Home");
        app.settle();
        assert_eq!(text(&app), source, "{line}");
        assert_eq!(file(&app, &uuid), source);
    }
}

#[test]
fn a_link_typed_at_the_end_is_hidden_when_the_caret_leaves() {
    let (app, uuid) = writing("# T\n\n");
    app.key("ctrl+End");
    app.type_text("[map](https://example.com/137) y");
    app.key("ctrl+Home");
    app.wait("the link", || shown(&app).ends_with("map y").then_some(()));
    app.key("ctrl+End");
    app.key("Home");
    assert_eq!(caret(&app), 5);
    assert!(shown(&app).ends_with("[map](https://example.com/137) y"));
    wait_file(&app, &uuid, "# T\n\n[map](https://example.com/137) y");
}

#[test]
fn a_dead_key_is_not_disturbed_by_the_marks_around_it() {
    let (app, uuid) = writing("# T\n\n**b** caf\n\nend\n");
    third_line(&app);
    outside::dead_acute(&app);
    assert_eq!(text(&app), "# T\n\n**b** caf\n\nend\n", "it is not in the text yet");
    app.type_text("e");
    wait_text(&app, "# T\n\n**b** café\n\nend\n");
    wait_file(&app, &uuid, "# T\n\n**b** café\n\nend\n");
}

#[test]
fn a_page_may_end_with_a_table_or_begin_with_one() {
    for source in ["# T\n\ntext\n\n| a |\n|---|\n| 137 |", "| a |\n|---|\n| 137 |\n\ntext\n"] {
        let (app, _) = writing(source);
        click_at(&app, find(source, "text") + 1);
        let [_, y, w, h] = app.get("editor-table").bounds();
        assert!(w > 10.0 && h > 30.0);
        let text = place(&app, find(source, "text")).1;
        assert!(text < y || text > y + h, "the text at {text} is under the grid at {y}+{h}");
    }
}

#[test]
fn links_open_with_control_only() {
    let source = "# T\n\ngo [out](https://example.com/137), [own](cerbo:///ba079793-b2ff-4ca6-ba88-8764ce6668c3), \
[gone](cerbo:///00000000-0000-4000-8000-00000000dead)\n\nend\n";
    let (app, _) = writing(source);
    let out = find(source, "out") + 1;
    app.press_at(1, place(&app, out));
    wait_caret(&app, out);
    assert!(!app.log().contains("OpenHref"));
    app.key("ctrl+End");
    app.settle();
    let to = place(&app, out);
    app.hold("ctrl", || app.press_at(1, to));
    app.wait("the address", || app.log().contains("OpenHref(\"https://example.com/137\")").then_some(()));
    let open = app.state("open");
    let to = place(&app, find(source, "gone") + 1);
    app.hold("ctrl", || app.press_at(1, to));
    app.settle();
    assert_eq!(app.state("open"), open, "a broken link opens nothing");
    let to = place(&app, find(source, "own") + 1);
    app.hold("ctrl", || app.press_at(1, to));
    app.wait_state("open", &json!(TEST_PAGE));
}

#[test]
fn a_tip_names_the_type_and_the_address() {
    let source = "# T\n\nin [Berlin]{schema:Place} and [Bonn]{nope:Thing} and [map](https://example.com/137)\n\nend\n";
    let (app, _) = writing(source);
    app.key("ctrl+End");
    for (word, tip) in [
        ("Berlin", "schema:Place\nhttps://schema.org/Place"),
        ("Bonn", "nope:Thing\nUnknown prefix \"nope\" in this vault"),
        ("map", "https://example.com/137"),
    ] {
        let (x, y) = place(&app, find(source, word) + 1);
        app.move_to(x, y);
        app.move_to(x + 1.0, y);
        app.get_text(tip);
        app.move_to(5.0, 5.0);
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn lists_and_quotes_go_on_with_enter() {
    let (app, _) = writing("# T\n\n- one\n");
    app.key("ctrl+End");
    app.key("BackSpace");
    app.key("Return");
    app.type_text("two");
    wait_text(&app, "# T\n\n- one\n- two");
    app.key("Return");
    app.key("Return");
    wait_text(&app, "# T\n\n- one\n- two\n");
    app.type_text("1. first");
    app.key("Return");
    app.type_text("second");
    app.key("Return");
    app.key("BackSpace");
    wait_text(&app, "# T\n\n- one\n- two\n1. first\n2. second\n");
    app.type_text("- [x] done");
    app.key("Return");
    app.type_text("next");
    app.key("Return");
    app.key("Return");
    app.type_text("> q");
    app.key("Return");
    app.type_text("r");
    wait_text(&app, "# T\n\n- one\n- two\n1. first\n2. second\n- [x] done\n- [ ] next\n> q\n> r");
    app.key("shift+Home");
    app.key("Tab");
    app.settle();
    let indented = text(&app);
    assert_ne!(indented.lines().last(), Some("> r"));
    app.key("shift+Tab");
    app.wait("the old line", || (text(&app).lines().last() == Some("> r")).then_some(()));
    assert_eq!(app.state("mode"), "Write");
}

#[test]
fn the_toolbar_and_the_keys_format_the_selection() {
    let (app, uuid) = writing("# T\n\nword\n");
    let line = 5;
    click_at(&app, line + 1);
    let pick = || {
        app.key("ctrl+Home");
        app.key("Down");
        app.key("Down");
        app.key("shift+End");
        app.settle();
    };
    pick();
    for (name, out) in [("bold", "**word**"), ("italic", "*word*"), ("strike", "~~word~~"), ("code", "`word`")] {
        app.click(&format!("page-editor-{name}"));
        wait_text(&app, &format!("# T\n\n{out}\n"));
        app.click(&format!("page-editor-{name}"));
        wait_text(&app, "# T\n\nword\n");
    }
    app.key("ctrl+b");
    wait_text(&app, "# T\n\n**word**\n");
    app.key("ctrl+z");
    wait_text(&app, "# T\n\nword\n");
    app.key("ctrl+shift+z");
    wait_text(&app, "# T\n\n**word**\n");
    app.key("ctrl+z");
    pick();
    app.key("ctrl+i");
    wait_text(&app, "# T\n\n*word*\n");
    assert_eq!(app.state("mode"), "Write");
    app.key("ctrl+z");
    pick();
    app.click("page-editor-bullet");
    wait_text(&app, "# T\n\n- word\n");
    app.click("page-editor-bullet");
    app.click("page-editor-quote");
    wait_text(&app, "# T\n\n> word\n");
    app.click("page-editor-quote");
    pick();
    app.click("page-editor-link");
    app.type_text("https://example.com");
    wait_text(&app, "# T\n\n[word](https://example.com)\n");
    wait_file(&app, &uuid, "# T\n\n[word](https://example.com)\n");
}

#[test]
fn undo_takes_back_word_after_word_and_redo_brings_them_again() {
    let (app, _) = writing("# T\n\n");
    app.key("ctrl+End");
    app.type_text("one two");
    wait_text(&app, "# T\n\none two");
    app.key("ctrl+z");
    wait_text(&app, "# T\n\none");
    app.key("ctrl+z");
    wait_text(&app, "# T\n\n");
    app.key("ctrl+z");
    wait_text(&app, "# T\n\n");
    app.key("ctrl+y");
    app.key("ctrl+shift+z");
    wait_text(&app, "# T\n\none two");
}

#[test]
fn words_are_deleted_and_copied_as_they_are_written() {
    let source = "# T\n\nsee **bold** word\n\nend\n";
    let (app, _) = writing(source);
    click_at(&app, find(source, "see") + 1);
    app.key("Home");
    app.key("shift+End");
    app.key("ctrl+c");
    app.key("ctrl+End");
    app.key("ctrl+v");
    wait_text(&app, &format!("{source}see **bold** word"));
    app.key("ctrl+BackSpace");
    app.settle();
    wait_text(&app, &format!("{source}see **bold** "));
}

#[test]
fn find_marks_all_and_steps_through_them() {
    let source = "# T\n\nCat one\n\n**cat** two\n\n[cat](https://example.com) three\n";
    let (app, _) = writing(source);
    let room = || {
        let [_, y, _, h] = app.get("page-format-toolbar").bounds();
        app.get("page-editor-scroller").bounds()[1] - y - h
    };
    assert!(room() < 4.0, "a closed bar takes {} pixels", room());
    app.key("ctrl+f");
    app.get("page-find-entry");
    app.type_text("cat");
    app.wait("the count", || (app.get("page-find-count").text() == "1 of 3").then_some(()));
    assert_eq!(ed(&app)["selection"], json!([5, 8]));
    app.key("Return");
    app.wait("the next one", || (app.get("page-find-count").text() == "2 of 3").then_some(()));
    assert!(shown(&app).contains("**cat**"), "it is shown where it is");
    shot(&app, "editor-find");
    app.key("shift+Return");
    app.key("shift+Return");
    app.wait("round the end", || (app.get("page-find-count").text() == "3 of 3").then_some(()));
    app.key("Escape");
    app.wait("the bar to close", || app.find("page-find-entry").is_none().then_some(()));
    app.wait("its room back", || (room() < 4.0).then_some(()));
    app.type_text("dog");
    app.wait("typing over it", || text(&app).contains("[dog](").then_some(()));
}

#[test]
fn on_a_phone_everything_is_in_reach() {
    let (app, _) = writing(TABLE);
    app.as_phone();
    for name in [PAGE, "page-format-toolbar", "page-editor-bold", "editor-table"] {
        app.expect_on_screen(name);
    }
    app.key("ctrl+f");
    app.type_text("Mon");
    app.wait("the count", || (app.get("page-find-count").text() == "1 of 1").then_some(()));
    for name in ["page-find-entry", "page-find-next", "page-find-previous", "page-find-count"] {
        app.expect_on_screen(name);
    }
    shot(&app, "editor-find-phone");
    app.key("Escape");
    app.key("ctrl+End");
    app.key("ctrl+Home");
    app.press_at(1, app.get_text("Mon").center());
    app.gone("editor-table");
    app.expect_on_screen(PAGE);
}
