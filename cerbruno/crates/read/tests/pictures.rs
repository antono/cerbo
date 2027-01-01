//! Pictures: the viewer, the whole window, the Attachments tab, and files that
//! are not downloaded.

mod common;

use cerbo_core::object;
use cerbruno_backend::Notice;
use cerbruno_shell::Event;
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::{POINTER, attach, follow, link, picture, reading, settle, until_open, writing};
use rune::{Key, KeyEvent, Mods, WheelEvent};

const IMAGE: &str = "b7000137-0000-4000-8000-000000000001";
const PDF: &str = "b7000137-0000-4000-8000-000000000002";
const DOT: &str = "b7000137-0000-4000-8000-000000000003";
const BAD: &str = "b7000137-0000-4000-8000-000000000004";

/// An open vault with a picture of 400 × 200.
fn opened(home: &TestHome, vault: &TestVault, text: &str) -> Ui {
    attach(vault, IMAGE, "house.png", &picture(400, 200));
    let page = vault.page("Start", text);
    let mut ui = reading(home, vault, &page);
    settle(&mut ui);
    ui
}

fn percent(ui: &Ui) -> String {
    ui.look("read-zoom-percent").text.expect("a number")
}

/// Where the picture is in the window: x, y, width, height.
fn place(ui: &Ui) -> [f32; 4] {
    ui.look("read-zoom-content").rect.map(f32::round)
}

fn is_zoomed(ui: &Ui) -> bool {
    ui.rt
        .elements()
        .iter()
        .any(|e| e.key.as_deref() == Some("read-zoom") && !e.exiting)
}

fn press(ui: &mut Ui, typed: &str) {
    let (key, mods) = (Key::Text(typed.into()), Mods::NONE);
    ui.rt.key(KeyEvent { key, mods });
    ui.frame(0.0);
}

/// Turn the wheel and wait until it stands still.
fn wheel(ui: &mut Ui, (x, y): (f32, f32), dy: f32) {
    ui.rt.pointer_move(x, y);
    ui.rt.wheel_event(WheelEvent::new(0.0, dy).at(x, y));
    for _ in 0..30 {
        ui.frame(1.0 / 60.0);
    }
}

/// The middle of the free space beside the picture.
const BESIDE: (f32, f32) = (30.0, 60.0);

#[test]
fn a_picture_of_a_page_fills_the_window() {
    covers!("editor-65", "viewers-74", "editor-67", "viewers-76");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = opened(&home, &vault, &format!("![House](cerbo:///{IMAGE})"));
    ui.click("image", "House");
    ui.frame(1.0);
    assert!(ui.has("dialog", "House"));
    let window = ui.look("read-zoom").rect;
    assert_eq!(window, [0.0, 0.0, 1100.0, 760.0]);
    let names = ["Zoom out", "Zoom in", "Fit to screen", "100%", "Close"];
    let at = names.map(|name| ui.rt.find_all_by_role("button", name)[0].rect[0]);
    assert!(at.is_sorted(), "{at:?}");

    // Three ways out, and the page is still there in its mode.
    ui.keys("escape");
    ui.frame(1.0);
    assert!(!is_zoomed(&ui) && ui.has("image", "House"));
    ui.click("image", "House");
    ui.frame(1.0);
    ui.click("button", "Close");
    ui.frame(1.0);
    assert!(!is_zoomed(&ui));
    ui.click("image", "House");
    ui.frame(1.0);
    ui.click_at(BESIDE.0, BESIDE.1);
    ui.frame(1.0);
    assert!(!is_zoomed(&ui) && ui.has("image", "House"));
    assert_eq!(common::opened(&ui).len(), 1);
}

#[test]
fn a_drag_that_ends_beside_the_picture_does_not_close() {
    covers!("editor-66", "editor-67", "viewers-75", "viewers-76");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = opened(&home, &vault, &format!("![House](cerbo:///{IMAGE})"));
    ui.click("image", "House");
    ui.frame(1.0);
    assert_eq!(place(&ui), [350.0, 280.0, 400.0, 200.0]);
    ui.drag_at((500.0, 400.0), (450.0, 137.0));
    assert_eq!(place(&ui), [300.0, 17.0, 400.0, 200.0]);
    // It starts beside the picture as well.
    ui.drag_at(BESIDE, (130.0, 160.0));
    assert!(is_zoomed(&ui));
    assert_eq!(place(&ui), [400.0, 117.0, 400.0, 200.0]);
}

#[test]
fn zooming_has_steps_and_ends() {
    covers!("editor-66", "viewers-75");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = opened(&home, &vault, &format!("![House](cerbo:///{IMAGE})"));
    ui.click("image", "House");
    ui.frame(1.0);
    assert_eq!(percent(&ui), "100%", "never larger than it is");
    ui.click("button", "Zoom in");
    assert_eq!((percent(&ui).as_str(), place(&ui)[2]), ("125%", 500.0));
    ui.click("button", "Zoom out");
    ui.click("button", "Zoom out");
    assert_eq!((percent(&ui).as_str(), place(&ui)[2]), ("80%", 320.0));
    for (key, shows) in [
        ("1", "100%"),
        ("+", "125%"),
        ("=", "156%"),
        ("-", "125%"),
        ("0", "100%"),
    ] {
        press(&mut ui, key);
        assert_eq!(percent(&ui), shows, "after {key}");
    }
    for _ in 0..20 {
        press(&mut ui, "+");
    }
    assert_eq!(percent(&ui), "1000%");
    ui.click("button", "100%");
    assert_eq!(percent(&ui), "100%");
    for _ in 0..20 {
        press(&mut ui, "-");
    }
    assert_eq!(percent(&ui), "10%");
    ui.click("button", "Fit to screen");
    assert_eq!(place(&ui), [350.0, 280.0, 400.0, 200.0]);
}

#[test]
fn the_wheel_zooms_at_the_pointer() {
    covers!("editor-66", "viewers-75");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = opened(&home, &vault, &format!("![House](cerbo:///{IMAGE})"));
    ui.click("image", "House");
    ui.frame(1.0);
    // At the left edge of the picture, which then stays where it is.
    wheel(&mut ui, (350.0, 380.0), 100.0);
    let [x, _, width, _] = place(&ui);
    assert_eq!((x, percent(&ui).as_str()), (350.0, "122%"));
    assert!((width - 400.0 * 0.2_f32.exp()).abs() < 1.0, "{width}");
    wheel(&mut ui, (350.0, 380.0), -100.0);
    assert_eq!(place(&ui), [350.0, 280.0, 400.0, 200.0]);

    // Twice as large at that point, and back.
    ui.frame(1.0);
    for wanted in [[250.0, 180.0, 800.0, 400.0], [350.0, 280.0, 400.0, 200.0]] {
        ui.click_at(450.0, 380.0);
        ui.click_at(450.0, 380.0);
        assert_eq!(place(&ui), wanted);
        ui.frame(1.0);
    }
}

#[test]
fn a_large_picture_and_another_window_size_fit() {
    covers!("editor-66", "viewers-75");
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, BAD, "wide.png", &picture(2136, 100));
    let mut ui = opened(&home, &vault, &format!("![Wide](cerbo:///{BAD})"));
    ui.click("image", "Wide");
    ui.frame(1.0);
    assert_eq!((place(&ui)[0], place(&ui)[2]), (16.0, 1068.0));
    assert_eq!(percent(&ui), "50%");
    press(&mut ui, "+");
    ui.resize(566.0, 760.0);
    ui.frame(1.0);
    assert_eq!((place(&ui)[0], place(&ui)[2]), (16.0, 534.0));
    assert_eq!(percent(&ui), "25%");
}

#[test]
fn no_other_key_works_over_the_picture() {
    covers!("editor-67", "viewers-76");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let long = "A line of words.\n\n".repeat(100);
    let mut ui = opened(
        &home,
        &vault,
        &format!("![House](cerbo:///{IMAGE})\n\n{long}"),
    );
    ui.click("image", "House");
    ui.frame(1.0);
    let (dark, tab) = (ui.shell().is_dark(), ui.shell().tab());
    for keys in ["ctrl+t", "alt+w", "j", "down", "ctrl+b", "ctrl+alt+2"] {
        ui.keys(keys);
    }
    settle(&mut ui);
    assert_eq!((ui.shell().is_dark(), ui.shell().tab()), (dark, tab));
    assert_eq!(ui.shell().mode(), cerbruno_shell::Mode::Read);
    assert!(is_zoomed(&ui) && common::scrolled(&ui) == 0.0);
    ui.keys("escape");
    ui.keys("ctrl+t");
    assert_ne!(ui.shell().is_dark(), dark, "and now it does");
}

#[test]
fn a_picture_in_a_link_follows_the_link() {
    covers!("editor-65", "viewers-74");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let there = vault.page("There", "Here now.");
    let text = format!("[![House](cerbo:///{IMAGE})](cerbo:///{there})");
    let mut ui = opened(&home, &vault, &text);
    ui.click("image", "House");
    until_open(&mut ui, &there);
    assert!(!is_zoomed(&ui));
}

#[test]
fn a_picture_in_a_line_is_drawn() {
    covers!("editor-37", "editor-65");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let image = format!("![House](cerbo:///{IMAGE})");
    let text = format!("| Name | Look |\n|---|---|\n| Home | {image} |\n\n**{image}**");
    let mut ui = opened(&home, &vault, &text);
    let shown = ui.rt.find_all_by_role("image", "House");
    assert_eq!(shown.len(), 2);
    assert!(
        shown
            .iter()
            .all(|e| e.rect[2] == 400.0 && e.rect[3] == 200.0)
    );
    ui.click("image", "House");
    ui.frame(1.0);
    assert!(ui.has("dialog", "House"));
}

#[test]
fn a_diagram_fills_the_window_and_a_broken_one_does_not() {
    covers!("editor-65", "editor-66", "viewers-74");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = "```mermaid\nflowchart LR\n  A[Start137] --> B[End137]\n```\n";
    let mut ui = opened(&home, &vault, text);
    let page = ui
        .look(&format!(
            "read-page-{}",
            ui.shell().target().uuid().unwrap()
        ))
        .rect;
    ui.click_at(page[0] + page[2] / 2.0, 100.0);
    ui.frame(1.0);
    assert!(ui.has("dialog", "Diagram"));
    let before = place(&ui)[2];
    press(&mut ui, "+");
    let grown = place(&ui)[2] / before;
    assert!((grown - 1.25).abs() < 0.01, "{grown}");
    drop(ui);

    let mut ui = opened(&home, &vault, "```mermaid\nnotADiagram137\n```\n");
    let at = ui
        .rt
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("Mermaid:")));
    let [x, y, w, h] = at.unwrap().rect;
    ui.click_at(x + w / 2.0, y + h / 2.0);
    ui.frame(1.0);
    assert!(!is_zoomed(&ui));
}

#[test]
fn the_viewer_shows_a_picture_and_its_size() {
    covers!(
        "viewers-02",
        "viewers-74",
        "editor-52",
        "editor-65",
        "viewers-98"
    );
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = opened(&home, &vault, &format!("[Picture](cerbo:///{IMAGE})"));
    follow(&mut ui, &format!("cerbo:///{IMAGE}"));
    until_open(&mut ui, IMAGE);
    settle(&mut ui);
    assert_eq!(
        ui.look("read-image-size").text.as_deref(),
        Some("400 × 200")
    );
    let shown = ui.look("read-image-picture").rect;
    assert_eq!([shown[2], shown[3]], [400.0, 200.0]);
    ui.click("button", "Fullscreen");
    ui.frame(1.0);
    assert!(ui.has("dialog", "house.png"));
    ui.keys("escape");
    ui.frame(1.0);
    ui.click("img", "house.png");
    ui.frame(1.0);
    assert!(ui.has("dialog", "house.png"));
}

#[test]
fn a_viewer_is_chosen_by_the_extension() {
    covers!("viewers-02");
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, PDF, "Guide.PDF", b"%PDF-1.4");
    // Only a dot-file: no extension.
    attach(&vault, DOT, ".png", &picture(10, 10));
    attach(&vault, BAD, "LOUD.BMP", &picture(30, 20));
    let text = format!("[a](cerbo:///{PDF})\n\n[b](cerbo:///{DOT})\n\n[c](cerbo:///{BAD})");
    let mut ui = opened(&home, &vault, &text);
    for (uuid, name) in [(PDF, "Guide.PDF"), (DOT, ".png")] {
        follow(&mut ui, &format!("cerbo:///{uuid}"));
        let path = vault.object(uuid).join(name);
        ui.until_outside("it opened outside", |o| o.opened.contains(&path));
        assert!(!ui.shows("read-image"), "{name}");
    }
    follow(&mut ui, &format!("cerbo:///{BAD}"));
    until_open(&mut ui, BAD);
    settle(&mut ui);
    assert_eq!(ui.look("read-image-size").text.as_deref(), Some("30 × 20"));
}

/// The clock stands still in it, so that nothing else draws the window anew.
#[test]
fn a_drawing_in_a_line_comes_when_it_is_read() {
    covers!("editor-37");
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, DOT, "plan.svg", DRAWING);
    let page = vault.page("Start", &format!("**![Plan](cerbo:///{DOT})**"));
    let mut ui = reading(&home, &vault, &page);
    ui.until_shown("image", "Plan");
    let [_, _, w, h] = ui.rt.find_all_by_role("image", "Plan")[0].rect;
    assert_eq!([w.round(), h.round()], [137.0, 60.0]);
}

const DRAWING: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="137" height="60">
    <rect width="137" height="60" fill="blue"/></svg>"#;

#[test]
fn a_file_that_is_no_picture_says_so() {
    covers!("viewers-75", "editor-65");
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, BAD, "bad.png", b"137 no picture");
    let mut ui = opened(&home, &vault, &format!("[bad](cerbo:///{BAD})"));
    follow(&mut ui, &format!("cerbo:///{BAD}"));
    until_open(&mut ui, BAD);
    ui.until_said("This image cannot be shown.");
    assert!(!ui.has("button", "Fullscreen"));
    drop(ui);

    // A drawing is read again for the whole window, and may be broken by then.
    attach(&vault, DOT, "plan.svg", DRAWING);
    let mut ui = opened(&home, &vault, &format!("[plan](cerbo:///{DOT})"));
    follow(&mut ui, &format!("cerbo:///{DOT}"));
    until_open(&mut ui, DOT);
    // It is drawn beside the window, which takes a while in a debug build.
    ui.until_said("137 × 60");
    assert_eq!(ui.look("read-image-size").text.as_deref(), Some("137 × 60"));
    std::fs::write(vault.object(DOT).join("plan.svg"), "137 no drawing").unwrap();
    ui.click("button", "Fullscreen");
    ui.until_said("This picture cannot be shown.");
    assert!(ui.has("dialog", "plan.svg"));
}

#[test]
fn the_tab_lists_the_files_of_the_page() {
    covers!("editor-53");
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, IMAGE, "house.png", &picture(40, 20));
    attach(&vault, PDF, "Guide.pdf", b"%PDF-1.4");
    let text = format!("[g](cerbo:///{PDF}) ![h](cerbo:///{IMAGE}) [g](cerbo:///{PDF})\n");
    let page = vault.page("Start", &text);
    let mut ui = writing(&home, &vault, &page);
    ui.until_shown("button", "Guide.pdf");
    let top = |ui: &Ui, uuid: &str| ui.look(&format!("read-attachment-{uuid}")).rect[1];
    assert!(top(&ui, PDF) < top(&ui, IMAGE), "in the order of the text");
    assert_eq!(ui.rt.find_all_by_role("button", "Guide.pdf").len(), 1);
    ui.click("button", "house.png");
    assert_eq!(ui.copied(), format!("![house.png](cerbo:///{IMAGE})"));
    assert!(ui.says("Markdown link copied"));
    ui.click("button", "Guide.pdf");
    assert_eq!(ui.copied(), format!("[Guide.pdf](cerbo:///{PDF})"));
    ui.click("button", "Open with system default app");
    let path = vault.object(PDF).join("Guide.pdf");
    ui.until_outside("it opened", |o| o.opened == [path.clone()]);
    drop(ui);

    // A new reference comes in once it is saved.
    let page = vault.page("Other", "");
    let mut ui = writing(&home, &vault, &page);
    ui.until_said("No attachments for this page.");
    ui.type_text("write-field", &format!("[g](cerbo:///{PDF})"));
    settle(&mut ui);
    ui.until_shown("button", "Guide.pdf");
    assert_eq!(ui.shell().facts().attachments, 1);
}

#[test]
fn an_attachment_goes_to_the_trash_and_the_text_stays() {
    covers!("editor-54");
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, PDF, "Guide.pdf", b"%PDF-1.4");
    let text = format!("[g](cerbo:///{PDF})\n");
    let page = vault.page("Start", &text);
    let mut ui = reading(&home, &vault, &page);
    ui.until_shown("button", "Guide.pdf");
    ui.click("button", "Delete attachment");
    ui.frame(1.0);
    assert!(ui.says("Delete attachment?"));
    assert!(ui.says(
        "\"Guide.pdf\" will be moved to the vault trash. Links to it in pages stay and stop working."
    ));
    ui.keys("escape");
    ui.frame(1.0);
    assert!(vault.object(PDF).exists());
    ui.click("button", "Delete attachment");
    ui.frame(1.0);
    let git = ui.rt.state.hold_saves("a test");
    ui.click("button", "Delete");
    settle(&mut ui);
    assert!(vault.object(PDF).exists(), "git is still at work");
    drop(git);
    ui.until_said("No attachments for this page.");
    let mut heard = ui.heard().iter();
    assert!(heard.any(|e| matches!(e, Event::VaultWritten)));
    assert!(!vault.object(PDF).exists());
    let trash = object::trash_dir(vault.ctx());
    let folders = std::fs::read_dir(trash).unwrap().map(|f| f.unwrap().path());
    let kept: Vec<_> = folders.filter(|f| f.join("Guide.pdf").exists()).collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(vault.read(&page), text);
}

#[test]
fn a_file_that_is_not_downloaded_is_no_broken_picture() {
    covers!("git-33", "editor-37", "editor-53");
    const WHY: &str =
        "Not downloaded: its bytes are still on the LFS server; the next sync downloads it";
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    attach(&vault, IMAGE, "house.png", POINTER);
    attach(&vault, PDF, "Guide.pdf", POINTER);
    let text = format!(
        "![My house](cerbo:///{IMAGE})\n\n![](cerbo:///{IMAGE})\n\n[Guide](cerbo:///{PDF}) [House](cerbo:///{IMAGE})"
    );
    let page = vault.page("Start", &text);
    vault.git_init();
    let mut ui = reading(&home, &vault, &page);
    ui.until_said("My house: not downloaded");
    assert!(ui.says("house.png: not downloaded"));
    let words = ui
        .rt
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref() == Some("My house: not downloaded"));
    let words = words.unwrap();
    assert!(words.text_style.unwrap().italic);
    let tooltip = |ui: &mut Ui, (x, y): (f32, f32)| {
        ui.rt.pointer_move(x, y);
        for _ in 0..40 {
            ui.frame(0.05);
        }
        ui.rt.help_tooltip().map(|(words, _)| words.to_owned())
    };
    let [x, y, w, h] = words.rect;
    assert_eq!(
        tooltip(&mut ui, (x + w / 2.0, y + h / 2.0)).as_deref(),
        Some(WHY)
    );
    let at = link(&ui, &format!("cerbo:///{PDF}"));
    assert_eq!(tooltip(&mut ui, at).as_deref(), Some(WHY));

    // The tab.
    ui.until_shown("button", "Guide.pdf");
    assert!(ui.says("not downloaded"));
    let open = ui
        .rt
        .find_all_by_role("button", "Not downloaded yet: sync to download it");
    assert_eq!(open.len(), 2);
    assert!(open.iter().all(|b| b.disabled));

    // The viewer.
    follow(&mut ui, &format!("cerbo:///{IMAGE}"));
    until_open(&mut ui, IMAGE);
    ui.until_said(
        "house.png is not downloaded: its bytes are still on the LFS server; the next sync downloads it.",
    );
    ui.keys("alt+left");
    until_open(&mut ui, &page);
    ui.keys("alt+r");
    ui.until_said("My house: not downloaded");

    // A sync brings the bytes: the page shows them without being opened again.
    std::fs::write(vault.object(IMAGE).join("house.png"), picture(137, 100)).unwrap();
    let id = vault.entry().id.clone();
    ui.notify(Notice::ObjectsChanged { vault: id });
    ui.until_shown("image", "My house");
    settle(&mut ui);
    let shown = ui.rt.find_all_by_role("image", "My house")[0].rect;
    assert_eq!([shown[2].round(), shown[3].round()], [137.0, 100.0]);
    assert!(!ui.says("My house: not downloaded"));
}
