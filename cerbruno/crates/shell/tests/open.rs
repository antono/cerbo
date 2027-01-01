//! What opens where, by the kind of object, and the header above a viewer.

use cerbo_core::object::ObjectType;
use cerbruno_backend::{LinkStatus, Notice};
use cerbruno_shell::{Event, How, Plugin, Shell, Tab, Target, Viewer, icons, object_header};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use rune::el;

fn is(s: &Shell, target: &Target, kind: ObjectType) -> bool {
    let entry = target.uuid().and_then(|uuid| s.objects().entry(uuid));
    entry.is_some_and(|e| e.object_type == kind)
}

static VIEWERS: Plugin = Plugin {
    name: "viewers",
    viewers: &[
        Viewer {
            id: "page",
            fits: |s, t| s.doc_for(t).map(|_| 1),
            view: |_, _, _| el().key("viewers-page"),
            header: None,
            tabs: &["attachments", "links", "agent"],
        },
        Viewer {
            id: "database",
            fits: |s, t| is(s, t, ObjectType::Database).then_some(1),
            view: |_, _, _| {
                let area = el().key("viewers-area").size(200.0, 200.0).focusable(true);
                el().key("viewers-database").child(area)
            },
            header: Some(|s, cx, _| object_header(s, cx, vec![el().key("viewers-extra")])),
            tabs: &["links", "agent"],
        },
        Viewer {
            id: "picture",
            fits: |s, t| {
                let entry = t.uuid().and_then(|uuid| s.objects().entry(uuid));
                let picture = entry.is_some_and(|e| e.title.ends_with(".png"));
                picture.then_some(1)
            },
            view: |_, _, _| el().key("viewers-picture"),
            header: Some(|s, cx, _| object_header(s, cx, Vec::new())),
            tabs: &["links", "agent"],
        },
    ],
    ..Plugin::EMPTY
};

fn open(ui: &mut Ui, uuid: &str) {
    let target = Target::object(uuid);
    ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
}

fn wait_for(ui: &mut Ui, uuid: &str) {
    ui.until_at_once("it opens", |s| s.target().uuid() == Some(uuid));
}

fn title(vault: &TestVault, uuid: &str) -> String {
    let meta = std::fs::read_to_string(vault.object(uuid).join("meta.ttl")).unwrap();
    let rest = meta.split("schema:name \"").nth(1).unwrap();
    rest.split('"').next().unwrap().to_owned()
}

#[test]
fn an_object_opens_in_the_viewer_of_its_kind() {
    covers!("viewers-01", "shell-73", "shell-74", "shell-76");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let library = vault.library();
    let files = vault.attachments();
    let mut ui = Ui::open_page(&home, &vault, library.page, &[&VIEWERS]);
    assert!(ui.shows("viewers-page") && !ui.shows("object-header"));

    open(&mut ui, library.database);
    wait_for(&mut ui, library.database);
    assert!(ui.shows("viewers-database") && ui.shows("viewers-extra"));
    assert!(ui.has("button", "Library"));
    assert!(!ui.shows("object-open-outside"), "it is no file");

    open(&mut ui, files.image);
    wait_for(&mut ui, files.image);
    ui.click_key("object-open-outside");
    let image = vault.object(files.image).join("dot.png");
    ui.until_outside("the file opens", |o| o.opened == [image.clone()]);

    ui.keys("alt+left");
    wait_for(&mut ui, library.database);
    ui.keys("alt+left");
    ui.until_at_once("the page is back", |s| s.doc().is_some());
    assert!(ui.shows("viewers-page"));
}

#[test]
fn a_file_without_a_viewer_opens_in_its_own_program() {
    covers!("viewers-01");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let files = vault.attachments();
    let mut ui = Ui::open_page(&home, &vault, files.page, &[&VIEWERS]);
    open(&mut ui, files.pdf);
    let pdf = vault.object(files.pdf).join("paper.pdf");
    ui.until_outside("the file opens", |o| o.opened == [pdf.clone()]);
    assert_eq!(ui.shell().target().uuid(), Some(files.page));
    assert!(!ui.shell().can_go_back(), "that is no step");

    std::fs::remove_file(pdf).unwrap();
    open(&mut ui, files.pdf);
    ui.until_said("paper.pdf has no file.");
}

#[test]
fn a_view_is_handed_to_the_sidebar() {
    covers!("viewers-01");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let view = "f1000137-0000-4000-8000-000000000001";
    vault.write_object(view, "a schema:ItemList ;\n\tschema:name \"Reading\"", &[]);
    let mut ui = Ui::open_page(&home, &vault, &id, &[&VIEWERS]);
    open(&mut ui, view);
    ui.until_at_once("it is saved first", |s| !s.is_saving());
    let asked = |e: &Event| matches!(e, Event::ShowView(uuid) if uuid == view);
    assert!(ui.heard().iter().any(asked));
    assert_eq!(ui.shell().target().uuid(), Some(id.as_str()));
}

#[test]
fn a_link_to_nothing_says_so_and_leaves_the_page_open() {
    covers!("viewers-01");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, &[&VIEWERS]);
    open(&mut ui, "137");
    ui.until_said("Nothing in this vault has the id 137.");
    assert_eq!(ui.shell().target().uuid(), Some(id.as_str()));
}

#[test]
fn a_link_can_name_another_vault() {
    covers!("viewers-01");
    let home = TestHome::new();
    let (vault, other) = (home.vault("notes"), home.vault("other"));
    let id = vault.page("Page", "one");
    let there = other.page("There", "137");
    let mut ui = Ui::open_page(&home, &vault, &id, &[&VIEWERS]);
    let follow = |ui: &mut Ui, vault: &str, uuid: &str| {
        let (vault, target) = (vault.to_owned(), Target::object(uuid));
        ui.rt
            .update(move |s, tx| s.open_linked(Some(&vault), target, tx));
    };
    follow(&mut ui, "137", &there);
    ui.until_said("The link points to a vault that is not registered here (137).");
    assert_eq!(ui.shell().target().uuid(), Some(id.as_str()));
    follow(&mut ui, &other.entry().id, &there);
    wait_for(&mut ui, &there);
    assert_eq!(ui.shell().vault().unwrap().name, "other");
}

/// Whether anything takes the keys.
fn has_focus(ui: &Ui) -> bool {
    ui.rt.elements().iter().any(|e| e.focused)
}

#[test]
fn the_title_of_an_object_is_edited_in_its_header() {
    covers!("viewers-01");
    const FIELD: &str = "object-title-field";
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.library().database;
    let mut ui = Ui::open_page(&home, &vault, id, &[&VIEWERS]);
    assert_eq!(ui.look("object-title").help.as_deref(), Some("Rename"));

    ui.click_key("object-title");
    ui.frame(0.0);
    assert!(ui.look(FIELD).focused);
    ui.keys("x");
    ui.keys("escape");
    assert!(ui.has("button", "Library") && !ui.shows(FIELD));
    assert!(!has_focus(&ui), "the next key presses no button");

    // The whole title is selected, so typing replaces it.
    ui.rt.update(|s, tx| s.emit(Event::EditTitle, tx));
    ui.frame(0.0);
    ui.rt.ime(rune::Ime::Commit("Books".into()));
    ui.keys("enter");
    assert!(!has_focus(&ui), "the next key presses no button");
    ui.until_at_once("it is renamed", |s| s.objects().label(id) == "Books");
    assert_eq!(title(&vault, id), "Books");
    assert!(ui.has("button", "Books"));

    ui.click_key("object-title");
    ui.rt.ime(rune::Ime::Commit("Shelf".into()));
    ui.frame(0.0);
    ui.click_key("viewers-area");
    ui.until_at_once("leaving saves it", |s| s.objects().label(id) == "Shelf");

    ui.click_key("object-title");
    ui.keys("backspace");
    ui.keys("enter");
    ui.frame(0.0);
    assert!(!ui.shows(FIELD) && ui.has("button", "Shelf"));
}

#[test]
fn the_tab_that_is_missing_beside_an_object_comes_back() {
    covers!("viewers-03");
    static TABS: Plugin = Plugin {
        name: "tabs",
        tabs: &[
            tab("attachments", "Attachments", 1),
            tab("links", "Links", 2),
            tab("agent", "Agent", 4),
        ],
        ..Plugin::EMPTY
    };
    let home = TestHome::new();
    let vault = home.vault("notes");
    let library = vault.library();
    let mut ui = Ui::open_page(&home, &vault, library.page, &[&VIEWERS, &TABS]);
    ui.click_key("tab-attachments");
    open(&mut ui, library.database);
    wait_for(&mut ui, library.database);
    let tabs: Vec<_> = ui.shell().tabs().iter().map(|t| t.id).collect();
    assert_eq!(tabs, ["links", "agent"]);
    assert_eq!(ui.shell().tab(), Some("agent"));
    open(&mut ui, library.page);
    wait_for(&mut ui, library.page);
    assert_eq!(ui.shell().tab(), Some("attachments"));
}

const fn tab(id: &'static str, title: &'static str, order: i16) -> Tab {
    Tab {
        id,
        title,
        icon: &icons::LINK,
        order,
        badge: |_| None,
        view: |_, _, _| el(),
    }
}

#[test]
fn the_link_to_the_daemon_is_made_beside_the_vault_and_told() {
    covers!("agent-02", "agent-06");
    let home = TestHome::new();
    home.install_daemon();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, &[&VIEWERS]);
    assert!(ui.shell().doc().is_some(), "nobody waited for the daemon");
    let connected = |s: &Shell| matches!(s.link(), LinkStatus::Connected { .. });
    ui.until_at_once("the daemon is there", connected);
    let told = |e: &Event| matches!(e, Event::Link(LinkStatus::Connected { .. }));
    assert!(ui.heard().iter().any(told));
}

#[test]
fn the_note_of_a_replaced_daemon_is_shown() {
    covers!("agent-07", "vault-18");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = Ui::open(&home, &vault, &[&VIEWERS]);
    let note = "Restarted Cerbo's background service after an update";
    ui.notify(Notice::Link(LinkStatus::Connected {
        version: "0.2.21".into(),
        note: Some(note.into()),
    }));
    ui.until_said(note);
}
