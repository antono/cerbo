//! The bar and its menus, the help, About, the theme, and quitting.

mod common;

use std::sync::OnceLock;

use cerbo_core::{page, temporary, uri};
use cerbruno_find::{open_at_start, open_link};
use cerbruno_shell::{Plugin, Shell, Side, Start, Target};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::{
    PLUGINS, Ran, go_to, hits, inside, open_page, press, search, settings, target, text_of,
    texts_in, until_open, use_theme, write,
};
use rune::{Key, QuitReason};

const F1: Key = Key::Function(1);

struct Test {
    home: TestHome,
    vault: TestVault,
    plan: String,
}

impl Test {
    fn new() -> Test {
        let home = TestHome::new();
        let vault = home.vault("notes");
        let plan = vault.page("Plan", "");
        Test { home, vault, plan }
    }

    fn open(&self) -> Ui {
        open_page(&self.home, &self.vault, &self.plan)
    }
}

fn has_dialog(ui: &Ui, name: &str) -> bool {
    ui.has("dialog", name)
}

/// The names of the entries of the open menu.
fn entries(ui: &Ui) -> Vec<String> {
    let all = ui.rt.elements().into_iter();
    let items = all.filter(|e| e.role == "menuitem" && !e.exiting);
    items.map(|e| e.label.unwrap_or_default()).collect()
}

/// The entry the keyboard is on.
fn entry(ui: &Ui) -> String {
    let mut all = ui.rt.elements().into_iter();
    let on = all.find(|e| e.role == "menuitem" && e.focused);
    on.expect("a focused entry").label.unwrap_or_default()
}

fn more(ui: &mut Ui) {
    ui.frame(1.0);
    ui.click("button", "More actions");
}

#[test]
fn the_theme_flips_from_the_keys_and_the_menu() {
    covers!("shell-18", "shell-137", "shell-138");
    let test = Test::new();
    use_theme(&test.home, "dark");
    let mut ui = test.open();
    let stored = |ui: &mut Ui, theme: &str| {
        ui.until_at_once("the theme is stored", |_| {
            settings(&test.home).theme.as_deref() == Some(theme)
        });
    };
    // The picture is of the theme one gets, like the name.
    let icon = |ui: &Ui| {
        let mut all = ui.shell().actions();
        let action = all.find(|a| a.id == "theme.toggle").unwrap();
        action.icon(ui.shell()).name
    };
    assert_eq!(icon(&ui), "sun");
    let dark = ui.look("toolbar").fill;
    ui.keys("ctrl+t");
    assert_eq!(icon(&ui), "moon");
    assert!(!ui.shell().is_dark());
    let light = ui.look("toolbar").fill;
    assert_ne!(dark, light);
    stored(&mut ui, "light");
    // Also over a window, which stays open.
    press(&mut ui, F1);
    ui.keys("ctrl+t");
    assert!(ui.shell().is_dark() && has_dialog(&ui, "Keyboard Shortcuts"));
    stored(&mut ui, "dark");
    ui.keys("escape");
    // The entry names where it goes, and choosing it closes the menu.
    more(&mut ui);
    assert!(ui.has("menuitem", "Light theme") && !ui.has("menuitem", "Dark theme"));
    ui.click("menuitem", "Light theme");
    assert!(!ui.shell().is_dark() && entries(&ui).is_empty());
    more(&mut ui);
    assert!(ui.has("menuitem", "Dark theme"));
}

#[test]
fn alt_and_an_arrow_go_through_the_history() {
    covers!("shell-21", "shell-22");
    let test = Test::new();
    let other = test.vault.page("Other", "one two");
    let mut ui = test.open();
    go_to(&mut ui, &other);
    ui.keys("alt+left");
    until_open(&mut ui, &test.plan);
    // There is nothing before it.
    ui.keys("alt+left");
    common::wait_a_little(&mut ui);
    assert_eq!(target(&ui), Some(test.plan.as_str()));
    ui.keys("alt+right");
    until_open(&mut ui, &other);
    // In a text the keys belong to the text.
    ui.click_key("around-text");
    for key in ["alt+left", "alt+right", "alt+left"] {
        ui.keys(key);
        common::wait_a_little(&mut ui);
        assert_eq!(target(&ui), Some(other.as_str()), "{key}");
    }
    ui.keys("ctrl+p");
    ui.keys("alt+left");
    common::wait_a_little(&mut ui);
    assert!(has_dialog(&ui, "Search"));
    assert_eq!(target(&ui), Some(other.as_str()));
}

#[test]
fn the_bar_has_its_controls_in_order() {
    covers!("shell-31", "shell-40", "shell-42");
    let test = Test::new();
    let mut ui = test.open();
    for width in [1100.0, 900.0] {
        ui.resize(width, 700.0);
        let names = [
            "Switch vault: notes",
            "Page tree",
            "New",
            "Go back",
            "Go forward",
            "Search pages",
            "Right panel",
            "More actions",
            "Quit Cerbo",
        ];
        let left = |name: &str| {
            let mut all = ui.rt.elements().into_iter();
            let one = all.find(|e| e.role == "button" && e.label.as_deref() == Some(name));
            one.unwrap_or_else(|| panic!("{name}")).rect[0]
        };
        assert!(names.map(left).is_sorted());
        let at = |key: &str| ui.look(key).rect[0];
        let end = [
            left("Search pages"),
            at("around-git"),
            at("around-vault-history"),
            at("around-trash"),
            left("Right panel"),
        ];
        assert!(end.is_sorted());
        assert!(
            left("Search pages") - left("Go forward") > 200.0,
            "room to drag"
        );
        // Neither the title nor the path of the page.
        assert_eq!(texts_in(&ui, "toolbar"), ["notes"]);
    }
    let dim = |ui: &Ui, key: &str| (ui.look(key).disabled, ui.look(key).layer_opacity);
    assert_eq!(dim(&ui, "nav-back"), (true, 0.4));
    assert_eq!(dim(&ui, "nav-forward"), (true, 0.4));
    let other = test.vault.page("Other", "");
    go_to(&mut ui, &other);
    ui.frame(1.0);
    assert_eq!(dim(&ui, "nav-back"), (false, 1.0));
    ui.click_key("nav-back");
    until_open(&mut ui, &test.plan);
    ui.frame(1.0);
    assert_eq!(dim(&ui, "nav-forward"), (false, 1.0));
    ui.click_key("nav-forward");
    until_open(&mut ui, &other);
}

#[test]
fn a_long_name_of_a_vault_is_cut() {
    covers!("shell-31");
    let home = TestHome::new();
    let vault = home.vault(&"Notes of the year 137 ".repeat(4));
    let plan = vault.page("Plan", "");
    let ui = open_page(&home, &vault, &plan);
    let [_, _, width, _] = ui.look("vault-button").rect;
    // 14rem for the name, and the two icons around it.
    assert!((224.0..290.0).contains(&width), "{width}");
}

#[test]
fn without_a_vault_the_button_offers_one() {
    covers!("shell-31");
    let test = Test::new();
    let mut ui = test.open();
    ui.rt.update(|s, tx| s.close_vault(tx));
    ui.until_at_once("no vault", |s| s.vault().is_none());
    // The one that was open is still in the list.
    ui.until_shown("button", "Switch vault");
    test.home.unregister(&test.vault);
    ui.rt.window_focus(false);
    ui.rt.window_focus(true);
    ui.until_shown("button", "Add vault");
}

#[test]
fn the_menu_at_the_end_has_everything_in_order() {
    covers!("shell-39", "shell-40", "shell-116");
    let test = Test::new();
    use_theme(&test.home, "dark");
    let mut ui = test.open();
    more(&mut ui);
    let app = [
        "Show all commands",
        "Light theme",
        "Zoom in (100%)",
        "Zoom out (100%)",
        "Reset zoom (100%)",
        "SPARQL console",
        "New folder",
        "Vault info",
        "Git credentials",
        "Keyboard shortcuts",
        "About Cerbo",
        "Quit",
    ];
    let page = [
        "Rename note",
        "Move note",
        "Copy link",
        "Reveal in tree",
        "Delete note",
    ];
    let shown = entries(&ui);
    assert_eq!(shown[..5], page);
    assert_eq!(shown[5..], app);
    let ys = page.iter().chain(&app).map(|name| {
        let mut all = ui.rt.elements().into_iter();
        let one = all.find(|e| e.role == "menuitem" && e.label.as_deref() == Some(name));
        one.unwrap().rect[1]
    });
    assert!(ys.collect::<Vec<_>>().is_sorted());
    // The keys stand at the right end.
    let texts = |ui: &Ui, key: &str| {
        let inside = inside(ui, &ui.look(key).path).into_iter();
        inside
            .filter_map(|e| Some((e.text?, e.rect, e.text_color)))
            .collect::<Vec<_>>()
    };
    for (key, label) in [
        ("action-page.rename", "R"),
        ("action-page.delete", "Delete"),
        ("action-search.commands", "Ctrl+Shift+P"),
        ("action-help.shortcuts", "F1"),
        ("action-app.quit", "Ctrl+Q"),
    ] {
        let found = texts(&ui, key);
        let keys = found.last().unwrap();
        assert!(keys.0.eq_ignore_ascii_case(label), "{key}: {}", keys.0);
        assert!(keys.1[0] > found[0].1[0] + 50.0);
    }
    // Deleting is red.
    let ink = |ui: &Ui, key: &str| texts(ui, key)[0].2;
    assert_ne!(
        ink(&ui, "action-page.delete"),
        ink(&ui, "action-page.rename")
    );
    assert_eq!(ink(&ui, "action-app.quit"), ink(&ui, "action-page.rename"));
    ui.click_key("action-help.shortcuts");
    assert!(has_dialog(&ui, "Keyboard Shortcuts"));
    ui.keys("escape");
    // Without a page there is only the rest.
    ui.rt
        .update(|s, tx| s.open(Target::Trash, cerbruno_shell::How::Push, tx));
    ui.until_at_once("the trash", |s| *s.target() == Target::Trash);
    more(&mut ui);
    assert_eq!(entries(&ui), app);
}

#[test]
fn the_menus_work_from_the_keyboard() {
    covers!("shell-47");
    let test = Test::new();
    let mut ui = test.open();
    let focus = |ui: &mut Ui, name: &str| {
        for _ in 0..40 {
            let mut all = ui.rt.elements().into_iter();
            if all.any(|e| e.focused && e.label.as_deref() == Some(name)) {
                return;
            }
            ui.keys("tab");
        }
        panic!("{name} never has the focus");
    };
    for key in ["enter", "space"] {
        ui.frame(1.0);
        focus(&mut ui, "More actions");
        ui.keys(key);
        ui.frame(0.0);
        assert_eq!(entry(&ui), "Rename note");
        ui.keys("up");
        assert_eq!(entry(&ui), "Quit", "it goes around");
        ui.keys("down");
        ui.keys("down");
        assert_eq!(entry(&ui), "Move note");
        for (key, name) in [
            ("j", "Copy link"),
            ("k", "Move note"),
            ("k", "Rename note"),
            ("k", "Quit"),
            ("j", "Rename note"),
        ] {
            ui.keys(key);
            ui.frame(0.0);
            assert_eq!(entry(&ui), name, "{key}");
        }
        ui.keys("escape");
        ui.frame(1.0);
        assert!(entries(&ui).is_empty());
        let mut all = ui.rt.elements().into_iter();
        assert!(all.any(|e| e.focused && e.label.as_deref() == Some("More actions")));
    }
    press(&mut ui, Key::Enter);
    ui.frame(0.0);
    ui.keys("down");
    ui.keys("enter");
    assert_eq!(ui.shell().get::<Ran>().0, ["page.move"]);
    assert!(entries(&ui).is_empty());

    // It keeps inside the window and is wide enough.
    more(&mut ui);
    ui.frame(1.0);
    let mut all = ui.rt.elements().into_iter();
    let [x, y, w, h] = all.find(|e| e.role == "menu").unwrap().rect;
    assert!(w >= 176.0 && x >= 4.0 && y >= 4.0);
    assert!(x + w <= 1096.0 && y + h <= 756.0);
    // A click elsewhere closes it and does nothing more.
    ui.click_key("toggle-tree");
    assert!(entries(&ui).is_empty());
    assert!(ui.shell().panel_shown(Side::Tree));
}

#[test]
fn a_menu_closes_when_the_window_changes() {
    covers!("shell-47");
    let test = Test::new();
    let mut ui = test.open();
    ui.rt.window_focus(true);
    ui.frame(0.0);
    let is_open = |ui: &mut Ui| {
        ui.frame(0.0);
        ui.frame(1.0);
        !entries(ui).is_empty()
    };
    more(&mut ui);
    assert!(is_open(&mut ui));
    ui.rt.window_focus(false);
    assert!(!is_open(&mut ui), "another window has the keyboard");
    ui.rt.window_focus(true);
    assert!(!is_open(&mut ui), "it does not come back");
    more(&mut ui);
    assert!(is_open(&mut ui));
    ui.resize(1000.0, 700.0);
    assert!(!is_open(&mut ui), "its button is somewhere else");
    more(&mut ui);
    assert!(is_open(&mut ui));
}

#[test]
fn a_click_on_its_button_closes_a_menu_for_good() {
    covers!("shell-47");
    let test = Test::new();
    let mut ui = test.open();
    more(&mut ui);
    assert!(!entries(&ui).is_empty());
    ui.click("button", "More actions");
    assert!(entries(&ui).is_empty());
    ui.frame(0.3);
    assert!(entries(&ui).is_empty());
}

#[test]
fn the_help_lists_the_keys_of_the_commands() {
    covers!(
        "shell-20",
        "shell-28",
        "shell-29",
        "shell-115",
        "shell-116",
        "shell-118"
    );
    let test = Test::new();
    let mut ui = test.open();
    ui.click_key("around-text");
    press(&mut ui, F1);
    assert!(has_dialog(&ui, "Keyboard Shortcuts"));
    for group in [
        "App actions",
        "Navigation",
        "Sidebar tree",
        "Preview mode",
        "Write mode",
    ] {
        assert!(
            ui.has("region", group) && ui.has("heading", group),
            "{group}"
        );
    }
    for line in [
        "Open page search: Ctrl+P",
        "Create new note: Ctrl+N",
        "Toggle light/dark theme: Ctrl+T",
        "Show this help: F1",
        "Quit application: Ctrl+Q",
        "SPARQL console: Ctrl+Shift+E",
        "Show Links (hide the right panel if already shown): Ctrl+Alt+2",
        "Go back in history: Alt+←",
        "Next row: j or ↓",
        "Expand folder, or step into it: l or →",
        "Scroll down: j or ↓",
        "Rename current note: r",
        "Bold: Ctrl+B",
        "Back to preview: Esc",
    ] {
        let mut all = ui.rt.elements().into_iter();
        let same = |e: &str| e.eq_ignore_ascii_case(line);
        assert!(
            all.any(|e| e.role == "listitem" && e.label.as_deref().is_some_and(same)),
            "{line}"
        );
    }
    // Every key it shows for a command is the one that works.
    let all = ui.rt.elements();
    let lines = all
        .iter()
        .filter(|e| e.role == "listitem")
        .filter_map(|e| e.label.clone());
    let lines: Vec<String> = lines.collect();
    for action in ui.shell().actions().filter(|a| a.id.starts_with("panel.")) {
        let keys = action.keys[0].label();
        assert!(
            lines.iter().any(|l| l.ends_with(&format!(": {keys}"))),
            "{}",
            action.id
        );
    }
    assert!(ui.says("Press") && ui.says("to close"));

    // The name at the left, the keys at the right.
    let line = all
        .iter()
        .find(|e| e.label.as_deref() == Some("Open page search: Ctrl+P"));
    let line = line.unwrap();
    let inside = inside(&ui, &line.path).into_iter();
    let parts: Vec<_> = inside.filter(|e| e.text.is_some()).collect();
    assert_eq!(parts[0].text.as_deref(), Some("Open page search"));
    let caps = parts[1..].iter().filter_map(|e| e.text.as_deref());
    assert_eq!(caps.collect::<Vec<_>>(), ["Ctrl", "+", "P"]);
    assert!(parts[1].rect[0] > line.rect[0] + line.rect[2] / 2.0);

    // Two columns from 720 points on, and never wider than 1350.
    let place = |ui: &Ui, name: &str| {
        let mut all = ui.rt.elements().into_iter();
        all.find(|e| e.role == "region" && e.label.as_deref() == Some(name))
            .unwrap()
            .rect
    };
    let panel = |ui: &Ui| {
        ui.rt
            .elements()
            .into_iter()
            .find(|e| e.role == "dialog")
            .unwrap()
            .rect
    };
    let columns = |ui: &Ui| place(ui, "Navigation")[0] > place(ui, "App actions")[0];
    ui.resize(720.0, 700.0);
    ui.frame(1.0);
    assert!(columns(&ui));
    ui.resize(719.0, 700.0);
    ui.frame(1.0);
    assert!(!columns(&ui));
    assert!(place(&ui, "Navigation")[1] > place(&ui, "App actions")[1]);
    ui.resize(1700.0, 700.0);
    ui.frame(1.0);
    assert_eq!(panel(&ui)[2], 1350.0);
    // The list scrolls inside, so its end can be reached in a small window.
    ui.resize(800.0, 420.0);
    ui.frame(1.0);
    let [_, y, _, h] = panel(&ui);
    assert!(y >= 0.0 && y + h <= 420.0);
    let bottom = y + h;
    assert!(place(&ui, "Write mode")[1] > bottom);
    for _ in 0..20 {
        ui.scroll("region", "App actions", -300.0);
        ui.frame(0.1);
    }
    let [_, y, _, h] = place(&ui, "Write mode");
    assert!(y + h < bottom);
    // Command mode finds it by other names.
    ui.keys("escape");
    search(&mut ui, ">hotkeys");
    assert_eq!(hits(&ui), ["Keyboard shortcuts"]);
    ui.keys("enter");
    assert!(has_dialog(&ui, "Keyboard Shortcuts"));
}

#[test]
fn the_help_closes_in_every_way() {
    covers!("shell-20", "shell-117", "shell-119");
    let test = Test::new();
    let mut ui = test.open();
    let is_open = |ui: &mut Ui| {
        ui.frame(1.0);
        has_dialog(ui, "Keyboard Shortcuts")
    };
    let open = |ui: &mut Ui| {
        press(ui, F1);
        assert!(is_open(ui));
    };
    open(&mut ui);
    press(&mut ui, F1);
    assert!(!is_open(&mut ui));
    open(&mut ui);
    ui.keys("escape");
    assert!(!is_open(&mut ui));
    open(&mut ui);
    // A click inside is no click beside it.
    ui.click("region", "App actions");
    assert!(is_open(&mut ui));
    ui.click("button", "Close");
    assert!(!is_open(&mut ui));
    open(&mut ui);
    ui.click_at(550.0, 755.0);
    assert!(!is_open(&mut ui));
}

#[test]
fn about_says_what_runs_and_copies_it() {
    covers!("shell-181");
    let test = Test::new();
    let mut ui = test.open();
    more(&mut ui);
    ui.click("menuitem", "About Cerbo");
    ui.until_shown("button", "Copy info");

    ui.frame(0.0);
    assert!(has_dialog(&ui, "About Cerbo"));
    let version = env!("CARGO_PKG_VERSION");
    assert!(text_of(&ui, "find-about-version").starts_with(version));
    ui.until_said("Vault storage");
    let config = test.home.dirs().config_dir.display().to_string();
    assert_eq!(text_of(&ui, "find-about-config"), config);
    ui.click("button", "Copy info");
    let copied = ui.copied();
    assert!(copied.starts_with(&format!("Cerbo {version}")));
    assert!(copied.contains(&format!("\nConfig: {config}\n")));
    assert!(copied.contains("\nLicense: LGPL-3.0-or-later"));
    assert!(ui.has("button", "Copied"));
    ui.frame(1.6);
    ui.frame(0.0);
    assert!(ui.has("button", "Copy info"));
    ui.click_key("find-about-close");
    ui.frame(1.0);
    assert!(!has_dialog(&ui, "About Cerbo"));
}

#[test]
fn every_way_to_quit_asks_first() {
    covers!("shell-120");
    let test = Test::new();
    let mut ui = test.open();
    #[derive(Default)]
    struct Quits(usize);
    ui.rt.state.insert(Quits::default());
    ui.rt.state.services_mut().quit = |s: &mut Shell, _| s.get_mut::<Quits>().0 += 1;
    let quits = |ui: &Ui| ui.shell().get::<Quits>().0;
    let ways: [fn(&mut Ui); 3] = [
        |ui| ui.keys("ctrl+q"),
        |ui| ui.click_key("quit-button"),
        |ui| {
            more(ui);
            ui.click("menuitem", "Quit");
        },
    ];
    for way in ways {
        way(&mut ui);
        assert!(ui.has("alertdialog", "Quit Application?"));
        assert!(ui.says("Are you sure you want to quit?"));
        assert!(ui.has("button", "Quit"));
        ui.click("button", "Cancel");
        ui.frame(1.0);
        assert!(!ui.shell().dialog_open());
        assert_eq!(quits(&ui), 0);
    }
    // What is typed is on disk before it goes on.
    ui.click_key("around-text");
    write(&mut ui, "typed");
    ui.keys("ctrl+q");
    ui.click("button", "Quit");
    ui.until_at_once("it goes on to quit", |s| s.get::<Quits>().0 == 1);
    assert!(test.vault.read(&test.plan).contains("typed"));
    // The end keeps the size of the window and no temporary objects.
    let id = &test.vault.entry().id;
    let store = temporary::ctx(&test.home.dirs().cache_dir, id).unwrap();
    page::page_create(&store, "Report".into()).unwrap();
    assert_eq!(page::page_list(&store).unwrap().len(), 1);
    ui.resize(1137.0, 737.0);
    ui.frame(0.0);
    assert!(ui.close());
    ui.rt.request_quit(QuitReason::SessionEnd);
    let bounds = settings(&test.home).window_bounds.expect("a stored size");
    assert_eq!((bounds.width, bounds.height), (1137.0, 737.0));
    assert!(page::page_list(&store).unwrap_or_default().is_empty());
}

#[test]
fn a_link_opens_its_object_in_its_vault() {
    covers!("shell-81");
    let home = TestHome::new();
    let [one, two] = ["one", "two"].map(|name| home.vault(name));
    let plan = one.page("Plan", "");
    let boiler = two.page("Boiler", "");
    let vocabulary = two.mixed().ontology;
    let mut ui = open_page(&home, &one, &plan);
    let follow = |ui: &mut Ui, link: &str| {
        let link = link.to_owned();
        ui.rt.update(move |s, tx| open_link(s, &link, tx));
        ui.frame(0.0);
    };
    let of_two = |uuid: &str| uri::absolute(&two.entry().id, uuid);
    follow(&mut ui, &of_two(&boiler));
    until_open(&mut ui, &boiler);
    assert_eq!(ui.shell().vault().unwrap().id, two.entry().id);
    // The name of a term belongs to its vocabulary.
    follow(&mut ui, &format!("{}#Boiler", of_two(vocabulary)));
    ui.until_at_once("its vocabulary opens", |s| {
        s.target().uuid() == Some(vocabulary)
    });
    assert!(ui.shows("around-data"));

    let nowhere = "b7000137-0000-4000-8000-000000000137";
    follow(&mut ui, "cerbo://nothing");
    ui.until_said("Cerbo cannot open the link cerbo://nothing: it names no object of a vault.");
    follow(&mut ui, &uri::absolute(nowhere, &boiler));
    ui.until_said(&format!(
        "The link points to a vault that is not registered here ({nowhere})."
    ));
    follow(&mut ui, &of_two(nowhere));
    ui.until_said(&format!("Nothing in this vault has the id {nowhere}."));
    assert_eq!(target(&ui), Some(vocabulary), "what was open stays");
}

/// Follows a link as soon as the app is there, as the program does with the
/// one it is given.
static STARTED_WITH: Plugin = Plugin {
    name: "started",
    init: |s| s.insert(Given(Some(GIVEN.get().unwrap().clone()))),
    tick: Some(|s, _, _| {
        if let Some(link) = s.get_mut::<Given>().0.take() {
            open_at_start(s, link);
        }
        false
    }),
    ..Plugin::EMPTY
};
static GIVEN: OnceLock<String> = OnceLock::new();
struct Given(Option<String>);

fn start_with(home: &TestHome, link: String) -> Ui {
    GIVEN.set(link).unwrap();
    let plugins = [PLUGINS, &[&STARTED_WITH]].concat();
    Ui::start(home, &plugins, Start::default())
}

#[test]
fn a_link_given_at_the_start_opens_in_its_vault() {
    covers!("shell-81");
    let home = TestHome::new();
    let [one, two] = ["one", "two"].map(|name| home.vault(name));
    one.page("Plan", "");
    let boiler = two.page("Boiler", "");
    let mut ui = start_with(&home, uri::absolute(&two.entry().id, &boiler));
    until_open(&mut ui, &boiler);
    assert_eq!(ui.shell().vault().unwrap().id, two.entry().id);
}

#[test]
fn a_short_link_given_at_the_start_opens_in_the_last_vault() {
    covers!("shell-81");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Plan", "");
    let boiler = vault.page("Boiler", "");
    let mut ui = start_with(&home, uri::local(&boiler));
    until_open(&mut ui, &boiler);
}

#[test]
fn a_wrong_link_given_at_the_start_is_reported_without_any_vault() {
    covers!("shell-81");
    let home = TestHome::new();
    let mut ui = start_with(&home, "cerbo://nothing".into());
    ui.until_said("Cerbo cannot open the link cerbo://nothing: it names no object of a vault.");
}
