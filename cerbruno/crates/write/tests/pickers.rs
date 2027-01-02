//! The lists that complete links, emoji and types while one types.

mod common;

use cerbruno_shell::{How, Mode, Target};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::*;
use rune::{DecorationStyle, PaintCommand};

struct Notes {
    home: TestHome,
    vault: TestVault,
    page: String,
    berlin: String,
    ui: Ui,
}

/// "Page" with this text, next to some notes, one of them in a folder.
fn notes(text: &str) -> Notes {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "137 km");
    vault.page("Amber", "yellow");
    vault.page("Zoo [old]", "");
    let made = |title: &str, path: &str| {
        let uuid = vault.page(title, "");
        cerbo_core::object::object_move(vault.ctx(), &uuid, Some(path.to_owned())).expect("moved");
    };
    made("Same", "work/plans");
    made("Same", "home");
    let page = vault.page("Page", text);
    let ui = open(&home, &vault, &page);
    Notes {
        home,
        vault,
        page,
        berlin,
        ui,
    }
}

const LIST: &str = "write-picker-content";

/// The names in the list, in order.
fn listed(ui: &Ui) -> Vec<String> {
    let elements = ui.rt.elements().into_iter();
    let options = elements.filter(|e| e.role == "option" && !e.exiting);
    options
        .filter_map(|e| e.accessible_name.or(e.label))
        .collect()
}

fn at_end(notes: &mut Notes) {
    let end = text(&notes.ui).len();
    caret(&mut notes.ui, end);
}

#[test]
fn a_bracket_opens_the_list_of_objects() {
    covers!("editor-14", "editor-17", "editor-20");
    let mut n = notes("# Page\nSee ");
    at_end(&mut n);
    typed(&mut n.ui, "[");
    assert!(n.ui.shows(LIST));
    let below = place(&n.ui, "# Page\nSe".len());
    assert!(n.ui.look(LIST).rect[1] > below.1);
    assert!(n.ui.has("searchbox", "Link search"));
    assert!(n.ui.says("Search objects"));
    let names = listed(&n.ui);
    assert_eq!(
        names,
        ["Amber", "Berlin", "Page", "Same", "Same", "Zoo [old]"]
    );
    // The type and the folder tell the two apart, and no uuid is shown.
    assert!(n.ui.says("[Note]"));
    assert!(n.ui.says("work/plans") && n.ui.says("home"));
    let shown = n.ui.rt.elements().into_iter().filter_map(|e| e.text);
    assert!(!shown.into_iter().any(|t| t.contains(&n.berlin)));
    let helps: Vec<String> =
        n.ui.rt
            .elements()
            .into_iter()
            .filter_map(|e| e.help)
            .collect();
    assert!(helps.contains(&n.berlin), "{helps:?}");
    assert!(helps.contains(&"work/plans/Same".to_owned()));
}

#[test]
fn a_bracket_is_not_always_a_link() {
    covers!("editor-14");
    let text = "# Page\n- \n\n1. \n\n`code \n\n!\n\n\\\n\nsee \n\nso \n\n```rust\nlet a\n```\n";
    let mut n = notes(text);
    for (before, typing) in [
        ("- ", "[ ] x"),
        ("1. ", "["),
        ("`code ", "["),
        ("!", "["),
        ("\\", "["),
        ("see ", "[ "),
        ("so ", "[[ber"),
        ("let a", "[0"),
    ] {
        let at = common::text(&n.ui).find(&format!("\n{before}\n")).unwrap();
        caret(&mut n.ui, at + 1 + before.len());
        typed(&mut n.ui, typing);
        assert!(!n.ui.shows(LIST), "{before:?} {typing:?}");
    }
    caret(&mut n.ui, "# Page".len());
    typed(&mut n.ui, " [");
    assert!(n.ui.shows(LIST));
}

#[test]
fn the_list_follows_what_is_typed() {
    covers!("editor-15", "editor-23", "editor-17");
    let mut n = notes("# Page\nSee ");
    at_end(&mut n);
    typed(&mut n.ui, "[");
    n.ui.rt.ime(rune::Ime::Commit("B".into()));
    // In the very next frame, with the window's clock standing still.
    n.ui.frame(0.0);
    assert_eq!(listed(&n.ui), ["Berlin", "Amber"]);
    typed(&mut n.ui, "er");
    assert_eq!(listed(&n.ui), ["Berlin", "Amber"]);
    let field = n.ui.look("write-picker-query");
    assert_eq!(field.description.as_deref(), Some("Ber"));
    assert!(n.ui.look(FIELD).focused);
    // By folder and by type.
    for _ in 0..3 {
        n.ui.keys("backspace");
    }
    typed(&mut n.ui, "PLANS");
    assert_eq!(listed(&n.ui), ["Same"]);
    for _ in 0..5 {
        n.ui.keys("backspace");
    }
    typed(&mut n.ui, "note");
    assert_eq!(listed(&n.ui).len(), 6);
    typed(&mut n.ui, "xyz");
    assert!(listed(&n.ui).is_empty());
    assert!(n.ui.says("No objects found"));
    assert!(n.ui.shows(LIST));
}

#[test]
fn a_new_page_is_in_the_list_and_a_deleted_one_is_not() {
    covers!("editor-23", "editor-19");
    let mut n = notes("# Page\n");
    n.vault.page("Brno", "new");
    cerbo_core::object::object_delete(n.vault.ctx(), &n.berlin).expect("deleted");
    n.ui.rt.update(|s, _| s.reload_objects());
    n.ui.until("they are known", |s| {
        s.objects().by_title("Berlin").is_empty()
    });
    at_end(&mut n);
    typed(&mut n.ui, "[b");
    assert_eq!(listed(&n.ui), ["Brno", "Amber"]);
}

#[test]
fn an_object_is_chosen_with_the_keys() {
    covers!(
        "editor-16",
        "editor-18",
        "editor-19",
        "editor-22",
        "editor-24"
    );
    let mut n = notes("# Page\nSee .\n");
    for (typing, key) in [("[ber", "enter"), ("[ber", "tab")] {
        caret(&mut n.ui, "# Page\nSee ".len());
        typed(&mut n.ui, typing);
        n.ui.keys("down");
        n.ui.keys("up");
        n.ui.keys("up");
        n.ui.keys("down");
        n.ui.keys(key);
        n.ui.frame(0.0);
        let link = format!("[Berlin](cerbo:///{})", n.berlin);
        let after = format!("# Page\nSee {link}.\n");
        assert_eq!(text(&n.ui), after);
        let caret = after.find(").").unwrap() + 1;
        assert_eq!(selection(&n.ui), (caret, caret));
        assert!(!n.ui.shows(LIST));
        assert!(n.ui.look(FIELD).focused);
        saved(&mut n.ui);
        assert_eq!(n.vault.read(&n.page), after);
        // One step back.
        n.ui.keys("ctrl+z");
        assert_eq!(text(&n.ui), format!("# Page\nSee {typing}.\n"));
        assert!(!n.ui.shows(LIST));
        n.ui.rt.update(|s, tx| {
            let from = "# Page\nSee ".len();
            s.doc_replace(from..from + typing.len(), "", tx);
        });
    }
}

#[test]
fn an_object_is_chosen_with_a_click() {
    covers!("editor-16");
    let mut n = notes("# Page\n");
    at_end(&mut n);
    typed(&mut n.ui, "[zoo");
    n.ui.click("option", "Zoo [old]");
    n.ui.frame(0.0);
    assert!(text(&n.ui).starts_with(
        r"# Page
[Zoo \[old\]](cerbo:///"
    ));
    assert!(n.ui.look(FIELD).focused);
    typed(&mut n.ui, " 137");
    assert!(text(&n.ui).ends_with(") 137"));
}

/// The rows of the list that are drawn with a background.
fn marked(ui: &mut Ui) -> Vec<String> {
    let drawn = ui.rt.frame_snapshot(0.0).snapshot.commands;
    let elements = ui.rt.elements();
    let row_of = |mut at: usize| {
        while elements[at].role != "option" {
            at = elements[at].parent?;
        }
        elements[at].accessible_name.clone()
    };
    let fills = drawn.iter().filter_map(|command| match command {
        PaintCommand::Fill {
            element_index,
            color,
            ..
        } if color.a > 0.05 => *element_index,
        _ => None,
    });
    let mut rows: Vec<String> = fills.filter_map(row_of).collect();
    rows.dedup();
    rows
}

#[test]
fn only_the_row_that_enter_takes_looks_chosen() {
    let mut n = notes("# Page\n");
    at_end(&mut n);
    typed(&mut n.ui, "[");
    let middle = |ui: &Ui, name: &str| {
        let rows = ui.rt.find_all_by_role("option", name);
        let [x, y, w, h] = rows.first().expect("a row").rect;
        (x + w / 2.0, y + h / 2.0)
    };
    let (page, berlin) = (middle(&n.ui, "Page"), middle(&n.ui, "Berlin"));
    n.ui.keys("backspace");
    n.ui.frame(1.0);
    assert!(!n.ui.shows(LIST));
    // The pointer rests where the list opens.
    n.ui.rt.pointer_move(page.0, page.1);
    n.ui.frame(1.0);
    typed(&mut n.ui, "[");
    n.ui.frame(1.0);
    assert_eq!(marked(&mut n.ui), ["Amber"]);
    n.ui.keys("down");
    n.ui.keys("down");
    n.ui.keys("down");
    n.ui.frame(1.0);
    assert_eq!(marked(&mut n.ui), ["Same"]);
    // One that moves chooses.
    n.ui.rt.pointer_move(berlin.0, berlin.1);
    n.ui.frame(0.0);
    n.ui.frame(1.0);
    assert_eq!(marked(&mut n.ui), ["Berlin"]);
    n.ui.keys("enter");
    n.ui.frame(0.0);
    let link = format!("# Page\n[Berlin](cerbo:///{})", n.berlin);
    assert_eq!(text(&n.ui), link);
}

#[test]
fn a_new_vocabulary_is_known_at_once() {
    let mut n = notes("# Page\n");
    let kitchen = n.vault.ontologies().kitchen;
    n.ui.rt.update(|s, _| s.reload_objects());
    n.ui.until("it is in the vault", |s| {
        s.objects().entry(kitchen).is_some()
    });
    settle(&mut n.ui);
    settle(&mut n.ui);
    at_end(&mut n);
    typed(&mut n.ui, "[Tabby]{pe");
    assert_eq!(listed(&n.ui), ["pet:"]);
}

#[test]
fn the_list_can_be_left_and_the_text_stays() {
    covers!("editor-16");
    let mut n = notes("# Page\n");
    at_end(&mut n);
    typed(&mut n.ui, "[be");
    assert!(n.ui.shows(LIST));
    n.ui.keys("escape");
    n.ui.frame(0.0);
    assert!(!n.ui.shows(LIST));
    assert_eq!(n.ui.shell().mode(), cerbruno_shell::Mode::Write);
    // It stays closed while the same word goes on.
    typed(&mut n.ui, "rl");
    assert!(!n.ui.shows(LIST));
    assert_eq!(text(&n.ui), "# Page\n[berl");
    typed(&mut n.ui, "] [b");
    assert!(n.ui.shows(LIST));
    typed(&mut n.ui, "]");
    assert!(!n.ui.shows(LIST));
    // The caret alone never opens it.
    for _ in 0..2 {
        n.ui.keys("left");
    }
    n.ui.frame(0.0);
    assert!(!n.ui.shows(LIST));
    assert_eq!(text(&n.ui), "# Page\n[berl] [b]");
}

#[test]
fn an_address_is_completed_and_the_words_stay() {
    covers!("editor-21", "editor-22");
    let mut n = notes("# Page\n");
    at_end(&mut n);
    typed(&mut n.ui, "[My town](cerbo://");
    assert_eq!(listed(&n.ui).len(), 6);
    assert!(n.ui.says("[Note]"));
    let address = format!("cerbo:///{}", n.berlin);
    let helps: Vec<String> =
        n.ui.rt
            .elements()
            .into_iter()
            .filter_map(|e| e.help)
            .collect();
    assert!(helps.contains(&address), "{helps:?}");
    typed(&mut n.ui, "berl");
    assert_eq!(listed(&n.ui), ["Berlin"]);
    n.ui.keys("enter");
    n.ui.frame(0.0);
    assert_eq!(text(&n.ui), format!("# Page\n[My town]({address})"));
    // An unknown object stays as it was written, and looks broken.
    let unknown = " [Ghost](cerbo:///c7000137-0000-4000-8000-000000000137)";
    typed(&mut n.ui, unknown);
    assert!(text(&n.ui).ends_with(unknown));
    n.ui.keys("ctrl+home");
    settle(&mut n.ui);
    let (color, line) = ink(&mut n.ui, "Ghost");
    assert!(is_color(color, 0xdc2626), "{color:?}");
    assert_eq!(line, Some(DecorationStyle::Dashed));
    let (color, line) = ink(&mut n.ui, "My town");
    assert!(is_color(color, 0x60a5fa), "{color:?}");
    assert_eq!(line, Some(DecorationStyle::Solid));
}

#[test]
fn an_empty_vault_says_so() {
    covers!("editor-21");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "# Page\n");
    let mut ui = open(&home, &vault, &id);
    caret(&mut ui, 7);
    typed(&mut ui, "[x](cerbo://nothing");
    assert!(ui.says("No objects found"));
    ui.keys("escape");
    ui.frame(0.0);
    assert!(!ui.shows(LIST));
}

#[test]
fn emoji_and_types_are_completed_too() {
    covers!("editor-84", "editor-85");
    let mut n = notes("# Page\n");
    at_end(&mut n);
    typed(&mut n.ui, ":rocke");
    assert_eq!(listed(&n.ui)[0], ":rocket:");
    n.ui.keys("enter");
    typed(&mut n.ui, " [Berlin]{schem");
    assert_eq!(listed(&n.ui), ["schema:"]);
    n.ui.keys("tab");
    n.ui.frame(0.0);
    assert_eq!(text(&n.ui), "# Page\n:rocket: [Berlin]{schema:");
    typed(&mut n.ui, "Place} at 10:30");
    assert!(!n.ui.shows(LIST));
}

#[test]
fn the_list_of_another_vault_has_its_own_objects() {
    let mut n = notes("# Page\nSee ");
    let other = n.home.vault("other");
    let page = other.page("Elsewhere", "See ");
    at_end(&mut n);
    typed(&mut n.ui, "[");
    assert!(listed(&n.ui).contains(&"Berlin".to_owned()));
    let id = other.entry().id.clone();
    n.ui.rt.update(|s, tx| s.open_vault(id.clone(), None, tx));
    n.ui.until("the other vault is open", |s| {
        s.vault().is_some_and(|v| v.id == id)
    });
    assert!(!n.ui.shows(LIST));
    n.ui.rt
        .update(|s, tx| s.open(Target::object(&page), How::Push, tx));
    n.ui.until("its page is open", |s| {
        s.doc().is_some_and(|d| d.uuid() == page)
    });
    n.ui.rt.update(|s, tx| s.set_mode(Mode::Write, tx));
    settle(&mut n.ui);
    at_end(&mut n);
    typed(&mut n.ui, "[");
    assert_eq!(listed(&n.ui), ["Elsewhere"]);
}

/// The keyboard of a phone keeps each word to itself until a space.
#[test]
fn the_list_follows_a_word_that_the_keyboard_has_not_finished() {
    let mut n = notes("# Page\nSee .\n");
    caret(&mut n.ui, "# Page\nSee ".len());
    typed(&mut n.ui, "[");
    for word in ["B", "Be", "Ber"] {
        let end = Some((word.len(), word.len()));
        n.ui.rt
            .ime(rune::Ime::Preedit(word.into(), end, Vec::new()));
        n.ui.frame(0.0);
        assert_eq!(listed(&n.ui), ["Berlin", "Amber"], "{word}");
    }
    let field = n.ui.look("write-picker-query");
    assert_eq!(field.description.as_deref(), Some("Ber"));
    n.ui.frame(0.5);
    n.ui.tap("option", "Berlin");
    n.ui.frame(0.0);
    let link = format!("[Berlin](cerbo:///{})", n.berlin);
    assert_eq!(text(&n.ui), format!("# Page\nSee {link}.\n"));
    assert!(!n.ui.shows(LIST));
    // Enter of such a keyboard finishes the word first.
    let end = text(&n.ui).len();
    caret(&mut n.ui, end);
    typed(&mut n.ui, "[");
    n.ui.rt
        .ime(rune::Ime::Preedit("Amb".into(), Some((3, 3)), Vec::new()));
    n.ui.frame(0.0);
    assert_eq!(listed(&n.ui), ["Amber"]);
    n.ui.rt.finish_composition();
    n.ui.keys("enter");
    n.ui.frame(0.0);
    assert!(
        text(&n.ui).contains("\n[Amber](cerbo:///"),
        "{}",
        text(&n.ui)
    );
}
