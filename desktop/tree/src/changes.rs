//! What the tree does to the vault. Each change is one job of the write queue,
//! so that changes reach the vault in the order they were asked for.

use crate::shown::{OwnView, node_place, stored_outline};
use crate::text::quoted;
use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::tree::TreeLayout;
use cerbo_core::view::{ViewNode, ViewTree};
use cerbo_services::model::page_tree::{Move, Placement, Step, TreeRow};
use cerbo_services::model::view_tree::{append_object, drop_view_node, drop_view_node_at_root, move_at, remove_at};
use cerbo_services::{ServiceError, ServiceResult, Services};
use cerbo_ui::{AppMsg, AreaCx, LeaveReason, Mode, OpenHow, OpenRequest, Toast};

use crate::drag::Target;

/// [`AreaCx::write`] to wait for.
pub async fn write<T: Send + 'static>(
    cx: &AreaCx,
    work: impl FnOnce(&Services) -> ServiceResult<T> + Send + 'static,
) -> ServiceResult<T> {
    let (tx, rx) = relm4::channel();
    cx.write(work, move |result| drop(tx.send(result)));
    rx.recv().await.unwrap_or_else(|| Err(ServiceError::failed("the write queue ended")))
}

// ── Places ──────────────────────────────────────────────────────────────────

/// The tree after a change, read in the same job, so that it is shown at once
/// and not only when the file watcher noticed.
pub struct Placed {
    pub objects: Vec<ObjectEntry>,
    pub layout: TreeLayout,
    /// Objects of a moved folder that stayed behind, and why.
    pub failed: Vec<(String, String)>,
}

fn read_tree(s: &Services, vault: &str, failed: Vec<(String, String)>) -> ServiceResult<Placed> {
    let mut objects = s.object_list(vault)?;
    objects.retain(|o| o.object_type != ObjectType::View);
    Ok(Placed { objects, layout: s.tree_layout(vault)?, failed })
}

/// Move the row when its folder changes, then store the order.
pub fn place(s: &Services, vault: &str, placement: &Placement) -> ServiceResult<Placed> {
    let failed = match &placement.moved {
        None => Vec::new(),
        Some(Move::Object { uuid, to }) => {
            s.object_move(vault, uuid, to.as_deref())?;
            Vec::new()
        }
        Some(Move::Folder { from, to }) => s.folder_rename(vault, from, to)?.failed,
    };
    s.folder_set_order(vault, &placement.parent, placement.order.clone())?;
    read_tree(s, vault, failed)
}

/// A folder's new path, for all in it.
pub fn rename_folder(s: &Services, vault: &str, from: &str, to: &str) -> ServiceResult<Placed> {
    let failed = s.folder_rename(vault, from, to)?.failed;
    read_tree(s, vault, failed)
}

/// Why some objects of a folder did not move, as one message.
pub fn left_behind(failed: &[(String, String)]) -> Option<String> {
    let reasons = failed.iter().map(|(uuid, why)| format!("{uuid}: {why}")).collect::<Vec<_>>().join("; ");
    match failed.len() {
        0 => None,
        1 => Some(format!("1 object could not be moved: {reasons}")),
        n => Some(format!("{n} objects could not be moved: {reasons}")),
    }
}

// ── Views ───────────────────────────────────────────────────────────────────

/// A change to the nodes of a view.
#[derive(Debug, Clone)]
pub enum ViewEdit {
    Step(Vec<usize>, Step),
    Remove(Vec<usize>),
    /// Drop the node at the first place on the one at the second.
    Drop(Vec<usize>, Vec<usize>, cerbo_services::model::tree_drag::DropZone),
    DropAtEnd(Vec<usize>),
}

impl ViewEdit {
    fn apply(&self, nodes: &[ViewNode]) -> Option<Vec<ViewNode>> {
        match self {
            ViewEdit::Step(at, step) => move_at(nodes, at, *step),
            ViewEdit::Remove(at) => remove_at(nodes, at),
            ViewEdit::Drop(from, to, zone) => drop_view_node(nodes, from, to, *zone),
            ViewEdit::DropAtEnd(from) => drop_view_node_at_root(nodes, from),
        }
    }

    /// The edit a drop asks for.
    pub fn of_drop(row: &TreeRow, target: &Target, find: impl Fn(&str) -> Option<TreeRow>) -> Option<Self> {
        let from = node_place(row)?.to_vec();
        match target {
            Target::End => Some(ViewEdit::DropAtEnd(from)),
            Target::Row { key, zone } => {
                let to = node_place(&find(key)?)?.to_vec();
                Some(ViewEdit::Drop(from, to, *zone))
            }
        }
    }
}

/// Edit the stored nodes of `view` and answer it as it is then. Nothing changes
/// when somebody else edited it since the person saw it.
pub fn edit_view(s: &Services, vault: &str, view: &OwnView, edit: &ViewEdit) -> ServiceResult<ViewTree> {
    let stored = s.view_nodes(vault, &view.uuid)?;
    if stored_outline(&stored) != view.nodes {
        return Err(ServiceError::failed("it was changed elsewhere at the same time; try again"));
    }
    if let Some(next) = edit.apply(&stored) {
        s.view_update(vault, &view.uuid, None, &next)?;
    }
    s.view_get(vault, &view.uuid)
}

fn append_to_view(s: &Services, vault: &str, view: &str, uuid: &str) -> ServiceResult<()> {
    let nodes = append_object(&s.view_nodes(vault, view)?, uuid);
    s.view_update(vault, view, None, &nodes)
}

pub fn add_to_view(cx: &AreaCx, view: String, uuid: String) {
    let Some(vault) = cx.state.read().vault.clone() else { return };
    let title = cx.state.read().views.iter().find(|v| v.uuid == view).map(|v| v.title.clone()).unwrap_or_default();
    let c = cx.clone();
    cx.write(
        move |s| append_to_view(s, &vault, &view, &uuid),
        move |result| match result {
            Ok(()) => {
                c.toast(format!("Added to {}", quoted(&title)));
                c.send(AppMsg::ReloadLists);
            }
            Err(e) => c.failed("add to the view", &e),
        },
    );
}

// ── New objects ─────────────────────────────────────────────────────────────

/// Make a note at once and open it with its title selected. In a view of the
/// person's own it also joins that view, so it shows where it was made.
pub fn new_note(cx: &AreaCx, folder: Option<String>, view: Option<String>) {
    let Some(vault) = cx.state.read().vault.clone() else { return };
    let c = cx.clone();
    cx.write(
        move |s| {
            let folder = folder.as_deref().filter(|f| !f.is_empty());
            let uuid = s.page_create(&vault, "Untitled", folder)?;
            // The note is there also when the view cannot take it.
            let joined = view.map_or(Ok(()), |view| append_to_view(s, &vault, &view, &uuid));
            Ok((vault, uuid, joined))
        },
        move |result| match result {
            Ok((vault, uuid, joined)) => {
                if let Err(e) = joined {
                    c.failed("add the note to the view", &e);
                }
                open_new(&c, vault, uuid, Some(Mode::Write));
            }
            Err(e) => c.failed("create the note", &e),
        },
    );
}

/// Make a database or a canvas at once and open it with its title selected.
pub fn new_object(cx: &AreaCx, object_type: ObjectType, folder: Option<String>) {
    let kind = object_type.info().label.to_lowercase();
    let Some(vault) = cx.state.read().vault.clone() else { return };
    let (c, title) = (cx.clone(), format!("Untitled {kind}"));
    cx.write(
        move |s| {
            let folder = folder.as_deref().filter(|f| !f.is_empty());
            let uuid = s.object_create(&vault, object_type, &title, folder)?;
            Ok((vault, uuid))
        },
        move |result| match result {
            Ok((vault, uuid)) => open_new(&c, vault, uuid, None),
            Err(e) => c.failed(&format!("create the {kind}"), &e),
        },
    );
}

fn open_new(cx: &AreaCx, vault: String, uuid: String, mode: Option<Mode>) {
    if cx.state.read().vault.as_ref() != Some(&vault) {
        return;
    }
    // Opening looks the object up in the lists.
    cx.send(AppMsg::ReloadLists);
    let how = OpenHow { keep_history: false, mode, edit_title: true };
    cx.send(AppMsg::Open(OpenRequest { vault: None, uuid, how }));
    cx.send(AppMsg::CloseDrawers);
}

// ── Trash ───────────────────────────────────────────────────────────────────

/// Save what is being typed into the open object, before it is changed below
/// the editor. `false`: it could not be saved, and the person was told.
pub async fn settle_open(cx: &AreaCx, uuid: &str) -> bool {
    if cx.state.read().open_uuid() != Some(uuid) {
        return true;
    }
    match cx.leave.run(LeaveReason::OpenOther).await {
        Ok(()) => true,
        Err(e) => {
            if !e.is_empty() {
                cx.toast(Toast::new(format!("Not everything is saved. {e}")).stays());
            }
            false
        }
    }
}

/// The page to show when the open object went away: the first of the list.
pub fn first_page(objects: &[ObjectEntry], but: &str) -> Option<String> {
    objects.iter().find(|o| o.object_type == ObjectType::Note && o.uuid != but).map(|o| o.uuid.clone())
}

fn leave_gone(cx: &AreaCx, uuid: &str) {
    let next = first_page(&cx.state.read().objects, uuid);
    cx.send(next.map_or(AppMsg::CloseObject, AppMsg::open));
}

/// To the trash, with a way back.
pub async fn delete(cx: AreaCx, uuid: String) {
    let known = {
        let state = cx.state.read();
        let title = state.title(&uuid).map(str::to_owned);
        state.vault.clone().zip(title)
    };
    let Some((vault, title)) = known else { return };
    if !settle_open(&cx, &uuid).await {
        return;
    }
    let id = uuid.clone();
    if let Err(e) = write(&cx, move |s| s.object_delete(&vault, &id)).await {
        return cx.failed("move it to the trash", &e);
    }
    let was_open = cx.state.read().open_uuid() == Some(&uuid);
    cx.send(AppMsg::ReloadLists);
    if was_open {
        leave_gone(&cx, &uuid);
    }
    let undo = AppMsg::RestoreObject { uuid };
    cx.toast(Toast::new(format!("Moved {} to the trash", quoted(&title))).undo(undo));
}

pub fn restore(cx: &AreaCx, uuid: String) {
    let Some(vault) = cx.state.read().vault.clone() else { return };
    let c = cx.clone();
    cx.write(
        move |s| s.trash_restore(&vault, &uuid),
        move |result| match result {
            Ok(_) => c.send(AppMsg::ReloadLists),
            Err(e) => c.failed("restore it", &e),
        },
    );
}

pub fn delete_folder(cx: &AreaCx, path: String) {
    let Some(vault) = cx.state.read().vault.clone() else { return };
    let c = cx.clone();
    cx.write(
        move |s| s.folder_delete(&vault, &path),
        move |result| match result {
            Ok(()) => c.send(AppMsg::ReloadLists),
            Err(e) => c.failed("delete the folder", &e),
        },
    );
}

// ── Temporary objects ───────────────────────────────────────────────────────

pub async fn save_temporary(cx: AreaCx, uuid: String) {
    let Some(vault) = cx.state.read().vault.clone() else { return };
    if !settle_open(&cx, &uuid).await {
        return;
    }
    let id = uuid.clone();
    match write(&cx, move |s| s.temporary_save(&vault, &id)).await {
        Ok(()) => cx.send(AppMsg::ReloadLists),
        Err(e) => cx.failed("save to the vault", &e),
    }
}

/// Ask, then delete it at once. What was open before it comes back.
pub async fn discard_temporary(cx: AreaCx, uuid: String) {
    let known = {
        let state = cx.state.read();
        let title = state.temporary.iter().find(|o| o.uuid == uuid).map(|o| o.title.clone());
        state.vault.clone().zip(title)
    };
    let Some((vault, title)) = known else { return };
    let question = cerbo_ui::Question::new("discard-temporary", "Discard Temporary Object?", "Discard")
        .destructive()
        .body(format!("{} is deleted at once. It was never in your vault, so it cannot be restored.", quoted(&title)));
    if !cx.dialogs.ask(question).await {
        return;
    }
    let id = uuid.clone();
    if let Err(e) = write(&cx, move |s| s.temporary_discard(&vault, &id)).await {
        return cx.failed("discard it", &e);
    }
    let (was_open, before) = {
        let state = cx.state.read();
        (state.open_uuid() == Some(&uuid), state.step_towards(-1).is_some())
    };
    if was_open {
        if before {
            cx.send(AppMsg::Back);
        } else {
            leave_gone(&cx, &uuid);
        }
    }
    cx.send(AppMsg::ReloadLists);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(uuid: &str, object_type: ObjectType) -> ObjectEntry {
        ObjectEntry {
            uuid: uuid.into(),
            title: uuid.into(),
            object_type,
            virtual_path: None,
            has_page: object_type != ObjectType::Database,
            file: None,
        }
    }

    #[test]
    fn after_a_deletion_the_first_other_note_opens() {
        let objects = [
            object("d", ObjectType::Database),
            object("m", ObjectType::Memory),
            object("a", ObjectType::Note),
            object("b", ObjectType::Note),
        ];
        assert_eq!(first_page(&objects, "a").as_deref(), Some("b"));
        assert_eq!(first_page(&objects, "d").as_deref(), Some("a"));
        assert_eq!(first_page(&objects[..3], "a"), None);
    }

    #[test]
    fn says_what_stayed_behind() {
        let one = ("u1".to_owned(), "in the way".to_owned());
        assert_eq!(left_behind(&[]), None);
        assert_eq!(left_behind(std::slice::from_ref(&one)).unwrap(), "1 object could not be moved: u1: in the way");
        assert_eq!(
            left_behind(&[one, ("u2".into(), "too".into())]).unwrap(),
            "2 objects could not be moved: u1: in the way; u2: too"
        );
    }
}
