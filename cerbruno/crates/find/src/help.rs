//! The window with all keyboard shortcuts.

use cerbruno_shell::{Shell, widgets};
use rune::{Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, text};
use rune_kit::Kit;

use crate::search::keycap;
use crate::window;

/// What the help says about an action: its name in the registry is made for a
/// menu, where the state of things is known.
const ACTIONS: &[(&str, &str)] = &[
    ("search.pages", "Open page search"),
    ("search.commands", "Search commands (command mode)"),
    ("page.new", "Create new note"),
    ("page.mode", "Switch between edit and preview"),
    ("panel.left", "Show or hide the page tree"),
    ("panel.right", "Show or hide the right panel"),
    (
        "panel.right.attachments",
        "Show Attachments (hide the right panel if already shown)",
    ),
    (
        "panel.right.links",
        "Show Links (hide the right panel if already shown)",
    ),
    (
        "panel.right.outline",
        "Show Outline (hide the right panel if already shown)",
    ),
    (
        "panel.right.agent",
        "Show Agent (hide the right panel if already shown)",
    ),
    (
        "panel.right.history",
        "Show History (hide the right panel if already shown)",
    ),
    ("theme.toggle", "Toggle light/dark theme"),
    ("view.zoomIn", "Enlarge the interface (up to 200%)"),
    ("view.zoomOut", "Shrink the interface (down to 50%)"),
    ("view.zoomReset", "Reset the interface zoom to 100%"),
    ("vault.switch", "Open vault selector"),
    ("vault.add", "Add vault"),
    ("sparql.console", "SPARQL console"),
    ("app.quit", "Quit application"),
    ("help.shortcuts", "Show this help"),
];
const NAVIGATION: &[(&str, &str)] = &[
    ("nav.back", "Go back in history"),
    ("nav.forward", "Go forward in history"),
    ("nav.next", "Next page (Vim-style)"),
    ("nav.prev", "Previous page (Vim-style)"),
];
const PAGE: &[(&str, &str)] = &[
    ("page.rename", "Rename current note"),
    ("page.move", "Move current note to a folder"),
    ("page.delete", "Delete current note"),
];

/// Keys that belong to a view and not to an action. `|` stands between keys
/// that do the same.
const TREE: &[(&str, &str)] = &[
    ("j|↓", "Next row"),
    ("k|↑", "Previous row"),
    ("h|←", "Collapse folder, or go to its parent"),
    ("l|→", "Expand folder, or step into it"),
    ("Enter", "Open object / toggle folder"),
    ("Alt+↑", "Move row up (also Alt k)"),
    ("Alt+↓", "Move row down (also Alt j)"),
    ("m", "Move object / rename folder"),
    ("r", "Rename object or folder"),
    ("Del|Backspace", "Delete object (in a view: remove the row)"),
];
const PREVIEW: &[(&str, &str)] = &[
    ("j|↓", "Scroll down"),
    ("k|↑", "Scroll up"),
    ("i", "Start writing (also Ctrl I, or a double click)"),
];
const WRITE: &[(&str, &str)] = &[
    ("Ctrl+B", "Bold"),
    ("Ctrl+I", "Italic"),
    ("Esc", "Back to preview"),
];

type Line = (String, &'static str);

struct Group {
    title: &'static str,
    lines: Vec<Line>,
}

fn groups(s: &Shell) -> Vec<Group> {
    // The keys an action really has.
    let registry = |known: &[(&'static str, &'static str)]| -> Vec<Line> {
        let line = |(id, what): &(&'static str, &'static str)| {
            let action = s.actions().find(|a| a.id == *id)?;
            Some((action.keys.first()?.label(), *what))
        };
        known.iter().filter_map(line).collect()
    };
    let fixed = |known: &[(&'static str, &'static str)]| -> Vec<Line> {
        let line = |(keys, what): &(&'static str, &'static str)| ((*keys).to_owned(), *what);
        known.iter().map(line).collect()
    };
    let both = |mut a: Vec<Line>, b| {
        a.extend(b);
        a
    };
    vec![
        Group {
            title: "App actions",
            lines: both(
                registry(ACTIONS),
                fixed(&[("Esc", "Close active dialog or modal")]),
            ),
        },
        Group {
            title: "Navigation",
            lines: both(
                registry(NAVIGATION),
                fixed(&[("Tab", "Cycle pages in sidebar")]),
            ),
        },
        Group {
            title: "Sidebar tree",
            lines: fixed(TREE),
        },
        Group {
            title: "Preview mode",
            lines: both(fixed(PREVIEW), registry(PAGE)),
        },
        Group {
            title: "Write mode",
            lines: fixed(WRITE),
        },
    ]
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>, k: &Kit, layer: &mut Vec<El>) {
    let (w, h) = widgets::room(cx);
    let width = 1350_f32.min(w - 24.0);
    let mut groups = groups(s).into_iter().map(|g| group(g, k));
    let column = || col().w(0.0).grow(1.0).min_w(0.0).gap(24.0);
    // The first group is about as long as all the others.
    let columns = if w >= 720.0 {
        row()
            .items_start()
            .gap(40.0)
            .child(column().children(groups.next()))
            .child(column().children(groups))
    } else {
        col().gap(24.0).children(groups)
    };
    let closing = row()
        .w_full()
        .center()
        .gap(6.0)
        .child(quiet("Press", k))
        .child(keycap("Esc", k))
        .child(quiet("to close", k));
    let dialog = widgets::dialog("find-help", "Keyboard Shortcuts")
        .width(width)
        .body_padded(false)
        .click_outside(true)
        .child(
            col()
                .key("find-help-list")
                .w_full()
                .max_h((h * 0.6).round())
                .padding(20.0)
                .scroll(ScrollSpec::default())
                .child(columns.w_full()),
        );
    let dialog = match k.touch_controls() {
        true => dialog,
        false => dialog.footer(closing),
    };
    dialog
        .on_close_tx(|s: &mut Shell, _: &mut Tx| window::close(s))
        .build(k, layer);
}

fn quiet(words: &'static str, k: &Kit) -> El {
    text(words).font(k.ty.small).color(k.c.text_muted)
}

fn group(group: Group, k: &Kit) -> El {
    col()
        .role("region")
        .label(group.title)
        .w_full()
        .gap(2.0)
        .child(
            text(group.title)
                .role("heading")
                .font(TextStyle::new(14.0, 600.0).lh(24.0))
                .color(k.c.text_base),
        )
        .children(group.lines.into_iter().map(|(keys, what)| {
            row()
                .role("listitem")
                .label(format!("{what}: {}", keys.replace('|', " or ")))
                .w_full()
                .min_h(28.0)
                .gap(12.0)
                .center_y()
                .child(
                    text(what)
                        .font(k.ty.ui)
                        .color(k.c.text_muted)
                        .wrap()
                        .w(0.0)
                        .grow(1.0),
                )
                .child(caps(&keys, k))
        }))
}

/// The keys as they look on the keyboard.
fn caps(keys: &str, k: &Kit) -> El {
    let (parts, between) = if keys.contains('|') {
        (keys.split('|'), "or")
    } else {
        (keys.split('+'), "+")
    };
    let mut caps = row().gap(4.0).center_y();
    for (i, part) in parts.enumerate() {
        if i > 0 {
            caps = caps.child(quiet(between, k));
        }
        caps = caps.child(keycap(part, k));
    }
    el().child(caps)
}
