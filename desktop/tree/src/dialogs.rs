//! The dialogs that ask for a name or a folder.

use crate::changes::{self, settle_open, write};
use crate::sidebar::Msg;
use crate::text;
use adw::prelude::*;
use cerbo_services::model::page_tree::{folder_paths, parent_path};
use cerbo_ui::widgets::{Check, Form, PathRow, path_problem};
use cerbo_ui::{AppMsg, AreaCx};

type Sidebar = relm4::Sender<Msg>;

fn folders(cx: &AreaCx) -> Vec<String> {
    let state = cx.state.read();
    folder_paths(&state.objects, &state.layout)
}

fn name_row(name: &str, title: &str, text: &str) -> adw::EntryRow {
    let row = adw::EntryRow::builder().name(name).title(title).text(text).build();
    begin_in(&row, true);
    row
}

/// Give the row the focus once the dialog is there, with all of its text
/// selected or the caret at the end. A menu that closes at the same time would
/// leave it on Cancel.
fn begin_in(row: &adw::EntryRow, select: bool) {
    row.connect_map(move |row| {
        let row = row.clone();
        gtk::glib::idle_add_local_once(move || {
            row.grab_focus();
            if select {
                row.select_region(0, -1);
            } else {
                row.set_position(-1);
            }
        });
    });
}

/// A new name for an object of any type, or a temporary one.
pub fn rename(cx: &AreaCx, uuid: String) {
    let known = {
        let state = cx.state.read();
        state.vault.clone().zip(state.object(&uuid).cloned())
    };
    let Some((vault, object)) = known else { return };
    let form = Form::new("rename", &format!("Rename {}", text::type_heading(&object)), "_Rename");
    let title = name_row("rename-title", "Name", &object.title);
    form.entry(&title, Check::filled);
    let c = cx.clone();
    form.on_submit(move || {
        let (cx, vault, uuid) = (c.clone(), vault.clone(), uuid.clone());
        let (old, new) = (object.title.clone(), title.text().trim().to_owned());
        async move {
            if new == old {
                return Ok(());
            }
            if !settle_open(&cx, &uuid).await {
                return Err("The changes to it could not be saved first.".into());
            }
            let id = uuid.clone();
            write(&cx, move |s| s.object_rename(&vault, &id, &new)).await.map_err(|e| e.to_string())?;
            cx.send(AppMsg::ReloadLists);
            // The name may also be its first heading.
            if cx.state.read().page() == Some(&uuid) {
                cx.send(AppMsg::ReloadPage { uuid });
            }
            Ok(())
        }
    });
    form.present(cx);
}

/// A new name for a view of the person's own.
pub fn rename_view(cx: &AreaCx, view: &str) {
    let known = {
        let state = cx.state.read();
        let title = state.views.iter().find(|v| v.uuid == view && !v.default).map(|v| v.title.clone());
        state.vault.clone().zip(title)
    };
    let Some((vault, old)) = known else { return };
    let form = Form::new("rename-view", "Rename View", "_Rename");
    let title = name_row("rename-view-title", "Name", &old);
    form.entry(&title, Check::filled);
    let (c, view) = (cx.clone(), view.to_owned());
    form.on_submit(move || {
        let (cx, vault, view) = (c.clone(), vault.clone(), view.clone());
        let (old, new) = (old.clone(), title.text().trim().to_owned());
        async move {
            if new != old {
                write(&cx, move |s| s.object_rename(&vault, &view, &new)).await.map_err(|e| e.to_string())?;
                cx.send(AppMsg::ReloadLists);
            }
            Ok(())
        }
    });
    form.present(cx);
}

/// Another folder for an object.
pub fn move_object(cx: &AreaCx, sidebar: &Sidebar, uuid: String) {
    let known = {
        let state = cx.state.read();
        // A temporary object has no place in the tree yet.
        state.vault.clone().zip(state.objects.iter().find(|o| o.uuid == uuid).cloned())
    };
    let Some((vault, object)) = known else { return };
    let old = object.virtual_path.clone().filter(|p| !p.is_empty());
    let form = Form::new("move", &format!("Move {}", text::type_heading(&object)), "_Move");
    form.describe(&format!(
        "{} is now in {}.",
        text::quoted(&object.title),
        match &old {
            Some(path) => text::quoted(path),
            None => "the root".into(),
        }
    ));
    let path = PathRow::new("move-path", "Folder (empty for the root)");
    path.set_folders(folders(cx));
    path.set_path(old.as_deref().unwrap_or(""));
    form.entry(path.row(), |text| Check::from_problem(path_problem(text)));
    begin_in(path.row(), true);
    let (c, sidebar) = (cx.clone(), sidebar.clone());
    form.on_submit(move || {
        let (cx, sidebar, vault, uuid) = (c.clone(), sidebar.clone(), vault.clone(), uuid.clone());
        let (old, new) = (old.clone(), path.path());
        async move {
            if new != old {
                let to = new.clone();
                write(&cx, move |s| s.object_move(&vault, &uuid, to.as_deref())).await.map_err(|e| e.to_string())?;
                sidebar.emit(Msg::Expand(new));
                cx.send(AppMsg::ReloadLists);
            }
            Ok(())
        }
    });
    form.present(cx);
}

/// An empty folder, in `parent` unless another path is typed.
pub fn new_folder(cx: &AreaCx, sidebar: &Sidebar, parent: &str) {
    let Some(vault) = cx.state.read().vault.clone() else { return };
    let form = Form::new("new-folder", "New Folder", "_Create");
    form.describe("The folder stays in the sidebar while it is empty, until you delete it.");
    let start = if parent.is_empty() { String::new() } else { format!("{parent}/") };
    let path = PathRow::new("new-folder-path", "Folder Path");
    path.set_folders(folders(cx));
    path.set_path(&start);
    form.entry(path.row(), move |text| match text.trim() {
        // The name is still to come.
        t if t.is_empty() || t == start => Check::Missing,
        t => Check::from_problem(path_problem(t)),
    });
    begin_in(path.row(), false);
    let (c, sidebar) = (cx.clone(), sidebar.clone());
    form.on_submit(move || {
        let (cx, sidebar, vault, new) = (c.clone(), sidebar.clone(), vault.clone(), path.path());
        async move {
            let Some(new) = new else { return Ok(()) };
            let to = new.clone();
            write(&cx, move |s| s.folder_create(&vault, &to)).await.map_err(|e| e.to_string())?;
            let parent = Some(parent_path(&new).to_owned()).filter(|p| !p.is_empty());
            sidebar.emit(Msg::Expand(parent));
            cx.send(AppMsg::ReloadLists);
            Ok(())
        }
    });
    form.present(cx);
}

/// The path of a folder after its last name became `name`, which may have
/// slashes to put it deeper.
pub fn renamed_path(path: &str, name: &str) -> String {
    match parent_path(path) {
        "" => name.trim().to_owned(),
        parent => format!("{parent}/{}", name.trim()),
    }
}

/// Another name for a folder; all in it moves along.
pub fn rename_folder(cx: &AreaCx, sidebar: &Sidebar, path: String) {
    let Some(vault) = cx.state.read().vault.clone() else { return };
    let form = Form::new("rename-folder", "Rename Folder", "_Rename");
    let hint = move |form: &Form, from: &str, to: &str| {
        form.describe(&match from == to || to.is_empty() {
            true => format!("The folder {}.", text::quoted(from)),
            false => format!("Everything under {} moves to {}.", text::quoted(from), text::quoted(to)),
        });
    };
    let last = path.rsplit('/').next().unwrap_or(&path).to_owned();
    let name = name_row("rename-folder-name", "New Name", &last);
    hint(&form, &path, &path);
    let from = path.clone();
    form.entry(&name, move |text| match text.trim() {
        "" => Check::Missing,
        t => Check::from_problem(path_problem(&renamed_path(&from, t))),
    });
    let (weak, from) = (form.dialog().downgrade(), path.clone());
    let f = form.clone();
    // The dialog keeps the row, so the row must not keep the dialog.
    let f = std::rc::Rc::new(std::cell::RefCell::new(Some(f)));
    if let Some(dialog) = weak.upgrade() {
        let f = f.clone();
        dialog.connect_closed(move |_| drop(f.take()));
    }
    name.connect_changed(move |row| {
        if let Some(form) = &*f.borrow() {
            hint(form, &from, &renamed_path(&from, &row.text()));
        }
    });
    let (c, sidebar) = (cx.clone(), sidebar.clone());
    form.on_submit(move || {
        let (cx, sidebar, vault) = (c.clone(), sidebar.clone(), vault.clone());
        let (from, to) = (path.clone(), renamed_path(&path, &name.text()));
        async move {
            if from == to {
                return Ok(());
            }
            let (f, t) = (from.clone(), to.clone());
            let placed =
                write(&cx, move |s| changes::rename_folder(s, &vault, &f, &t)).await.map_err(|e| e.to_string())?;
            sidebar.emit(Msg::FolderMoved { from, to, placed });
            Ok(())
        }
    });
    form.present(cx);
}

#[cfg(test)]
mod tests {
    use super::renamed_path;

    #[test]
    fn a_new_name_keeps_the_parent() {
        assert_eq!(renamed_path("notes", "ideas"), "ideas");
        assert_eq!(renamed_path("notes/rust", " async "), "notes/async");
        assert_eq!(renamed_path("notes/rust", "lang/rust"), "notes/lang/rust");
    }
}
