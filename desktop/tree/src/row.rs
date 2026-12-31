//! The widget of one row.

use crate::text;
use cerbo_services::model::page_tree::{FolderRow, ObjectNode, TreeRow};
use cerbo_ui::{icons, widgets};
use gtk::accessible::{Property, State};
use gtk::prelude::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

/// A button that shows while the pointer is over the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowButton {
    NewNote,
    RenameFolder,
    Move,
    Rename,
    Delete,
}

const OF_FOLDER: [(RowButton, &str, &str, &str); 2] = [
    (RowButton::NewNote, "new", icons::NEW_NOTE, "New Note Here"),
    (RowButton::RenameFolder, "rename", icons::RENAME, "Rename Folder…"),
];

const OF_OBJECT: [(RowButton, &str, &str, &str); 3] = [
    (RowButton::Move, "move", icons::MOVE, "Move to…"),
    (RowButton::Rename, "rename", icons::RENAME, "Rename…"),
    (RowButton::Delete, "delete", icons::DELETE, "Move to Trash"),
];

/// Pixels a level goes in.
const LEVEL: i32 = 12;
/// Where the icon of a row at the root begins: after the arrow of a folder.
const ARROW: i32 = 22;

/// The left edge of a row's content, for the line that shows a drop.
pub fn indent(depth: usize) -> i32 {
    depth as i32 * LEVEL
}

pub struct RowWidget {
    pub root: gtk::Box,
    arrow: gtk::Image,
    icon: gtk::Image,
    label: gtk::Label,
    note: gtk::Label,
    buttons: OnceCell<gtk::Box>,
    current: RefCell<Option<TreeRow>>,
    active: Cell<bool>,
    pressed: Rc<dyn Fn(RowButton, &TreeRow)>,
}

impl RowWidget {
    /// `buttons` answers whether hover buttons show now; `pressed` does what one
    /// of them says.
    pub fn new(buttons: impl Fn() -> bool + 'static, pressed: Rc<dyn Fn(RowButton, &TreeRow)>) -> Rc<Self> {
        let me = Rc::new(Self {
            root: gtk::Box::builder().spacing(6).css_classes(["tree-row"]).build(),
            arrow: gtk::Image::new(),
            icon: gtk::Image::new(),
            label: gtk::Label::builder()
                .xalign(0.0)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .single_line_mode(true)
                .build(),
            note: gtk::Label::builder()
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .single_line_mode(true)
                .css_classes(["caption", "dimmed"])
                .visible(false)
                .build(),
            buttons: OnceCell::new(),
            current: RefCell::default(),
            active: Cell::new(false),
            pressed,
        });
        for part in
            [me.arrow.upcast_ref::<gtk::Widget>(), me.icon.upcast_ref(), me.label.upcast_ref(), me.note.upcast_ref()]
        {
            me.root.append(part);
        }
        let pointer = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(&me);
        pointer.connect_enter(move |motion, _, _| {
            let touch = motion.current_event_device().is_some_and(|d| d.source() == gtk::gdk::InputSource::Touchscreen);
            if let Some(me) = weak.upgrade().filter(|_| !touch && buttons()) {
                me.show_buttons();
            }
        });
        let weak = Rc::downgrade(&me);
        pointer.connect_leave(move |_| {
            if let Some(me) = weak.upgrade() {
                me.hide_buttons();
            }
        });
        me.root.add_controller(pointer);
        // GTK gives every row of a list the role of a list item, and takes another
        // one only until assistive technology first asks for the row.
        me.root.connect_root_notify(|root| {
            if root.root().is_none() {
                return;
            }
            if let Some(item) = root.parent().filter(|i| i.accessible_role() == gtk::AccessibleRole::ListItem) {
                item.set_accessible_role(gtk::AccessibleRole::TreeItem);
            }
        });
        let weak = Rc::downgrade(&me);
        me.root.connect_map(move |_| {
            if let Some(me) = weak.upgrade() {
                me.tell();
            }
        });
        me
    }

    pub fn key(&self) -> Option<String> {
        self.current.borrow().as_ref().map(TreeRow::key)
    }

    pub fn depth(&self) -> usize {
        self.current.borrow().as_ref().map_or(0, TreeRow::depth)
    }

    fn show_buttons(self: &Rc<Self>) {
        let bar = self.buttons.get_or_init(|| {
            let bar =
                gtk::Box::builder().spacing(6).css_classes(["tree-row-buttons"]).valign(gtk::Align::Center).build();
            for (which, name, icon, tooltip) in OF_FOLDER.iter().chain(&OF_OBJECT) {
                let button = widgets::icon_button(&format!("tree-hover-{name}"), icon, tooltip);
                // The keys and the menu of the row do the same.
                button.set_focusable(false);
                let (weak, which) = (Rc::downgrade(self), *which);
                button.connect_clicked(move |_| {
                    let Some(me) = weak.upgrade() else { return };
                    let row = me.current.borrow().clone();
                    if let Some(row) = row {
                        (me.pressed)(which, &row);
                    }
                });
                bar.append(&button);
            }
            self.root.append(&bar);
            bar
        });
        let folder = matches!(*self.current.borrow(), Some(TreeRow::Folder(_)));
        let mut child = bar.first_child();
        let mut index = 0;
        while let Some(button) = child {
            button.set_visible((index < OF_FOLDER.len()) == folder);
            index += 1;
            child = button.next_sibling();
        }
        bar.set_visible(true);
    }

    pub fn hide_buttons(&self) {
        if let Some(bar) = self.buttons.get() {
            bar.set_visible(false);
        }
    }

    pub fn clear(&self) {
        self.hide_buttons();
        self.current.replace(None);
    }

    /// Show this row. `active`: it is the open object.
    pub fn fill(&self, row: &TreeRow, active: bool) {
        self.root.set_margin_start(indent(row.depth()));
        match row {
            TreeRow::Folder(folder) => self.fill_folder(folder),
            TreeRow::Object(object) => self.fill_object(object),
        }
        self.root.set_widget_name(&row_name(row));
        self.current.replace(Some(row.clone()));
        self.active.set(active);
        if self.root.is_mapped() {
            self.tell();
        }
    }

    /// Tell assistive technology about the row. That is the list's own widget
    /// around this one, which has the focus. It must be on screen: while a row
    /// is bound for the first time nobody owns that widget yet, and only to ask
    /// for it would free it.
    fn tell(&self) {
        let (Some(row), Some(item)) = (&*self.current.borrow(), self.root.parent()) else { return };
        let (label, expanded) = match row {
            TreeRow::Folder(f) => (f.name.clone(), Some(f.expanded)),
            TreeRow::Object(o) if o.missing => (o.title.clone(), None),
            TreeRow::Object(o) => (text::spoken(&o.title, o.object_type), None),
        };
        item.update_property(&[Property::Label(&label), Property::Level(row.depth() as i32 + 1)]);
        item.update_state(&[State::Expanded(expanded), State::Selected(Some(self.active.get()))]);
    }

    fn fill_folder(&self, folder: &FolderRow) {
        self.arrow.set_visible(true);
        self.arrow.set_icon_name(Some(if folder.expanded { icons::COLLAPSE } else { icons::EXPAND }));
        self.arrow.set_opacity(if folder.has_children { 1.0 } else { 0.0 });
        self.icon.set_margin_start(0);
        self.icon.set_icon_name(Some(match (folder.in_view.query, folder.expanded && folder.has_children) {
            (true, _) => icons::FIND,
            (false, true) => icons::FOLDER_OPEN,
            (false, false) => icons::FOLDER,
        }));
        self.label.set_label(&folder.name);
        self.label.set_css_classes(&[]);
        self.root.set_tooltip_text(match folder.in_view.at.is_some() || folder.in_view.query {
            true => None,
            false => Some(&folder.path),
        });
        let note = folder.in_view.note.as_deref();
        let problem = note.and_then(text::query_problem);
        let failed = problem.is_some();
        self.note.set_label(if failed { "Query failed" } else { note.unwrap_or_default() });
        self.note.set_visible(note.is_some());
        self.note.set_tooltip_text(problem.as_deref());
        self.note.set_css_classes(if failed { &["caption", "error"] } else { &["caption", "dimmed"] });
    }

    fn fill_object(&self, object: &ObjectNode) {
        self.arrow.set_visible(false);
        self.icon.set_margin_start(ARROW);
        self.icon.set_icon_name(Some(match object.missing {
            true => icons::WARNING,
            false => icons::of_object(object.object_type, Some(&object.title)),
        }));
        self.label.set_label(&object.title);
        self.label.set_css_classes(if object.missing { &["dimmed", "tree-missing"] } else { &[] });
        self.root.set_tooltip_text(Some(&object.title));
        self.note.set_visible(false);
    }
}

/// The name of a row's widget. A view may show an object more than once, so
/// there it is the place.
pub fn row_name(row: &TreeRow) -> String {
    match row {
        TreeRow::Folder(f) => format!("tree-folder-{}", f.path),
        TreeRow::Object(o) if o.key == o.uuid => format!("tree-row-{}", o.uuid),
        TreeRow::Object(o) => format!("tree-node-{}", o.key.trim_start_matches("v:")),
    }
}
