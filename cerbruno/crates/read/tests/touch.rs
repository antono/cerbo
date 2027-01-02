//! Reading mode and what belongs to it, with fingers on a phone (spec
//! `native-desktop-ui`).

mod common;

use cerbo_core::rpc::FileTexts;
use cerbruno_shell::{DiffSource, Mode};
use cerbruno_testkit::{TestHome, TestVault, Ui};
use common::{attach, open_diff, picture, reading, settle, until_open, writing};
use rune::{PhysicalKeyCode, TouchPhase};

const IMAGE: &str = "b7000137-0000-4000-8000-000000000001";
const PDF: &str = "b7000137-0000-4000-8000-000000000002";

/// A page with a picture of 400 × 200 in the vault, on a phone.
fn phone(home: &TestHome, vault: &TestVault, text: &str) -> Ui {
    attach(vault, IMAGE, "house.png", &picture(400, 200));
    let page = vault.page("Start", text);
    let mut ui = reading(home, vault, &page);
    settle(&mut ui);
    ui.phone();
    ui
}

/// The picture of a page over the whole window.
fn zoomed(home: &TestHome, vault: &TestVault) -> Ui {
    let mut ui = phone(home, vault, &format!("![House](cerbo:///{IMAGE})"));
    ui.tap("image", "House");
    ui.frame(1.0);
    assert!(ui.has("dialog", "House"));
    ui
}

/// Where the picture is in the window: x, y, width, height.
fn place(ui: &Ui) -> [f32; 4] {
    ui.look("read-zoom-content").rect
}

fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0)
}

fn show_tab(ui: &mut Ui, code: PhysicalKeyCode, typed: char) {
    ui.key_at("ctrl+alt", code, typed);
    ui.frame(0.5);
}

#[test]
fn a_page_fits_and_two_taps_start_writing() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = format!(
        "# Plans\n\nPlain words.\n\n| Name | Count |\n|---|---|\n| Ann | 137 |\n\n\
         ```\nsome code\n```\n\n![House](cerbo:///{IMAGE})"
    );
    let mut ui = phone(&home, &vault, &text);
    ui.fits_fingers("the page");
    ui.tap("button", "Sort by Count");
    assert!(ui.has("button", "Sort by Count, ascending"));

    ui.frame(1.0);
    let all = ui.rt.elements().into_iter();
    let mut words = all.filter(|e| e.text.as_deref() == Some("Plain words."));
    let [x, y, _, h] = words.next().expect("the words").rect;
    ui.tap_at((x + 20.0, y + h / 2.0));
    assert_eq!(ui.shell().mode(), Mode::Read);
    // The second tap is never at the same place.
    ui.tap_at((x + 26.0, y + h / 2.0 + 4.0));
    assert_eq!(ui.shell().mode(), Mode::Write);
}

#[test]
fn a_wide_table_scrolls_inside_itself() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let names = ["Kitchen", "Cellar", "Garden", "Office", "Garage", "Attic"];
    let text = format!(
        "| {} |\n|{}\n| {} |",
        names.join(" | "),
        "---|".repeat(names.len()),
        ["137"; 6].join(" | ")
    );
    let mut ui = phone(&home, &vault, &text);
    let left = |ui: &Ui| ui.rt.find_all_by_role("button", "Sort by Cellar")[0].rect[0];
    let (before, page) = (left(&ui), ui.look("read-column").rect);
    let y = ui.rt.find_all_by_role("button", "Sort by Kitchen")[0].rect[1] + 20.0;
    ui.swipe((300.0, y), (200.0, y));
    assert!(left(&ui) < before - 50.0);
    assert_eq!(ui.look("read-column").rect, page);
}

#[test]
fn the_outline_and_the_attachments_take_taps() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, PDF, "Guide.pdf", b"%PDF-1.4");
    let text = format!("# One\n\n[g](cerbo:///{PDF})\n\n## Two\n\nWords.");
    let mut ui = phone(&home, &vault, &text);
    show_tab(&mut ui, PhysicalKeyCode::Digit3, '3');
    ui.fits_fingers("the outline");
    ui.tap("link", "Two");
    assert_eq!(ui.shell().facts().heading, Some(1));

    show_tab(&mut ui, PhysicalKeyCode::Digit1, '1');
    ui.until_shown("button", "Guide.pdf");
    ui.fits_fingers("the attachments");
    ui.tap("button", "Guide.pdf");
    assert_eq!(ui.copied(), format!("[Guide.pdf](cerbo:///{PDF})"));
    ui.tap("button", "Delete attachment");
    ui.frame(0.5);
    assert!(ui.says("Delete attachment?"));
    ui.fits_fingers("the question");
}

#[test]
fn a_change_on_disk_is_answered_with_taps() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "The plan.\n");
    let mut ui = writing(&home, &vault, &page);
    ui.type_text("write-field", "mine 137 ");
    vault.write(&page, "The plan is theirs.\n");
    ui.until_shown("group", "External changes detected");
    ui.phone();
    ui.fits_fingers("the question");
    ui.tap("button", "Preview diff");
    ui.until_said("theirs");
    ui.frame(0.5);
    ui.fits_fingers("the question with the diff");
    ui.tap("button", "Load changes");
    ui.until("theirs is loaded", |s| {
        s.doc().unwrap().text() == "The plan is theirs.\n"
    });
}

#[test]
fn a_diff_fits_and_closes() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "One.\n");
    let plugins = &[&common::DIFFS, &common::MODES, &cerbruno_read::PLUGIN];
    let mut ui = Ui::open_page(&home, &vault, &page, plugins);
    ui.phone();
    let file = FileTexts {
        path: "page.md".into(),
        before: "Old words\n".into(),
        after: "New words\n".into(),
    };
    let source = DiffSource::Given {
        title: "An edit of the agent with a long name".to_owned(),
        object: None,
        files: vec![file],
    };
    open_diff(&mut ui, source);
    ui.until_shown("button", "Close diff");
    settle(&mut ui);
    ui.fits_fingers("the diff");
    ui.tap("button", "Close diff");
    until_open(&mut ui, &page);
}

#[test]
fn the_viewer_of_a_picture_fits() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = phone(&home, &vault, &format!("[Picture](cerbo:///{IMAGE})"));
    let at = common::link(&ui, &format!("cerbo:///{IMAGE}"));
    ui.tap_at(at);
    until_open(&mut ui, IMAGE);
    settle(&mut ui);
    ui.fits_fingers("the viewer");
    ui.tap("button", "100%");
    ui.frame(0.5);
    assert_eq!(ui.look("read-image-picture").rect[2], 400.0);
    ui.tap("button", "Fit");
    ui.frame(1.0);
    ui.tap("img", "house.png");
    ui.frame(1.0);
    assert!(ui.has("dialog", "house.png"));
}

#[test]
fn a_finger_moves_the_zoomed_picture() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = zoomed(&home, &vault);
    ui.fits_fingers("the picture");
    let [x, y, w, h] = place(&ui);
    let from = middle([x, y, w, h]);
    ui.swipe(from, (from.0 - 60.0, from.1 - 90.0));
    assert!(near(place(&ui), [x - 60.0, y - 90.0, w, h]));
}

#[test]
fn two_fingers_zoom_at_their_middle_and_move() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = zoomed(&home, &vault);
    let before = place(&ui);
    let (x, y) = middle(before);
    let (left, right) = ((x - 40.0, y), (x + 40.0, y));
    let (to_left, to_right) = ((x - 80.0, y), (x + 80.0, y));
    ui.finger(1, TouchPhase::Started, left);
    ui.finger(2, TouchPhase::Started, right);
    ui.move_fingers(&[(1, left, to_left), (2, right, to_right)]);
    let larger = place(&ui);
    assert!(larger[2] > before[2] * 1.3, "{before:?} {larger:?}");
    let now = middle(larger);
    assert!((now.0 - x).abs() < 1.0 && (now.1 - y).abs() < 1.0);

    // Both go down by the same.
    let down = |(x, y): (f32, f32)| (x, y + 50.0);
    ui.move_fingers(&[(1, to_left, down(to_left)), (2, to_right, down(to_right))]);
    let moved = place(&ui);
    assert!((moved[2] - larger[2]).abs() < 1.0);
    assert!((moved[1] - larger[1] - 50.0).abs() < 1.0, "{moved:?}");
    ui.finger(1, TouchPhase::Ended, down(to_left));
    ui.finger(2, TouchPhase::Ended, down(to_right));
    assert_eq!(place(&ui), moved);
}

#[test]
fn a_second_finger_goes_on_where_the_picture_is() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = zoomed(&home, &vault);
    let from = middle(place(&ui));
    let to = (from.0 - 60.0, from.1 - 40.0);
    ui.finger(1, TouchPhase::Started, from);
    ui.move_fingers(&[(1, from, to)]);
    let moved = place(&ui);
    let second = (to.0 + 80.0, to.1);
    ui.finger(2, TouchPhase::Started, second);
    assert_eq!(place(&ui), moved, "the picture jumped");
    let apart = (second.0 + 80.0, second.1);
    ui.move_fingers(&[(1, to, to), (2, second, apart)]);
    ui.finger(2, TouchPhase::Ended, apart);
    ui.finger(1, TouchPhase::Ended, to);
    assert!(place(&ui)[2] > moved[2] * 1.3);
}

#[test]
fn taps_enlarge_the_picture_and_close_it() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = zoomed(&home, &vault);
    let before = place(&ui);
    let (x, y) = middle(before);
    ui.tap_at((x, y));
    ui.tap_at((x + 7.0, y + 6.0));
    assert!((place(&ui)[2] - before[2] * 2.0).abs() < 1.0);
    ui.frame(1.0);
    ui.tap("button", "Fit to screen");
    assert!(near(place(&ui), before));

    // Beside it, with a finger that is not quite still.
    ui.frame(1.0);
    let beside = (x, before[1] / 2.0);
    ui.finger(1, TouchPhase::Started, beside);
    let end = (beside.0 + 4.0, beside.1 + 3.0);
    ui.finger(1, TouchPhase::Moved, end);
    ui.finger(1, TouchPhase::Ended, end);
    ui.frame(1.0);
    assert!(!ui.has("dialog", "House") && ui.has("image", "House"));
}
