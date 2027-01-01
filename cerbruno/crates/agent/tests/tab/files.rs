use cerbo_core::rpc::SessionEventBody;
use cerbruno_testkit::covers;
use cerbruno_testkit::fixtures::PNG;
use rune::{ClipboardContent, ClipboardImage, FileDialogKind};
use serde_json::json;

use crate::home::{App, app};

const CHAT: (&str, &str) = ("group", "Message");

/// An agent that says which files it got.
fn blocks(pictures: bool) -> App {
    app(json!({
        "prompt_capabilities": { "image": pictures, "embeddedContext": true },
        "turns": [[{ "do": "blocks" }], [{ "do": "blocks" }]],
    }))
}

/// The names of the files the daemon stored with the messages.
fn stored(app: &App) -> Vec<String> {
    let events = app.stored().into_iter();
    let files = events.filter_map(|e| match e.body {
        SessionEventBody::UserMessage { attachments, .. } => Some(attachments),
        _ => None,
    });
    files.flatten().map(|file| file.name).collect()
}

#[test]
fn dropped_and_chosen_files_go_with_the_text() {
    covers!("agent-14");
    let mut app = blocks(false);
    let picture = app.file("dot.png", PNG);
    let list = app.file("list.txt", &[b'7'; 1370]);
    app.ui.drop_files(&[list], CHAT.0, CHAT.1);
    app.ui.until_shown("listitem", "list.txt, 1.3 KB");
    app.ui.click("button", "Attach files");
    app.ui.answer_file_dialog(FileDialogKind::Open, &[picture]);
    app.ui.until_shown("img", "Preview of dot.png");
    app.say("Look");
    app.until_sent(1);
    assert_eq!(stored(&app), ["list.txt", "dot.png"]);
    app.ui.until_said("1-list.txt text/plain: 7777");
    app.ui.until_said("link dot.png image/png");
    assert!(!app.ui.has("img", "Preview of dot.png"), "the chips left");
    // The bubble shows them, with their sizes in the tooltip.
    assert!(app.ui.has("list", "Attachments"));
    assert!(app.ui.has("listitem", "list.txt") && app.ui.has("listitem", "dot.png"));
}

#[test]
fn a_file_alone_is_a_message_and_a_removed_one_is_gone() {
    covers!("agent-14");
    let mut app = blocks(true);
    let picture = app.file("dot.png", PNG);
    let list = app.file("list.txt", b"137");
    app.ui.drop_files(&[picture, list], CHAT.0, CHAT.1);
    app.ui.until_shown("listitem", "list.txt, 3 B");
    app.ui.click("button", "Remove list.txt");
    assert!(!app.ui.has("listitem", "list.txt, 3 B"));
    app.ui.click("button", "Send");
    app.until_sent(1);
    assert_eq!(stored(&app), ["dot.png"]);
    app.ui.until_said("image image/png");
}

#[test]
fn files_that_are_too_big_or_too_many_are_refused_with_a_reason() {
    covers!("agent-14");
    let mut app = blocks(true);
    const MIB: usize = 1024 * 1024;
    let huge = app.file("huge.bin", &vec![0; 10 * MIB + 1]);
    let small = app.file("small.txt", b"137");
    app.ui.drop_files(&[huge, small], CHAT.0, CHAT.1);
    app.ui
        .until_said("huge.bin is too large: a file may be at most 10 MiB.");
    app.ui.until_shown("listitem", "small.txt, 3 B");
    let nine = vec![0; 9 * MIB];
    let files = ["a.bin", "b.bin", "c.bin"].map(|name| app.file(name, &nine));
    app.ui.drop_files(&files, CHAT.0, CHAT.1);
    app.ui
        .until_said("c.bin does not fit: the files of a message may be 20 MiB together.");
    assert!(app.ui.has("listitem", "b.bin, 9 MB"));
    app.ui.click("button", "Remove a.bin");
    app.ui.click("button", "Remove b.bin");
    let many: Vec<_> = (0..10)
        .map(|n| app.file(&format!("{n}.txt"), b"137"))
        .collect();
    app.ui.drop_files(&many, CHAT.0, CHAT.1);
    app.ui.until_said("A message takes at most 10 files.");
    app.ui.until_shown("listitem", "8.txt, 3 B");
    assert!(!app.ui.has("listitem", "9.txt, 3 B"));
    // A folder is no file.
    let folder = app.home.path().join("folder");
    std::fs::create_dir(&folder).expect("made");
    app.ui.click("button", "Remove 8.txt");
    app.ui.drop_files(&[folder], CHAT.0, CHAT.1);
    app.ui.until_said("folder is not a file");
}

#[test]
fn a_pasted_picture_is_one_chip_and_the_text_stays() {
    covers!("agent-15");
    let mut app = blocks(true);
    app.type_text("What is this?");
    let picture = ClipboardImage::from_png(PNG.to_vec()).expect("a picture");
    app.ui
        .clipboard()
        .set_content(ClipboardContent::default().with_image(picture));
    app.ui.keys("ctrl+v");
    app.ui.until_shown("img", "Preview of pasted-image.png");
    assert_eq!(app.field(), "What is this?");
    app.ui.keys("enter");
    app.until_sent(1);
    assert_eq!(stored(&app), ["pasted-image.png"]);
    assert_eq!(app.sent(), ["What is this?"]);
}

#[test]
fn copied_files_are_attached_and_text_is_only_text() {
    covers!("agent-15");
    let mut app = blocks(true);
    let list = app.file("list.txt", b"137");
    app.type_text("See ");
    app.ui.clipboard().set_content(ClipboardContent::new(
        "**bold** <b>text</b> [link](https://example.com)",
    ));
    app.ui.keys("ctrl+v");
    app.ui.frame(0.1);
    let text = "See **bold** <b>text</b> [link](https://example.com)";
    assert_eq!(app.field(), text);
    assert!(!app.ui.has("list", "Attachments"));
    // A file manager also gives the path as text and a picture of the file.
    let path = list.display().to_string();
    app.ui
        .clipboard()
        .set_content(ClipboardContent::new(path).with_files([list]));
    app.ui.keys("ctrl+v");
    app.ui.until_shown("listitem", "list.txt, 3 B");
    assert_eq!(app.field(), text, "not its path");
}

#[test]
fn a_cancelled_turn_brings_a_waiting_file_back() {
    covers!("agent-13", "agent-14", "agent-10");
    let mut app = app(json!({ "turns": [
        [{ "do": "text", "text": "Busy." }, { "do": "wait_cancel" }],
    ] }));
    let list = app.file("list.txt", b"137");
    app.say("one");
    app.ui.until_said("Busy.");
    app.ui.drop_files(&[list], CHAT.0, CHAT.1);
    app.ui.until_shown("button", "Remove list.txt");
    app.say("two");
    assert!(!app.ui.has("button", "Remove list.txt"));
    app.ui.click("button", "Cancel the agent's turn");
    app.ui.until_shown("button", "Remove list.txt");
    assert_eq!(app.field(), "two");
}
