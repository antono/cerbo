//! The sidebar with no other feature.

use cerbruno_shell::How;
use cerbruno_testkit::{TestHome, Ui, covers};
use cerbruno_tree::PLUGIN;
use rune::Color;

#[test]
fn a_folder_opens_and_a_page_in_it_too() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let first = vault.page("First", "one");
    let mixed = vault.mixed();
    let mut ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN]);
    ui.click("treeitem", "img");
    assert!(!ui.has("treeitem", "Trip"), "the folder is closed");
    ui.click("treeitem", "img");
    ui.click("treeitem", "Trip");
    ui.until_at_once("it opens", |s| s.target().uuid() == Some(mixed.trip));
    ui.click("treeitem", "Vocab, Ontology");
    ui.until_at_once("it opens", |s| s.target().uuid() == Some(mixed.ontology));
    assert!(ui.says("cerbruno cannot show this yet."));
}

#[test]
fn the_row_of_the_open_page_is_selected_wherever_it_is_opened() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let first = vault.page("First", "one");
    let mixed = vault.mixed();
    let mut ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN]);
    let accent = Color::srgb(0x1e2535);
    assert_eq!(ui.look(&first).fill, accent);
    let target = cerbruno_shell::Target::object(mixed.trip);
    ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    ui.until_at_once("it opens", |s| {
        s.doc().is_some_and(|d| d.uuid() == mixed.trip)
    });
    // Its folder opened for it.
    assert_eq!(ui.look(mixed.trip).fill, accent);
    assert_ne!(ui.look(&first).fill, accent);
}

#[test]
fn a_page_made_by_another_program_appears() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let first = vault.page("First", "one");
    let mut ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN]);
    vault.page("Second", "two");
    ui.until_at_once("the watcher sees it", |s| {
        s.objects().by_title("Second").len() == 1
    });
    ui.until_shown("treeitem", "Second");
}

#[test]
fn every_kind_has_its_own_icon_in_the_colour_of_the_text() {
    covers!("tree-06", "tree-07", "agent-90");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let first = vault.page("First", "one");
    vault.mixed();
    let mut ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN]);
    ui.click("button", "Show types");
    ui.until_shown("menuitemcheckbox", "Agent memories");
    ui.click("menuitemcheckbox", "Agent memories");
    ui.keys("escape");
    ui.frame(1.0);
    let rows = [
        "First",
        "Vocab, Ontology",
        "img",
        "Agent memory",
        "Trip rule, Agent memory",
    ];
    for dark in [true, false] {
        for row in rows {
            let (icon, label) = parts(&ui, row);
            assert_eq!(icon.rect[2..], [16.0, 16.0]);
            assert_eq!(icon.text_color, label.text_color, "{row}");
        }
        // Drawn in one colour, so what differs is the shape.
        let kinds = [rows[0], rows[1], rows[2], rows[4]];
        let shapes = kinds.map(|row| {
            let icon = parts(&ui, row).0.path;
            let pixels = ui.rt.capture_subtree_pixels(&icon).expect("pixels");
            pixels.rgba().to_vec()
        });
        for (i, shape) in shapes.iter().enumerate() {
            assert!(shape.chunks(4).any(|p| p[3] > 0), "{} is empty", kinds[i]);
            assert!(!shapes[..i].contains(shape), "{} is another one", kinds[i]);
        }
        let text = parts(&ui, "First").1.text_color;
        let wanted = Color::srgb(if dark { 0xe8eaed } else { 0x1a1a1a });
        assert_eq!(text, Some(wanted));
        ui.keys("ctrl+t");
        ui.frame(1.0);
    }
}

/// The icon and the label of a row.
fn parts(ui: &Ui, row: &str) -> (rune::ElementInfo, rune::ElementInfo) {
    let elements = ui.rt.elements();
    let of = |e: &rune::ElementInfo| e.role == "treeitem" && e.label.as_deref() == Some(row);
    let row = elements.iter().position(of);
    assert!(row.is_some());
    let part = |key: &str| {
        let mut inside = elements.iter().filter(|e| e.parent == row);
        let found = inside.find(|e| e.key.as_deref() == Some(key));
        found.unwrap_or_else(|| panic!("no {key}")).clone()
    };
    (part("icon"), part("label"))
}

#[test]
fn a_closed_vault_leaves_no_rows() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let first = vault.page("First", "one");
    let mut ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN]);
    ui.until_shown("treeitem", "First");
    ui.rt.update(|s, tx| s.close_vault(tx));
    ui.until_at_once("it is closed", |s| s.vault().is_none());
    assert!(!ui.has("treeitem", "First"));
}
