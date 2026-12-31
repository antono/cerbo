//! No text is ever lost: saving while one types, on the way to another page,
//! at the end, and when saving fails.
mod editor;

use cerbo_core::memory::{MemoryInput, memory_write};
use cerbo_gtk_e2e::*;
use editor::*;
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, SystemTime};

const OTHER: &str = "00000000-0000-4000-8000-000000000138";

fn end(app: &App) {
    app.key("ctrl+End");
}

fn times(app: &App, uuid: &str) -> [SystemTime; 2] {
    let folder = path(app, uuid).parent().unwrap().to_owned();
    ["page.md", "meta.ttl"].map(|f| folder.join(f).metadata().unwrap().modified().unwrap())
}

/// Let or do not let the page's folder be written.
fn lock(app: &App, uuid: &str, locked: bool) {
    let folder = path(app, uuid).parent().unwrap().to_owned();
    let mode = if locked { 0o555 } else { 0o755 };
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn looking_at_a_page_writes_nothing() {
    for source in
        [large_page(), "# T \n\n\tone\r\ntwo  \n\n* a\n+ b\n\n\n___\n[a]: https://example.com\n\n\n".to_owned()]
    {
        let (app, uuid) = writing(&source);
        let before = times(&app, &uuid);
        assert!(text(&app) == source, "the buffer is the file");
        for key in ["Down", "Down", "End", "Left", "ctrl+End", "Up", "ctrl+a", "Right", "ctrl+e", "ctrl+e"] {
            app.key(key);
        }
        ready(&app);
        app.probe("open", json!(TEST_PAGE));
        app.wait_state("open", &json!(TEST_PAGE));
        // Longer than an edit would wait before it is saved.
        std::thread::sleep(Duration::from_millis(1000));
        assert!(file(&app, &uuid) == source);
        assert_eq!(times(&app, &uuid), before);
    }
}

#[test]
fn one_word_is_one_word_on_disk() {
    let source = "# T \n\n* one  \n+ two\n\n\ttext *here* and __there__\n\n\n";
    let (app, uuid) = writing(source);
    let meta = times(&app, &uuid)[1];
    click_at(&app, source.find("here").unwrap() + 4);
    app.type_text("abouts");
    assert_eq!(app.state("unsaved"), true);
    wait_file(&app, &uuid, &source.replace("here* and", "hereabouts* and"));
    app.wait_state("unsaved", &json!(false));
    assert_ne!(times(&app, &uuid)[1], meta, "an edit stamps the page");

    // Typed and taken back: nothing to save.
    let before = times(&app, &uuid);
    app.type_text("x");
    app.key("BackSpace");
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(times(&app, &uuid), before);
}

#[test]
fn a_page_without_a_heading_stays_so() {
    let (app, uuid) = writing("just text\n");
    end(&app);
    app.type_text("137");
    wait_file(&app, &uuid, "just text\n137");
}

#[test]
fn the_heading_names_the_page() {
    let (app, uuid) = whole("# Trip\n\n```sh\n# no title\n```\n");
    write(&app);
    app.key("ctrl+Home");
    app.key("End");
    app.type_text(" to 137");
    app.wait("the new title", || (app.get("window-title").text() == "Trip to 137").then_some(()));
    app.get_text("Trip to 137");
    assert_eq!(app.state("open"), json!(uuid));
    assert_eq!(file(&app, &uuid), "# Trip to 137\n\n```sh\n# no title\n```\n");
    // The caret stays, and there is nothing to ask.
    assert_eq!(caret(&app), "# Trip to 137".len());
    assert!(dialog(&app).is_null());
    let meta = path(&app, &uuid).with_file_name("meta.ttl");
    assert!(std::fs::read_to_string(meta).unwrap().contains("\"Trip to 137\""));
}

#[test]
fn links_into_the_own_vault_become_local() {
    let (app, uuid) = writing("# T\n\nsee \n\nend\n");
    third_line(&app);
    app.type_text(&format!("[x](cerbo://{VAULT_ID}/{TEST_PAGE}) [y](cerbo://{OTHER}/{TEST_PAGE}) z"));
    let stored = format!("# T\n\nsee [x](cerbo:///{TEST_PAGE}) [y](cerbo://{OTHER}/{TEST_PAGE}) z\n\nend\n");
    wait_file(&app, &uuid, &stored);
    wait_text(&app, &stored);
    // Typing goes on where it was.
    app.type_text("!");
    wait_text(&app, &stored.replace(" z\n", " z!\n"));
}

#[test]
fn another_page_at_once_keeps_the_edit() {
    let (app, uuid) = whole("# Trip\n\nbody\n");
    write(&app);
    end(&app);
    app.type_text("last words 137");
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
    assert_eq!(file(&app, &uuid), "# Trip\n\nbody\nlast words 137");
}

#[test]
fn a_link_followed_at_once_keeps_the_edit() {
    let source = format!("# Trip\n\n[index](cerbo:///{TEST_PAGE})\n\nend\n");
    let (app, uuid) = whole(&source);
    write(&app);
    end(&app);
    app.type_text("last words 137");
    let link = place(&app, source.find("index").unwrap() + 2);
    app.hold("ctrl", || app.press_at(1, link));
    app.wait_state("open", &json!(TEST_PAGE));
    assert_eq!(file(&app, &uuid), source + "last words 137");
}

#[test]
fn another_vault_at_once_keeps_the_edit() {
    let (app, uuid) = whole_with("# Trip\n\nbody\n", |setup| drop(setup.other_vault(OTHER, "Other")));
    write(&app);
    end(&app);
    app.type_text("last words 137");
    app.key("ctrl+o");
    app.click_text("Other");
    app.wait_state("vault", &json!(OTHER));
    assert_eq!(file(&app, &uuid), "# Trip\n\nbody\nlast words 137");
}

#[test]
fn quitting_at_once_keeps_the_edit() {
    let (mut app, uuid) = whole("# Trip\n\nbody\n");
    write(&app);
    end(&app);
    app.type_text("last words 137");
    app.key("ctrl+q");
    assert!(app.wait_exit());
    assert_eq!(file_after(&app, &uuid), "# Trip\n\nbody\nlast words 137");
}

#[test]
fn closing_the_window_at_once_keeps_the_edit() {
    let (mut app, uuid) = whole("# Trip\n\nbody\n");
    write(&app);
    end(&app);
    app.type_text("last words 137");
    app.close_window();
    assert!(app.wait_exit());
    assert_eq!(file_after(&app, &uuid), "# Trip\n\nbody\nlast words 137");
}

/// The file once the program, which knows the vault's place, is gone.
fn file_after(app: &App, uuid: &str) -> String {
    std::fs::read_to_string(app.vault().join("vault").join(uuid).join("page.md")).unwrap()
}

#[test]
fn a_failed_save_keeps_the_text_until_it_works() {
    let (app, uuid) = whole("# Trip\n\nbody\n");
    write(&app);
    end(&app);
    lock(&app, &uuid, true);
    app.type_text("do not lose 137");
    wait_said(&app, "Could not save the page: ");
    assert_eq!(app.state("unsaved"), true);
    app.get("header-unsaved");

    // It is neither left behind on the way to another page nor at the end.
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.settle();
    assert_eq!(app.state("open"), json!(uuid));
    assert_eq!(text(&app), "# Trip\n\nbody\ndo not lose 137");
    app.key("ctrl+q");
    wait_dialog(&app, "quit-unsaved-dialog");
    app.get_text("Quit Without Saving?");
    app.click_text("Cancel");
    app.wait("the page again", || dialog(&app).is_null().then_some(()));

    lock(&app, &uuid, false);
    app.click(PAGE);
    end(&app);
    app.type_text(" now");
    wait_file(&app, &uuid, "# Trip\n\nbody\ndo not lose 137 now");
    app.wait_state("unsaved", &json!(false));
}

#[test]
fn a_deleted_page_is_not_written_back() {
    let (app, uuid) = whole("# Trip\n\nbody\n");
    write(&app);
    end(&app);
    app.type_text("ghost");
    let folder = path(&app, &uuid).parent().unwrap().to_owned();
    std::fs::remove_dir_all(&folder).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!folder.exists());
    assert!(dialog(&app).is_null());
}

#[test]
fn a_new_page_takes_its_name_as_it_is_typed() {
    let (app, uuid) = whole("# Trip\n\nbody\n");
    app.key("ctrl+n");
    app.wait("another page", || (app.state("open") != json!(uuid)).then_some(()));
    ready(&app);
    assert_eq!(text(&app), "# Untitled\n");
    app.wait("the title selected", || (ed(&app)["selection"] == json!([2, 10])).then_some(()));
    app.type_text("Lake 137");
    let new = app.state("open").as_str().unwrap().to_owned();
    wait_file(&app, &new, "# Lake 137\n");
    app.wait("its name", || (app.get("window-title").text() == "Lake 137").then_some(()));
    assert!(dialog(&app).is_null(), "the page it made itself is no outside change");
}

#[test]
fn keys_change_the_mode_and_the_text_goes_along() {
    let (app, _) = whole("# Trip\n\nbody\n");
    let mode = |key: &str, wanted: &str| {
        app.key(key);
        app.wait_state("mode", &json!(wanted));
    };
    mode("i", "Write");
    ready(&app);
    end(&app);
    app.type_text("typed 137");
    // The preview has it before it is saved.
    mode("Escape", "Preview");
    app.get("area-preview-preview");
    wait_said(&app, "typed 137");
    mode("ctrl+i", "Write");
    ready(&app);
    assert_eq!(caret(&app), "# Trip\n\nbody\ntyped 137".len());
    mode("ctrl+e", "Preview");
    mode("ctrl+e", "Write");
}

#[test]
fn undo_goes_on_after_the_preview_and_another_page() {
    let (app, uuid) = writing("# Trip\n\nbody\n");
    end(&app);
    app.type_text("one");
    app.key("ctrl+e");
    write(&app);
    app.key("ctrl+z");
    wait_text(&app, "# Trip\n\nbody\n");
    app.key("ctrl+shift+z");
    wait_text(&app, "# Trip\n\nbody\none");
    wait_file(&app, &uuid, "# Trip\n\nbody\none");

    let open = |uuid: &str| {
        app.probe("open", json!(uuid));
        app.wait_state("open", &json!(uuid));
    };
    let other = file(&app, TEST_PAGE);
    open(TEST_PAGE);
    wait_text(&app, &other);
    ready(&app);
    app.key("ctrl+z");
    assert_eq!(text(&app), other, "each page has its own history");
    open(&uuid);
    wait_text(&app, "# Trip\n\nbody\none");
    ready(&app);
    app.key("ctrl+z");
    wait_text(&app, "# Trip\n\nbody\n");
    wait_file(&app, &uuid, "# Trip\n\nbody\n");

    // Another text on disk: the old history does not fit it.
    open(TEST_PAGE);
    wait_text(&app, &other);
    replace_file(&path(&app, &uuid), "# Trip\n\nnew\n");
    open(&uuid);
    wait_text(&app, "# Trip\n\nnew\n");
    ready(&app);
    app.key("ctrl+z");
    assert_eq!(text(&app), "# Trip\n\nnew\n");
}

#[test]
fn a_task_ticked_in_the_preview_is_the_one_that_changes() {
    let source = "# Trip\n\n```ts\n- [ ] no task\n```\n\n> 1) [ ] one\n\n- [ ] two\n";
    let (app, uuid) = whole(source);
    let boxes = app.wait("both boxes", || {
        let all: Vec<_> = app.tree().into_iter().filter(|n| n.name() == "task-box" && n.visible()).collect();
        (all.len() == 2).then_some(all)
    });
    app.press_at(1, boxes[1].center());
    let ticked = source.replace("[ ] two", "[x] two");
    wait_file(&app, &uuid, &ticked);
    app.press_at(1, boxes[0].center());
    wait_file(&app, &uuid, &ticked.replace("[ ] one", "[x] one"));
}

#[test]
fn memories_open_in_the_same_editor() {
    let mut memory = String::new();
    let (app, _) = whole_with("# Trip\n\nbody\n", |setup| {
        let input = MemoryInput {
            uuid: None,
            title: "Likes tea".into(),
            description: "What the test remembers".into(),
            kind: "project".into(),
            body: "Green.\n".into(),
        };
        memory = memory_write(&vault_ctx(setup.root(), &setup.vault_path()), &input).unwrap();
    });
    // The tree hides memories until the person asks for them.
    app.click("tree-filter");
    app.click_text("Agent memories");
    app.key("Escape");
    app.gone("tree-filter-menu");
    app.click(&format!("tree-row-{memory}"));
    app.wait_state("open", &json!(memory));
    let before = file(&app, &memory);
    assert!(before.contains("Green."));
    write(&app);
    end(&app);
    app.type_text("137");
    wait_file(&app, &memory, &(before + "137"));
}

#[test]
fn typing_stays_fast_on_a_large_page() {
    let source = large_page();
    let (app, uuid) = writing(&source);
    end(&app);
    app.probe("editor", json!({ "reset": true }));
    // Longer than the wait for a save, which then runs meanwhile.
    let words = "the quick brown fox jumps over 137 lazy dogs ".repeat(4);
    for c in words.chars() {
        app.type_text(&c.to_string());
    }
    let mut keys: Vec<u64> = serde_json::from_value(ed(&app)["keys_us"].clone()).unwrap();
    keys.sort_unstable();
    let slow = keys[keys.len() * 95 / 100];
    // 16 ms is for the released program; this one is not optimized.
    assert!(slow < 60_000, "a key takes {slow} us");
    wait_file(&app, &uuid, &(source + &words));
}

#[test]
fn the_end_of_a_large_page_is_in_sight_on_a_phone() {
    let (app, _) = writing(&large_page());
    app.as_phone();
    end(&app);
    app.type_text("137");
    app.wait("the caret in sight", || {
        let (_, y) = place(&app, caret(&app));
        let [_, top, _, height] = app.get("page-editor-scroller").bounds();
        (y > top && y < top + height).then_some(())
    });
}

#[test]
fn a_page_that_cannot_be_read_leaves_the_open_one() {
    let (app, uuid) = whole("# Trip\n\nbody 137\n");
    let steps = app.state("steps");
    let other = path(&app, TEST_PAGE);
    let allow = |mode| std::fs::set_permissions(&other, std::fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    app.click(&format!("tree-row-{TEST_PAGE}"));
    wait_said(&app, "Could not read the page: ");
    assert_eq!(app.state("open"), json!(uuid));
    assert_eq!(app.state("text"), "# Trip\n\nbody 137\n");
    assert_eq!(app.state("steps"), steps);
    allow(0o644);
    app.click(&format!("tree-row-{TEST_PAGE}"));
    app.wait_state("open", &json!(TEST_PAGE));
}

#[test]
fn a_save_reads_no_lists_again() {
    let (app, uuid) = whole("# Trip\n\nbody\n");
    write(&app);
    app.wait_state("daemon", &json!("Connected"));
    // What comes with the start is over when nothing came for a while.
    let lists = || ed(&app)["lists"].as_u64().unwrap();
    app.wait("the start to end", || {
        let before = lists();
        std::thread::sleep(Duration::from_millis(1000));
        (lists() == before).then_some(())
    });
    let before = lists();
    end(&app);
    app.type_text("one");
    wait_file(&app, &uuid, "# Trip\n\nbody\none");
    app.type_text(" two");
    wait_file(&app, &uuid, "# Trip\n\nbody\none two");
    // Longer than the watcher gathers changes before it tells of them.
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(lists(), before);
    // Another title is news for the lists.
    app.key("ctrl+Home");
    app.key("End");
    app.type_text(" 137");
    app.wait("the lists", || (lists() > before).then_some(()));
}
