//! Above the tree: which view it shows, the view's own menu, and the filter.

use crate::sidebar::Msg;
use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::view::ViewMeta;
use cerbo_ui::widgets::{Menu, MenuEntry, menu_popover, more_button};
use cerbo_ui::{AppMsg, AreaCx, icons};
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

const ALL_NOTES: &str = "All Notes";

pub struct Head {
    pub root: gtk::Box,
    chosen: gtk::Label,
    menu: gtk::MenuButton,
    filter: gtk::MenuButton,
    /// The types in the vault, and whether each is shown.
    types: Rc<RefCell<Vec<(ObjectType, bool)>>>,
}

/// The types to offer in the filter: those the vault has, in core's order.
fn present(objects: &[ObjectEntry], hidden: &[ObjectType]) -> Vec<(ObjectType, bool)> {
    ObjectType::ALL
        .into_iter()
        .filter(|t| *t != ObjectType::View && objects.iter().any(|o| o.object_type == *t))
        .map(|t| (t, !hidden.contains(&t)))
        .collect()
}

/// The person's own views, by title.
fn own(views: &[ViewMeta]) -> Vec<(String, String)> {
    views.iter().filter(|v| !v.default).map(|v| (v.uuid.clone(), v.title.clone())).collect()
}

fn named(button: &gtk::MenuButton, text: &str) {
    button.set_tooltip_text(Some(text));
    button.update_property(&[gtk::accessible::Property::Label(text)]);
}

/// A menu would close at the first click, and several types are often switched
/// one after another.
fn types_popover(types: &[(ObjectType, bool)], input: &relm4::Sender<Msg>) -> gtk::Popover {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let heading = gtk::Label::builder().label("Show Types").xalign(0.0).css_classes(["heading"]).build();
    // The marks of the checks begin there.
    heading.set_margin_start(4);
    list.append(&heading);
    for &(object_type, on) in types {
        let check = gtk::CheckButton::builder()
            .name(format!("tree-filter-{}", object_type.info().plural.to_lowercase()))
            .label(object_type.info().plural)
            .active(on)
            .build();
        let input = input.clone();
        check.connect_toggled(move |check| input.emit(Msg::Show(object_type, check.is_active())));
        list.append(&check);
    }
    gtk::Popover::builder().name("tree-filter-menu").css_classes(["tree-types"]).child(&list).build()
}

impl Head {
    pub fn new(cx: &AreaCx, sidebar: &relm4::Sender<Msg>) -> Self {
        let chosen = gtk::Label::builder()
            .name("view-switcher-title")
            .label(ALL_NOTES)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        let views = gtk::MenuButton::builder()
            .name("view-switcher-select")
            .child(&chosen)
            .always_show_arrow(true)
            .hexpand(true)
            .css_classes(["flat"])
            .build();
        named(&views, "Sidebar View");
        let c = cx.clone();
        views.set_create_popup_func(move |button| {
            let (now, all) = {
                let state = c.state.read();
                (state.active_view.clone().unwrap_or_default(), own(&state.views))
            };
            let cx = c.clone();
            // In a label "_" marks the access key.
            let all = all.into_iter().map(|(id, title)| (id, title.replace('_', "__")));
            let choices = [(String::new(), ALL_NOTES.to_owned())].into_iter().chain(all);
            let choose = MenuEntry::radio(now, choices, move |id| {
                let view = Some(id.to_owned()).filter(|id| !id.is_empty());
                cx.send(AppMsg::SetActiveView { view });
            });
            let popover = menu_popover("view-switcher-menu", Menu::new().section([choose]));
            button.set_popover(Some(&popover));
        });

        let c = cx.clone();
        let menu = more_button("view-menu", "View Menu", move || {
            let send = |label: &str, msg: AppMsg| {
                let cx = c.clone();
                MenuEntry::new(label, move || cx.send(msg.clone()))
            };
            Menu::new()
                .section([send("_Rename View…", AppMsg::AskRenameView { view: None })])
                .section([send("Move View to _Trash", AppMsg::DeleteView { view: None })])
        });
        menu.set_visible(false);

        let types = Rc::<RefCell<Vec<(ObjectType, bool)>>>::default();
        let filter = gtk::MenuButton::builder()
            .name("tree-filter")
            .icon_name(icons::FILTER)
            .css_classes(["flat"])
            .tooltip_text("Show Types")
            .valign(gtk::Align::Center)
            .build();
        named(&filter, "Show Types");
        let (t, input) = (types.clone(), sidebar.clone());
        filter.set_create_popup_func(move |button| {
            button.set_popover(Some(&types_popover(&t.borrow(), &input)));
        });

        let root = gtk::Box::builder().name("tree-head").css_classes(["tree-head"]).spacing(6).build();
        root.append(&views);
        root.append(&menu);
        root.append(&filter);
        Self { root, chosen, menu, filter, types }
    }

    /// Follow the active view.
    pub fn show_view(&self, cx: &AreaCx) {
        let state = cx.state.read();
        let view = state.active_view.as_ref().and_then(|id| state.views.iter().find(|v| v.uuid == *id && !v.default));
        self.chosen.set_label(view.map_or(ALL_NOTES, |v| &v.title));
        self.chosen.set_tooltip_text(view.map(|v| v.title.as_str()));
        self.menu.set_visible(view.is_some());
        // A view shows what it holds, whatever its type.
        self.filter.set_visible(view.is_none());
    }

    pub fn show_types(&self, objects: &[ObjectEntry], hidden: &[ObjectType]) {
        let types = present(objects, hidden);
        let some_hidden = types.iter().any(|(_, on)| !on);
        self.types.replace(types);
        if some_hidden {
            self.filter.add_css_class("accent");
        } else {
            self.filter.remove_css_class("accent");
        }
        named(&self.filter, if some_hidden { "Show Types (Some Are Hidden)" } else { "Show Types" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(object_type: ObjectType) -> ObjectEntry {
        ObjectEntry {
            uuid: "u".into(),
            title: "T".into(),
            object_type,
            virtual_path: None,
            has_page: false,
            file: None,
        }
    }

    #[test]
    fn the_filter_offers_what_the_vault_has() {
        let objects = [ObjectType::Canvas, ObjectType::View, ObjectType::Note, ObjectType::Note].map(object);
        let hidden = [ObjectType::Canvas, ObjectType::Attachment];
        assert_eq!(present(&objects, &hidden), [(ObjectType::Note, true), (ObjectType::Canvas, false)]);
    }
}
