//! The commands of the sidebar. Those about "the note" act on the row with
//! the focus, else on the open object.

use cerbo_core::object::ObjectType;
use cerbruno_shell::{Action, Chord, Shell, ToolbarSpot, icons};
use rune::{ChordKey, ChordMod, Tx};

use crate::model::Item;
use crate::state::{self, Tree};
use crate::{create, dialogs, moves, remove, rows};

const fn letter(c: char) -> Chord {
    Chord::key(ChordKey::Char(c))
}

const fn capital(c: char) -> Chord {
    Chord::Key(rune::Chord::new(ChordKey::Char(c)).with(ChordMod::Shift))
}

pub static ACTIONS: &[Action] = &[
    Action {
        id: "nav.next",
        label: |_| "Next page".into(),
        icon: &icons::ARROW_DOWN,
        synonyms: &["down"],
        keys: &[capital('j')],
        when: has_rows,
        outside_text: true,
        run: |s, tx| state::step(s, true, tx),
        ..Action::EMPTY
    },
    Action {
        id: "nav.prev",
        label: |_| "Previous page".into(),
        icon: &icons::ARROW_UP,
        synonyms: &["up"],
        keys: &[capital('k')],
        when: has_rows,
        outside_text: true,
        run: |s, tx| state::step(s, false, tx),
        ..Action::EMPTY
    },
    Action {
        id: "page.new",
        label: |_| "New note".into(),
        icon: &icons::FILE_PLUS,
        synonyms: &[
            "create note",
            "add note",
            "new page",
            "create page",
            "add page",
        ],
        keys: &[Chord::ctrl('n')],
        when: has_vault,
        over_dialogs: true,
        place: Some(ToolbarSpot::NewMenu(10)),
        run: |s, tx| create::object(s, ObjectType::Note, None, tx),
        ..Action::EMPTY
    },
    Action {
        id: "object.new.view",
        label: |_| "New view".into(),
        icon: &icons::LIST_TREE,
        synonyms: &["create view", "add view"],
        when: has_vault,
        place: Some(ToolbarSpot::NewMenu(20)),
        run: |s, tx| create::object(s, ObjectType::View, None, tx),
        ..Action::EMPTY
    },
    Action {
        id: "object.new.database",
        label: |_| "New database".into(),
        icon: &icons::DATABASE,
        synonyms: &["create database", "add database"],
        when: has_vault,
        place: Some(ToolbarSpot::NewMenu(30)),
        run: |s, tx| create::object(s, ObjectType::Database, None, tx),
        ..Action::EMPTY
    },
    Action {
        id: "object.new.canvas",
        label: |_| "New canvas".into(),
        icon: &icons::WAYPOINTS,
        synonyms: &["create canvas", "add canvas"],
        when: has_vault,
        place: Some(ToolbarSpot::NewMenu(40)),
        run: |s, tx| create::object(s, ObjectType::Canvas, None, tx),
        ..Action::EMPTY
    },
    Action {
        id: "folder.new",
        label: |_| "New folder".into(),
        icon: &icons::FOLDER_PLUS,
        synonyms: &["create folder", "add folder", "directory"],
        when: has_vault,
        place: Some(ToolbarSpot::NewMenu(50)),
        run: |s, tx| dialogs::new_folder(s, None, tx),
        ..Action::EMPTY
    },
    // The same once more, for the other menu that has it.
    Action {
        id: "folder.new.more",
        label: |_| "New folder".into(),
        icon: &icons::FOLDER_PLUS,
        when: has_vault,
        hidden: true,
        place: Some(ToolbarSpot::MoreMenu(50)),
        run: |s, tx| dialogs::new_folder(s, None, tx),
        ..Action::EMPTY
    },
    Action {
        id: "page.rename",
        label: |s| format!("Rename {}", subject_name(s)),
        icon: &icons::TEXT_CURSOR_INPUT,
        synonyms: &["title", "rename page"],
        keys: &[letter('r')],
        when: has_subject,
        outside_text: true,
        place: Some(ToolbarSpot::PageMenu(10)),
        run: rename,
        ..Action::EMPTY
    },
    Action {
        id: "page.move",
        label: |s| format!("Move {}", subject_name(s)),
        icon: &icons::FOLDER_INPUT,
        synonyms: &["folder", "path", "move page"],
        keys: &[letter('m')],
        when: has_subject,
        outside_text: true,
        place: Some(ToolbarSpot::PageMenu(20)),
        run: move_it,
        ..Action::EMPTY
    },
    Action {
        id: "page.copyLink",
        label: |_| "Copy link".into(),
        icon: &icons::LINK,
        synonyms: &["copy page link", "clipboard", "reference"],
        when: has_object,
        place: Some(ToolbarSpot::PageMenu(30)),
        run: |s, tx| {
            if let Some(uuid) = s.target().uuid().map(str::to_owned) {
                copy_link(s, &uuid, tx);
            }
        },
        ..Action::EMPTY
    },
    Action {
        id: "page.reveal",
        label: |_| "Reveal in tree".into(),
        icon: &icons::LOCATE_FIXED,
        synonyms: &["show in tree", "locate", "sidebar"],
        when: has_object,
        place: Some(ToolbarSpot::PageMenu(40)),
        run: state::reveal_open,
        ..Action::EMPTY
    },
    Action {
        id: "page.delete",
        label: |s| format!("Delete {}", subject_name(s)),
        icon: &icons::TRASH2,
        synonyms: &["remove", "trash", "delete page"],
        keys: &[
            Chord::key(ChordKey::Delete),
            Chord::key(ChordKey::Backspace),
        ],
        when: has_subject,
        outside_text: true,
        destructive: true,
        place: Some(ToolbarSpot::PageMenu(50)),
        run: delete,
        ..Action::EMPTY
    },
    Action {
        id: "view.rename",
        label: |_| "Rename view".into(),
        icon: &icons::PENCIL,
        synonyms: &["view title", "sidebar view"],
        when: has_view,
        run: rename_view,
        ..Action::EMPTY
    },
    Action {
        id: "view.delete",
        label: |_| "Delete view".into(),
        icon: &icons::TRASH2,
        synonyms: &["remove view", "sidebar view"],
        when: has_view,
        destructive: true,
        run: remove::ask_view,
        ..Action::EMPTY
    },
];

fn has_vault(s: &Shell) -> bool {
    s.vault().is_some()
}

fn has_rows(s: &Shell) -> bool {
    !s.get::<Tree>().rows.is_empty()
}

fn has_view(s: &Shell) -> bool {
    s.get::<Tree>().view.is_some()
}

fn has_object(s: &Shell) -> bool {
    s.target().uuid().is_some()
}

fn has_subject(s: &Shell) -> bool {
    has_object(s) || s.get::<Tree>().focused_item().is_some()
}

/// What the open object is called in "Rename note".
fn subject_name(s: &Shell) -> String {
    let entry = s.target().uuid().and_then(|u| s.objects().entry(u));
    let name = entry.map_or("note", rows::type_name);
    remove::in_sentence(name)
}

/// The row with the focus, and whether it is one of a view.
fn row(s: &Shell) -> Option<(Item, bool)> {
    let tree = s.get::<Tree>();
    let item = tree.focused_item()?.clone();
    Some((item, tree.shown_view().is_some()))
}

fn open_object(s: &Shell) -> Option<String> {
    s.target().uuid().map(str::to_owned)
}

fn rename(s: &mut Shell, tx: &mut Tx) {
    match row(s) {
        Some((item, _)) if item.is_object() => dialogs::rename_object(s, &item.id, tx),
        Some((item, false)) => dialogs::rename_folder(s, &item.id, tx),
        Some(_) => {}
        None => {
            if let Some(uuid) = open_object(s) {
                dialogs::rename_object(s, &uuid, tx);
            }
        }
    }
}

fn move_it(s: &mut Shell, tx: &mut Tx) {
    match row(s) {
        // The rows of a view are not in folders of the vault.
        Some((_, true)) => {}
        Some((item, _)) if item.is_object() => dialogs::move_object(s, &item.id, tx),
        Some((item, _)) => dialogs::rename_folder(s, &item.id, tx),
        None => {
            if let Some(uuid) = open_object(s) {
                dialogs::move_object(s, &uuid, tx);
            }
        }
    }
}

fn delete(s: &mut Shell, tx: &mut Tx) {
    match row(s) {
        Some((item, true)) => moves::remove_from_view(s, &item.id, tx),
        Some((item, false)) if item.is_object() => remove::ask(s, &item.id, tx),
        Some(_) => {}
        None => {
            if let Some(uuid) = open_object(s) {
                remove::ask(s, &uuid, tx);
            }
        }
    }
}

pub fn rename_view(s: &mut Shell, tx: &mut Tx) {
    if let Some(uuid) = s.get::<Tree>().view.as_ref().map(|v| v.uuid.clone()) {
        dialogs::rename_object(s, &uuid, tx);
    }
}

/// A Markdown link to the object. A bracket in the title would end it early.
pub fn copy_link(s: &Shell, uuid: &str, tx: &mut Tx) {
    let mut title = String::new();
    for c in s.objects().label(uuid).chars() {
        if matches!(c, '[' | ']' | '\\') {
            title.push('\\');
        }
        title.push(c);
    }
    tx.copy(format!("[{title}](cerbo:///{uuid})"));
}
