//! Moving rows: by drag, by key and from the menu, in all notes and in views.

use cerbo_core::CerboContext;
use cerbo_core::object;
use cerbo_core::page;
use cerbo_core::tree;
use cerbo_core::view::{self, ViewNode};
use cerbruno_shell::Shell;
use rune::Tx;

use crate::model::{self, Item, Move, NodePath, Placement};
use crate::state::{self, DropSpot, Reveal, Tree};
use crate::{views, writes};

/// What a move does: to the vault or to the open view.
enum Change {
    Vault(Placement),
    /// The new nodes and, if it is still the same row, where it is now.
    View(Vec<ViewNode>, Option<NodePath>),
}

fn change(s: &Shell, id: &str, spot: &DropSpot) -> Option<Change> {
    let tree = s.get::<Tree>();
    let item = &tree.row(id)?.item;
    if let Some(view) = tree.shown_view() {
        let from = item.at.as_ref()?;
        let nodes = match spot {
            DropSpot::End => views::dropped_last(&view.stored, from)?,
            DropSpot::Row(on, zone) => {
                let on = tree.row(on)?.item.at.as_ref()?;
                views::dropped(&view.stored, from, on, *zone)?
            }
        };
        return Some(Change::View(nodes, None));
    }
    let placement = match spot {
        DropSpot::End => model::placement(&tree.nodes, item, "", usize::MAX)?,
        DropSpot::Row(on, zone) => model::dropped(&tree.nodes, item, &tree.row(on)?.item, *zone)?,
    };
    Some(Change::Vault(placement))
}

fn nudged(s: &Shell, id: &str, down: bool) -> Option<Change> {
    let tree = s.get::<Tree>();
    let item = &tree.row(id)?.item;
    match tree.shown_view() {
        Some(view) => {
            let (nodes, at) = views::swapped(&view.stored, item.at.as_ref()?, down)?;
            Some(Change::View(nodes, Some(at)))
        }
        None => model::nudge(&tree.nodes, item, down).map(Change::Vault),
    }
}

pub fn can_drop(s: &Shell, id: &str, spot: &DropSpot) -> bool {
    change(s, id, spot).is_some()
}

pub fn can_nudge(s: &Shell, id: &str, down: bool) -> bool {
    nudged(s, id, down).is_some()
}

pub fn drop_on(s: &mut Shell, id: &str, spot: &DropSpot) {
    if let Some(change) = change(s, id, spot) {
        apply(s, id, change);
    }
}

/// Swap the row under the cursor with its neighbour.
pub fn nudge(s: &mut Shell, down: bool) {
    if let Some(id) = s.get::<Tree>().cursor.clone() {
        nudge_row(s, &id, down);
    }
}

pub fn nudge_row(s: &mut Shell, id: &str, down: bool) {
    if let Some(change) = nudged(s, id, down) {
        apply(s, id, change);
    }
}

fn apply(s: &mut Shell, id: &str, change: Change) {
    if s.get::<Tree>().busy {
        return;
    }
    match change {
        Change::View(nodes, at) => {
            // The row has another id in its new place.
            let cursor = at.map(|at| {
                let steps: Vec<String> = at.iter().map(usize::to_string).collect();
                format!("~{}", steps.join("/"))
            });
            s.get_mut::<Tree>().cursor = cursor;
            save_view(s, nodes);
        }
        Change::Vault(placement) => {
            let item = s.get::<Tree>().row(id).map(|r| r.item.clone());
            if let Some(item) = item {
                place(s, &item, placement);
            }
        }
    }
}

fn place(s: &mut Shell, item: &Item, placement: Placement) {
    s.get_mut::<Tree>().busy = true;
    let Placement { to, parent, order } = placement;
    // The rows leave out hidden types, the stored order does not.
    let layout = &s.get::<Tree>().layout;
    let none = std::collections::HashSet::new();
    let all = model::vault_tree(state::in_tree(s).into_iter(), layout, &none);
    let before = model::children_of(&all, &parent).unwrap_or_default();
    let entry = item.entry();
    let order = model::with_hidden(order, before, &entry);
    // The order that the rows were made from.
    let known = layout.order.get(&parent).cloned();

    let folder = match &to {
        Some(Move::Folder { from, to }) => Some((from.clone(), to.clone())),
        _ => None,
    };
    let reveal = match (&to, &folder) {
        (None, _) => None,
        (_, Some((_, to))) => Some(Reveal::Folder(to.clone())),
        _ => item.uuid().map(|u| Reveal::Object(u.to_owned())),
    };
    writes::write(
        s,
        move |vault| {
            let ctx = vault.ctx();
            let stored = tree::tree_layout(&ctx)?.order.remove(&parent);
            let order = if stored == known {
                order
            } else {
                model::onto_stored(stored.unwrap_or_default(), order, &entry)
            };
            let failed = match to {
                None => Vec::new(),
                Some(Move::Object { uuid, to }) => {
                    object::object_move(&ctx, &uuid, to)?;
                    Vec::new()
                }
                Some(Move::Folder { from, to }) => page::folder_rename(&ctx, &from, &to)?.failed,
            };
            tree::folder_set_order(&ctx, &parent, order)?;
            Ok(failed)
        },
        move |s, done, _| match done {
            Ok(failed) => {
                if let Some((from, to)) = folder {
                    carry(s, &from, &to);
                }
                s.get_mut::<Tree>().reveal = reveal;
                tell_failed(s, failed);
            }
            Err(e) => {
                s.get_mut::<Tree>().busy = false;
                s.fail("Could not move it", e);
            }
        },
    );
}

/// The folder has a new path: it stays open or closed, and focused.
fn carry(s: &mut Shell, from: &str, to: &str) {
    let tree = s.get_mut::<Tree>();
    tree.closed = model::carry_closed(&tree.closed, from, to);
    if let Some(cursor) = &mut tree.cursor
        && model::is_under(cursor, from)
    {
        *cursor = format!("{to}{}", &cursor[from.len()..]);
    }
}

fn tell_failed(s: &mut Shell, failed: Vec<(String, String)>) {
    if failed.is_empty() {
        return;
    }
    let each: Vec<String> = failed.iter().map(|(u, e)| format!("{u}: {e}")).collect();
    let what = format!("{} pages could not be moved", failed.len());
    s.fail(&what, each.join("; "));
}

/// Give a folder another path, with everything in it. `then` hears whether it
/// worked.
pub fn rename_folder(
    s: &mut Shell,
    from: String,
    to: String,
    then: impl FnOnce(&mut Shell, Result<(), String>) + Send + 'static,
) {
    let (old, new) = (from.clone(), to.clone());
    writes::write(
        s,
        move |vault| page::folder_rename(&vault.ctx(), &from, &to),
        move |s, done, _| match done {
            Ok(report) => {
                carry(s, &old, &new);
                s.get_mut::<Tree>().reveal = Some(Reveal::Folder(new));
                then(s, Ok(()));
                tell_failed(s, report.failed);
            }
            Err(e) => then(s, Err(e)),
        },
    );
}

/// Give the open view new nodes, made from those that are shown.
fn save_view(s: &mut Shell, nodes: Vec<ViewNode>) {
    let Some(view) = s.get::<Tree>().shown_view() else {
        return;
    };
    let (uuid, shown) = (view.uuid.clone(), view.stored.clone());
    s.get_mut::<Tree>().busy = true;
    write_view(s, uuid, move |stored| {
        if stored == shown {
            Ok(nodes)
        } else {
            Err("The view was changed meanwhile. It is shown as it is now.".to_owned())
        }
    });
}

/// Put an object at the end of a view.
pub fn add_to_view(s: &mut Shell, view: String, object: String) {
    write_view(s, view, move |stored| Ok(views::appended(&stored, &object)));
}

/// Change the nodes that the file of a view has.
fn write_view(
    s: &mut Shell,
    uuid: String,
    change: impl FnOnce(Vec<ViewNode>) -> Result<Vec<ViewNode>, String> + Send + 'static,
) {
    writes::write(
        s,
        move |vault| change_view(&vault.ctx(), &uuid, change),
        |s, done, _| {
            if let Err(e) = done {
                s.fail("Could not change the view", e);
            }
        },
    );
}

pub fn change_view(
    ctx: &CerboContext,
    uuid: &str,
    change: impl FnOnce(Vec<ViewNode>) -> Result<Vec<ViewNode>, String>,
) -> Result<(), String> {
    let nodes = change(view::view_nodes(ctx, uuid)?)?;
    // No query changes here, so none has to be tried on the index.
    view::view_update(ctx, uuid, None, &nodes, &|_| Ok(Vec::new()))
}

/// Take a row out of the open view. The object stays in the vault.
pub fn remove_from_view(s: &mut Shell, id: &str, _: &mut Tx) {
    let tree = s.get::<Tree>();
    let at = tree.row(id).and_then(|r| r.item.at.as_ref());
    let nodes = tree.shown_view().zip(at);
    let nodes = nodes.and_then(|(view, at)| views::removed(&view.stored, at));
    if let Some(nodes) = nodes.filter(|_| !tree.busy) {
        save_view(s, nodes);
    }
}
