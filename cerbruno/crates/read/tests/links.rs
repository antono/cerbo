//! Links of a page in reading mode.

mod common;

use cerbruno_shell::Mode;
use cerbruno_testkit::{TestHome, covers};
use common::{follow, link, reading, settle, top_of, until_open};

const NOBODY: &str = "00000137-0000-4000-8000-000000000137";

#[test]
fn a_link_by_id_opens_the_object() {
    covers!("editor-25", "editor-26", "editor-28");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let other = vault.page("New name", "Here.");
    let this_vault = format!("cerbo://{}/{other}", vault.entry().id);
    let text = format!(
        "The [old name](cerbo:///{other}).\n\nAlso [here]({this_vault}).\n\n[Gone](cerbo:///{NOBODY})."
    );
    let page = vault.page("Start", &text);
    let mut ui = reading(&home, &vault, &page);
    // The words in the brackets stay, though the page is called otherwise.
    assert!(ui.says("The old name."));
    assert!(!ui.says("New name"));

    follow(&mut ui, &format!("cerbo:///{NOBODY}"));
    let gone = format!("Nothing in this vault has the id {NOBODY}");
    ui.until_said(&gone);
    assert_eq!(ui.shell().target().uuid(), Some(page.as_str()));

    follow(&mut ui, &this_vault);
    until_open(&mut ui, &other);
    assert_eq!(ui.shell().mode(), Mode::Read);
    ui.keys("alt+left");
    until_open(&mut ui, &page);
    follow(&mut ui, &format!("cerbo:///{other}"));
    until_open(&mut ui, &other);
    ui.until_said("Here.");
}

#[test]
fn links_work_inside_tables_lists_and_quotes() {
    covers!("editor-27");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let other = vault.page("Other", "Here.");
    let places = [
        format!("| A | B |\n|---|---|\n| x | [there](cerbo:///{other}) |"),
        format!("- one\n  - [there](cerbo:///{other})"),
        format!("> A quote\n>\n> 1. [there](cerbo:///{other})"),
        format!("## To [there](cerbo:///{other})"),
    ];
    let pages = places.map(|text| vault.page("Start", &text));
    let mut ui = reading(&home, &vault, &pages[0]);
    for page in &pages {
        if ui.shell().target().uuid() != Some(page) {
            // By the list of the outside: a link of the page before it.
            vault.write(&other, &format!("[next](cerbo:///{page})"));
            ui.until("the new link is there", |s| {
                s.doc().is_some_and(|d| d.text().contains(page.as_str()))
            });
            ui.frame(0.1);
            follow(&mut ui, &format!("cerbo:///{page}"));
            until_open(&mut ui, page);
            ui.frame(0.1);
        }
        follow(&mut ui, &format!("cerbo:///{other}"));
        until_open(&mut ui, &other);
    }
}

#[test]
fn a_memory_opens_like_a_page() {
    covers!("editor-29");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mixed = vault.mixed();
    let address = format!("cerbo:///{}", mixed.memory);
    let page = vault.page("Start", &format!("[A rule]({address})"));
    let mut ui = reading(&home, &vault, &page);
    follow(&mut ui, &address);
    until_open(&mut ui, mixed.memory);
    ui.until("it is shown as a text", |s| s.doc().is_some());
    assert!(ui.shows(&format!("read-page-{}", mixed.memory)));
    ui.keys("alt+left");
    until_open(&mut ui, &page);
}

#[test]
fn only_real_objects_are_found() {
    covers!("editor-30");
    let home = TestHome::new();
    let vault = home.vault("notes");
    std::fs::create_dir_all(vault.object(NOBODY)).unwrap();
    let bare = "00000137-0000-4000-8000-000000000001";
    std::fs::create_dir_all(vault.object(bare)).unwrap();
    std::fs::write(vault.object(bare).join("page.md"), "No name.").unwrap();
    let page = vault.page(
        "Start",
        &format!(
            "[empty](cerbo:///{NOBODY})\n\n[bad](cerbo:///../../secret)\n\n[bare](cerbo:///{bare})"
        ),
    );
    let mut ui = reading(&home, &vault, &page);
    follow(&mut ui, &format!("cerbo:///{NOBODY}"));
    ui.until_said("Nothing in this vault has the id");
    // Not an address of an object at all, so it leads nowhere.
    follow(&mut ui, "cerbo:///../../secret");
    settle(&mut ui);
    assert_eq!(ui.shell().target().uuid(), Some(page.as_str()));
    assert!(ui.outside().opened.is_empty());

    follow(&mut ui, &format!("cerbo:///{bare}"));
    until_open(&mut ui, bare);
    assert_eq!(ui.shell().objects().label(bare), "Untitled");
}

#[test]
fn a_link_to_another_vault_opens_it() {
    covers!("editor-25");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let other = home.vault("work");
    let there = other.page("There", "Of the other vault.");
    let address = format!("cerbo://{}/{there}", other.entry().id);
    let page = vault.page("Start", &format!("[over there]({address})"));
    let mut ui = reading(&home, &vault, &page);
    follow(&mut ui, &address);
    until_open(&mut ui, &there);
    assert_eq!(ui.shell().vault().unwrap().id, other.entry().id);
    ui.until_said("Of the other vault.");
}

#[test]
fn a_heading_is_scrolled_to() {
    covers!("editor-25", "editor-36");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let long = "A line of words.\n\n".repeat(60);
    let text = format!("[Down](#section-137)\n\n{long}# Section 137!\n\n{long}");
    let page = vault.page("Start", &text);
    let from = vault.page("From", &format!("[In](cerbo:///{page}#section-137)"));
    let mut ui = reading(&home, &vault, &page);
    assert!(!ui.says("Section 137!"), "far below");
    follow(&mut ui, "#section-137");
    settle(&mut ui);
    let at = top_of(&ui, "Section 137!").expect("it is drawn");
    assert!((0.0..60.0).contains(&at), "at the top, not at {at}");

    // The same from another page.
    let mut ui = {
        drop(ui);
        reading(&home, &vault, &from)
    };
    follow(&mut ui, &format!("cerbo:///{page}#section-137"));
    until_open(&mut ui, &page);
    settle(&mut ui);
    let at = top_of(&ui, "Section 137!").expect("it is drawn");
    assert!((0.0..60.0).contains(&at), "at the top, not at {at}");
}

#[test]
fn addresses_of_the_web_open_outside() {
    covers!("tree-57", "editor-25");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let open = [
        "https://example.com/137",
        "http://example.com/137",
        "mailto:person@example.com",
        "tel:+137",
    ];
    let not = [
        "file:///etc/hostname",
        "javascript:alert(137)",
        "ftp://example.com",
    ];
    let links = open
        .iter()
        .chain(&not)
        .map(|a| format!("[a link]({a})\n\n"));
    let page = vault.page("Start", &links.collect::<String>());
    let mut ui = reading(&home, &vault, &page);
    for address in not {
        // It may not even be a link.
        if !ui.rt.links(address).is_empty() {
            follow(&mut ui, address);
        }
    }
    settle(&mut ui);
    assert!(ui.outside().addresses.is_empty());
    assert!(ui.outside().opened.is_empty());
    for address in open {
        follow(&mut ui, address);
    }
    assert_eq!(ui.outside().addresses, open);
    assert_eq!(ui.shell().target().uuid(), Some(page.as_str()));
}

/// Rune opens no `tg:` addresses, so the system's own program is asked.
#[test]
fn a_telegram_address_opens_outside() {
    covers!("tree-57");
    use std::os::unix::fs::PermissionsExt;
    let programs = tempfile::tempdir().unwrap();
    let opener = programs.path().join("xdg-open");
    let asked = programs.path().join("asked");
    std::fs::write(
        &opener,
        format!("#!/bin/sh\necho \"$1\" > {}\n", asked.display()),
    )
    .unwrap();
    std::fs::set_permissions(&opener, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap();
    let path = format!("{}:{path}", programs.path().display());
    let home = TestHome::with_env(&[("PATH", &path)]);
    let vault = home.vault("notes");
    let page = vault.page("Start", "[chat](tg://resolve?domain=example)");
    let mut ui = reading(&home, &vault, &page);
    follow(&mut ui, "tg://resolve?domain=example");
    ui.until("the program ran", |_| {
        std::fs::read_to_string(&asked).is_ok_and(|a| a == "tg://resolve?domain=example\n")
    });
}

#[test]
fn the_address_of_a_link_shows_under_it() {
    covers!("tree-58", "editor-35");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let other = vault.page("Other", "Here.");
    let id = format!("cerbo:///{other}");
    let web = "https://example.com/137";
    let low = "https://example.com/low";
    let long = "Words.\n\n".repeat(30);
    let text =
        format!("[web]({web}) and [page]({id})\n\n[none](#)\n\n{long}[low]({low})\n\n{long}{long}");
    let page = vault.page("Start", &text);
    let mut ui = reading(&home, &vault, &page);
    let rest = |ui: &mut cerbruno_testkit::Ui, address: &str| {
        let (x, y) = link(ui, address);
        ui.rt.pointer_move(x, y);
        for _ in 0..20 {
            ui.frame(0.1);
        }
    };
    let popover = |ui: &cerbruno_testkit::Ui, words: &str| {
        ui.rt
            .help_tooltip()
            .filter(|(said, _)| *said == words)
            .map(|(_, rect)| rect)
    };
    assert_eq!(popover(&ui, web), None);
    assert!(
        ui.says("web and page") && !ui.says(&other),
        "no ids on the page"
    );
    rest(&mut ui, web);
    let [x, y, _, _] = popover(&ui, web).expect("the address shows");
    let below = ui.rt.links(web)[0].lines[0];
    assert!(y >= below[1] + below[3], "under the link");
    assert!(y < below[1] + below[3] + 24.0, "and near it");
    assert!(x >= 8.0);
    // An id is shown only here.
    rest(&mut ui, &id);
    assert!(popover(&ui, &id).is_some());
    assert!(popover(&ui, web).is_none());
    // Escape, scrolling and a press hide it.
    ui.keys("escape");
    ui.frame(1.0);
    assert!(popover(&ui, &id).is_none(), "Escape hides it");
    ui.rt.pointer_move(500.0, 700.0);
    ui.frame(1.0);
    rest(&mut ui, web);
    assert!(popover(&ui, web).is_some());
    ui.rt.wheel(500.0, 400.0, -300.0);
    ui.frame(1.0);
    ui.frame(1.0);
    assert!(popover(&ui, web).is_none(), "scrolling hides it");
    ui.rt.wheel(500.0, 400.0, 3000.0);
    settle(&mut ui);
    // An address that leads nowhere has none.
    rest(&mut ui, "#");
    assert_eq!(ui.rt.help_tooltip(), None);
    rest(&mut ui, web);
    assert!(popover(&ui, web).is_some());
    let (x, y) = link(&ui, web);
    ui.click_at(x, y);
    ui.frame(1.0);
    assert!(popover(&ui, web).is_none(), "a press hides it");

    // The keyboard shows it as well.
    ui.rt.pointer_move(500.0, 700.0);
    ui.frame(1.0);
    for _ in 0..60 {
        if popover(&ui, &id).is_some() {
            break;
        }
        ui.keys("tab");
        ui.frame(1.0);
    }
    assert!(popover(&ui, &id).is_some(), "with the focus on the link");
    ui.keys("escape");

    // Above a link at the bottom of the window.
    while ui.rt.links(low).is_empty() {
        ui.rt.wheel(500.0, 400.0, -10.0);
        ui.frame(0.2);
    }
    settle(&mut ui);
    rest(&mut ui, low);
    let [_, y, _, h] = popover(&ui, low).expect("the address shows");
    let line = ui.rt.links(low)[0].lines[0];
    assert!(y + h <= line[1], "over the link: {y} + {h}, {line:?}");
}
