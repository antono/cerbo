//! What stands where in a wide, a medium and a narrow window, and the tabs of
//! the right panel.

mod common;

use cerbruno_shell::{Side, Width};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::{AgentLinked, go_to, hits, open_page, search, settings, tab_key, until_open, write};

struct Test {
    home: TestHome,
    vault: TestVault,
    plan: String,
}

impl Test {
    fn new() -> Test {
        let home = TestHome::new();
        let vault = home.vault("notes");
        let plan = vault.page("Plan", "a plan");
        Test { home, vault, plan }
    }

    fn open(&self, width: f32) -> Ui {
        let mut ui = open_page(&self.home, &self.vault, &self.plan);
        resize(&mut ui, width);
        ui
    }
}

fn resize(ui: &mut Ui, width: f32) {
    ui.resize(width, 700.0);
    ui.frame(0.0);
}

fn rect(ui: &Ui, key: &str) -> [f32; 4] {
    ui.look(key).rect
}

fn width_of(ui: &Ui, key: &str) -> f32 {
    rect(ui, key)[2]
}

/// Drag a border sideways.
fn drag(ui: &mut Ui, key: &str, by: f32) {
    let [x, y, w, h] = rect(ui, key);
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    ui.drag_at((x, y), (x + by, y));
}

#[test]
fn a_wide_window_has_both_panels_beside_the_page() {
    covers!("shell-48");
    let test = Test::new();
    let mut ui = test.open(1400.0);
    // With the line beside it.
    assert_eq!(
        width_of(&ui, "sidebar") + width_of(&ui, "resize-tree"),
        260.0
    );
    assert_eq!(
        width_of(&ui, "right-panel") + width_of(&ui, "resize-right"),
        280.0
    );
    let [tree, main, right] = ["sidebar", "main", "right-panel"].map(|k| rect(&ui, k));
    assert!(tree[0] + tree[2] <= main[0] && main[0] + main[2] <= right[0]);
    // Four points beside the line are enough to hit it.
    let line = rect(&ui, "resize-tree")[0];
    for (x, width) in [(-4.5, 259.0), (5.5, 259.0), (-3.5, 296.0)] {
        ui.drag_at((line + x, 300.0), (line + x + 37.0, 300.0));
        assert_eq!(width_of(&ui, "sidebar"), width, "{x}");
    }
    let line = rect(&ui, "resize-tree")[0];
    ui.drag_at((line + 4.5, 300.0), (line + 41.5, 300.0));
    assert_eq!(width_of(&ui, "sidebar"), 333.0);
    for (by, width) in [(900.0, 600.0), (-900.0, 200.0)] {
        drag(&mut ui, "resize-tree", by);
        assert_eq!(width_of(&ui, "sidebar") + 1.0, width);
    }
    // Half of the window where that is more than 600.
    for (window, by, width) in [(1400.0, -900.0, 700.0), (1400.0, 900.0, 250.0)] {
        resize(&mut ui, window);
        drag(&mut ui, "resize-right", by);
        assert_eq!(width_of(&ui, "right-panel") + 1.0, width);
    }
    // Only the width of the tree is remembered.
    drag(&mut ui, "resize-tree", 137.0);
    drag(&mut ui, "resize-right", -37.0);
    assert_eq!(width_of(&ui, "right-panel") + 1.0, 287.0);
    ui.until_at_once("the width is stored", |_| {
        settings(&test.home).sidebar_width == Some(337)
    });
    drop(ui);
    let ui = test.open(1400.0);
    assert_eq!(width_of(&ui, "sidebar") + 1.0, 337.0);
    assert_eq!(width_of(&ui, "right-panel") + 1.0, 280.0);
}

#[test]
fn a_border_under_the_pointer_is_thicker() {
    covers!("shell-48");
    let test = Test::new();
    let mut ui = test.open(1400.0);
    for (line, thick) in [
        ("resize-tree", "resize-tree-thick"),
        ("resize-right", "resize-right-thick"),
    ] {
        let ink = |ui: &Ui| ui.look(thick).effective_fill.map_or(0.0, |fill| fill.a);
        let [x, y, w, h] = rect(&ui, line);
        assert_eq!((w, width_of(&ui, thick)), (1.0, 2.0));
        assert_eq!(ink(&ui), 0.0);
        ui.rt.pointer_move(x + 0.5, y + h / 2.0);
        ui.frame(1.0);
        ui.frame(1.0);
        assert!(ink(&ui) > 0.9, "{line}");
        assert_eq!(rect(&ui, line), [x, y, w, h], "nothing moves");
        ui.rt.pointer_move(700.0, 300.0);
        ui.frame(1.0);
        ui.frame(1.0);
        assert!(ink(&ui) < 0.1, "{line}");
    }
}

#[test]
fn the_page_keeps_its_width() {
    covers!("shell-49");
    let test = Test::new();
    let mut ui = test.open(1600.0);
    drag(&mut ui, "resize-tree", 240.0);
    drag(&mut ui, "resize-right", -320.0);
    assert_eq!(width_of(&ui, "sidebar") + 1.0, 500.0);
    assert_eq!(width_of(&ui, "right-panel") + 1.0, 600.0);
    let mut widths = Vec::new();
    for window in [1500.0, 1460.0, 1300.0, 1110.0, 1050.0, 1000.0, 860.0, 700.0] {
        resize(&mut ui, window);
        assert!(width_of(&ui, "main") >= 360.0, "{window}");
        let right = ui
            .shows("right-panel")
            .then(|| width_of(&ui, "right-panel") + 1.0);
        widths.push((width_of(&ui, "sidebar") + 1.0, right.unwrap_or(0.0)));
    }
    let expected = [
        (500.0, 600.0),
        (500.0, 600.0),
        (500.0, 440.0),
        // The right panel is as narrow as it gets.
        (500.0, 250.0),
        (440.0, 250.0),
        (390.0, 250.0),
        (500.0, 0.0),
        (340.0, 0.0),
    ];
    assert_eq!(widths, expected);
    // With more room they are what they were.
    resize(&mut ui, 1600.0);
    assert_eq!(width_of(&ui, "sidebar") + 1.0, 500.0);
    assert_eq!(width_of(&ui, "right-panel") + 1.0, 600.0);
}

#[test]
fn the_layout_follows_the_width_of_the_window() {
    covers!("shell-50");
    let test = Test::new();
    let mut ui = test.open(1000.0);
    for (width, class, tree, right) in [
        (1000.0, Width::Wide, true, true),
        (999.0, Width::Medium, true, false),
        (700.0, Width::Medium, true, false),
        (699.0, Width::Narrow, false, false),
        (360.0, Width::Narrow, false, false),
        (700.0, Width::Medium, true, false),
        (1000.0, Width::Wide, true, true),
    ] {
        resize(&mut ui, width);
        assert_eq!(ui.shell().width(), class, "{width}");
        assert_eq!(
            (ui.shows("sidebar"), ui.shows("right-panel")),
            (tree, right),
            "{width}"
        );
    }
}

#[test]
fn in_a_medium_window_the_right_panel_floats_over_the_page() {
    covers!("shell-51");
    let test = Test::new();
    let mut ui = test.open(800.0);
    let before = rect(&ui, "main");
    assert!(ui.shows("sidebar") && !ui.shows("right-panel"));
    ui.click_key("toggle-right");
    ui.frame(1.0);
    assert_eq!(rect(&ui, "main"), before);
    let [x, y, w, h] = rect(&ui, "right-panel");
    assert_eq!((x, w, y + h), (520.0, 280.0, 700.0));
    assert!(ui.shows("sidebar"));
    // The page can be read beside it: nothing is dimmed.
    assert_eq!(ui.look("floating").fill.a, 0.0);
    assert!(ui.shows("tabs") && ui.has("region", "Backlinks"));
}

#[test]
fn in_a_narrow_window_only_the_page_is_docked() {
    covers!("shell-52");
    let test = Test::new();
    let other = test.vault.page("Other", "another");
    let mut ui = test.open(400.0);
    assert_eq!(width_of(&ui, "main"), 400.0);
    ui.click_key("toggle-tree");
    ui.frame(1.0);
    let [x, _, w, _] = rect(&ui, "sidebar");
    assert_eq!((x, w), (0.0, 280.0));
    assert_eq!(width_of(&ui, "main"), 400.0);
    // The vault and New are above the tree.
    let top = |key: &str| rect(&ui, key)[1];
    let new = ui
        .rt
        .elements()
        .into_iter()
        .find(|e| e.label.as_deref() == Some("New"));
    let first = top(&format!("around-row-{other}"));
    assert!(top("vault-button") < first && new.unwrap().rect[1] < first);
    ui.click("button", "New");
    ui.click("menuitem", "New note");
    assert_eq!(ui.shell().get::<common::Ran>().0, ["page.new"]);
    ui.frame(1.0);
    // Choosing a page closes it.
    assert!(ui.shows("sidebar"));
    ui.click_key(&format!("around-row-{other}"));
    until_open(&mut ui, &other);
    ui.frame(1.0);
    assert!(!ui.shows("sidebar"));

    ui.click("button", "More actions");
    ui.click_key("action-panel.right");
    ui.frame(1.0);
    assert_eq!(rect(&ui, "right-panel"), [0.0, 280.0, 400.0, 420.0]);
    let backdrop = ui.look("floating").fill;
    assert!(backdrop.a > 0.0, "it dims what is behind");
    for tab in ["attachments", "links", "outline", "agent", "history"] {
        assert!(ui.shows(&format!("tab-{tab}")), "{tab}");
    }
    ui.click_key("tab-outline");
    assert!(ui.shows("around-outline"));
}

#[test]
fn the_bar_of_a_narrow_window_has_only_what_is_needed() {
    covers!("shell-53");
    let test = Test::new();
    let other = test.vault.page("Other", "another");
    let mut ui = test.open(400.0);
    for gone in ["vault-button", "nav-forward", "toggle-right"] {
        assert!(!ui.shows(gone), "{gone}");
    }
    assert!(!ui.has("button", "New"));
    let left = |name: &str| {
        let all = ui.rt.elements().into_iter();
        let mut buttons = all.filter(|e| e.role == "button");
        let one = buttons.find(|e| e.label.as_deref() == Some(name));
        one.unwrap_or_else(|| panic!("{name}")).rect[0]
    };
    let more = left("More actions");
    let order = [
        left("Page tree"),
        left("Go back"),
        left("Search pages"),
        rect(&ui, "around-git")[0],
        more,
        left("Quit Cerbo"),
    ];
    assert!(order.is_sorted(), "{order:?}");
    assert!(left("Quit Cerbo") + width_of(&ui, "quit-button") <= 400.0);

    let first = |ui: &mut Ui| {
        ui.click("button", "More actions");
        let all = ui.rt.elements().into_iter();
        let items = all.filter(|e| e.role == "menuitem" && !e.exiting);
        let names: Vec<_> = items.filter_map(|e| e.label).take(2).collect();
        ui.keys("escape");
        ui.frame(1.0);
        names
    };
    // Going forward is offered when there is a step.
    assert_eq!(first(&mut ui)[0], "Show right panel");
    go_to(&mut ui, &other);
    ui.click_key("nav-back");
    until_open(&mut ui, &test.plan);
    assert_eq!(first(&mut ui), ["Go forward", "Show right panel"]);
    ui.click("button", "More actions");
    ui.click("menuitem", "Go forward");
    until_open(&mut ui, &other);
}

#[test]
fn an_overlay_closes_in_every_way_and_there_is_one_at_a_time() {
    covers!("shell-54");
    let test = Test::new();
    for (width, side, key) in [
        (400.0, Side::Tree, "sidebar"),
        (400.0, Side::Right, "right-panel"),
        (800.0, Side::Right, "right-panel"),
    ] {
        let mut ui = test.open(width);
        let show = |ui: &mut Ui| {
            match (side, width) {
                (Side::Tree, _) => ui.click_key("toggle-tree"),
                (Side::Right, 400.0) => {
                    ui.click("button", "More actions");
                    ui.click_key("action-panel.right");
                }
                _ => ui.click_key("toggle-right"),
            }
            ui.frame(1.0);
        };
        let is_open = |ui: &mut Ui| {
            ui.frame(1.0);
            ui.shows(key)
        };
        show(&mut ui);
        assert!(is_open(&mut ui), "{key} {width}");
        ui.keys("escape");
        assert!(!is_open(&mut ui), "{key} {width}: escape");
        // A click beside it goes nowhere else: the page does not get it.
        show(&mut ui);
        let beside = match side {
            Side::Tree => (390.0, 300.0),
            Side::Right => (width / 2.0, 60.0),
        };
        ui.click_at(beside.0, beside.1);
        assert!(!is_open(&mut ui), "{key} {width}: beside");
        assert!(!ui.look("around-text").focused, "{key} {width}");
        // Its shortcut, which works for every size.
        show(&mut ui);
        match side {
            Side::Tree => ui.click_key("toggle-tree"),
            Side::Right => tab_key(&mut ui, 2),
        }
        assert!(!is_open(&mut ui), "{key} {width}: its own toggle");
    }
    let mut ui = test.open(800.0);
    ui.click_key("toggle-right");
    ui.frame(1.0);
    ui.click_key("toggle-right");
    ui.frame(1.0);
    assert!(!ui.shows("right-panel"));

    // One takes the place of the other.
    resize(&mut ui, 400.0);
    ui.click_key("toggle-tree");
    ui.frame(1.0);
    tab_key(&mut ui, 4);
    ui.frame(1.0);
    assert!(!ui.shows("sidebar") && ui.shows("around-agent"));
    ui.key_at("ctrl", rune::PhysicalKeyCode::Backslash, '\\');
    ui.frame(1.0);
    assert!(ui.shows("sidebar") && !ui.shows("right-panel"));
}

#[test]
fn an_overlay_changes_nothing_for_the_wide_window() {
    covers!("shell-55");
    let test = Test::new();
    let mut ui = test.open(1100.0);
    ui.click_key("toggle-right");
    ui.click_key("toggle-tree");
    let hidden = |s: &cerbo_core::ui_settings::UiSettings| {
        (s.left_sidebar_visible, s.right_sidebar_visible) == (Some(false), Some(false))
    };
    ui.until_at_once("both are hidden", |_| hidden(&settings(&test.home)));
    resize(&mut ui, 400.0);
    ui.click_key("toggle-tree");
    ui.frame(1.0);
    assert!(ui.shows("sidebar"));
    ui.keys("escape");
    ui.frame(1.0);
    ui.click("button", "More actions");
    ui.click_key("action-panel.right");
    ui.frame(1.0);
    assert!(ui.shows("right-panel"));
    // Growing closes what floats.
    resize(&mut ui, 1100.0);
    assert!(!ui.shows("sidebar") && !ui.shows("right-panel"));
    assert!(hidden(&settings(&test.home)));
    // And the other way round.
    ui.click_key("toggle-right");
    ui.click_key("toggle-tree");
    resize(&mut ui, 400.0);
    ui.click_key("toggle-tree");
    ui.click_key("toggle-tree");
    ui.frame(1.0);
    resize(&mut ui, 1100.0);
    assert!(ui.shows("sidebar") && ui.shows("right-panel"));
}

#[test]
fn the_keys_and_commands_of_the_tabs() {
    covers!("shell-89");
    let test = Test::new();
    let mut ui = test.open(1100.0);
    ui.click_key("toggle-right");
    assert_eq!(ui.shell().tab(), None);
    let tabs = ["attachments", "links", "outline", "agent", "history"];
    for (i, tab) in tabs.into_iter().enumerate() {
        tab_key(&mut ui, i + 1);
        assert_eq!(ui.shell().tab(), Some(tab), "a hidden panel opens on it");
        let other = (i + 1) % 5;
        tab_key(&mut ui, other + 1);
        assert_eq!(ui.shell().tab(), Some(tabs[other]), "another is selected");
        tab_key(&mut ui, other + 1);
        assert!(!ui.shows("right-panel"), "the selected one hides the panel");
    }
    // Also while a text is being written.
    ui.click_key("around-text");
    tab_key(&mut ui, 3);
    assert!(ui.shows("around-outline"));
    let titles = ["Attachments", "Links", "Outline", "Agent", "History"];
    let names = titles.map(|t| format!("Show {t}"));
    search(&mut ui, ">show ");
    let listed = hits(&ui);
    assert!(names.iter().all(|n| listed.contains(n)), "{listed:?}");
    write(&mut ui, "agent");
    ui.keys("enter");
    ui.frame(1.0);
    assert_eq!(ui.shell().tab(), Some("agent"));
}

#[test]
fn the_badges_of_the_tabs() {
    covers!("shell-91");
    let test = Test::new();
    let mut ui = test.open(1100.0);
    let mark = |ui: &Ui| common::texts_in(ui, "tab-attachments");
    assert!(ui.has("tab", "Attachments") && mark(&ui).is_empty());
    for (count, drawn) in [(1, "1"), (99, "99"), (100, "99+"), (137, "99+")] {
        ui.rt.update(|s, _| s.facts_mut().attachments = count);
        ui.frame(0.0);
        assert!(ui.has("tab", &format!("Attachments, {count} attachments")));
        assert_eq!(mark(&ui), [drawn]);
    }

    let dot = |ui: &Ui, state: &str| {
        assert!(ui.has("tab", &format!("Agent, Agent {state}")), "{state}");
        ui.look("tab-agent-dot")
    };
    let off = dot(&ui, "not connected");
    assert_eq!(off.fill, ui.look("right-panel").fill, "it is hollow");
    assert!(off.border_color.is_some());

    ui.rt.update(|s, _| s.insert(AgentLinked(true)));
    ui.frame(0.0);
    let linked = dot(&ui, "connected");
    assert!(linked.fill != off.fill && linked.border_color.is_none());
    assert!(linked.loop_phase.is_none());

    ui.rt.update(|s, _| s.facts_mut().agent.working = 1);
    ui.frame(0.0);
    let working = dot(&ui, "working");
    assert_eq!(working.fill, linked.fill);
    assert!(working.loop_phase.is_some(), "it pulses");

    // How strong the dot is drawn, over one of its pulses.
    let strength = |ui: &mut Ui| {
        [0.0; 6].map(|_: f32| {
            ui.frame(0.2);
            ui.look("tab-agent-dot").opacity
        })
    };
    let moving = strength(&mut ui);
    assert!(moving.iter().any(|o| *o < 0.9), "{moving:?}");

    // The question comes first: the agent waits for it.
    ui.rt.update(|s, _| s.facts_mut().agent.approvals = 1);
    ui.frame(0.0);
    let waiting = dot(&ui, "waiting for approval");
    assert!(waiting.fill != linked.fill && waiting.fill != off.fill);
    // The pulse fades out for a moment.
    ui.frame(1.0);
    let still = strength(&mut ui);
    assert!(still.iter().all(|o| *o > 0.99), "{still:?}");
}
