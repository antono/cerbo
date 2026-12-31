//! The menus of the rows and of the space below them.

use crate::changes;
use crate::keys::Command;
use crate::shown::{Shown, node_place};
use crate::sidebar::Msg;
use cerbo_core::object::ObjectType;
use cerbo_core::rpc::PageRef;
use cerbo_services::model::page_tree::{FolderRow, ObjectNode, Step, TreeRow};
use cerbo_services::model::view_tree::addable_views;
use cerbo_ui::widgets::{Menu, MenuEntry};
use cerbo_ui::{AppMsg, AreaCx, Panel, Viewer, markdown_link};
use gtk::prelude::*;

/// Makes the menus.
#[derive(Clone)]
pub struct Menus {
    pub cx: AreaCx,
    pub shown: Shown,
    pub sidebar: relm4::Sender<Msg>,
}

impl Menus {
    fn send(&self, label: &str, msg: AppMsg) -> MenuEntry {
        let cx = self.cx.clone();
        MenuEntry::new(label, move || cx.send(msg.clone()))
    }

    pub fn of_row(&self, row: &TreeRow) -> Menu {
        match row {
            TreeRow::Object(o) if o.missing => self.of_node(Menu::new(), row),
            TreeRow::Object(o) => self.of_object(o, row),
            TreeRow::Folder(_) if self.shown.in_view() => self.of_node(Menu::new(), row),
            TreeRow::Folder(f) => self.of_folder(f, row),
        }
    }

    fn steps(&self, row: &TreeRow) -> [MenuEntry; 2] {
        [("Move _Up", Step::Up, "<Alt>Up"), ("Move _Down", Step::Down, "<Alt>Down")].map(|(label, step, accel)| {
            let (sidebar, key) = (self.sidebar.clone(), row.key());
            MenuEntry::new(label, move || sidebar.emit(Msg::Step { key: Some(key.clone()), step }))
                .enabled(self.shown.can_move(row, step))
                .accel(accel)
        })
    }

    /// What applies to the place of a row in a view, not to the object. Nothing
    /// for what a query found.
    fn of_node(&self, menu: Menu, row: &TreeRow) -> Menu {
        if node_place(row).is_none() {
            return menu;
        }
        let (sidebar, key) = (self.sidebar.clone(), row.key());
        let remove = MenuEntry::new("Remove From _View", move || sidebar.emit(Msg::RemoveNode(key.clone())));
        menu.section(self.steps(row)).section([remove])
    }

    fn of_object(&self, object: &ObjectNode, row: &TreeRow) -> Menu {
        let uuid = object.uuid.clone();
        let some = || Some(uuid.clone());
        let page = PageRef { path: uuid.clone(), title: object.title.clone(), ..Default::default() };
        let cx = self.cx.clone();
        let chat = MenuEntry::new("Add to _Chat", move || {
            cx.send(AppMsg::AddToChat(page.clone()));
            cx.send(AppMsg::ShowPanel(Panel::Agent));
        });
        let menu = Menu::new().section([self.send("_Open", AppMsg::open(&uuid)), chat]).section([
            self.send("_Move to…", AppMsg::AskMove { uuid: some() }).accel("m"),
            self.send("_Rename…", AppMsg::AskRename { uuid: some() }).accel("r"),
            self.copy_link(&uuid),
        ]);
        let menu = match self.shown.in_view() {
            true => self.of_node(menu, row),
            false => menu.section(self.steps(row)),
        };
        let shown = self.shown.view_id();
        let add = {
            let state = self.cx.state.read();
            addable_views(&state.views, shown.as_deref())
                .into_iter()
                .map(|v| {
                    let msg = AppMsg::AddToView { view: v.uuid.clone(), uuid: uuid.clone() };
                    self.send(&v.title.replace('_', "__"), msg)
                })
                .collect::<Vec<_>>()
        };
        let menu = match add.is_empty() {
            true => menu,
            false => menu.section([MenuEntry::submenu("_Add to View", Menu::new().section(add))]),
        };
        let delete = self.send("Move to _Trash", AppMsg::Delete { uuid: some() });
        // In a view the key takes the row out of the view instead.
        menu.section([if self.shown.in_view() { delete } else { delete.accel("Delete") }])
    }

    fn copy_link(&self, uuid: &str) -> MenuEntry {
        let (cx, uuid) = (self.cx.clone(), uuid.to_owned());
        MenuEntry::new("Copy _Link", move || {
            let link = {
                let state = cx.state.read();
                let Some(object) = state.object(&uuid) else { return };
                markdown_link(&object.title, &uuid, Viewer::of(object) == Some(Viewer::Image))
            };
            cx.window.clipboard().set_text(&link);
            cx.toast("Link copied");
        })
    }

    fn of_folder(&self, folder: &FolderRow, row: &TreeRow) -> Menu {
        let path = folder.path.clone();
        let some = || Some(path.clone());
        let new = |object_type| AppMsg::NewObject { object_type, folder: some() };
        let menu = Menu::new()
            .section([
                self.send("New _Note Here", AppMsg::NewNote { folder: some() }),
                self.send("New _Database Here", new(ObjectType::Database)),
                self.send("New _Canvas Here", new(ObjectType::Canvas)),
                self.send("New _Folder Here…", AppMsg::AskNewFolder { parent: path.clone() }),
            ])
            .section([self.send("_Rename Folder…", AppMsg::AskRenameFolder { path: path.clone() }).accel("r")])
            .section(self.steps(row));
        // Also hidden objects count: only an empty folder can be deleted.
        if folder.objects > 0 {
            return menu;
        }
        let (cx, path) = (self.cx.clone(), folder.path.clone());
        menu.section([MenuEntry::new("D_elete Folder", move || changes::delete_folder(&cx, path.clone()))])
    }

    /// Below the rows. A view has no such menu: a new object goes to a folder.
    pub fn of_space(&self) -> Option<Menu> {
        if self.shown.in_view() || self.cx.state.read().vault.is_none() {
            return None;
        }
        let new = |object_type| AppMsg::NewObject { object_type, folder: None };
        Some(
            Menu::new()
                .section([
                    self.send("New _Note", AppMsg::NewNote { folder: None }).accel("<Control>n"),
                    self.send("New _View", new(ObjectType::View)),
                    self.send("New _Database", new(ObjectType::Database)),
                    self.send("New _Canvas", new(ObjectType::Canvas)),
                ])
                .section([self.send("New _Folder…", AppMsg::AskNewFolder { parent: String::new() })]),
        )
    }
}

/// What a key does to a row that is not of the tree itself.
pub fn run(cx: &AreaCx, shown: &Shown, sidebar: &relm4::Sender<Msg>, command: Command, row: &TreeRow) {
    let in_view = shown.in_view();
    match (command, row) {
        (Command::Delete, _) if in_view => sidebar.emit(Msg::RemoveNode(row.key())),
        (Command::Rename | Command::Move, TreeRow::Folder(f)) if !in_view => {
            cx.send(AppMsg::AskRenameFolder { path: f.path.clone() });
        }
        (_, TreeRow::Folder(_)) => {}
        (_, TreeRow::Object(o)) if o.missing => {}
        (Command::Rename, TreeRow::Object(o)) => cx.send(AppMsg::AskRename { uuid: Some(o.uuid.clone()) }),
        (Command::Move, TreeRow::Object(o)) => cx.send(AppMsg::AskMove { uuid: Some(o.uuid.clone()) }),
        (Command::Delete, TreeRow::Object(o)) => cx.send(AppMsg::Delete { uuid: Some(o.uuid.clone()) }),
        (Command::Tree(_) | Command::Step(_), _) => {}
    }
}
