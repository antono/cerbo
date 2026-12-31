//! Read mode in the whole app: what it does together with the editor, the
//! tree, the panels and the programs of the system.

mod preview_files;

use cerbo_gtk_e2e::*;
use preview_files::*;
use serde_json::json;

const TASKS: &str = "\
# Tasks

```ts
- [ ] in code
```

- [ ] first job
- [x] second job, see [the end](#end)

> - [ ] quoted job

1) [ ] counted job

## End

Done.
";

/// The box in the line of this text.
fn box_of(app: &App, text: &str) -> (f64, f64) {
    let (_, y) = middle(text_at(app, text));
    app.wait(&format!("the box of {text}"), || {
        let boxes = app.tree().into_iter().filter(|n| n.name() == "task-box" && n.visible());
        boxes.map(|n| n.center()).find(|at| (at.1 - y).abs() < 12.0)
    })
}

#[test]
fn a_task_is_ticked_and_saved_at_once() {
    let it = whole("Tasks", TASKS);
    let app = &it.app;
    let mut wanted = TASKS.to_owned();
    app.press_at(1, box_of(app, "first job"));
    wanted = wanted.replace("- [ ] first", "- [x] first");
    it.wait_on_disk(&wanted);
    // The box has the focus now, so the space bar takes it back.
    app.key(" ");
    it.wait_on_disk(TASKS);
    wanted = TASKS.to_owned();
    for (text, from, to) in [
        ("second job", "- [x] second", "- [ ] second"),
        ("quoted job", "> - [ ] quoted", "> - [x] quoted"),
        ("counted job", "1) [ ] counted", "1) [x] counted"),
    ] {
        app.press_at(1, box_of(app, text));
        wanted = wanted.replace(from, to);
        it.wait_on_disk(&wanted);
    }
    // Neither the words of a task nor a link in them change it.
    click_word(app, "first job");
    click_word(app, "the end");
    app.settle();
    assert_eq!(it.on_disk(), wanted);
    app.wait_state("mode", &json!("Preview"));
    app.as_phone();
    app.press_at(1, box_of(app, "first job"));
    wanted = wanted.replace("- [ ] first", "- [x] first");
    it.wait_on_disk(&wanted);
    app.screenshot("preview-tasks-phone.png");

    // The editor has the same text, and what it did not save yet goes along.
    app.as_desktop();
    app.key("ctrl+e");
    it.writing();
    assert_eq!(app.get("page-editor-input").text(), wanted);
    app.key("ctrl+End");
    app.type_text("137 more");
    app.key("ctrl+e");
    it.reading();
    app.press_at(1, box_of(app, "first job"));
    app.wait("both changes", || {
        let text = it.on_disk();
        (text.contains("- [ ] first") && text.contains("137 more")).then_some(())
    });
}

#[test]
fn ticking_keeps_the_place() {
    let text = (1..=137).map(|i| format!("Paragraph {i}.\n\n- [ ] open task {i}\n\n")).collect::<String>();
    let it = whole("Many Tasks", &text);
    let app = &it.app;
    text_at(app, "Paragraph 1.");
    let place = || app.probe("text.place", json!({ "widget": "page-preview", "text": "open task 60" }));
    app.wait("task 60", || {
        if place().is_null() {
            app.wheel("page-preview", 5);
            return None;
        }
        Some(())
    });
    app.wheel("page-preview", 2);
    scrolled(app, "page-preview");
    let before = text_at(app, "open task 60");
    app.press_at(1, box_of(app, "open task 60"));
    it.wait_on_disk(&text.replace("- [ ] open task 60\n", "- [x] open task 60\n"));
    app.settle();
    let after = text_at(app, "open task 60");
    assert!((before[1] - after[1]).abs() <= 3.0, "{before:?} {after:?}");
}

#[test]
fn keys_change_the_mode_and_only_one_is_drawn() {
    let it = whole("Modes", "# Modes\n\nSome words.\n");
    let app = &it.app;
    click_word(app, "words");
    app.key("i");
    it.writing();
    app.gone("page-preview");
    app.key("ctrl+End");
    app.type_text("137 typed");
    app.wait("the text", || app.state("text").as_str().unwrap().contains("137 typed").then_some(()));
    let hidden = app.tree().into_iter().find(|n| n.name() == "page-preview").expect("the preview, hidden");
    assert!(!hidden.text().contains("typed"), "nothing is drawn while writing");
    app.key("Escape");
    it.reading();
    text_at(app, "137 typed");
    app.gone("page-editor-input");
    app.key("ctrl+i");
    it.writing();
    app.key("ctrl+e");
    it.reading();
    app.key("ctrl+e");
    it.writing();
}

#[test]
fn an_object_opens_where_it_belongs() {
    let setup = with_opener(Setup::new().vault());
    let vault = setup.vault_path();
    let ctx = vault_ctx(setup.root(), &vault);
    attach(&vault, PICTURE, "dot.png", "image/png", &png(137, 137));
    attach(&vault, PDF, "paper.pdf", "application/pdf", &pdf(2));
    attach(&vault, FAR, "sheet.txt", "text/plain", b"137\n");
    let no_query = |_: &str| Ok(Vec::new());
    let database = cerbo_core::database_edit::database_create(&ctx, "Rows", None).unwrap();
    let view = cerbo_core::view::view_create(&ctx, "Angle", &[], &no_query).unwrap();
    let memory = cerbo_core::memory::MemoryInput {
        title: "Fact".into(),
        description: "One fact".into(),
        kind: "project".into(),
        body: "It is 137.\n".into(),
        ..Default::default()
    };
    let memory = cerbo_core::memory::memory_write(&ctx, &memory).unwrap();
    let nobody = "00000000-0000-4000-8000-000000000999";
    let links = [
        ("paper", PDF),
        ("picture", PICTURE),
        ("rows", database.as_str()),
        ("fact", memory.as_str()),
        ("sheet", FAR),
        ("nobody", nobody),
        ("angle", view.as_str()),
    ];
    let text = links.map(|(word, uuid)| format!("- [{word}](cerbo:///{uuid})\n")).concat();
    let it = whole_with(setup, "Links", &text);
    let app = &it.app;
    app.as_desktop();
    for (word, uuid, shown) in [
        ("paper", PDF, "pdf"),
        ("picture", PICTURE, "image"),
        ("rows", database.as_str(), "database"),
        ("fact", memory.as_str(), "preview"),
    ] {
        click_word(app, word);
        app.wait_state("open", &json!(uuid));
        app.wait_state("mainView", &json!(shown));
        app.wait_state("step", &json!(1));
        if word == "picture" {
            app.wait("the title", || (app.window_title() == format!("dot.png — {VAULT_NAME}")).then_some(()));
            app.click("viewer-open-externally");
            opened_outside(app, "dot.png");
        }
        app.key("alt+Left");
        app.wait_state("open", &json!(it.page));
        app.wait_state("step", &json!(0));
    }
    click_word(app, "sheet");
    opened_outside(app, "sheet.txt");
    click_word(app, "nobody");
    app.get_text(&format!("Nothing in this vault has the id {nobody}."));
    click_word(app, "angle");
    app.wait_state("activeView", &json!(view));
    assert_eq!(app.state("open"), json!(it.page), "the page stays");

    app.as_phone();
    click_word(app, "paper");
    app.get("pdf-viewer");
    app.expect_on_screen("viewer-open-externally");
}

#[test]
fn outside_links_open_in_the_system_and_say_where_they_lead() {
    let text = "# Outside\n\nThe [website](https://example.com/137), a [letter](mailto:e2e@example.com), \
        a [call](tel:+137) and an [empty](#) one.\n";
    let it = whole_with(with_opener(Setup::new().vault()), "Outside", text);
    let app = &it.app;
    click_word(app, "website");
    opened_outside(app, "https://example.com/137");
    let count = |wanted: usize| {
        app.wait(&format!("{wanted} openings"), || {
            let all = std::fs::read_to_string(app.root().join("opened")).unwrap();
            (all.lines().filter(|l| *l == "https://example.com/137").count() == wanted).then_some(())
        });
    };
    let at = middle(text_at(app, "website"));
    app.press_at(2, at);
    count(2);
    app.hold("ctrl", || app.press_at(1, at));
    count(3);
    click_word(app, "letter");
    opened_outside(app, "mailto:e2e@example.com");
    click_word(app, "call");
    opened_outside(app, "tel:+137");

    // The address shows under the pointer, until it leaves or on Escape.
    app.move_to(5.0, 5.0);
    app.gone("link-href-popover");
    point_at(app, "website");
    app.get_text("https://example.com/137");
    app.screenshot("preview-address.png");
    app.move_to(5.0, 5.0);
    app.gone("link-href-popover");
    point_at(app, "letter");
    app.get("link-href-popover");
    app.key("Escape");
    app.gone("link-href-popover");
    point_at(app, "empty");
    app.settle();
    assert!(app.find("link-href-popover").is_none(), "there is no address to show");
    assert_eq!((app.state("mode"), app.state("open")), (json!("Preview"), json!(it.page)));
}

#[test]
fn selected_text_is_copied_across_blocks() {
    let it = whole("Quote", "# Quote\n\nFirst words here.\n\n- item one\n- item two\n\nLast words.\n");
    let app = &it.app;
    let (from, to) = (text_at(app, "First"), text_at(app, "item two"));
    app.drag((from[0] + 1.0, middle(from).1), (to[0] + to[2] + 3.0, middle(to).1));
    app.screenshot("preview-selection.png");
    app.key("ctrl+c");
    app.key("ctrl+e");
    it.writing();
    app.key("ctrl+End");
    app.key("ctrl+v");
    app.wait("the copied text", || {
        let text = app.state("text").as_str().unwrap().to_owned();
        ["First words here.", "item one", "item two"].iter().all(|t| text.matches(t).count() == 2).then_some(())
    });
    assert_eq!(app.state("text").as_str().unwrap().matches("Last words.").count(), 1);
}

#[test]
fn the_outline_follows_the_editor() {
    let it = whole("Book", &chapters());
    let app = &it.app;
    app.as_desktop();
    app.key("ctrl+e");
    it.writing();
    app.key("ctrl+alt+3");
    app.wait("the headings", || (headings(app).len() == 61).then_some(()));
    app.key("ctrl+End");
    app.type_text("## New Heading");
    app.wait("the new heading", || headings(app).last().is_some_and(|h| h == "New Heading").then_some(()));

    app.click_text("Chapter 5");
    let wanted = it.text.find("## Chapter 5").unwrap();
    app.wait("the caret at the heading", || (app.probe("editor", json!({}))["caret"] == json!(wanted)).then_some(()));
    app.wait("the mark", || (current(app).as_deref() == Some("Chapter 5")).then_some(()));
    let focused = |name: &str| app.tree().iter().any(|n| n.name() == name && n.0["focus"] == true);
    app.wait("the keyboard in the editor", || focused("page-editor-input").then_some(()));
    app.screenshot("preview-outline-write.png");

    // Another tab and back: the list stays where it was.
    app.wheel("outline-panel", 5);
    let place = scrolled(app, "outline-panel");
    assert!(place > 0.0);
    app.click("right-tab-links");
    app.gone("outline-panel");
    app.click("right-tab-outline");
    app.get("outline-panel");
    assert_eq!(scrolled(app, "outline-panel"), place);

    app.key("ctrl+e");
    it.reading();
    app.as_phone();
    app.gone("outline-panel");
    app.click("header-right-panel");
    app.expect_on_screen("outline-panel");
    app.screenshot("preview-outline-phone.png");
    app.wheel("outline-panel", -30);
    app.click_text("Chapter 2");
    app.gone("outline-panel");
    app.wait_state("heading", &json!(3));
    wait_at_top(app, "Chapter 2");
}

#[test]
fn attachments_are_counted_opened_and_linked() {
    let setup = with_opener(Setup::new().vault());
    attach(&setup.vault_path(), PICTURE, "dot.png", "image/png", &png(137, 137));
    attach(&setup.vault_path(), PDF, "a [b].pdf", "application/pdf", &pdf(2));
    let text = format!("# Files\n\n[dot](cerbo:///{PICTURE}) and [paper](cerbo:///{PDF}).\n");
    let it = whole_with(setup, "Files", &text);
    let app = &it.app;
    app.as_desktop();
    // Known before the panel is ever shown.
    app.wait_state("attachments", &json!(2));
    app.key("ctrl+alt+1");
    app.wait("the badge", || (app.get("right-tab-badge-attachments").text() == "2").then_some(()));
    let open = |title: &str| {
        let (_, y) = app.get_text(title).center();
        let buttons = app.tree().into_iter().filter(|n| n.name() == "attachment-open" && n.visible());
        let button = buttons.map(|n| n.center()).find(|at| (at.1 - y).abs() < 20.0).expect("its button");
        app.press_at(1, button);
    };
    app.get("attachment-item");
    open("dot.png");
    opened_outside(app, "dot.png");
    app.key("ctrl+e");
    it.writing();
    app.key("ctrl+End");
    for (title, link) in [
        ("dot.png", format!("![dot.png](cerbo:///{PICTURE})")),
        ("a [b].pdf", format!("[a \\[b\\].pdf](cerbo:///{PDF})")),
    ] {
        app.click_text(title);
        // The mode twice, and the keyboard is in the text again.
        app.key("ctrl+e");
        it.reading();
        app.key("ctrl+e");
        it.writing();
        app.key("ctrl+End");
        app.key("ctrl+v");
        app.wait(&link, || app.state("text").as_str().unwrap().contains(&link).then_some(()));
    }
}

#[test]
fn undo_brings_an_attachment_back() {
    let setup = Setup::new().vault();
    attach(&setup.vault_path(), PICTURE, "dot.png", "image/png", &png(137, 137));
    let it = whole_with(setup, "Files", &format!("# Files\n\n[dot](cerbo:///{PICTURE})\n"));
    let app = &it.app;
    app.as_desktop();
    app.wait_state("attachments", &json!(1));
    app.key("ctrl+alt+1");
    app.click("attachment-delete");
    app.wait_state("attachments", &json!(0));
    let file = app.vault().join("vault").join(PICTURE).join("dot.png");
    assert!(!file.exists());
    app.click_text("Undo");
    app.wait_state("attachments", &json!(1));
    assert!(file.exists());
    app.get("attachment-item");
}

#[test]
fn the_page_reads_well_in_the_dark() {
    let text = "# Dark\n\nSome [link](https://example.com/137) and `code`.\n\n| City | People |\n|---|--:|\n| Oslo | 137 |\n\n\
        ```rust\nfn main() { println!(\"137\"); }\n```\n\n```mermaid\nflowchart LR\n  A[Write] --> B[Read]\n```\n\n- [x] done\n";
    let it = whole("Dark", text);
    let app = &it.app;
    app.get("mermaid-diagram");
    app.key("ctrl+t");
    app.wait_state("theme", &json!("dark"));
    let corner = |app: &App, name: &str| {
        let [x, y, ..] = app.get("page-preview").bounds();
        pixel(&app.screenshot(name), (x + 4.0, y + 4.0))
    };
    app.wait("a dark page", || corner(app, "preview-dark.png").iter().all(|c| *c < 80).then_some(()));
    app.get("mermaid-diagram");
    app.resize(SMALLEST);
    text_at(app, "Dark");
    app.screenshot("preview-dark-smallest.png");
    app.as_desktop();
    app.key("ctrl+t");
    app.wait_state("theme", &json!("light"));
    app.wait("a light page", || corner(app, "preview-light-again.png").iter().all(|c| *c > 180).then_some(()));
}

#[test]
fn a_temporary_page_has_a_ground_of_its_own() {
    let mut it = whole("Kept", "# Kept\n\nWords.\n");
    it.app.wait_state("daemon", &json!("Connected"));
    let ctx = cerbo_core::temporary::ctx(&it.app.root().join("cache/cerbo"), VAULT_ID).unwrap();
    let uuid = cerbo_core::page::page_create_with_metadata(&ctx, "Answer".into(), None, None).unwrap();
    cerbo_core::page::page_write(&ctx, uuid.clone(), "# Answer\n\n137\n".into()).unwrap();
    text_at(&it.app, "Words");
    let ground = |app: &App| {
        let [x, y, ..] = app.get("page-preview").bounds();
        pixel(&app.screenshot("preview-temporary.png"), (x + 4.0, y + 4.0))
    };
    let usual = ground(&it.app);
    let second = it.app.start_again(&[&format!("cerbo:///{uuid}")]);
    assert!(it.app.wait_exit_of(second).success());
    it.app.wait_state("open", &json!(uuid));
    text_at(&it.app, "Answer");
    it.app.wait("another colour", || (ground(&it.app) != usual).then_some(()));
}
