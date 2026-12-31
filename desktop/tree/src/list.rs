//! The rows in a `GtkListView`. It makes widgets only for what is on screen, so
//! a vault of thousands of notes opens as fast as a small one.

use crate::row::{RowButton, RowWidget};
use crate::shown::Shown;
use cerbo_services::model::page_tree::TreeRow;
use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Widgets are found by the child of a list item: a `GtkListView` tells
/// nothing else about its rows.
type Widgets = Rc<RefCell<HashMap<gtk::Widget, Rc<RowWidget>>>>;

pub struct List {
    pub view: gtk::ListView,
    pub scroller: gtk::ScrolledWindow,
    store: gio::ListStore,
    selection: gtk::MultiSelection,
    widgets: Widgets,
    active: Rc<RefCell<Option<String>>>,
}

fn row_of(item: &glib::Object) -> TreeRow {
    item.downcast_ref::<glib::BoxedAnyObject>().expect("a row").borrow::<TreeRow>().clone()
}

fn is_active(row: &TreeRow, active: Option<&str>) -> bool {
    matches!(row, TreeRow::Object(o) if !o.missing && Some(o.uuid.as_str()) == active)
}

/// The part of `old` to replace: how many rows stay at the start and the end.
fn unchanged(old: &[String], new: &[String]) -> (usize, usize) {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    (start, end)
}

impl List {
    pub fn new(shown: &Shown, pressed: Rc<dyn Fn(RowButton, &TreeRow)>) -> Self {
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        // Selected is the open object; the person cannot select rows, so what
        // looks chosen is always what is open.
        let selection = gtk::MultiSelection::new(Some(store.clone()));
        let widgets = Widgets::default();
        let active = Rc::<RefCell<Option<String>>>::default();

        let factory = gtk::SignalListItemFactory::new();
        let (w, s) = (widgets.clone(), shown.clone());
        factory.connect_setup(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
            let s = s.clone();
            let row = RowWidget::new(move || !s.in_view() && !s.dragging(), pressed.clone());
            item.set_selectable(false);
            item.set_child(Some(&row.root));
            w.borrow_mut().insert(row.root.clone().upcast(), row);
        });
        let (w, a) = (widgets.clone(), active.clone());
        factory.connect_bind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
            let (Some(child), Some(object)) = (item.child(), item.item()) else { return };
            let widget = w.borrow().get(&child).cloned();
            if let Some(widget) = widget {
                let row = row_of(&object);
                widget.fill(&row, is_active(&row, a.borrow().as_deref()));
            }
        });
        let w = widgets.clone();
        factory.connect_unbind(move |_, item| {
            let child = item.downcast_ref::<gtk::ListItem>().and_then(|i| i.child());
            if let Some(row) = child.and_then(|c| w.borrow().get(&c).cloned()) {
                row.clear();
            }
        });
        let w = widgets.clone();
        factory.connect_teardown(move |_, item| {
            if let Some(child) = item.downcast_ref::<gtk::ListItem>().and_then(|i| i.child()) {
                w.borrow_mut().remove(&child);
            }
        });

        let view = gtk::ListView::builder()
            .name("tree-list")
            .model(&selection)
            .factory(&factory)
            .single_click_activate(true)
            .accessible_role(gtk::AccessibleRole::Tree)
            .css_classes(["navigation-sidebar", "tree-list"])
            .build();
        view.update_property(&[gtk::accessible::Property::Label("Page tree")]);
        view.action_set_enabled("list.select-all", false);
        view.action_set_enabled("list.unselect-all", false);
        let scroller =
            gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&view).build();
        Self { view, scroller, store, selection, widgets, active }
    }

    /// Show these rows, keeping the place, the focus and the widgets of what
    /// stays.
    pub fn set_rows(&self, rows: &[TreeRow]) {
        let focused = self.has_focus().then(|| self.focused()).flatten();
        let old: Vec<glib::Object> = self.store.iter::<glib::Object>().flatten().collect();
        let old_keys: Vec<String> = old.iter().map(|o| row_of(o).key()).collect();
        let keys: Vec<String> = rows.iter().map(TreeRow::key).collect();
        let (start, end) = unchanged(&old_keys, &keys);

        let known: HashMap<&str, &glib::Object> = old_keys.iter().map(String::as_str).zip(&old).collect();
        let mut changed = HashSet::new();
        let mut objects = Vec::with_capacity(rows.len());
        for (row, key) in rows.iter().zip(&keys) {
            objects.push(match known.get(key.as_str()) {
                Some(object) => {
                    let boxed = object.downcast_ref::<glib::BoxedAnyObject>().expect("a row");
                    if *boxed.borrow::<TreeRow>() != *row {
                        boxed.replace(row.clone());
                        changed.insert(key.as_str());
                    }
                    (*object).clone()
                }
                None => glib::BoxedAnyObject::new(row.clone()).upcast(),
            });
        }
        let gone = old.len() - start - end;
        let added = &objects[start..objects.len() - end];
        if gone > 0 || !added.is_empty() {
            self.store.splice(start as u32, gone as u32, added);
        }
        self.select();
        let active = self.active.borrow().clone();
        for widget in self.bound() {
            let row =
                widget.key().filter(|k| changed.contains(k.as_str())).and_then(|k| rows.iter().find(|r| r.key() == k));
            if let Some(row) = row {
                widget.fill(row, is_active(row, active.as_deref()));
            }
        }
        if let Some(key) = focused
            && self.focused().as_ref() != Some(&key)
        {
            // Its row went: the nearest one keeps the keyboard in the tree.
            let was = old_keys.iter().position(|k| *k == key).unwrap_or(0);
            let now = keys.iter().position(|k| *k == key).unwrap_or(was.min(keys.len().saturating_sub(1)));
            self.focus(now);
        }
    }

    /// Mark the open object. `true` when it is another one than before.
    pub fn set_active(&self, uuid: Option<&str>) -> bool {
        if self.active.borrow().as_deref() == uuid {
            return false;
        }
        self.active.replace(uuid.map(str::to_owned));
        self.select();
        for widget in self.bound() {
            let row = widget.key().and_then(|k| self.position(&k)).and_then(|i| self.store.item(i as u32));
            if let Some(row) = row.map(|o| row_of(&o)) {
                widget.fill(&row, is_active(&row, uuid));
            }
        }
        true
    }

    fn select(&self) {
        let active = self.active.borrow();
        let wanted = gtk::Bitset::new_empty();
        if active.is_some() {
            for (i, item) in self.store.iter::<glib::Object>().flatten().enumerate() {
                if is_active(&row_of(&item), active.as_deref()) {
                    wanted.add(i as u32);
                }
            }
        }
        if !self.selection.selection().equals(&wanted) {
            self.selection.set_selection(&wanted, &gtk::Bitset::new_range(0, self.store.n_items()));
        }
    }

    /// Scroll as little as needed to show the open object.
    pub fn show_active(&self) {
        let selection = self.selection.selection();
        if !selection.is_empty() {
            self.view.scroll_to(selection.minimum(), gtk::ListScrollFlags::NONE, None);
        }
    }

    pub fn position(&self, key: &str) -> Option<usize> {
        self.store.iter::<glib::Object>().flatten().position(|o| row_of(&o).key() == key)
    }

    pub fn focus(&self, position: usize) {
        if (position as u32) < self.store.n_items() {
            self.view.scroll_to(position as u32, gtk::ListScrollFlags::FOCUS, None);
        }
    }

    /// Focus a row of a list that has just come on screen. It has no rows
    /// before its first frame, and a menu that closed at the same time takes
    /// the focus back to its button: try until the row has kept it.
    pub fn keep_focus(&self, position: usize) {
        const TRIES: u32 = 30;
        let (frames, kept) = (Cell::new(0), Cell::new(0));
        self.view.add_tick_callback(move |view, _| {
            frames.set(frames.get() + 1);
            let focus = view.root().and_then(|r| r.focus());
            if focus.is_some_and(|f| f.is_ancestor(view)) {
                kept.set(kept.get() + 1);
            } else {
                kept.set(0);
                if (position as u32) < view.model().map_or(0, |m| m.n_items()) {
                    // This only says which row it is while the focus is elsewhere.
                    view.scroll_to(position as u32, gtk::ListScrollFlags::FOCUS, None);
                    view.grab_focus();
                }
            }
            if kept.get() > 5 || frames.get() > TRIES { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
        });
    }

    /// The key of the row that has the focus, or had it last.
    pub fn focused(&self) -> Option<String> {
        focused_row(&self.view, &self.widgets)
    }

    pub fn has_focus(&self) -> bool {
        let focus = self.view.root().and_then(|r| r.focus());
        focus.is_some_and(|f| f == self.view || f.is_ancestor(&self.view))
    }

    /// The rows on screen, and some around it.
    pub fn bound(&self) -> Vec<Rc<RowWidget>> {
        self.widgets.borrow().values().filter(|w| w.key().is_some()).cloned().collect()
    }

    /// What the gestures need, without keeping the list alive in a circle.
    pub fn finder(&self) -> Finder {
        Finder { view: self.view.downgrade(), widgets: self.widgets.clone() }
    }
}

fn focused_row(view: &gtk::ListView, widgets: &Widgets) -> Option<String> {
    let item = view.focus_child()?;
    widgets.borrow().get(&item.first_child()?)?.key()
}

/// Finds rows by where they are.
#[derive(Clone)]
pub struct Finder {
    view: glib::WeakRef<gtk::ListView>,
    widgets: Widgets,
}

/// A row and where it is in the list's view.
pub struct Place {
    pub key: String,
    pub depth: usize,
    pub top: f64,
    pub height: f64,
    pub widget: Rc<RowWidget>,
}

impl Finder {
    pub fn view(&self) -> Option<gtk::ListView> {
        self.view.upgrade()
    }

    pub fn focused(&self) -> Option<String> {
        focused_row(&self.view()?, &self.widgets)
    }

    fn places(&self) -> Vec<Place> {
        let Some(view) = self.view() else { return Vec::new() };
        let widgets = self.widgets.borrow();
        let place = |widget: &Rc<RowWidget>| {
            let key = widget.key()?;
            let item = widget.root.parent().filter(|i| i.is_child_visible())?;
            let bounds = item.compute_bounds(&view)?;
            let (top, height) = (bounds.y().into(), bounds.height().into());
            Some(Place { key, depth: widget.depth(), top, height, widget: widget.clone() })
        };
        widgets.values().filter_map(place).collect()
    }

    /// The row at height `y` of the view.
    pub fn at(&self, y: f64) -> Option<Place> {
        self.places().into_iter().find(|p| p.top <= y && y < p.top + p.height)
    }
}

#[cfg(test)]
mod tests {
    use super::unchanged;

    fn keys(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn only_the_rows_between_are_replaced() {
        for (old, new, expected) in [
            ("a b c", "a b c", (3, 0)),
            ("a b c", "a x b c", (1, 2)),
            ("a b c", "a c", (1, 1)),
            ("a b c", "b a c", (0, 1)),
            ("", "a", (0, 0)),
            ("a", "", (0, 0)),
            ("a a", "a", (1, 0)),
        ] {
            assert_eq!(unchanged(&keys(old), &keys(new)), expected, "{old} -> {new}");
        }
    }
}
