//! The commands of the window itself.

use rune::{ChordKey, PhysicalKeyCode};

use crate::layout::{self, Side};
use crate::{Act, Action, Chord, Shell, ToolbarSpot, icons};

pub(crate) static ACTIONS: &[Action] = &[
    TREE,
    RIGHT,
    tab(
        "panel.right.attachments",
        |_| "Show Attachments".into(),
        &[Chord::ctrl_alt_place(PhysicalKeyCode::Digit1)],
        |s| has_tab(s, "attachments"),
        |s, _| s.toggle_tab("attachments"),
    ),
    tab(
        "panel.right.links",
        |_| "Show Links".into(),
        &[Chord::ctrl_alt_place(PhysicalKeyCode::Digit2)],
        |s| has_tab(s, "links"),
        |s, _| s.toggle_tab("links"),
    ),
    tab(
        "panel.right.outline",
        |_| "Show Outline".into(),
        &[Chord::ctrl_alt_place(PhysicalKeyCode::Digit3)],
        |s| has_tab(s, "outline"),
        |s, _| s.toggle_tab("outline"),
    ),
    tab(
        "panel.right.agent",
        |_| "Show Agent".into(),
        &[Chord::ctrl_alt_place(PhysicalKeyCode::Digit4)],
        |s| has_tab(s, "agent"),
        |s, _| s.toggle_tab("agent"),
    ),
    tab(
        "panel.right.history",
        |_| "Show History".into(),
        &[Chord::ctrl_alt_place(PhysicalKeyCode::Digit5)],
        |s| has_tab(s, "history"),
        |s, _| s.toggle_tab("history"),
    ),
    BACK,
    FORWARD,
    Action {
        id: "theme.toggle",
        label: |s| {
            if s.is_dark() {
                "Light theme"
            } else {
                "Dark theme"
            }
            .into()
        },
        icon: &icons::MOON,
        // Like the label, it stands for the theme one gets.
        icon_now: Some(|s| {
            if s.is_dark() {
                &icons::SUN
            } else {
                &icons::MOON
            }
        }),
        synonyms: &["theme", "dark", "light", "appearance", "color"],
        keys: &[Chord::ctrl('t')],
        over_dialogs: true,
        place: Some(ToolbarSpot::MoreMenu(20)),
        run: |s, _| s.toggle_theme(),
        ..Action::EMPTY
    },
    Action {
        id: "view.zoomIn",
        label: |s| format!("Zoom in ({}%)", percent(s.zoom())),
        icon: &icons::ZOOM_IN,
        synonyms: &[
            "zoom",
            "scale",
            "bigger",
            "enlarge",
            "larger",
            "interface size",
        ],
        keys: &[Chord::ctrl_shift_place(PhysicalKeyCode::Equal)],
        over_dialogs: true,
        place: Some(ToolbarSpot::MoreMenu(30)),
        run: |s, _| s.set_zoom(layout::zoomed_in(s.zoom())),
        ..Action::EMPTY
    },
    Action {
        id: "view.zoomOut",
        label: |s| format!("Zoom out ({}%)", percent(s.zoom())),
        icon: &icons::ZOOM_OUT,
        synonyms: &["zoom", "scale", "smaller", "shrink", "interface size"],
        keys: &[Chord::ctrl_shift_place(PhysicalKeyCode::Minus)],
        over_dialogs: true,
        place: Some(ToolbarSpot::MoreMenu(31)),
        run: |s, _| s.set_zoom(layout::zoomed_out(s.zoom())),
        ..Action::EMPTY
    },
    Action {
        id: "view.zoomReset",
        label: |_| "Reset zoom (100%)".into(),
        icon: &icons::ROTATE_CCW,
        synonyms: &["zoom", "scale", "actual size", "default size", "100%"],
        keys: &[Chord::ctrl_shift_place(PhysicalKeyCode::Digit0)],
        over_dialogs: true,
        place: Some(ToolbarSpot::MoreMenu(32)),
        run: |s, _| s.set_zoom(1.0),
        ..Action::EMPTY
    },
    QUIT,
];

pub(crate) const TREE: Action = Action {
    id: "panel.left",
    label: |s| shown(s, Side::Tree, "page tree"),
    icon: &icons::PANEL_LEFT,
    synonyms: &["page tree", "sidebar", "left panel", "toggle"],
    keys: &[Chord::ctrl_place(PhysicalKeyCode::Backslash)],
    run: |s, _| s.show_panel(Side::Tree, !s.panel_shown(Side::Tree)),
    ..Action::EMPTY
};

pub(crate) const RIGHT: Action = Action {
    id: "panel.right",
    label: |s| shown(s, Side::Right, "right panel"),
    icon: &icons::PANEL_RIGHT,
    synonyms: &[
        "right panel",
        "backlinks",
        "similar",
        "attachments",
        "files",
        "toggle",
    ],
    keys: &[Chord::ctrl_shift_place(PhysicalKeyCode::Backslash)],
    when: |s| !s.tabs().is_empty(),
    run: |s, _| s.show_panel(Side::Right, !s.panel_shown(Side::Right)),
    ..Action::EMPTY
};

pub(crate) const BACK: Action = Action {
    id: "nav.back",
    label: |_| "Go back".into(),
    icon: &icons::ARROW_LEFT,
    synonyms: &["history", "previous"],
    keys: &[Chord::alt(ChordKey::Left)],
    when: Shell::can_go_back,
    outside_text: true,
    run: Shell::go_back,
    ..Action::EMPTY
};

pub(crate) const FORWARD: Action = Action {
    id: "nav.forward",
    label: |_| "Go forward".into(),
    icon: &icons::ARROW_RIGHT,
    synonyms: &["history", "next"],
    keys: &[Chord::alt(ChordKey::Right)],
    when: Shell::can_go_forward,
    outside_text: true,
    run: Shell::go_forward,
    ..Action::EMPTY
};

pub(crate) const QUIT: Action = Action {
    id: "app.quit",
    label: |_| "Quit".into(),
    icon: &icons::LOG_OUT,
    synonyms: &["exit", "close", "quit cerbo"],
    keys: &[Chord::ctrl('q')],
    when: |s| !s.is_mobile(),
    place: Some(ToolbarSpot::MoreMenu(100)),
    run: Shell::ask_quit,
    ..Action::EMPTY
};

const fn tab(
    id: &'static str,
    label: fn(&Shell) -> String,
    keys: &'static [Chord],
    when: fn(&Shell) -> bool,
    run: Act,
) -> Action {
    Action {
        id,
        label,
        icon: &icons::PANEL_RIGHT,
        synonyms: &["right panel", "tab"],
        keys,
        when,
        run,
        ..Action::EMPTY
    }
}

fn has_tab(s: &Shell, id: &str) -> bool {
    s.tabs().iter().any(|t| t.id == id)
}

fn shown(s: &Shell, side: Side, name: &str) -> String {
    let verb = if s.panel_shown(side) { "Hide" } else { "Show" };
    format!("{verb} {name}")
}

fn percent(zoom: f64) -> f64 {
    (zoom * 100.0).round()
}
