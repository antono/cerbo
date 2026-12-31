//! Which text is selected, whoever shows it. The agent quotes it ("Add
//! selection to chat context", "Comment…") without knowing the editor, the
//! preview or a diff.

use crate::bus::{EventBus, News};
use gtk::gio;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextSource {
    /// An object of the vault: a page, a card, a cell.
    Object { uuid: String, title: String },
    /// A message of the agent chat.
    Chat,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextSelection {
    /// As Markdown where the source has it. Never blank.
    pub text: String,
    pub source: TextSource,
    /// Where the selection is, in the coordinates of `anchor`, for a popover.
    pub area: gtk::gdk::Rectangle,
    pub anchor: gtk::Widget,
}

/// The entries of the agent chat for the menu of a text view that shows a note
/// (`GtkTextView::set_extra_menu`). The agent area owns the actions of the
/// window behind them; an entry that does not apply now is left out.
pub fn chat_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    for (label, action) in [
        ("_Add Selection to Chat Context", "win.chat-quote"),
        ("Co_mment…", "win.chat-comment"),
        ("Add _Page to Chat Context", "win.chat-page"),
    ] {
        let item = gio::MenuItem::new(Some(label), Some(action));
        item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
        menu.append_item(&item);
    }
    menu
}

/// Implemented by whatever shows selectable text.
pub trait SelectionSource {
    /// `None` when nothing but white space is selected, or nothing is shown.
    fn selection(&self) -> Option<TextSelection>;
    /// Deselect; called after the text was quoted.
    fn clear_selection(&self);
}

type Source = Weak<dyn SelectionSource>;

/// Knows every source, and which one the person selected in last.
#[derive(Clone)]
pub struct SelectionHub {
    /// Last touched first.
    sources: Rc<RefCell<Vec<Source>>>,
    events: EventBus,
}

impl SelectionHub {
    pub fn new(events: EventBus) -> Self {
        Self { sources: Rc::default(), events }
    }

    /// Call whenever the source's selection changes; the first call registers
    /// it. The hub keeps no source alive.
    pub fn touched(&self, source: &Rc<dyn SelectionSource>) {
        let weak = Rc::downgrade(source);
        let mut sources = self.sources.borrow_mut();
        sources.retain(|s| s.strong_count() > 0 && !s.ptr_eq(&weak));
        sources.insert(0, weak);
        drop(sources);
        self.events.publish(News::Selection);
    }

    fn live(&self) -> Vec<Rc<dyn SelectionSource>> {
        self.sources.borrow().iter().filter_map(Weak::upgrade).collect()
    }

    /// The selected text: of the source touched last that has any.
    pub fn current(&self) -> Option<TextSelection> {
        self.live().iter().find_map(|s| s.selection())
    }

    pub fn clear(&self) {
        for source in self.live() {
            if source.selection().is_some() {
                source.clear_selection();
                return;
            }
        }
    }
}
