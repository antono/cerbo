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

use cerbo_ui::{Area, AreaCx, AreaId, HeaderItems, MainView, Slot, style};
use relm4::{Component, ComponentController};

/// Build the area's widgets. The app calls it once, at start.
pub fn launch(cx: AreaCx) -> Area {
    style::add(include_str!("tree.css"));
    keys::contribute_help(&cx);
    let bar = temporary::bar(&cx);
    let trash = trash::Trash::builder().launch(cx.clone()).detach();
    let sidebar = sidebar::Sidebar::builder().launch(cx).detach();
    let (button, close) = (trash.model().button().clone(), trash.model().close().clone());

    let inbox = sidebar.sender().clone();
    let (tree, view) = (sidebar.widget().clone(), trash.widget().clone());
    Area::new(AreaId::Tree, move |msg| inbox.emit(sidebar::Msg::App(msg)))
        .part(Slot::Sidebar, &tree)
        .part(Slot::SidebarFooter, &button)
        .part_with(Slot::Main(MainView::Trash), &view, HeaderItems::new().end(&close))
        .part(Slot::Banner, &bar)
        .keep(sidebar)
        .keep(trash)
}
