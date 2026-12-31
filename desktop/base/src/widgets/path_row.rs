//! A folder path with suggestions from the folders that exist.

use super::{Choice, ChoiceList, focus_of};
use adw::prelude::*;
use cerbo_core::vault::validate_virtual_path;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const MOST: usize = 8;

/// An `AdwEntryRow` for a virtual path. While the person types, folders that
/// begin with the text are offered below it: arrows go through them, Tab takes
/// the marked or the first one, Enter the marked one, Esc closes the list and
/// not the dialog. Add it with `Form::entry` and [`path_problem`].
#[derive(Clone)]
pub struct PathRow {
    row: adw::EntryRow,
    inner: Rc<Inner>,
}

struct Inner {
    folders: RefCell<Vec<String>>,
    list: ChoiceList,
    popover: gtk::Popover,
    /// The text is being set by a choice, which must not offer more.
    taking: Cell<bool>,
}

/// What is wrong with a virtual path, as a sentence. An empty one is the root.
pub fn path_problem(path: &str) -> Option<String> {
    let problem = validate_virtual_path(path.trim()).err()?;
    Some(format!("The path has a problem: {problem}."))
}

/// The folders that begin with `typed`, without `typed` itself.
fn suggestions<'a>(folders: &'a [String], typed: &str) -> Vec<&'a String> {
    let (typed, low) = (typed.trim(), typed.trim().to_lowercase());
    if typed.is_empty() {
        return Vec::new();
    }
    folders.iter().filter(|f| *f != typed && f.to_lowercase().starts_with(&low)).take(MOST).collect()
}

impl PathRow {
    /// The row is named `name`, its suggestions `<name>-suggestions`.
    pub fn new(name: &str, title: &str) -> Self {
        let row = adw::EntryRow::builder().name(name).title(title).build();
        let list = ChoiceList::new(&format!("{name}-suggestions"));
        list.mark_late();
        list.set_field(&row);
        let popover = gtk::Popover::builder()
            .name(format!("{name}-suggestions"))
            .child(list.widget())
            .autohide(false)
            .has_arrow(false)
            .can_focus(false)
            .position(gtk::PositionType::Bottom)
            .build();
        popover.add_css_class("menu");
        super::menu::belong_to(&popover, row.upcast_ref());
        focus_of(&row).update_property(&[
            gtk::accessible::Property::Autocomplete(gtk::AccessibleAutocomplete::List),
            gtk::accessible::Property::HasPopup(true),
        ]);
        let inner = Rc::new(Inner { folders: RefCell::default(), list, popover, taking: Cell::new(false) });
        let me = Self { row, inner };

        // The row keeps the rest alive, so that only the row has to be kept.
        let inner = me.inner.clone();
        me.row.connect_changed(move |row| inner.offer(row));
        let (weak, row) = (Rc::downgrade(&me.inner), me.row.downgrade());
        me.inner.list.on_pick(move |choice| {
            let (Some(inner), Some(row)) = (weak.upgrade(), row.upgrade()) else { return };
            inner.taking.set(true);
            row.set_text(&choice.id);
            inner.taking.set(false);
            row.set_position(-1);
            inner.popover.popdown();
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&me.inner);
        keys.connect_key_pressed(move |_, key, _, state| {
            let handled = weak.upgrade().is_some_and(|inner| inner.key(key, state));
            if handled { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        me.row.add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(&me.inner);
        focus.connect_leave(move |_| {
            if let Some(inner) = weak.upgrade() {
                inner.popover.popdown();
            }
        });
        me.row.add_controller(focus);
        let row = me.row.downgrade();
        me.inner.popover.connect_visible_notify(move |popover| {
            if let Some(row) = row.upgrade() {
                focus_of(&row).update_state(&[gtk::accessible::State::Expanded(Some(popover.is_visible()))]);
            }
        });
        me
    }

    pub fn row(&self) -> &adw::EntryRow {
        &self.row
    }

    /// The folders that exist, in the order to offer them.
    pub fn set_folders(&self, folders: Vec<String>) {
        self.inner.folders.replace(folders);
    }

    /// The path as the backend stores it: trimmed, none at the root.
    pub fn path(&self) -> Option<String> {
        Some(self.row.text().trim().to_owned()).filter(|p| !p.is_empty())
    }

    /// Put a path in without offering anything, the caret at its end.
    pub fn set_path(&self, path: &str) {
        self.inner.taking.set(true);
        self.row.set_text(path);
        self.inner.taking.set(false);
        self.row.set_position(-1);
    }
}

impl Inner {
    fn offer(&self, row: &adw::EntryRow) {
        if self.taking.get() {
            return;
        }
        let folders = self.folders.borrow();
        let found = suggestions(&folders, &row.text());
        if found.is_empty() || !row.is_mapped() {
            self.popover.popdown();
            return;
        }
        self.list.set_choices(found.into_iter().map(|f| Choice::new(f, f)).collect());
        self.popover.set_width_request(row.width().min(400));
        self.popover.popup();
    }

    fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> bool {
        if !self.popover.is_visible() {
            return false;
        }
        match key {
            gdk::Key::Escape => self.popover.popdown(),
            gdk::Key::Tab if state.is_empty() => self.list.pick(self.list.marked().unwrap_or(0)),
            gdk::Key::Return | gdk::Key::KP_Enter if self.list.marked().is_none() => {
                // The typed path is the answer: the dialog's button takes it.
                self.popover.popdown();
                return false;
            }
            _ => return self.list.key(key, state),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_folders_that_begin_with_the_text() {
        let folders = ["Notes", "Notes/Rust", "notes/go", "Work", "Заметки/2026"].map(String::from);
        let find = |typed| suggestions(&folders, typed).into_iter().map(String::as_str).collect::<Vec<_>>();
        assert_eq!(find("no"), ["Notes", "Notes/Rust", "notes/go"]);
        assert_eq!(find("Notes"), ["Notes/Rust", "notes/go"]);
        assert_eq!(find("заметки"), ["Заметки/2026"]);
        assert!(find("  ").is_empty());
        let many: Vec<String> = (0..137).map(|n| format!("folder {n}")).collect();
        assert_eq!(suggestions(&many, "folder").len(), MOST);
    }

    #[test]
    fn says_what_is_wrong() {
        assert_eq!(path_problem(" notes/rust "), None);
        assert_eq!(path_problem(""), None);
        assert_eq!(path_problem("/notes").unwrap(), "The path has a problem: leading or trailing slash.");
    }
}
