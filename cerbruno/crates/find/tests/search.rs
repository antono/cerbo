//! The search window: objects, texts and commands.

mod common;

use cerbo_core::search_history::{history_path, now, ranked, record};
use cerbo_core::{page, temporary};
use cerbruno_backend::{Notice, index};
use cerbruno_shell::{Event, Mode};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::{
    PLUGINS, Ran, hits, hold_index, inside, new_view, open, open_page, pixels, press, pressed,
    search, selected, take_index, target, text_of, texts_in, until_index_answered, until_open,
    use_theme, wait_a_little, write,
};
use rune::{Color, Key};

fn is_searching(ui: &Ui) -> bool {
    ui.has("dialog", "Search")
}

/// The whole text of the field.
fn query(ui: &Ui) -> String {
    let tree = ui.rt.accessibility_tree();
    let nodes = tree.nodes.iter().map(|(_, node)| node);
    let names = ["Search objects", "Search text", "Search commands"];
    let mut fields = nodes.filter(|n| n.label().is_some_and(|l| names.contains(&l)));
    let field = fields.next().expect("the search field");
    field.value().unwrap_or_default().to_owned()
}

/// Put `text` in place of what is typed.
fn retype(ui: &mut Ui, text: &str) {
    ui.keys("ctrl+a");
    if text.is_empty() {
        ui.keys("backspace");
    } else {
        write(ui, text);
    }
}

fn titles(vault: &TestVault) -> Vec<String> {
    let pages = page::page_list(vault.ctx()).unwrap();
    pages.into_iter().map(|p| p.title).collect()
}

#[test]
fn ctrl_p_opens_an_empty_field_with_every_page() {
    covers!("shell-07", "shell-42");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let plan = vault.page("Plan", "a plan");
    vault.page("Beta", "a page");
    let mut ui = open_page(&home, &vault, &plan);
    // Also while the text of the page has the focus.
    ui.click_key("around-text");
    ui.keys("ctrl+p");
    assert!(is_searching(&ui));
    assert_eq!(query(&ui), "");
    assert!(ui.has("textbox", "Search objects"));
    let mut listed = hits(&ui);
    listed.sort();
    assert!(listed.contains(&"Beta".to_owned()) && listed.contains(&"Plan".to_owned()));
    for hint in [
        "to navigate",
        "to open",
        "to create",
        "for text",
        "for commands",
    ] {
        assert!(ui.says(hint), "{hint}");
    }
    // It has the focus: what is typed goes there and not into the page.
    write(&mut ui, "bet");
    assert_eq!((query(&ui).as_str(), hits(&ui).len()), ("bet", 1));
    ui.keys("escape");
    ui.frame(1.0);
    assert!(!is_searching(&ui));
    assert_eq!(ui.shell().doc().unwrap().text(), "a plan");

    // The button of the toolbar does the same, with nothing left in the field.
    ui.click("button", "Search pages");
    assert!(is_searching(&ui));
    assert_eq!(query(&ui), "");
    let help = ui.look("action-search.pages").help;
    assert_eq!(help.as_deref(), Some("Search pages (Ctrl+P)"));

    // Not over another dialog.
    ui.keys("escape");
    press(&mut ui, Key::Function(1));
    ui.keys("ctrl+p");
    assert!(!is_searching(&ui) && ui.has("dialog", "Keyboard Shortcuts"));
}

#[test]
fn ctrl_shift_p_opens_and_closes_the_commands() {
    covers!("shell-08", "shell-65");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Plan", "");
    let mut ui = open(&home, &vault);
    ui.keys("ctrl+shift+p");
    assert_eq!(query(&ui), ">");
    assert!(ui.has("option", "Hide page tree"));
    // The caret is behind it.
    write(&mut ui, "theme");
    assert_eq!(query(&ui), ">theme");
    ui.keys("ctrl+shift+p");
    ui.frame(1.0);
    assert!(!is_searching(&ui));
    // Any search closes, not only that of commands.
    ui.keys("ctrl+p");
    ui.keys("ctrl+shift+p");
    ui.frame(1.0);
    assert!(!is_searching(&ui));
    // It takes the place of another window.
    press(&mut ui, Key::Function(1));
    ui.keys("ctrl+shift+p");
    ui.frame(1.0);
    assert!(is_searching(&ui) && !ui.has("dialog", "Keyboard Shortcuts"));
}

#[test]
fn every_kind_of_object_is_found_with_its_type_and_icon() {
    covers!("shell-57", "shell-63");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mixed = vault.mixed();
    let library = vault.library();
    vault.page("Ёлка", "");
    let lists = new_view(&vault, "Reading list");
    let mut ui = open(&home, &vault);
    // The start clears what is there already.
    let store = temporary::ctx(&home.dirs().cache_dir, &vault.entry().id).unwrap();
    page::page_create(&store, "Trip draft".into()).unwrap();
    changed(&mut ui, &vault, "Trip draft");

    search(&mut ui, "TRIP");
    assert_eq!(hits(&ui), ["Trip", "Trip rule"], "no temporary object");
    let row = |ui: &Ui, i: usize| texts_in(ui, &format!("find-hit-{i}"));
    let mut drawn = vec![icon_of(&mut ui, 0)];
    assert_eq!(row(&ui, 0), ["Trip"], "a page needs no type");
    assert_eq!(row(&ui, 1), ["Trip rule", "Agent memory"]);
    retype(&mut ui, "trip rule");
    drawn.push(icon_of(&mut ui, 0));
    for (typed, title, kind) in [
        ("map", "map.png", "Image"),
        ("libr", "Library", "Database"),
        ("voc", "Vocab", "Ontology"),
        ("reading l", "Reading list", "View"),
    ] {
        retype(&mut ui, typed);
        assert_eq!(row(&ui, 0), [title, kind]);
        drawn.push(icon_of(&mut ui, 0));
    }
    // One picture for each kind, and none of them empty.
    for (i, icon) in drawn.iter().enumerate() {
        assert!(icon.iter().any(|pixel| *pixel != icon[0]), "{i} is empty");
        assert!(!drawn[i + 1..].contains(icon), "{i} is there twice");
    }
    retype(&mut ui, "елка");
    assert_eq!(hits(&ui), ["Ёлка"]);
    // The view that everybody has is not theirs.
    retype(&mut ui, "all notes");
    assert_eq!(hits(&ui), Vec::<String>::new());

    // The icons are those of the tree.
    let objects = ui.shell().objects();
    let icon = |uuid: &str| objects.icon(uuid);
    let icons = [mixed.memory, mixed.image, library.database, &lists].map(icon);
    for (i, icon) in icons.iter().enumerate() {
        assert!(
            !icons[i + 1..]
                .iter()
                .any(|other| std::ptr::eq(*icon, *other))
        );
    }

    for i in 0..20 {
        vault.page(&format!("Many {i}"), "");
    }
    changed(&mut ui, &vault, "Many 19");
    retype(&mut ui, "many");
    assert_eq!(hits(&ui).len(), 15);
}

/// The part of a hit with its icon, left of the title.
fn icon_of(ui: &mut Ui, hit: usize) -> Vec<[u8; 4]> {
    let (width, all) = pixels(ui, &format!("find-hit-{hit}"));
    let pixels = all.chunks(4).map(|p| [p[0], p[1], p[2], p[3]]);
    let marked = pixels
        .enumerate()
        .filter(|(i, _)| (8..24).contains(&(i % width)));
    marked.map(|(_, pixel)| pixel).collect()
}

#[test]
fn the_selected_hit_has_the_highlight_of_every_list() {
    covers!("shell-142");
    let home = TestHome::new();
    let vault = home.vault("notes");
    for title in ["Fern a", "Fern b"] {
        vault.page(title, "");
    }
    for (theme, accent) in [("light", 0xf1f5f9), ("dark", 0x1e2535)] {
        use_theme(&home, theme);
        let mut ui = open(&home, &vault);
        search(&mut ui, "fern");
        ui.keys("down");
        ui.frame(1.0);
        assert_eq!(selected(&ui), 1);
        assert_eq!(ui.look("find-hit-1").fill, Color::srgb(accent), "{theme}");
        assert_eq!(ui.look("find-hit-0").fill.a, 0.0, "{theme}");
    }
}

/// Tell the app that there is a new object, and wait until it knows.
fn changed(ui: &mut Ui, vault: &TestVault, title: &str) {
    let vault = vault.entry().id.clone();
    ui.notify(Notice::ObjectsChanged { vault });
    ui.until(title, |s| s.objects().by_title(title).len() == 1);
}

#[test]
fn a_page_is_created_only_after_git_is_done() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Plan 137", "");
    let mut ui = open(&home, &vault);
    let before = titles(&vault);
    let hold = ui.rt.state.hold_saves("a test");
    search(&mut ui, "Quill");
    ui.click("button", "Create page \"Quill\"");
    for _ in 0..20 {
        ui.frame(0.05);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(titles(&vault), before, "git still reads the vault");
    drop(hold);
    ui.until("the new page opens", |s| {
        let open = s.target().uuid().and_then(|uuid| s.objects().entry(uuid));
        open.is_some_and(|e| e.title == "Quill")
    });
}

#[test]
fn a_page_is_created_when_no_title_fits() {
    covers!("shell-57");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let plan = vault.page("Plan 137", "");
    let mut ui = open(&home, &vault);
    let made = |ui: &mut Ui, title: &str| {
        let wanted = title.to_owned();
        ui.until_at_once("the new page opens", move |s| {
            let open = s.target().uuid().and_then(|uuid| s.objects().entry(uuid));
            open.is_some_and(|e| e.title == wanted)
        });
        assert!(titles(&vault).contains(&title.to_owned()), "{title}");
        assert_eq!(ui.shell().mode(), Mode::Write);
        ui.frame(1.0);
        assert!(!is_searching(ui));
    };
    // With the button.
    search(&mut ui, "Quill");
    assert!(ui.says("Nothing found matching \"Quill\""));
    ui.click("button", "Create page \"Quill\"");
    made(&mut ui, "Quill");
    // With Enter, once nothing fits.
    ui.rt.update(|s, tx| s.set_mode(Mode::Read, tx));
    search(&mut ui, " Heron ");
    ui.keys("enter");
    made(&mut ui, "Heron");
    // With Ctrl+Enter although something fits.
    search(&mut ui, "Plan");
    assert_eq!(hits(&ui), ["Plan 137"]);
    ui.keys("ctrl+enter");
    made(&mut ui, "Plan");
    // Unless that title is taken, whatever its letters.
    let before = titles(&vault).len();
    search(&mut ui, "pLAN 137");
    ui.keys("ctrl+enter");
    until_open(&mut ui, &plan);
    assert_eq!(titles(&vault).len(), before);
    // Nothing typed names no page.
    ui.keys("ctrl+p");
    retype(&mut ui, "   ");
    ui.keys("ctrl+enter");
    assert!(is_searching(&ui));
    assert_eq!(titles(&vault).len(), before);
}

#[test]
fn a_hit_opens_as_a_link_to_it_would() {
    covers!("shell-58", "shell-63");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mixed = vault.mixed();
    let library = vault.library();
    let reading = new_view(&vault, "Winter");
    let pages = ["Fern a", "Fern b", "Fern c"].map(|t| vault.page(t, t));
    let mut ui = open(&home, &vault);
    search(&mut ui, "fern");
    assert_eq!(selected(&ui), 0);
    ui.keys("down");
    assert_eq!(selected(&ui), 1);
    ui.keys("up");
    ui.keys("up");
    assert_eq!(selected(&ui), 2, "it goes around");
    ui.keys("down");
    assert_eq!(selected(&ui), 0);
    ui.keys("down");
    ui.keys("enter");
    ui.frame(0.0);
    assert!(!ui.shell().dialog_open());
    until_open(&mut ui, &pages[1]);

    search(&mut ui, "fern");
    ui.click("option", "Fern c");
    until_open(&mut ui, &pages[2]);

    // A memory is a page to read as well, and the data has its own viewers.
    search(&mut ui, "trip rule");
    ui.keys("enter");
    until_open(&mut ui, mixed.memory);
    assert!(ui.shows("around-text"));
    for (typed, uuid) in [("library", library.database), ("vocab", mixed.ontology)] {
        search(&mut ui, typed);
        ui.keys("enter");
        until_open(&mut ui, uuid);
        assert!(ui.shows("around-data"));
    }
    // A file nothing here can show goes to its own program.
    search(&mut ui, "map");
    ui.keys("enter");
    let file = vault.object(mixed.image).join("map.png");
    ui.until_outside("the picture opens", |o| o.opened == [file.clone()]);
    // A view is shown in the sidebar and leaves the page alone.
    let before = target(&ui).map(str::to_owned);
    search(&mut ui, "winter");
    ui.keys("enter");
    let shown = |e: &Event| matches!(e, Event::ShowView(uuid) if *uuid == reading);
    assert!(ui.heard().iter().any(shown));
    assert_eq!(target(&ui).map(str::to_owned), before);
}

#[test]
fn the_best_title_comes_first() {
    covers!("shell-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    for title in ["Unplanned", "Big plan", "Plan b", "Plan a", "Plan"] {
        vault.page(title, "");
    }
    let opened = vault.page("Plan z", "");
    let list = new_view(&vault, "Plan 0");
    let path = history_path(&home.dirs().cache_dir, &vault.entry().id);
    record(&path, &opened, now()).unwrap();
    let mut ui = open(&home, &vault);
    search(&mut ui, "plan");
    let order = [
        "Plan",
        // Starts with it: opened before, then pages, then the rest.
        "Plan z",
        "Plan a",
        "Plan b",
        "Plan 0",
        "Big plan",
        "Unplanned",
    ];
    assert_eq!(hits(&ui), order);
    assert!(ui.shell().objects().entry(&list).is_some());
}

#[test]
fn what_was_opened_from_search_comes_first_until_it_is_forgotten() {
    covers!("shell-60", "shell-69", "shell-70");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let [_, beta, gamma] = ["Alpha", "Beta", "Gamma"].map(|t| vault.page(t, t));
    let library = vault.library();
    let path = history_path(&home.dirs().cache_dir, &vault.entry().id);
    let mut ui = open(&home, &vault);
    // Opening from anywhere else is not recorded.
    let elsewhere = beta.clone();
    ui.rt.update(move |s, tx| {
        use cerbruno_shell::{How, Target};
        s.open(Target::object(elsewhere), How::Push, tx);
    });
    until_open(&mut ui, &beta);
    ui.keys("ctrl+p");
    let before = hits(&ui);
    assert_eq!(before.first().map(String::as_str), Some("Alpha"));
    assert_eq!(
        before.last().map(String::as_str),
        Some("Library"),
        "no page"
    );
    ui.keys("escape");
    assert!(!path.exists());

    let open_hit = |ui: &mut Ui, typed: &str, uuid: &str, times: usize| {
        search(ui, typed);
        ui.keys("enter");
        until_open(ui, uuid);
        ui.until_at_once("it is recorded", |_| ranked(&path, now()).len() == times);
    };
    open_hit(&mut ui, "gam", &gamma, 1);
    open_hit(&mut ui, "libr", library.database, 2);
    search(&mut ui, "gam");
    ui.keys("enter");
    ui.until_at_once("twice", |_| {
        let all = ranked(&path, now());
        all[0].uuid == gamma && all[0].rank > all[1].rank
    });
    ui.keys("ctrl+p");
    assert_eq!(hits(&ui)[..3], ["Gamma", "Library", "Alpha"]);
    assert_eq!(selected(&ui), 0);
    drop(ui);

    // It is of this device, and of this vault.
    let mut ui = open(&home, &vault);
    ui.keys("ctrl+p");
    assert_eq!(hits(&ui)[..2], ["Gamma", "Library"]);
    retype(&mut ui, ">forget");
    assert_eq!(hits(&ui), ["Clear search history"]);
    ui.keys("enter");
    ui.until_at_once("it is forgotten", |_| ranked(&path, now()).is_empty());
    ui.keys("ctrl+p");
    assert_eq!(hits(&ui)[0], "Alpha");
}

#[test]
fn text_mode_finds_pages_by_what_they_say() {
    covers!("shell-61");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let boiler = vault.page(
        "House",
        "# House\n\nIntro.\n\n## Cellar\n\nThe boiler was serviced in May by the plumber.\n",
    );
    vault.page("Garden", "# Garden\n\nTomatoes and beans.\n");
    let mut ui = open(&home, &vault);
    search(&mut ui, "?");
    assert!(ui.has("textbox", "Search text"));
    assert!(ui.says("Type to search the text of pages"));
    assert!(!ui.says("to create"));
    write(&mut ui, "boiler a serviced");
    ui.frame(0.2);
    ui.until_shown("option", "House");
    assert_eq!(hits(&ui), ["House"]);
    // The words stand out, and only those of two letters or more.
    let texts = texts_in(&ui, "find-hit-0");
    assert_eq!(texts[0], "House");
    let snippet = texts[1..].concat();
    assert!(snippet.contains("The boiler was serviced"), "{snippet}");
    let mut drawn = |words: &str| {
        retype(&mut ui, words);
        ui.frame(0.2);
        until_index_answered(&mut ui);
        assert_eq!(hits(&ui), ["House"], "{words}");
        assert_eq!(texts_in(&ui, "find-hit-0")[1..].concat(), snippet);
        pixels(&mut ui, "find-hit-0")
    };
    let both = drawn("?boiler a serviced");
    assert!(both == drawn("?boiler serviced"), "\"a\" stands out");
    assert!(both != drawn("?boiler"), "\"serviced\" does not stand out");
    assert!(both != drawn("?serviced"), "\"boiler\" does not stand out");
    drawn("?boiler a serviced");
    // Without embeddings only words were compared, and it says so.
    assert!(!text_of(&ui, "find-note").is_empty());
    ui.keys("enter");
    until_open(&mut ui, &boiler);

    search(&mut ui, "?zebra");
    ui.frame(0.2);
    ui.until_said("No page says \"zebra\"");
    // Enter never makes a page here.
    let before = titles(&vault).len();
    ui.keys("enter");
    ui.keys("ctrl+enter");
    assert!(is_searching(&ui));
    assert_eq!(titles(&vault).len(), before);
    // Nothing typed: the pages opened from here.
    retype(&mut ui, "?");
    assert_eq!(hits(&ui), ["House"]);
}

#[test]
fn a_hit_by_meaning_names_the_section_it_is_in() {
    covers!("shell-61");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let about = |what: &str| format!("The {what} number 137 stands here for long. ").repeat(40);
    let text = format!(
        "# House\n\n## Garden\n\n{}\n\n## Cellar\n\n{}\n",
        about("tomato"),
        about("boiler")
    );
    vault.page("House", &text);
    vault.page("Office", &about("desk"));
    let mut ui = open(&home, &vault);
    let session = ui.shell().vault().unwrap().clone();
    index::enable_embeddings(&session, &|_| {}).unwrap();
    let found = index::search(&session, "boiler number", 20).unwrap();
    let section = found.hits[0].section.clone().expect("a section");
    search(&mut ui, "?boiler number");
    ui.frame(0.2);
    ui.until_shown("option", "House");
    assert!(!ui.shows("find-note"), "meaning was compared as well");
    let texts = texts_in(&ui, "find-hit-0");
    assert_eq!(texts[..2], ["House".to_owned(), section]);
    assert!(texts[2].contains("boiler"));
    // Two lines of it at most.
    let hit = inside(&ui, &ui.look("find-hit-0").path);
    let snippet = hit.iter().find(|e| e.text.as_ref() == Some(&texts[2]));
    assert!(snippet.unwrap().rect[3] <= 36.0);
}

#[test]
fn text_search_waits_for_a_pause_and_keeps_the_old_hits() {
    covers!("shell-62");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Berlin", "museums and trains");
    vault.page("Oslo", "museums and boats");
    let mut ui = open(&home, &vault);
    search(&mut ui, "?trains");
    assert!(
        ui.shows("find-busy"),
        "it is known at once that it searches"
    );
    // No time passes, so nothing is asked.
    wait_a_little(&mut ui);
    assert!(ui.shows("find-busy") && hits(&ui).is_empty());
    ui.frame(0.14);
    ui.frame(0.0);
    assert!(ui.shows("find-busy"));
    ui.frame(0.02);
    ui.until_shown("option", "Berlin");
    assert!(!ui.shows("find-busy"));

    // While the next one runs the old hits stay, below a mark that says so.
    retype(&mut ui, "?boats");
    assert_eq!(hits(&ui), ["Berlin"]);
    assert_eq!(ui.look("find-busy").label.as_deref(), Some("Searching"));
    // An answer to a question that was replaced is not shown, whether it was
    // on its way, here waiting for the index,
    let held = take_index(&ui);
    ui.frame(0.2);
    std::thread::sleep(std::time::Duration::from_millis(100));
    write(&mut ui, " zebra");
    drop(held);
    until_index_answered(&mut ui);
    assert_eq!(hits(&ui), ["Berlin"]);
    assert!(ui.shows("find-busy"));
    // or not begun.
    let go_on = hold_index(&mut ui);
    ui.frame(0.2);
    retype(&mut ui, "?trains");
    drop(go_on);
    for _ in 0..100 {
        ui.frame(0.0);
        assert_eq!(hits(&ui), ["Berlin"]);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    ui.frame(0.2);
    ui.frame(0.0);

    // A failure says why and takes nothing away.
    let held = take_index(&ui);
    retype(&mut ui, "?boats");
    ui.frame(0.2);
    ui.until_said("Search failed: The index is temporarily unavailable.");
    assert_eq!(hits(&ui), ["Berlin"]);
    assert!(!ui.shows("find-busy"));
    drop(held);
    retype(&mut ui, "?boats ");
    ui.frame(0.2);
    ui.until_shown("option", "Oslo");
    assert!(!ui.says("Search failed"));
}

#[test]
fn commands_are_listed_when_they_work_now() {
    covers!("shell-01", "shell-64");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let plan = vault.page("Theme park", "");
    let mut ui = open_page(&home, &vault, &plan);
    ui.keys("ctrl+shift+p");
    let all = hits(&ui);
    let listed = |name: &str| all.contains(&name.to_owned());
    for name in [
        "Hide page tree",
        "Light theme",
        "New note",
        "Rename note",
        "Copy link",
        "Clear search history",
        "SPARQL console",
        "About Cerbo",
        "Quit",
    ] {
        assert!(listed(name), "{name}");
    }
    assert!(!listed("Show all commands"), "it is this list");
    assert!(!listed("Go back"), "there is no step yet");
    // The shortcut stands at the right end of the line.
    retype(&mut ui, ">sparql");
    let [x, _, w, _] = ui.look("find-hit-0").rect;
    let elements = ui.rt.elements().into_iter();
    let mut keys = elements.filter(|e| e.text.as_deref() == Some("Ctrl+Shift+E"));
    let [at, _, width, _] = keys.next().expect("its shortcut").rect;
    assert!(at > x + w / 2.0 && at + width <= x + w);
    // The labels follow what is shown.
    ui.keys("escape");
    ui.click_key("toggle-tree");
    ui.keys("ctrl+t");
    search(&mut ui, ">show page tree");
    assert_eq!(hits(&ui), ["Show page tree"]);
    retype(&mut ui, ">dark");
    assert_eq!(hits(&ui)[0], "Dark theme");
    retype(&mut ui, ">zebra");
    assert!(ui.says("No commands match \"zebra\""));
    // Without the sign the same text finds objects.
    retype(&mut ui, ">theme");
    ui.keys("home");
    ui.keys("delete");
    assert_eq!(
        (query(&ui).as_str(), hits(&ui)),
        ("theme", vec!["Theme park".to_owned()])
    );

    // With nothing open there is nothing to rename and no vault to forget.
    ui.keys("escape");
    ui.rt.update(|s, tx| s.close_vault(tx));
    ui.until_at_once("no vault", |s| s.vault().is_none());
    ui.keys("ctrl+shift+p");
    let left = hits(&ui);
    for gone in ["Rename note", "Copy link", "Clear search history"] {
        assert!(!left.contains(&gone.to_owned()), "{gone}");
    }
    assert!(left.contains(&"Quit".to_owned()));
}

#[test]
fn commands_match_by_name_then_by_other_words_then_by_use() {
    covers!("shell-66");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Plan", "");
    let mut ui = open(&home, &vault);
    search(&mut ui, ">ZOOM");
    let zoom = ["Zoom in (100%)", "Zoom out (100%)", "Reset zoom (100%)"];
    assert_eq!(hits(&ui), zoom);
    retype(&mut ui, ">hotkeys");
    assert_eq!(hits(&ui), ["Keyboard shortcuts"]);
    retype(&mut ui, ">theme");
    assert_eq!(hits(&ui), ["Light theme"]);
    retype(&mut ui, ">page");
    let order = hits(&ui);
    let at = |name: &str| order.iter().position(|n| n == name);
    let by_name = at("Search pages").expect("its name fits");
    let by_other_word = at("Clear search history").expect("another word of it fits");
    assert!(by_name < by_other_word, "{order:?}");
    // The one run last comes first among its equals.
    retype(&mut ui, ">reset zoom");
    ui.keys("enter");
    search(&mut ui, ">zoom");
    assert_eq!(hits(&ui), [zoom[2], zoom[0], zoom[1]]);
    drop(ui);
    // Only until the app ends.
    let mut ui = open(&home, &vault);
    search(&mut ui, ">zoom");
    assert_eq!(hits(&ui), zoom);
}

#[test]
fn a_command_runs_after_search_has_closed() {
    covers!("shell-67");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Plan", "");
    let mut ui = open(&home, &vault);
    search(&mut ui, ">folder");
    ui.keys("enter");
    assert_eq!(ui.shell().get::<Ran>().0, ["folder.new"]);
    ui.frame(1.0);
    assert!(!is_searching(&ui));
    // What it opens has the focus.
    search(&mut ui, ">sparql");
    ui.click("option", "SPARQL console");
    ui.frame(1.0);
    assert!(!is_searching(&ui) && ui.has("dialog", "SPARQL Console"));
    assert!(ui.look("find-query").focused);
}

#[test]
fn the_buttons_switch_the_mode_and_keep_the_text() {
    covers!("shell-68");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Room 137", "");
    let mut ui = open(&home, &vault);
    let modes = |ui: &Ui| ["Objects", "Text", "Commands"].map(|m| pressed(ui, m) == Some(true));
    search(&mut ui, "137");
    assert_eq!(modes(&ui), [true, false, false]);
    ui.click("button", "Commands");
    assert_eq!(
        (query(&ui).as_str(), modes(&ui)),
        (">137", [false, false, true])
    );
    ui.click("button", "Text");
    assert_eq!(
        (query(&ui).as_str(), modes(&ui)),
        ("?137", [false, true, false])
    );
    ui.click("button", "Objects");
    assert_eq!(
        (query(&ui).as_str(), hits(&ui)),
        ("137", vec!["Room 137".to_owned()])
    );
    // The field still has the focus, and a sign typed by hand counts too.
    retype(&mut ui, "> zoom");
    assert_eq!(modes(&ui), [false, false, true]);
    ui.click("button", "Text");
    assert_eq!(query(&ui), "?zoom");
    // From the menu, without a keyboard.
    ui.keys("escape");
    ui.frame(1.0);
    ui.click("button", "More actions");
    ui.click_key("action-search.commands");
    assert_eq!(modes(&ui), [false, false, true]);
}

#[test]
fn another_vault_has_another_history() {
    let home = TestHome::new();
    let [one, two] = ["one", "two"].map(|name| home.vault(name));
    let alpha = one.page("Alpha", "");
    let beta = two.page("Beta", "");
    let path = history_path(&home.dirs().cache_dir, &one.entry().id);
    record(&path, &alpha, now()).unwrap();
    let mut ui = Ui::open(&home, &one, PLUGINS);
    ui.keys("ctrl+p");
    let id = two.entry().id.clone();
    ui.rt.update(move |s, tx| s.open_vault(id, None, tx));
    ui.until_at_once("the other vault", |s| s.objects().entry(&beta).is_some());
    assert!(!ui.shell().dialog_open(), "search closed with its vault");
    ui.keys("ctrl+p");
    assert_eq!(hits(&ui), ["Beta"]);
}
