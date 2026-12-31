//! The list under the search field. It never takes the focus: the field keeps
//! it and moves the mark. (`cerbo_ui`'s `ChoiceList` ranks its entries itself
//! and has no snippets, types or hotkeys.)

use gtk::prelude::*;
use gtk::{gio, glib, pango};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    /// The end of the widget names: `search-row-<id>`.
    pub id: String,
    pub icon: &'static str,
    pub title: String,
    /// At the end of the row.
    pub aside: Option<Aside>,
    /// The heading over the text that was found.
    pub section: Option<String>,
    pub snippet: Option<Snippet>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aside {
    /// What the object is.
    Type(&'static str),
    /// `Ctrl+Shift+E`.
    Hotkey(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    pub text: String,
    /// The bytes in bold.
    pub bold: Vec<Range<usize>>,
}

#[derive(Clone)]
pub struct ResultList(Rc<Inner>);

struct Inner {
    root: gtk::ScrolledWindow,
    list: gtk::ListView,
    marks: gtk::SingleSelection,
    store: gio::ListStore,
    shown: RefCell<Vec<Row>>,
    /// The row a screen reader said last.
    said: RefCell<Option<String>>,
    /// The widget with the focus, which tells assistive technology what is
    /// marked.
    field: glib::WeakRef<gtk::Widget>,
}

/// The widgets of one row.
struct Parts {
    icon: gtk::Image,
    title: gtk::Label,
    section: gtk::Label,
    snippet: gtk::Label,
    aside: gtk::Label,
}

const PARTS: &str = "cerbo-search-parts";

fn text_label(classes: &[&str]) -> gtk::Label {
    gtk::Label::builder().xalign(0.0).ellipsize(pango::EllipsizeMode::End).css_classes(classes.to_vec()).build()
}

fn build() -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let texts = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    let parts = Parts {
        icon: gtk::Image::new(),
        title: text_label(&[]),
        section: text_label(&["caption", "dimmed"]),
        snippet: text_label(&["caption"]),
        aside: text_label(&["caption", "dimmed"]),
    };
    parts.snippet.set_wrap(true);
    parts.snippet.set_wrap_mode(pango::WrapMode::WordChar);
    parts.snippet.set_lines(2);
    parts.aside.set_ellipsize(pango::EllipsizeMode::None);
    texts.append(&parts.title);
    texts.append(&parts.section);
    texts.append(&parts.snippet);
    row.append(&parts.icon);
    row.append(&texts);
    row.append(&parts.aside);
    // Safety: only `fill` reads it, as the same type.
    unsafe { row.set_data(PARTS, parts) };
    row
}

fn fill(widget: &gtk::Box, row: &Row) {
    // Safety: `build` put it there, and it lives as long as the widget.
    let Some(parts) = (unsafe { widget.data::<Parts>(PARTS).map(|p| p.as_ref()) }) else { return };
    widget.set_widget_name(&format!("search-row-{}", row.id));
    parts.icon.set_icon_name(Some(row.icon));
    let show = |label: &gtk::Label, what: &str, text: Option<&str>| {
        label.set_widget_name(&format!("search-{what}-{}", row.id));
        label.set_label(text.unwrap_or_default());
        label.set_visible(text.is_some());
    };
    show(&parts.title, "title", Some(&row.title));
    show(&parts.section, "section", row.section.as_deref());
    show(&parts.snippet, "snippet", row.snippet.as_ref().map(|s| s.text.as_str()));
    let bold = pango::AttrList::new();
    for range in row.snippet.iter().flat_map(|s| &s.bold) {
        let mut attribute = pango::AttrInt::new_weight(pango::Weight::Bold);
        attribute.set_start_index(range.start as u32);
        attribute.set_end_index(range.end as u32);
        bold.insert(attribute);
    }
    parts.snippet.set_attributes(Some(&bold));
    match &row.aside {
        Some(Aside::Type(name)) => show(&parts.aside, "type", Some(name)),
        Some(Aside::Hotkey(keys)) => show(&parts.aside, "hotkey", Some(keys)),
        None => show(&parts.aside, "aside", None),
    }
}

/// What a screen reader says after the title.
fn description(row: &Row) -> String {
    let aside = row.aside.as_ref().map(|a| match a {
        Aside::Type(name) => *name,
        Aside::Hotkey(keys) => keys.as_str(),
    });
    let parts = [aside, row.section.as_deref(), row.snippet.as_ref().map(|s| s.text.as_str())];
    parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

impl ResultList {
    /// `field` is the widget that has the focus; `picked` gets the place of a
    /// row that was clicked.
    pub fn new(field: &impl IsA<gtk::Widget>, picked: impl Fn(u32) + 'static) -> Self {
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let marks = gtk::SingleSelection::new(Some(store.clone()));
        let factory = gtk::SignalListItemFactory::new();
        let list = gtk::ListView::builder()
            .name("search-results")
            .model(&marks)
            .factory(&factory)
            .single_click_activate(true)
            .can_focus(false)
            .css_classes(["choices", "search-results"])
            .build();
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .vexpand(true)
            .build();
        list.connect_activate(move |_, position| picked(position));
        field.upcast_ref::<gtk::Widget>().update_relation(&[gtk::accessible::Relation::Controls(&[list.upcast_ref()])]);
        let me = Self(Rc::new(Inner {
            root,
            list,
            marks,
            store,
            shown: RefCell::default(),
            said: RefCell::default(),
            field: field.clone().upcast::<gtk::Widget>().downgrade(),
        }));

        factory.connect_setup(|_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
            item.set_focusable(false);
            item.set_child(Some(&build()));
        });
        factory.connect_bind(move |_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
            let (Some(boxed), Some(child)) =
                (item.item().and_downcast::<glib::BoxedAnyObject>(), item.child().and_downcast::<gtk::Box>())
            else {
                return;
            };
            let row = boxed.borrow::<Row>();
            fill(&child, &row);
            item.set_accessible_label(&row.title);
            item.set_accessible_description(&description(&row));
        });
        me
    }

    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.0.root
    }

    /// Show these rows. The mark goes to the first one; with `keep` it stays on
    /// its row, or near it when that one is gone.
    pub fn show(&self, rows: Vec<Row>, keep: bool) {
        let marked = self.marked().filter(|_| keep).map(|at| {
            let before = self.0.shown.borrow();
            let id = before.get(at as usize).map(|r| r.id.as_str());
            rows.iter().position(|r| Some(r.id.as_str()) == id).map_or(at, |new| new as u32)
        });
        if *self.0.shown.borrow() != rows {
            let items: Vec<_> = rows.iter().cloned().map(glib::BoxedAnyObject::new).collect();
            self.0.store.splice(0, self.0.store.n_items(), &items);
            self.0.shown.replace(rows);
        }
        if let Some(last) = self.len().checked_sub(1) {
            self.mark(marked.unwrap_or(0).min(last));
        }
    }

    fn len(&self) -> u32 {
        self.0.store.n_items()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn marked(&self) -> Option<u32> {
        Some(self.0.marks.selected()).filter(|p| *p < self.len())
    }

    /// Move the mark down (1) or up (-1), round at the ends.
    pub fn step(&self, by: i64) {
        let count = i64::from(self.len());
        if count > 0 {
            let now = self.marked().map_or(-1, i64::from);
            self.mark((now + by).rem_euclid(count) as u32);
        }
    }

    fn mark(&self, position: u32) {
        self.0.list.scroll_to(position, gtk::ListScrollFlags::SELECT, None);
        // The focus stays in the field, so the marked row is said aloud. The
        // relation `ActiveDescendant` would do it, but GTK 4.24 keeps a dead
        // pointer to the row when the list drops it, and crashes.
        let row = self.0.shown.borrow().get(position as usize).cloned();
        let (Some(row), Some(field)) = (row, self.0.field.upgrade()) else { return };
        if self.0.said.replace(Some(row.id.clone())).as_ref() != Some(&row.id) {
            let text = [row.title.clone(), description(&row)].join(", ");
            field.announce(&text, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }
}
