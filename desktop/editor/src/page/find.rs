//! Find in the open page (Ctrl+F in write mode).

use crate::view::Editor;
use adw::prelude::*;
use cerbo_ui::actions::KeyPress;
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AreaCx, MainView, icons};
use gtk::{gdk, glib};
use regex::RegexBuilder;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

pub struct Find {
    view: Editor,
    bar: gtk::SearchBar,
    entry: gtk::SearchEntry,
    count: gtk::Label,
    found: RefCell<Vec<Range<usize>>>,
    current: Cell<Option<usize>>,
}

fn matches(text: &str, query: &str) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    let pattern = RegexBuilder::new(&regex::escape(query)).case_insensitive(true).build();
    pattern.map(|p| p.find_iter(text).map(|m| m.range()).collect()).unwrap_or_default()
}

impl Find {
    pub fn new(cx: &AreaCx, view: &Editor) -> Rc<Self> {
        let entry = gtk::SearchEntry::builder()
            .name("page-find-entry")
            .placeholder_text("Find in this page")
            .hexpand(true)
            .max_width_chars(36)
            .build();
        let count = gtk::Label::builder().name("page-find-count").css_classes(["dimmed", "numeric"]).build();
        let previous = icon_button("page-find-previous", icons::UP, "Previous Match (Shift+Enter)");
        let next = icon_button("page-find-next", icons::DOWN, "Next Match (Enter)");
        let row = gtk::Box::builder().spacing(6).build();
        row.append(&entry);
        row.append(&count);
        row.append(&previous);
        row.append(&next);
        let bar =
            gtk::SearchBar::builder().name("page-find").show_close_button(true).visible(false).child(&row).build();
        bar.connect_entry(&entry);
        // While it slid in, the entry would not take the focus, and what is
        // typed right after Ctrl+F would be lost.
        if let Some(revealer) = bar.first_child().and_downcast::<gtk::Revealer>() {
            revealer.set_transition_type(gtk::RevealerTransitionType::None);
        }
        let me = Rc::new(Self {
            view: view.clone(),
            bar,
            entry,
            count,
            found: RefCell::default(),
            current: Cell::new(None),
        });
        let weak = Rc::downgrade(&me);
        me.entry.connect_search_changed(move |_| {
            if let Some(me) = weak.upgrade() {
                me.search();
                me.go(0);
            }
        });
        for (button, by) in [(&previous, -1), (&next, 1)] {
            let weak = Rc::downgrade(&me);
            button.connect_clicked(move |_| {
                if let Some(me) = weak.upgrade() {
                    me.go(by);
                }
            });
        }
        let weak = Rc::downgrade(&me);
        me.entry.connect_activate(move |_| {
            if let Some(me) = weak.upgrade() {
                me.go(1);
            }
        });
        let keys = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let weak = Rc::downgrade(&me);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(me) = weak.upgrade() else { return glib::Propagation::Proceed };
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
            match key {
                gdk::Key::Return | gdk::Key::KP_Enter if shift => me.go(-1),
                gdk::Key::Up => me.go(-1),
                gdk::Key::Down => me.go(1),
                gdk::Key::Escape => me.bar.set_search_mode(false),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        me.entry.add_controller(keys);
        let weak = Rc::downgrade(&me);
        me.bar.connect_search_mode_enabled_notify(move |bar| {
            let Some(me) = weak.upgrade() else { return };
            if !bar.is_search_mode() {
                me.found.borrow_mut().clear();
                me.current.set(None);
                me.view.set_found(Vec::new(), None);
                me.view.text_view().grab_focus();
                // Its revealer keeps its height when it does not slide.
                bar.set_visible(false);
            }
        });
        install_key(cx, &me);
        me
    }

    pub fn widget(&self) -> &gtk::SearchBar {
        &self.bar
    }

    pub fn is_open(&self) -> bool {
        self.bar.is_search_mode()
    }

    pub fn close(&self) {
        self.bar.set_search_mode(false);
    }

    fn open(&self) {
        let doc = self.view.doc();
        let sel = doc.selection();
        let chosen = doc.text()[sel].to_owned();
        self.bar.set_visible(true);
        self.bar.set_search_mode(true);
        if !chosen.is_empty() && !chosen.contains('\n') && self.entry.text() != chosen {
            self.entry.set_text(&chosen);
        }
        self.entry.grab_focus();
        self.entry.select_region(0, -1);
        self.search();
    }

    /// The text changed.
    pub fn text_changed(&self) {
        if self.is_open() {
            self.search();
        }
    }

    fn search(&self) {
        let doc = self.view.doc();
        self.found.replace(matches(&doc.text(), &self.entry.text()));
        let at = doc.selection();
        self.current.set(self.found.borrow().iter().position(|m| *m == at));
        self.tell();
    }

    fn tell(&self) {
        let found = self.found.borrow();
        let text = match self.current.get() {
            _ if self.entry.text().is_empty() => String::new(),
            _ if found.is_empty() => "No matches".into(),
            Some(n) => format!("{} of {}", n + 1, found.len()),
            None => format!("{} matches", found.len()),
        };
        self.count.set_label(&text);
        self.view.set_found(found.clone(), self.current.get());
    }

    /// Select the next (`1`) or previous (`-1`) match, or with 0 the first
    /// one from the caret on.
    fn go(&self, by: isize) {
        let to = {
            let found = self.found.borrow();
            let caret = self.view.doc().selection();
            let count = found.len() as isize;
            if count == 0 {
                return self.tell();
            }
            let from_here = found.iter().position(|m| m.start >= caret.start).map_or(0, |n| n as isize);
            let to = match self.current.get() {
                Some(n) if by != 0 => n as isize + by,
                _ if by < 0 => from_here - 1,
                _ => from_here,
            };
            to.rem_euclid(count) as usize
        };
        let range = self.found.borrow()[to].clone();
        self.current.set(Some(to));
        self.view.select(range);
        self.tell();
    }
}

/// GTK asks the controller added last first, so this one sees Ctrl+F before
/// the window's hotkeys do, which open the search of the vault with it.
fn install_key(cx: &AreaCx, find: &Rc<Find>) {
    let (cx, weak) = (cx.clone(), Rc::downgrade(find));
    let window = cx.window.clone();
    let added = Cell::new(false);
    window.connect_map(move |window| {
        if added.replace(true) {
            return;
        }
        let keys = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let (cx, weak) = (cx.clone(), weak.clone());
        keys.connect_key_pressed(move |_, key, code, state| {
            let press = KeyPress::new(key, code, state);
            let Some(find) = weak.upgrade() else { return glib::Propagation::Proceed };
            let here = gtk::prelude::GtkWindowExt::focus(&cx.window)
                .is_some_and(|w| w.is_ancestor(&find.bar) || w == *find.view.text_view());
            let ours = press.ctrl && !press.shift && !press.alt && press.name == "f";
            if !ours || !here || cx.dialogs.is_open() || cx.state.read().main_view() != MainView::Editor {
                return glib::Propagation::Proceed;
            }
            find.open();
            glib::Propagation::Stop
        });
        window.add_controller(keys);
    });
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn finds_any_case_and_takes_signs_as_they_are() {
        assert_eq!(matches("Cat, cat. CAT", "cat"), [0..3, 5..8, 10..13]);
        assert_eq!(matches("a.b axb (137)", "a.b"), [0..3]);
        assert_eq!(matches("a (137)", "(137)"), [2..7]);
        assert_eq!(matches("Ünter", "ünter"), [0..6]);
        assert!(matches("a", "").is_empty());
    }
}
