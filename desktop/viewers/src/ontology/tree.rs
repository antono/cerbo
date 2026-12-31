//! The list of classes, nested under their parents, and of the properties.

use super::model::{
    TreeNode, TreeRow, Usage, build_tree, filter_tree, matches, open_at_first, other_label, reveal_keys, visible_rows,
};
use adw::prelude::*;
use cerbo_core::ontology::OntologyData;
use cerbo_ui::icons;
use cerbo_ui::widgets::icon_button;
use gtk::{gdk, gio, glib, pango};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

#[derive(Debug, Clone, PartialEq)]
enum Row {
    Class {
        row: TreeRow,
        pages: usize,
    },
    /// The heading of the properties, which folds them.
    Fold {
        count: usize,
        open: bool,
    },
    Property {
        iri: String,
        name: String,
        label: Option<String>,
    },
    Note(&'static str),
}

impl Row {
    fn iri(&self) -> Option<&str> {
        match self {
            Row::Class { row, .. } => Some(&row.iri),
            Row::Property { iri, .. } => Some(iri),
            Row::Fold { .. } | Row::Note(_) => None,
        }
    }

    fn key(&self) -> Option<&str> {
        match self {
            Row::Class { row, .. } => Some(&row.key),
            other => other.iri(),
        }
    }
}

struct Property {
    iri: String,
    name: String,
    label: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TreeEvent {
    /// Another class or property is selected.
    Selected(String),
    /// A row was clicked or Enter was pressed on it, also on the selected one.
    Opened(String),
}

/// What is selected: the term, and which of its rows if it has several.
#[derive(Debug, Clone, Default)]
struct Selected {
    iri: String,
    key: Option<String>,
}

pub struct Tree {
    me: Weak<Self>,
    root: gtk::ScrolledWindow,
    list: gtk::ListView,
    store: gio::ListStore,
    selection: gtk::SingleSelection,
    /// What `store` has.
    rows: RefCell<Vec<Row>>,
    roots: RefCell<Vec<TreeNode>>,
    properties: RefCell<Vec<Property>>,
    usage: RefCell<Usage>,
    expanded: RefCell<BTreeSet<String>>,
    properties_open: Cell<bool>,
    query: RefCell<String>,
    selected: RefCell<Option<Selected>>,
    /// The rows change: what the list then selects is not the person's choice.
    filling: Cell<bool>,
    on_event: Box<dyn Fn(TreeEvent)>,
}

impl Tree {
    pub fn new(on_event: impl Fn(TreeEvent) + 'static) -> Rc<Self> {
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::builder().model(&store).autoselect(false).can_unselect(true).build();
        let list = gtk::ListView::builder().name("ontology-tree").model(&selection).build();
        list.add_css_class("navigation-sidebar");
        list.update_property(&[gtk::accessible::Property::Label("Classes and Properties")]);
        let root = gtk::ScrolledWindow::builder().child(&list).vexpand(true).build();
        root.set_hscrollbar_policy(gtk::PolicyType::Never);
        let tree = Rc::new_cyclic(|me: &Weak<Self>| Self {
            me: me.clone(),
            root,
            list,
            store,
            selection,
            rows: RefCell::default(),
            roots: RefCell::default(),
            properties: RefCell::default(),
            usage: RefCell::default(),
            expanded: RefCell::default(),
            properties_open: Cell::new(true),
            query: RefCell::default(),
            selected: RefCell::default(),
            filling: Cell::new(false),
            on_event: Box::new(on_event),
        });
        tree.listen();
        tree
    }

    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.root
    }

    fn listen(&self) {
        let factory = gtk::SignalListItemFactory::new();
        let me = self.me.clone();
        factory.connect_bind(move |_, item| {
            let (Some(me), Some(item)) = (me.upgrade(), item.downcast_ref::<gtk::ListItem>()) else { return };
            let Some(row) = item.item().and_downcast::<glib::BoxedAnyObject>() else { return };
            me.bind(item, &row.borrow::<Row>());
        });
        factory.connect_unbind(|_, item| {
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                item.set_child(None::<&gtk::Widget>);
            }
        });
        self.list.set_factory(Some(&factory));

        let me = self.me.clone();
        self.selection.connect_selected_notify(move |selection| {
            let Some(me) = me.upgrade().filter(|me| !me.filling.get()) else { return };
            let row = me.rows.borrow().get(selection.selected() as usize).cloned();
            let Some(iri) = row.as_ref().and_then(Row::iri).map(str::to_owned) else { return };
            let key = row.as_ref().and_then(Row::key).map(str::to_owned);
            me.selected.replace(Some(Selected { iri: iri.clone(), key }));
            (me.on_event)(TreeEvent::Selected(iri));
        });
        let me = self.me.clone();
        self.list.connect_activate(move |_, position| me.upgrade().iter().for_each(|me| me.open(position)));

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = self.me.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(me) = me.upgrade() else { return glib::Propagation::Proceed };
            let row = me.rows.borrow().get(me.selection.selected() as usize).cloned();
            let Some(Row::Class { row, .. }) = row else { return glib::Propagation::Proceed };
            let toggles = match key {
                gdk::Key::Right | gdk::Key::KP_Right => row.has_children && !row.open,
                gdk::Key::Left | gdk::Key::KP_Left => row.open,
                _ => false,
            };
            if !toggles || me.is_searching() {
                return glib::Propagation::Proceed;
            }
            me.toggle(&row.key);
            glib::Propagation::Stop
        });
        self.list.add_controller(keys);
    }

    fn open(&self, position: u32) {
        let row = self.rows.borrow().get(position as usize).cloned();
        if let Some(iri) = row.as_ref().and_then(Row::iri).map(str::to_owned) {
            let key = row.as_ref().and_then(Row::key).map(str::to_owned);
            self.selected.replace(Some(Selected { iri: iri.clone(), key }));
            (self.on_event)(TreeEvent::Opened(iri));
        }
    }

    fn is_searching(&self) -> bool {
        !self.query.borrow().trim().is_empty()
    }

    // ── What it shows ──────────────────────────────────────────────────────

    /// Show a vocabulary. With `first` nothing of the last one stays.
    pub fn show(&self, data: &OntologyData, first: bool) {
        let roots = build_tree(data);
        let v = &data.vocabulary;
        if first {
            self.selected.replace(None);
            self.query.replace(String::new());
            self.expanded.replace(open_at_first(&roots, v.classes.len()));
            self.properties_open.set(true);
        }
        self.roots.replace(roots);
        let mut properties: Vec<Property> = v
            .properties
            .iter()
            .map(|p| Property { iri: p.iri.clone(), name: p.name.clone(), label: p.label.clone() })
            .collect();
        properties.sort_by_key(|p| p.name.to_lowercase());
        self.properties.replace(properties);
        self.fill();
    }

    pub fn set_usage(&self, usage: Usage) {
        self.usage.replace(usage);
        self.fill();
    }

    pub fn search(&self, query: &str) {
        self.query.replace(query.to_owned());
        self.fill();
    }

    /// Select a term from outside and bring its row into view.
    pub fn select(&self, iri: Option<&str>) {
        let same = self.selected.borrow().as_ref().map(|s| s.iri.as_str()) == iri;
        if !same {
            self.selected.replace(iri.map(|iri| Selected { iri: iri.to_owned(), key: None }));
        }
        if let Some(iri) = iri.filter(|_| !same) {
            let above = reveal_keys(&self.roots.borrow(), iri);
            self.expanded.borrow_mut().extend(above);
            if self.properties.borrow().iter().any(|p| p.iri == iri) {
                self.properties_open.set(true);
            }
        }
        self.fill();
        let position = self.selection.selected();
        if !same && position != gtk::INVALID_LIST_POSITION {
            self.list.scroll_to(position, gtk::ListScrollFlags::NONE, None);
        }
    }

    fn toggle(&self, key: &str) {
        let has_focus = self.list.focus_child().is_some();
        let mut expanded = self.expanded.borrow_mut();
        if !expanded.remove(key) {
            expanded.insert(key.to_owned());
        }
        drop(expanded);
        self.fill();
        // The row that had the focus was made again.
        let position = self.selection.selected();
        if has_focus && position != gtk::INVALID_LIST_POSITION {
            self.list.scroll_to(position, gtk::ListScrollFlags::FOCUS, None);
        }
    }

    fn wanted(&self) -> Vec<Row> {
        let query = self.query.borrow();
        let searching = self.is_searching();
        let (roots, usage) = (self.roots.borrow(), self.usage.borrow());
        let classes = if searching {
            visible_rows(&filter_tree(&roots, &query), &BTreeSet::new(), true)
        } else {
            visible_rows(&roots, &self.expanded.borrow(), false)
        };
        let mut rows: Vec<Row> = Vec::new();
        if classes.is_empty() {
            rows.push(Row::Note(if searching { "No class matches." } else { "No classes." }));
        }
        rows.extend(classes.into_iter().map(|row| {
            let pages = if row.external { 0 } else { usage.get(&row.iri).map_or(0, Vec::len) };
            Row::Class { row, pages }
        }));
        let properties = self.properties.borrow();
        let found: Vec<&Property> =
            properties.iter().filter(|p| !searching || matches(&p.name, p.label.as_deref(), &query)).collect();
        if !found.is_empty() {
            let open = self.properties_open.get();
            rows.push(Row::Fold { count: found.len(), open });
            let shown = found.into_iter().filter(|_| open);
            rows.extend(shown.map(|p| Row::Property {
                iri: p.iri.clone(),
                name: p.name.clone(),
                label: p.label.clone(),
            }));
        }
        rows
    }

    /// Change only the rows that differ, so that the list stays where it is.
    fn fill(&self) {
        let rows = self.wanted();
        self.filling.set(true);
        let (start, removed, added) = {
            let old = self.rows.borrow();
            let start = old.iter().zip(&rows).take_while(|(a, b)| a == b).count();
            let (old, new) = (&old[start..], &rows[start..]);
            let end = old.iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count();
            (start, old.len() - end, new.len() - end)
        };
        let new: Vec<glib::BoxedAnyObject> =
            rows[start..start + added].iter().map(|row| glib::BoxedAnyObject::new(row.clone())).collect();
        self.rows.replace(rows);
        if removed > 0 || added > 0 {
            self.store.splice(start as u32, removed as u32, &new);
        }
        let position = {
            let (rows, selected) = (self.rows.borrow(), self.selected.borrow());
            selected.as_ref().and_then(|s| {
                let same_row = rows.iter().position(|r| s.key.is_some() && r.key() == s.key.as_deref());
                same_row.or_else(|| rows.iter().position(|r| r.iri() == Some(s.iri.as_str())))
            })
        };
        self.selection.set_selected(position.map_or(gtk::INVALID_LIST_POSITION, |p| p as u32));
        self.filling.set(false);
    }

    // ── A row ──────────────────────────────────────────────────────────────

    fn bind(&self, item: &gtk::ListItem, row: &Row) {
        let is_term = row.iri().is_some();
        item.set_selectable(is_term);
        item.set_activatable(is_term);
        item.set_focusable(is_term);
        let child: gtk::Widget = match row {
            Row::Note(text) => {
                let label = gtk::Label::builder().name("ontology-none").label(*text).xalign(0.0).build();
                label.add_css_class("dimmed");
                label.upcast()
            }
            Row::Fold { count, open } => self.fold(*count, *open).upcast(),
            Row::Class { row, pages } => {
                item.set_accessible_label(&row.name);
                self.class(item, row, *pages).upcast()
            }
            Row::Property { name, label, .. } => {
                item.set_accessible_label(name);
                let line = self.line(item, &format!("ontology-property-{name}"));
                line.append(&no_arrow());
                named(&line, name, label.as_deref());
                line.upcast()
            }
        };
        item.set_child(Some(&child));
    }

    fn fold(&self, count: usize, open: bool) -> gtk::Button {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let arrow = gtk::Image::from_icon_name(if open { icons::COLLAPSE } else { icons::EXPAND });
        // As wide as the arrows of the classes.
        arrow.add_css_class("ontology-twisty");
        line.append(&arrow);
        let label = gtk::Label::new(Some(&format!("Properties ({count})")));
        label.add_css_class("heading");
        line.append(&label);
        let button = gtk::Button::builder().name("ontology-properties").child(&line).build();
        button.add_css_class("flat");
        button.update_property(&[gtk::accessible::Property::Label("Properties")]);
        button.update_state(&[gtk::accessible::State::Expanded(Some(open))]);
        let me = self.me.clone();
        button.connect_clicked(move |_| {
            // The click changes the list this button is in.
            let me = me.clone();
            glib::idle_add_local_once(move || {
                if let Some(me) = me.upgrade() {
                    me.properties_open.set(!open);
                    me.fill();
                }
            });
        });
        button
    }

    /// The box of a term; a click opens it, also when it is selected already.
    fn line(&self, item: &gtk::ListItem, name: &str) -> gtk::Box {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        line.set_widget_name(name);
        let click = gtk::GestureClick::new();
        let (me, item) = (self.me.clone(), item.downgrade());
        click.connect_released(move |_, _, _, _| {
            if let (Some(me), Some(item)) = (me.upgrade(), item.upgrade()) {
                me.open(item.position());
            }
        });
        line.add_controller(click);
        line
    }

    fn class(&self, item: &gtk::ListItem, row: &TreeRow, pages: usize) -> gtk::Box {
        let line = self.line(item, &format!("ontology-class-{}", row.path));
        line.set_margin_start(18 * i32::try_from(row.depth).unwrap_or(0));
        if row.has_children && !self.is_searching() {
            let (icon, tooltip) = if row.open { (icons::COLLAPSE, "Collapse") } else { (icons::EXPAND, "Expand") };
            let twisty = icon_button(&format!("ontology-twisty-{}", row.path), icon, tooltip);
            twisty.add_css_class("ontology-twisty");
            // The arrow keys do the same from the row.
            twisty.set_focusable(false);
            twisty.update_state(&[gtk::accessible::State::Expanded(Some(row.open))]);
            let (me, key) = (self.me.clone(), row.key.clone());
            twisty.connect_clicked(move |_| {
                let (me, key) = (me.clone(), key.clone());
                glib::idle_add_local_once(move || me.upgrade().iter().for_each(|me| me.toggle(&key)));
            });
            line.append(&twisty);
        } else {
            line.append(&no_arrow());
        }
        let name = named(&line, &row.name, row.label.as_deref());
        if row.external {
            name.add_css_class("dimmed");
            name.set_tooltip_text(Some("Not in this vocabulary"));
        }
        if pages > 0 {
            let count = gtk::Label::builder()
                .name(format!("ontology-usage-{}", row.name))
                .label(pages.to_string())
                .tooltip_text("Pages annotated with it")
                .build();
            count.add_css_class("dimmed");
            count.add_css_class("numeric");
            count.set_hexpand(true);
            count.set_halign(gtk::Align::End);
            line.append(&count);
        }
        line
    }
}

/// The room of an arrow, for a row that has none.
fn no_arrow() -> gtk::Box {
    let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    space.add_css_class("ontology-twisty");
    space
}

/// The name of a term and its label, where that says more.
fn named(line: &gtk::Box, name: &str, label: Option<&str>) -> gtk::Label {
    let text = gtk::Label::builder().label(name).ellipsize(pango::EllipsizeMode::End).xalign(0.0).build();
    line.append(&text);
    if let Some(label) = other_label(name, label) {
        let more = gtk::Label::builder().label(label).ellipsize(pango::EllipsizeMode::End).xalign(0.0).build();
        more.add_css_class("dimmed");
        line.append(&more);
    }
    text
}
