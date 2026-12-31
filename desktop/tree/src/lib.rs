//! The left pane: page tree, views, creation of objects, trash and temporary objects.

mod changes;
mod dialogs;
mod drag;
mod head;
mod keys;
mod list;
mod menus;
mod row;
mod shown;
mod sidebar;
mod temporary;
mod text;
mod trash;

use cerbo_ui::{Area, AreaCx, AreaId, MainView, Slot, style};
use relm4::{Component, ComponentController};
use gtk::prelude::*;

/// Build the area's widgets. The app calls it once, at start.
pub fn launch(cx: AreaCx) -> Area {
    style::add(include_str!("tree.css"));
    keys::contribute_help(&cx);
    let bar = temporary::bar(&cx);
    let trash = trash::Trash::builder().launch(cx.clone()).detach();
    let sidebar = sidebar::Sidebar::builder().launch(cx).detach();
    sidebar.widget().append(trash.model().button());

    let inbox = sidebar.sender().clone();
    let (tree, view) = (sidebar.widget().clone(), trash.widget().clone());
    Area::new(AreaId::Tree, move |msg| inbox.emit(sidebar::Msg::App(msg)))
        .part(Slot::Sidebar, &tree)
        .part(Slot::Main(MainView::Trash), &view)
        .part(Slot::Banner, &bar)
        .keep(sidebar)
        .keep(trash)
}
