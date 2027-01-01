//! The window around the features: toolbar, panels, navigation, questions,
//! theme and zoom.

use cerbo_core::state;
use cerbo_core::ui_settings::load_ui_settings;
use cerbruno_shell::{
    Action, Badge, BadgeKind, Chord, Confirm, DiffSource, Event, How, Plugin, QuitCheck, Shell,
    Side, Tab, Target, Theme, Toast, ToastKind, ToolbarSpot, Viewer, Width, icons,
};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use rune::{PhysicalKeyCode, QuitReason, TitlebarAction, el};

#[derive(Default)]
struct Log(Vec<&'static str>);

const LOG: Action = Action {
    label: |_| "Log".to_owned(),
    run: |s, _| s.get_mut::<Log>().0.push("run"),
    ..Action::EMPTY
};

const TAB: Tab = Tab {
    id: "links",
    title: "Links",
    icon: &icons::LINK,
    order: 2,
    badge: |_| None,
    view: |_, _, _| el().key("links-body").h(3000.0),
};

static FEATURE: Plugin = Plugin {
    name: "feature",
    init: |s| {
        s.insert(Log::default());
        s.services_mut().quit_checks.push(QuitCheck {
            applies: |s| s.get::<Log>().0.contains(&"check"),
            view: |_, _| el().key("feature-quit").h(20.0),
        });
    },
    actions: &[
        Action {
            id: "feature.new",
            place: Some(ToolbarSpot::NewMenu(1)),
            keys: &[Chord::ctrl('n')],
            ..LOG
        },
        Action {
            id: "feature.page",
            place: Some(ToolbarSpot::PageMenu(1)),
            destructive: true,
            ..LOG
        },
        Action {
            id: "feature.gone",
            place: Some(ToolbarSpot::PageMenu(2)),
            keys: &[Chord::ctrl('g')],
            when: |_| false,
            ..LOG
        },
        Action {
            id: "feature.find",
            place: Some(ToolbarSpot::End(10)),
            ..LOG
        },
    ],
    viewers: &[
        Viewer {
            id: "note",
            fits: |s, t| s.doc_for(t).map(|_| 2),
            view: |_, _, _| el().key("note"),
            header: None,
            tabs: &["attachments", "links", "agent"],
        },
        Viewer {
            id: "trash",
            fits: |_, t| (*t == Target::Trash).then_some(2),
            view: |_, _, _| el().key("trash"),
            header: None,
            tabs: &["agent"],
        },
        Viewer {
            id: "diff",
            fits: |_, t| matches!(t, Target::Diff(_)).then_some(2),
            view: |_, _, _| el().key("diff"),
            header: None,
            tabs: &["links"],
        },
        Viewer {
            id: "bare",
            fits: |_, t| (*t == Target::History).then_some(2),
            view: |_, _, _| el().key("bare"),
            header: None,
            tabs: &[],
        },
    ],
    tabs: &[
        TAB,
        Tab {
            id: "agent",
            title: "Agent",
            icon: &icons::BOT,
            order: 4,
            view: |_, _, _| el().key("agent-body"),
            ..TAB
        },
        Tab {
            id: "attachments",
            title: "Attachments",
            icon: &icons::PAPERCLIP,
            order: 1,
            badge: |_| {
                Some(Badge {
                    kind: BadgeKind::Count(137),
                    label: "137 attachments".into(),
                })
            },
            view: |_, _, _| el().key("attachments-body"),
        },
    ],
    on_key: Some(|s, _, _| {
        s.get_mut::<Log>().0.push("offered");
        false
    }),
    ..Plugin::EMPTY
};

struct Test {
    home: TestHome,
    vault: TestVault,
    /// Three pages.
    ids: [String; 3],
}

impl Test {
    fn new() -> Test {
        let home = TestHome::new();
        let vault = home.vault("notes");
        let ids = ["Beta", "Alpha", "Gamma"].map(|title| vault.page(title, title));
        Test { home, vault, ids }
    }

    fn open(&self) -> Ui {
        Ui::open_page(&self.home, &self.vault, &self.ids[0], &[&FEATURE])
    }

    fn settings(&self) -> cerbo_core::ui_settings::UiSettings {
        load_ui_settings(self.home.dirs()).unwrap()
    }

    /// Wait for the settings written so far.
    fn stored(&self, ui: &mut Ui, done: impl Fn(&cerbo_core::ui_settings::UiSettings) -> bool) {
        ui.until_at_once("the settings are stored", |_| done(&self.settings()));
    }
}

fn go(ui: &mut Ui, target: Target) {
    let wanted = target.clone();
    ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    ui.until_at_once("it opens", |s| *s.target() == wanted);
}

/// Left, top, width and height of the element with this key.
fn rect(ui: &Ui, key: &str) -> [f32; 4] {
    ui.look(key).rect
}

/// Whether a screen reader calls the button pressed.
fn toggled(ui: &Ui, key: &str) -> Option<bool> {
    let label = ui.look(key).label;
    let tree = ui.rt.accessibility_tree();
    let mut nodes = tree.nodes.iter().map(|(_, node)| node);
    let node = nodes.find(|n| n.label() == label.as_deref() && n.toggled().is_some())?;
    Some(node.toggled() == Some(rune::a11y::Toggled::True))
}

fn width_of(ui: &Ui, key: &str) -> f32 {
    rect(ui, key)[2]
}

#[test]
fn the_toolbar_names_the_vault_and_offers_the_actions() {
    covers!("shell-32");
    let test = Test::new();
    let mut ui = test.open();
    assert!(ui.has("button", "Switch vault: notes"));
    assert!(!ui.has("button", "Beta"), "the page is not in the bar");
    assert_eq!(ui.rt.find_all_by_role("toolbar", "Window").len(), 1);
    let [x, y, w, h] = rect(&ui, "toolbar");
    assert_eq!((x, y, w), (0.0, 0.0, 1100.0));
    for below in ["sidebar", "main", "right-panel"] {
        assert_eq!(rect(&ui, below)[1], h, "{below}");
    }
    for name in [
        "Page tree",
        "New",
        "Go back",
        "Go forward",
        "Log",
        "Right panel",
        "More actions",
        "Quit Cerbo",
    ] {
        assert!(ui.has("button", name), "{name}");
    }
    ui.click_key("vault-button");
    assert!(matches!(ui.heard().last(), Some(Event::ShowVaults)));
    ui.click("button", "New");
    ui.click("menuitem", "Log");
    assert_eq!(ui.shell().get::<Log>().0, ["run"]);
    assert!(!ui.shows("action-feature.new"), "the menu closed");
}

#[test]
fn the_menu_at_the_end_has_the_page_first_and_only_what_works() {
    let test = Test::new();
    let mut ui = test.open();
    ui.click("button", "More actions");
    assert!(!ui.shows("action-feature.gone"));
    let top = |key: &str| rect(&ui, key)[1];
    let order = [
        "action-feature.page",
        "action-theme.toggle",
        "action-view.zoomIn",
        "action-view.zoomOut",
        "action-view.zoomReset",
        "action-app.quit",
    ]
    .map(top);
    assert!(order.is_sorted(), "{order:?}");
    ui.keys("escape");
    ui.frame(1.0);
    assert!(!ui.shows("action-app.quit"));
}

#[test]
fn an_action_that_is_not_available_still_takes_its_key() {
    covers!("shell-02");
    let test = Test::new();
    let mut ui = test.open();
    ui.keys("ctrl+g");
    assert!(ui.shell().get::<Log>().0.is_empty());
    ui.keys("ctrl+y");
    assert_eq!(ui.shell().get::<Log>().0, ["offered"]);
    // The modifiers must be right too.
    ui.keys("ctrl+shift+n");
    assert_eq!(ui.shell().get::<Log>().0, ["offered"; 2]);
}

#[test]
fn a_letter_is_found_by_its_place_on_a_keyboard_without_latin_letters() {
    covers!("shell-02");
    let test = Test::new();
    let mut ui = test.open();
    // Ctrl+N on a Russian keyboard.
    ui.key_at("ctrl", PhysicalKeyCode::KeyN, 'т');
    assert_eq!(ui.shell().get::<Log>().0, ["run"]);
}

#[test]
fn no_two_actions_share_a_key() {
    let test = Test::new();
    let ui = test.open();
    let actions: Vec<_> = ui.shell().actions().collect();
    for (i, a) in actions.iter().enumerate() {
        for b in &actions[i + 1..] {
            assert_ne!(a.id, b.id);
            let same = a
                .keys
                .iter()
                .any(|k| b.keys.iter().any(|other| k.same_keys(other)));
            assert!(!same, "{} and {}", a.id, b.id);
        }
    }
}

#[test]
fn back_and_forward_leave_out_deleted_objects() {
    covers!("shell-73", "shell-74", "shell-76");
    let test = Test::new();
    let mut ui = test.open();
    let [first, second, third] = test.ids.clone().map(Target::object);
    assert!(!ui.shell().can_go_back());
    go(&mut ui, second.clone());
    go(&mut ui, third.clone());
    go(&mut ui, third.clone());
    cerbo_core::page::page_delete(&test.ctx(), test.ids[1].clone()).unwrap();
    ui.rt.update(|s, _| s.reload_objects());
    ui.until_at_once("it is gone", |s| s.objects().entry(&test.ids[1]).is_none());
    ui.keys("alt+left");
    ui.until_at_once("the first page opens", |s| *s.target() == first);
    assert!(!ui.shell().can_go_back());
    ui.click_key("nav-forward");
    ui.until_at_once("the third page opens", |s| *s.target() == third);
    assert!(!ui.shell().can_go_forward());
    ui.click_key("nav-back");
    ui.until_at_once("the first page opens", |s| *s.target() == first);
    go(&mut ui, Target::Trash);
    assert!(!ui.shell().can_go_forward(), "a new step drops them");
}

impl Test {
    fn ctx(&self) -> cerbo_core::CerboContext {
        cerbo_core::CerboContext {
            config_dir: self.vault.path().into(),
            cache_dir: self.home.dirs().cache_dir.clone(),
        }
    }
}

#[test]
fn opening_the_same_page_again_keeps_its_text() {
    covers!("shell-73");
    let test = Test::new();
    let mut ui = test.open();
    let revision = ui.shell().doc().unwrap().revision();
    ui.rt.update(|s, tx| s.doc_replace(0..0, "137 ", tx));
    let there = Target::Object {
        uuid: test.ids[0].clone(),
        at: Some("heading".into()),
    };
    go(&mut ui, there);
    assert!(ui.shell().doc().unwrap().revision() > revision);
    assert!(!ui.shell().can_go_back());
}

#[test]
fn a_vault_opens_at_its_last_page() {
    covers!("shell-75", "shell-76", "tree-109");
    let test = Test::new();
    let mut ui = Ui::open(&test.home, &test.vault, &[&FEATURE]);
    // Never opened: the first page by title.
    assert_eq!(ui.shell().target().uuid(), Some(test.ids[1].as_str()));
    go(&mut ui, Target::object(test.ids[2].clone()));
    let stored = |id: &str| {
        let state = state::load_state(test.home.dirs()).unwrap();
        let of_vault = state.vault_states.get(&test.vault.entry().id);
        of_vault.and_then(|v| v.last_open_page.as_deref()) == Some(id)
    };
    ui.until_at_once("it is remembered", |_| stored(&test.ids[2]));
    drop(ui);
    let ui = Ui::open(&test.home, &test.vault, &[&FEATURE]);
    assert_eq!(ui.shell().target().uuid(), Some(test.ids[2].as_str()));
    drop(ui);

    cerbo_core::page::page_delete(&test.ctx(), test.ids[2].clone()).unwrap();
    let index = test.vault.page("Index", "");
    let ui = Ui::open(&test.home, &test.vault, &[&FEATURE]);
    assert_eq!(ui.shell().target().uuid(), Some(index.as_str()));
}

#[test]
fn an_empty_vault_gets_an_index_page() {
    covers!("shell-75", "tree-109");
    let home = TestHome::new();
    let vault = home.vault("empty");
    let ui = Ui::open(&home, &vault, &[&FEATURE]);
    let uuid = ui.shell().target().uuid().unwrap();
    assert_eq!(ui.shell().objects().label(uuid), "Index");
}

#[test]
fn the_title_names_the_page_and_the_vault() {
    covers!("shell-33", "shell-186");
    let test = Test::new();
    let mut ui = test.open();
    ui.frame(0.0);
    assert_eq!(ui.rt.window_title(), Some("Beta — notes"));
    go(&mut ui, Target::Nothing);
    ui.frame(0.0);
    assert_eq!(ui.rt.window_title(), Some("notes"));
}

#[test]
fn the_free_part_of_the_bar_moves_the_window() {
    covers!("shell-33");
    let test = Test::new();
    let mut ui = test.open();
    let free = rect(&ui, "nav-forward")[0] + 137.0;
    ui.rt.pointer_move(free, 20.0);
    ui.rt.pointer_down(free, 20.0);
    ui.rt.pointer_move(free + 30.0, 20.0);
    assert_eq!(ui.rt.take_titlebar_action(), Some(TitlebarAction::Drag));
    ui.rt.pointer_up(free + 30.0, 20.0);
    ui.frame(1.0);
    ui.click_at(free, 20.0);
    ui.click_at(free, 20.0);
    let twice = Some(TitlebarAction::DoubleClick);
    assert_eq!(ui.rt.take_titlebar_action(), twice);

    let [x, y, w, h] = rect(&ui, "toggle-tree");
    ui.rt.pointer_down(x + w / 2.0, y + h / 2.0);
    ui.rt.pointer_move(x + 137.0, y);
    assert_eq!(ui.rt.take_titlebar_action(), None, "a button does not");
}

#[test]
fn panels_are_shown_at_first_and_remembered() {
    covers!("shell-14", "shell-15", "shell-43");
    let test = Test::new();
    let mut ui = test.open();
    let pressed = |ui: &Ui| ["toggle-tree", "toggle-right"].map(|key| toggled(ui, key));
    assert_eq!(pressed(&ui), [Some(true); 2]);
    assert_eq!(width_of(&ui, "sidebar"), 259.0);
    assert_eq!(width_of(&ui, "right-panel"), 279.0);
    ui.key_at("ctrl", PhysicalKeyCode::Backslash, '\\');
    assert!(!ui.shows("sidebar"));
    ui.click_key("toggle-right");
    assert!(!ui.shows("right-panel"));
    assert_eq!(pressed(&ui), [Some(false); 2]);
    test.stored(&mut ui, |s| {
        s.left_sidebar_visible == Some(false) && s.right_sidebar_visible == Some(false)
    });
    drop(ui);
    let mut ui = test.open();
    assert!(!ui.shows("sidebar") && !ui.shows("right-panel"));
    ui.key_at("ctrl+shift", PhysicalKeyCode::Backslash, '|');
    assert!(ui.shows("right-panel"));
}

#[test]
fn dragging_the_line_changes_the_width_and_stores_that_of_the_tree() {
    covers!("tree-111");
    let test = Test::new();
    let mut ui = test.open();
    let drag = |ui: &mut Ui, key: &str, by: f32| {
        let [x, y, w, h] = rect(ui, key);
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        ui.drag_at((x, y), (x + by, y));
    };
    drag(&mut ui, "resize-tree", 77.0);
    assert_eq!(width_of(&ui, "sidebar"), 336.0);
    test.stored(&mut ui, |s| s.sidebar_width == Some(337));
    drag(&mut ui, "resize-right", -500.0);
    assert_eq!(width_of(&ui, "main"), 360.0, "the page keeps its room");
    drag(&mut ui, "resize-tree", -500.0);
    assert_eq!(width_of(&ui, "sidebar"), 199.0);
}

#[test]
fn the_right_panel_floats_in_a_medium_window() {
    covers!("shell-05", "shell-92");
    let test = Test::new();
    let mut ui = test.open();
    ui.resize(900.0, 700.0);
    assert_eq!(ui.shell().width(), Width::Medium);
    assert!(ui.shows("sidebar") && !ui.shows("right-panel"));
    ui.click_key("toggle-right");
    assert!(ui.shows("floating") && ui.shows("right-panel"));
    assert_eq!(ui.shell().tab(), Some("links"));
    ui.click_key("tab-agent");
    ui.keys("escape");
    ui.frame(1.0);
    assert!(!ui.shows("right-panel"));
    ui.click_key("toggle-right");
    ui.resize(1100.0, 700.0);
    assert!(!ui.shows("floating"), "it closes when the window changes");
    assert!(ui.shows("right-panel"), "and stands beside the page again");
    assert_eq!(ui.shell().tab(), Some("agent"), "with the same tab");
    assert_eq!(test.settings().right_sidebar_visible, None);
}

#[test]
fn both_panels_float_in_a_narrow_window() {
    covers!("shell-92");
    let test = Test::new();
    let mut ui = test.open();
    ui.resize(400.0, 700.0);
    for key in ["sidebar", "right-panel", "vault-button", "toggle-right"] {
        assert!(!ui.shows(key), "{key}");
    }
    ui.click_key("toggle-tree");
    assert!(ui.shows("sidebar") && ui.shows("vault-button"));
    // A click beside the drawer closes it.
    ui.click_at(390.0, 400.0);
    ui.frame(1.0);
    assert!(!ui.shows("sidebar"));
    ui.click("button", "More actions");
    ui.click_key("action-panel.right");
    ui.frame(1.0);
    let [x, y, w, h] = rect(&ui, "right-panel");
    assert_eq!((x, y, w, h), (0.0, 280.0, 400.0, 420.0));
    ui.rt.update(|s, _| s.show_panel(Side::Tree, true));
    ui.frame(1.0);
    assert!(!ui.shows("right-panel"), "one at a time");
}

#[test]
fn the_tab_is_remembered_and_falls_back_where_it_is_missing() {
    covers!("shell-88", "shell-90", "viewers-03");
    let test = Test::new();
    let mut ui = test.open();
    assert_eq!(ui.shell().tab(), Some("links"));
    assert!(ui.has("tab", "Attachments, 137 attachments"));
    let help = ui.look("tab-links").help;
    assert_eq!(help.as_deref(), Some("Links (Ctrl+Alt+2)"));
    assert!(ui.has("tablist", "Right panel"));
    go(&mut ui, Target::Trash);
    assert_eq!(ui.shell().tab(), Some("agent"));
    assert!(!ui.shows("tab-links"));
    go(&mut ui, Target::History);
    assert_eq!(ui.shell().tab(), None);
    assert!(!ui.shows("toggle-right") && !ui.shows("right-panel"));
    go(&mut ui, Target::object(test.ids[1].clone()));
    assert_eq!(ui.shell().tab(), Some("links"));
    ui.click_key("tab-attachments");
    assert!(ui.shows("attachments-body") && !ui.shows("links-body"));
    test.stored(&mut ui, |s| {
        s.right_panel_tab.as_deref() == Some("attachments")
    });
    drop(ui);
    assert_eq!(test.open().shell().tab(), Some("attachments"));
}

#[test]
fn the_right_panel_stays_with_the_object_of_a_change() {
    let test = Test::new();
    let mut ui = test.open();
    let page = test.ids[1].clone();
    let panel = format!("panel-links-{page}");
    go(&mut ui, Target::object(&page));
    assert!(ui.shows(&panel));
    let given = |object| {
        Target::Diff(DiffSource::Given {
            title: "A change of the agent".into(),
            files: Vec::new(),
            object,
        })
    };
    let of_page = [
        Target::Diff(DiffSource::Commit {
            commit: "137".into(),
            uuid: page.clone(),
        }),
        Target::Diff(DiffSource::Uncommitted { uuid: page.clone() }),
        given(Some(page.clone())),
    ];
    for change in of_page {
        go(&mut ui, change.clone());
        assert!(ui.shows("diff") && ui.shows(&panel), "{change:?}");
    }
    go(&mut ui, given(None));
    assert!(!ui.shows(&panel), "it is about no object");
}

#[test]
fn the_keys_of_the_tabs() {
    covers!("shell-88");
    let test = Test::new();
    let mut ui = test.open();
    ui.key_at("ctrl+alt", PhysicalKeyCode::Digit4, '4');
    assert_eq!(ui.shell().tab(), Some("agent"));
    ui.key_at("ctrl+alt", PhysicalKeyCode::Digit4, '4');
    assert_eq!(ui.shell().tab(), None);
    ui.key_at("ctrl+alt", PhysicalKeyCode::Digit2, '2');
    assert_eq!(ui.shell().tab(), Some("links"));
    ui.key_at("ctrl+alt", PhysicalKeyCode::Digit3, '3');
    assert_eq!(ui.shell().tab(), Some("links"), "there is no outline");

    ui.click_key("tab-links");
    for (key, tab) in [
        ("right", "agent"),
        ("right", "attachments"),
        ("left", "agent"),
        ("home", "attachments"),
        ("end", "agent"),
    ] {
        ui.keys(key);
        ui.frame(0.0);
        assert_eq!(ui.shell().tab(), Some(tab), "{key}");
    }
}

#[test]
fn a_tab_scrolls_below_the_strip_and_keeps_its_place() {
    covers!("shell-93");
    let test = Test::new();
    let mut ui = test.open();
    let top = |ui: &Ui| rect(ui, "links-body")[1];
    let before = top(&ui);
    let strip = rect(&ui, "tabs");
    let [x, y, w, h] = rect(&ui, "right-panel");
    ui.rt.wheel(x + w / 2.0, y + h / 2.0, -300.0);
    for _ in 0..60 {
        ui.frame(0.05);
    }
    let scrolled = top(&ui);
    assert!(scrolled < before);
    assert_eq!(rect(&ui, "tabs"), strip);
    ui.click_key("tab-agent");
    ui.frame(1.0);
    ui.click_key("tab-links");
    ui.frame(1.0);
    assert_eq!(top(&ui), scrolled);
    ui.click_key("toggle-right");
    ui.frame(1.0);
    ui.click_key("toggle-right");
    ui.frame(1.0);
    assert_eq!(top(&ui), scrolled);
    go(&mut ui, Target::object(test.ids[1].clone()));
    ui.frame(1.0);
    assert_eq!(top(&ui), before, "another page starts at the top");
}

#[test]
fn the_theme_follows_the_system_until_the_person_chooses() {
    covers!("shell-133", "shell-134", "shell-136");
    let test = Test::new();
    let mut ui = test.open();
    assert_eq!(ui.shell().theme(), Theme::System);
    assert!(ui.shell().is_dark());
    ui.rt.set_system_dark(false);
    ui.frame(0.0);
    assert!(!ui.shell().is_dark(), "it changes with the system");
    ui.rt.set_system_dark(true);
    ui.frame(0.0);
    ui.keys("ctrl+t");
    assert_eq!(ui.shell().theme(), Theme::Light);
    test.stored(&mut ui, |s| s.theme.as_deref() == Some("light"));
    drop(ui);
    let mut ui = test.open();
    assert_eq!(ui.shell().theme(), Theme::Light);
    ui.keys("ctrl+t");
    assert!(ui.shell().is_dark());
}

#[test]
fn zoom_makes_everything_larger_and_is_stored() {
    covers!("shell-17");
    let test = Test::new();
    let mut ui = test.open();
    let before = rect(&ui, "toolbar")[3];
    ui.key_at("ctrl+shift", PhysicalKeyCode::Equal, '+');
    assert_eq!(ui.shell().zoom(), 1.1);
    ui.key_at("ctrl+shift", PhysicalKeyCode::Equal, '+');
    test.stored(&mut ui, |s| s.zoom == Some(1.25));
    // 1100 points at 125 % are 880: the right panel has no place any more.
    ui.frame(0.0);
    assert_eq!(ui.shell().width(), Width::Medium);
    assert!(rect(&ui, "toolbar")[3] >= before);
    ui.key_at("ctrl+shift", PhysicalKeyCode::Digit0, ')');
    assert_eq!(ui.shell().zoom(), 1.0);
    let mut steps = Vec::new();
    for _ in 0..7 {
        ui.key_at("ctrl+shift", PhysicalKeyCode::Minus, '_');
        steps.push(ui.shell().zoom());
    }
    assert_eq!(steps, [0.9, 0.8, 0.75, 0.67, 0.5, 0.5, 0.5]);
    for _ in 0..12 {
        ui.key_at("ctrl+shift", PhysicalKeyCode::Equal, '+');
    }
    assert_eq!(ui.shell().zoom(), 2.0);
    test.stored(&mut ui, |s| s.zoom == Some(2.0));
    drop(ui);
    assert_eq!(test.open().shell().zoom(), 2.0);
    let file = test.home.dirs().config_dir.join("ui.toml");
    std::fs::write(file, "zoom = -1.0\n").unwrap();
    assert_eq!(test.open().shell().zoom(), 1.0);
}

fn ask(ui: &mut Ui) {
    ui.rt.update(|s, _| {
        let ask = Confirm {
            title: "Sure?".into(),
            text: "There is no way back.".into(),
            yes: "Do it".into(),
            danger: true,
        };
        s.confirm(ask, |s, _| s.get_mut::<Log>().0.push("yes"));
    });
    ui.frame(0.0);
    assert!(ui.shows("confirm-yes"));
}

#[test]
fn the_keyboard_answers_a_question() {
    covers!("shell-03", "shell-111", "shell-112", "shell-113");
    let test = Test::new();
    let mut ui = test.open();
    let said = |ui: &Ui| ui.shell().get::<Log>().0.len();
    for keys in [&["enter"][..], &["escape"], &["left", "right", "enter"]] {
        ask(&mut ui);
        for key in keys {
            ui.keys(key);
        }
        assert!(!ui.shell().dialog_open(), "{keys:?}");
        assert_eq!(said(&ui), 0, "{keys:?}");
        ui.frame(1.0);
    }
    for (n, key) in ["right", "tab", "up"].into_iter().enumerate() {
        ask(&mut ui);
        ui.keys("x");
        ui.keys("ctrl+n");
        ui.keys(key);
        ui.keys("enter");
        assert_eq!(said(&ui), n + 1, "{key}");
        ui.frame(1.0);
    }
}

#[test]
fn a_click_beside_a_question_cancels_it() {
    covers!("shell-111");
    let test = Test::new();
    let mut ui = test.open();
    ask(&mut ui);
    ui.frame(1.0);
    ui.click_at(10.0, 700.0);
    assert!(!ui.shell().dialog_open());
    assert!(ui.shell().get::<Log>().0.is_empty());
}

#[test]
fn quitting_always_asks_and_starts_with_cancel() {
    covers!("shell-36");
    let test = Test::new();
    let mut ui = test.open();
    ui.click_key("quit-button");
    assert!(ui.has("button", "Cancel") && ui.shows("quit-yes"));
    ui.keys("enter");
    assert!(!ui.shell().dialog_open());
    ui.frame(1.0);
    ui.rt.state.get_mut::<Log>().0.push("check");
    ui.keys("ctrl+q");
    assert!(ui.shows("feature-quit"));
    let heard = ui.heard();
    assert!(heard.iter().any(|e| matches!(e, Event::CloseDialogs)));
    ui.keys("escape");
    assert!(!ui.shell().dialog_open());
}

#[test]
fn the_buttons_of_a_question_stay_in_a_small_window() {
    covers!("shell-17", "shell-36");
    let test = Test::new();
    let mut ui = test.open();
    // A feature has something to say as well.
    ui.rt.state.get_mut::<Log>().0.push("check");
    for _ in 0..12 {
        ui.key_at("ctrl+shift", PhysicalKeyCode::Equal, '+');
    }
    assert_eq!(ui.shell().zoom(), 2.0);
    for (width, height) in [(500.0, 760.0), (500.0, 480.0), (360.0, 480.0)] {
        ui.resize(width, height);
        ui.keys("ctrl+q");
        ui.frame(1.0);
        ui.frame(1.0);
        let dialog = rect(&ui, "quit-dialog");
        for key in ["quit-no", "quit-yes"] {
            let look = ui.look(key);
            let hidden = look.rect.iter().zip(look.visible);
            let hidden = hidden.map(|(all, seen)| (all - seen).abs());
            assert!(hidden.sum::<f32>() < 1.0, "{key} in {width}×{height}");
            let [x, y, w, h] = look.rect;
            let right = dialog[0] + dialog[2];
            let bottom = dialog[1] + dialog[3];
            assert!(x > dialog[0] && x + w < right, "{key} in {width}×{height}");
            assert!(y > dialog[1] && y + h < bottom, "{key} in {width}×{height}");
        }
        ui.keys("escape");
        ui.frame(1.0);
        assert!(!ui.shell().dialog_open());
    }
    ui.keys("ctrl+q");
    ui.frame(1.0);
    ui.click_key("quit-yes");
    let mut closed = false;
    for _ in 0..1000 {
        closed |= ui.rt.take_shell_request() == Some(rune::Shell::Close);
        if closed {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        ui.frame(0.0);
    }
    assert!(closed, "the button works");
}

#[test]
fn a_message_goes_away_and_an_error_stays() {
    covers!("shell-180");
    let test = Test::new();
    let mut ui = test.open();
    ui.rt.update(|s, _| {
        s.toast(Toast {
            title: "Copied".into(),
            action: Some(("Undo".into(), |s, _| s.get_mut::<Log>().0.push("undo"))),
            ..Toast::default()
        });
        s.toast(Toast {
            kind: ToastKind::Error,
            title: "Broken".into(),
            ..Toast::default()
        });
    });
    ui.frame(0.0);
    assert!(ui.shows("toast-1") && ui.shows("toast-2"));
    for _ in 0..80 {
        ui.frame(0.1);
    }
    assert!(!ui.shows("toast-1") && ui.shows("toast-2"));
}

#[test]
fn the_action_of_a_message_closes_it() {
    let test = Test::new();
    let mut ui = test.open();
    ui.rt.update(|s, _| {
        s.toast(Toast {
            title: "Deleted".into(),
            action: Some(("Undo".into(), |s, _| s.get_mut::<Log>().0.push("undo"))),
            ..Toast::default()
        });
    });
    ui.frame(1.0);
    ui.click("button", "Undo");
    ui.frame(1.0);
    assert_eq!(ui.shell().get::<Log>().0, ["undo"]);
    assert!(!ui.shows("toast-1"));
}

#[test]
fn closing_a_message_gives_the_focus_back() {
    let test = Test::new();
    let mut ui = test.open();
    let fail_and_close = |ui: &mut Ui| {
        ui.rt.update(|s, _| s.fail("Could not sync", "137 times"));
        ui.frame(1.0);
        ui.click("button", "Close");
        ui.frame(1.0);
        assert!(!ui.says("Could not sync"));
    };
    ui.click_key("tab-links");
    fail_and_close(&mut ui);
    assert!(ui.look("tab-links").focused, "back where it was");

    ui.rt.update(|_, tx| tx.blur());
    fail_and_close(&mut ui);
    let focused = |ui: &Ui| ui.rt.elements().iter().any(|e| e.focused);
    assert!(!focused(&ui), "nothing had it");
}

#[test]
fn messages_leave_the_round_button_of_a_page_free() {
    let test = Test::new();
    let mut ui = test.open();
    ui.rt.update(|s, _| s.fail("Could not sync", "137 times"));
    ui.frame(1.0);
    let ([_, top, _, height], [_, y, _, h]) = (rect(&ui, "main"), rect(&ui, "toast-1"));
    // The button is 44 high and 16 from the bottom.
    assert!(y + h <= top + height - 60.0, "{y} {h}");
}

#[test]
fn it_is_said_when_the_open_page_disappears() {
    let test = Test::new();
    let mut ui = test.open();
    let delete = |ui: &mut Ui, id: &String| {
        cerbo_core::page::page_delete(&test.ctx(), id.clone()).unwrap();
        ui.rt.update(|s, _| s.reload_objects());
        ui.until_at_once("it is gone", |s| s.objects().entry(id).is_none());
    };
    delete(&mut ui, &test.ids[1]);
    assert!(!ui.shows("toast-1"), "another page is no news");
    ui.rt.update(|s, tx| s.doc_replace(0..0, "137", tx));
    delete(&mut ui, &test.ids[0]);
    assert!(ui.says("“Beta” is not in the vault any more"));
    assert!(ui.says("What you typed is still here."));
}

#[test]
fn the_size_of_the_window_is_stored_when_the_app_ends() {
    covers!("shell-121", "vault-103");
    let test = Test::new();
    let mut ui = test.open();
    ui.resize(1037.0, 737.0);
    ui.rt.request_quit(QuitReason::SessionEnd);
    let bounds = test.settings().window_bounds.unwrap();
    assert_eq!((bounds.width, bounds.height), (1037.0, 737.0));
    drop(ui);
    // A window that is this small is broken.
    let mut ui = test.open();
    ui.resize(137.0, 137.0);
    ui.rt.request_quit(QuitReason::SessionEnd);
    assert_eq!(test.settings().window_bounds.unwrap().width, 1037.0);
}

#[test]
fn escape_closes_the_innermost_and_the_focus_returns() {
    covers!("shell-05");
    let test = Test::new();
    let mut ui = test.open();
    ui.click_key("tab-links");
    assert!(ui.look("tab-links").focused);
    ui.click("button", "More actions");
    assert!(ui.shows("action-app.quit"));
    ui.keys("ctrl+q");
    ui.frame(1.0);
    assert!(!ui.shows("action-app.quit"), "one thing at a time");
    assert!(ui.shows("quit-no"));
    ui.keys("escape");
    ui.frame(1.0);
    assert!(!ui.shell().dialog_open());

    ui.click_key("tab-links");
    ask(&mut ui);
    assert!(!ui.look("tab-links").focused);
    ui.keys("escape");
    ui.frame(1.0);
    assert!(ui.look("tab-links").focused, "back where it was");
}

#[test]
fn unsaved_text_puts_a_dot_on_the_menu() {
    let test = Test::new();
    let mut ui = test.open();
    assert!(!ui.shows("save-dot"));
    ui.rt.update(|s, tx| s.doc_replace(0..0, "137", tx));
    ui.frame(0.0);
    assert!(ui.shows("save-dot"));
    assert!(ui.has("button", "More actions (unsaved changes)"));
    ui.until("the page is saved", |s| !s.is_saving());
    ui.frame(1.0);
    assert!(!ui.shows("save-dot"));
}

#[test]
fn settings_change_at_once_and_failures_are_told() {
    let test = Test::new();
    let mut ui = test.open();
    let file = test.home.dirs().config_dir.join("ui.toml");
    ui.rt
        .update(|s, _| s.change_settings(|s| s.font_size = Some(13)));
    assert_eq!(ui.shell().settings().font_size, Some(13));
    test.stored(&mut ui, |s| s.font_size == Some(13));
    std::fs::write(file, "theme = [").unwrap();
    ui.rt
        .update(|s, _| s.change_settings(|s| s.font_size = Some(14)));
    ui.until_at_once("the person is told", |s| s.settings().font_size == Some(14));
    ui.until_said("Could not save the settings");
}

#[test]
fn the_defaults_of_the_services_work() {
    let test = Test::new();
    let mut ui = test.open();
    ui.rt.update(|s: &mut Shell, tx| {
        use cerbruno_shell::{SignInAnswer, SignInAsk, SignInPurpose, SignInQuestion};
        let ask = SignInAsk {
            purpose: SignInPurpose::Sync,
            question: SignInQuestion::Passphrase {
                key_file: "key".into(),
                wrong: false,
            },
        };
        let sign_in = s.services().sign_in;
        let done = |s: &mut Shell, answer, _: &mut rune::Tx| {
            assert_eq!(answer, SignInAnswer::Cancelled);
            s.get_mut::<Log>().0.push("cancelled");
        };
        sign_in(s, ask, Box::new(done), tx);
    });
    assert_eq!(ui.shell().get::<Log>().0, ["cancelled"]);
}
