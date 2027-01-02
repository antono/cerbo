//! The menus of a row and of the empty space below the rows.

use cerbo_core::object::ObjectType;
use cerbruno_shell::{ChatItem, Event, How, Shell, Target, icons};
use rune::{El, Icon, Tx, el};
use rune_kit::{Kit, Menu, MenuItem, context_menu};

use crate::model::{Item, What};
use crate::state::{TREE, Tree};
use crate::{actions, create, dialogs, moves, remove};

type Act = fn(&mut Shell, &str, &mut Tx);

/// Entries of a menu about one row.
struct Entries<'a> {
    menu: Menu,
    id: &'a str,
}

impl Entries<'_> {
    fn add(self, key: &str, label: &str, icon: &'static Icon, act: Act) -> Self {
        self.item(key, label, icon, false, true, act)
    }

    fn item(
        mut self,
        key: &str,
        label: &str,
        icon: &'static Icon,
        danger: bool,
        on: bool,
        act: Act,
    ) -> Self {
        let id = self.id.to_owned();
        let item = MenuItem::new(label)
            .key(key)
            .icon(icon)
            .danger(danger)
            .aria_disabled(!on)
            .on_select_tx(move |s: &mut Shell, tx| {
                close(s);
                act(s, &id, tx);
            });
        self.menu = self.menu.item(item);
        self
    }

    fn order(self, s: &Shell) -> Self {
        let (up, down) = (
            moves::can_nudge(s, self.id, false),
            moves::can_nudge(s, self.id, true),
        );
        self.item(
            "row-up",
            "Move up",
            &icons::ARROW_UP,
            false,
            up,
            |s, id, _| moves::nudge_row(s, id, false),
        )
        .item(
            "row-down",
            "Move down",
            &icons::ARROW_DOWN,
            false,
            down,
            |s, id, _| moves::nudge_row(s, id, true),
        )
    }

    fn remove(self) -> Self {
        self.item(
            "row-remove",
            "Remove from view",
            &icons::X,
            true,
            true,
            moves::remove_from_view,
        )
    }
}

fn close(s: &mut Shell) {
    s.get_mut::<Tree>().menu = None;
}

/// `tree` with the menu that is open on it.
pub fn with_menu(s: &Shell, tree: El, k: &Kit, layer: &mut Vec<El>) -> El {
    let state = s.get::<Tree>();
    let Some(open) = &state.menu else {
        return tree;
    };
    let anchor = el().key("tree-menu-at").size(0.0, 0.0).absolute(0.0, 0.0);
    let menu = context_menu("tree-menu", anchor, Some(open.at))
        .label("Actions")
        .min_width(200.0)
        .focus_return(TREE)
        .on_close(close);
    let menu = match &open.row {
        None => empty_space(menu, k),
        Some(id) => match state.row(id) {
            Some(row) => of_row(s, &row.item, menu, k),
            None => return tree,
        },
    };
    tree.child(menu.build(k, layer))
}

fn empty_space(menu: Menu, k: &Kit) -> Menu {
    const NEW: [&str; 5] = [
        "page.new",
        "object.new.view",
        "object.new.database",
        "object.new.canvas",
        "folder.new",
    ];
    let of = |id: &str| actions::ACTIONS.iter().find(|a| a.id == id);
    NEW.into_iter().filter_map(of).fold(menu, |menu, action| {
        // The labels of these do not depend on what is open.
        let label = match action.id {
            "page.new" => "New note",
            "object.new.view" => "New view",
            "object.new.database" => "New database",
            "object.new.canvas" => "New canvas",
            _ => "New folder",
        };
        let mut item = MenuItem::new(label)
            .key(format!("new-{}", action.id))
            .icon(action.icon)
            .on_select_tx(move |s: &mut Shell, tx| {
                close(s);
                s.run(action, tx);
            });
        if let Some(chord) = action.keys.first().filter(|_| !k.touch_controls()) {
            item = item.shortcut(chord.label());
        }
        menu.item(item)
    })
}

fn of_row(s: &Shell, item: &Item, menu: Menu, k: &Kit) -> Menu {
    let entries = Entries { menu, id: &item.id };
    let in_view = s.get::<Tree>().shown_view().is_some();
    let stored = item.at.is_some();
    match &item.what {
        What::Object {
            uuid,
            missing: false,
            ..
        } => of_object(s, uuid, entries, in_view, stored),
        What::Folder { objects } if !in_view => of_folder(s, entries, *objects == 0, k),
        _ if stored => entries.order(s).remove().menu,
        // What a query found and is gone by now.
        _ => entries.menu,
    }
}

fn of_object(s: &Shell, uuid: &str, entries: Entries, in_view: bool, stored: bool) -> Menu {
    let has_agent = s
        .plugins()
        .iter()
        .flat_map(|p| p.tabs)
        .any(|t| t.id == "agent");
    let mut e = entries.add("row-open", "Open", &icons::FILE_TEXT, |s, id, tx| {
        if let Some(uuid) = uuid_of(s, id) {
            s.open(Target::object(uuid), How::Push, tx);
        }
    });
    if has_agent {
        e = e.add(
            "row-chat",
            "Add to chat context",
            &icons::MESSAGE_SQUARE_PLUS,
            |s, id, tx| {
                if let Some(uuid) = uuid_of(s, id) {
                    let item = ChatItem {
                        title: s.objects().label(&uuid).to_owned(),
                        uuid: Some(uuid),
                        ..ChatItem::default()
                    };
                    s.emit(Event::AddToChat(item), tx);
                }
            },
        );
    }
    e = e
        .add(
            "row-move",
            "Move to…",
            &icons::FOLDER_INPUT,
            dialogs::move_object,
        )
        .add(
            "row-rename",
            "Rename",
            &icons::PENCIL,
            dialogs::rename_object,
        )
        .add("row-copy-link", "Copy link", &icons::LINK, |s, id, tx| {
            if let Some(uuid) = uuid_of(s, id) {
                actions::copy_link(s, &uuid, tx);
            }
        });
    if !in_view || stored {
        e = e.order(s);
    }
    if stored {
        e = e.remove();
    }
    let tree = s.get::<Tree>();
    let shown = tree.shown_view().map(|v| v.uuid.clone());
    let others = tree
        .views
        .iter()
        .filter(|v| !v.default && Some(&v.uuid) != shown.as_ref());
    for view in others {
        let (object, to) = (uuid.to_owned(), view.uuid.clone());
        let item = MenuItem::new(format!("Add to view: {}", view.title))
            .key(format!("row-add-{}", view.uuid))
            .icon(&icons::LIST_TREE)
            .on_select_tx(move |s: &mut Shell, _| {
                close(s);
                moves::add_to_view(s, to.clone(), object.clone());
            });
        e.menu = e.menu.item(item);
    }
    e.item(
        "row-delete",
        "Delete",
        &icons::TRASH2,
        true,
        true,
        remove::ask,
    )
    .menu
}

fn uuid_of(s: &Shell, id: &str) -> Option<String> {
    let row = s.get::<Tree>().row(id)?;
    row.item.uuid().map(str::to_owned)
}

fn of_folder(s: &Shell, entries: Entries, empty: bool, k: &Kit) -> Menu {
    fn here(s: &mut Shell, kind: ObjectType, id: &str, tx: &mut Tx) {
        create::object(s, kind, Some(id.to_owned()), tx);
    }
    let mut e = entries
        .add(
            "folder-note",
            "New note here",
            &icons::FILE_PLUS,
            |s, id, tx| {
                here(s, ObjectType::Note, id, tx);
            },
        )
        .add(
            "folder-database",
            "New database here",
            &icons::DATABASE,
            |s, id, tx| here(s, ObjectType::Database, id, tx),
        )
        .add(
            "folder-canvas",
            "New canvas here",
            &icons::WAYPOINTS,
            |s, id, tx| here(s, ObjectType::Canvas, id, tx),
        )
        .add(
            "folder-folder",
            "New folder here",
            &icons::FOLDER_PLUS,
            |s, id, tx| {
                dialogs::new_folder(s, Some(id), tx);
            },
        )
        .add(
            "folder-rename",
            "Rename folder",
            &icons::FOLDER_PEN,
            dialogs::rename_folder,
        );
    if k.touch_controls() {
        // The mouse drags it there.
        e = e.add(
            "folder-move",
            "Move to…",
            &icons::FOLDER_INPUT,
            dialogs::move_folder,
        );
    }
    let e = e.order(s);
    if !empty {
        return e.menu;
    }
    e.item(
        "folder-delete",
        "Delete folder",
        &icons::FOLDER_X,
        true,
        true,
        |s, id, _| remove::folder(s, id),
    )
    .menu
}
