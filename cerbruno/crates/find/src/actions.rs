//! The commands of this crate.

use cerbruno_shell::{Action, Chord, Shell, ToolbarSpot, icons};
use rune::{ChordKey, Tx};

use crate::window::{self, Window};
use crate::{about, console, search};

pub static ACTIONS: &[Action] = &[
    Action {
        id: "search.pages",
        label: |_| "Search pages".into(),
        icon: &icons::SEARCH,
        synonyms: &["find", "open page", "go to"],
        keys: &[Chord::ctrl('p')],
        place: Some(ToolbarSpot::End(10)),
        run: |s, tx| toggle(s, Window::Search, |s, tx| search::show(s, "", tx), tx),
        ..Action::EMPTY
    },
    Action {
        id: "search.commands",
        label: |_| "Show all commands".into(),
        icon: &icons::COMMAND,
        synonyms: &["command palette"],
        keys: &[Chord::ctrl_shift('p')],
        over_dialogs: true,
        // Listed here it would only open itself.
        hidden: true,
        place: Some(ToolbarSpot::MoreMenu(10)),
        run: |s, tx| toggle(s, Window::Search, |s, tx| search::show(s, ">", tx), tx),
        ..Action::EMPTY
    },
    Action {
        id: "search.clearHistory",
        label: |_| "Clear search history".into(),
        icon: &icons::HISTORY,
        synonyms: &["forget recent", "recent pages"],
        when: |s| s.vault().is_some(),
        run: search::forget,
        ..Action::EMPTY
    },
    Action {
        id: "sparql.console",
        label: |_| "SPARQL console".into(),
        icon: &icons::DATABASE,
        synonyms: &["query", "graph", "rdf"],
        keys: &[Chord::ctrl_shift('e')],
        over_dialogs: true,
        place: Some(ToolbarSpot::MoreMenu(40)),
        run: |s, tx| toggle(s, Window::Console, console::show, tx),
        ..Action::EMPTY
    },
    Action {
        id: "help.shortcuts",
        label: |_| "Keyboard shortcuts".into(),
        icon: &icons::KEYBOARD,
        synonyms: &["help", "hotkeys", "keys"],
        keys: &[Chord::key(ChordKey::Function(1))],
        over_dialogs: true,
        place: Some(ToolbarSpot::MoreMenu(80)),
        run: |s, tx| {
            toggle(
                s,
                Window::Help,
                |s, tx| window::show(s, Window::Help, tx),
                tx,
            )
        },
        ..Action::EMPTY
    },
    Action {
        id: "app.about",
        label: |_| "About Cerbo".into(),
        icon: &icons::INFO,
        synonyms: &["version", "about", "build", "commit", "git hash"],
        place: Some(ToolbarSpot::MoreMenu(90)),
        run: about::show,
        ..Action::EMPTY
    },
];

/// The shortcut that opened a window closes it too.
fn toggle(s: &mut Shell, window: Window, show: fn(&mut Shell, &mut Tx), tx: &mut Tx) {
    if !window::closed(s, window) {
        show(s, tx);
    }
}
