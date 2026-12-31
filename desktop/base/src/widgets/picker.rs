//! Choosing one thing of many by typing: a search entry over a list. The focus
//! stays in the entry; arrows move the mark in the list.

use super::focus_of;
use super::fuzzy::FuzzyIndex;
use adw::prelude::*;
use gtk::{gdk, gio, glib, pango};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// One entry of a [`ChoiceList`] or [`Picker`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    /// What the handler gets. Also the end of the row's widget name.
    pub id: String,
    pub label: String,
    /// A second line: an id, a folder, an explanation. Searched too.
    pub detail: Option<String>,
    /// From [`crate::icons`].
    pub icon: Option<&'static str>,
}

impl Choice {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self { id: id.into(), label: label.into(), ..Self::default() }
    }

    pub fn detail(mut self, text: impl Into<String>) -> Self {
        self.detail = Some(text.into());
        self
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }
}

type Handler = Rc<dyn Fn(&Choice)>;

/// The list of a [`Picker`], for whoever has a text field of their own. It never
/// takes the focus: pass it the keys with [`Self::key`]. Rows are named
/// `<name>-row-<id>`.
#[derive(Clone)]
pub struct ChoiceList(Rc<ListInner>);

struct ListInner {
    root: gtk::Stack,
    list: gtk::ListView,
    marks: gtk::SingleSelection,
    shown: gio::ListStore,
    all: RefCell<Vec<Choice>>,
    index: RefCell<FuzzyIndex>,
    /// The text field, which tells assistive technology what is marked.
    field: RefCell<Option<glib::WeakRef<gtk::Widget>>>,
    rows: RefCell<Vec<(u32, glib::WeakRef<gtk::Widget>)>>,
    /// Whether a row is marked before an arrow was pressed.
    eager: Cell<bool>,
    picked: RefCell<Option<Handler>>,
}

fn choice_of(item: &gtk::ListItem) -> Option<Choice> {
    let boxed = item.item().and_downcast::<glib::BoxedAnyObject>()?;
    Some(boxed.borrow::<Choice>().clone())
}

fn row() -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
    texts.set_valign(gtk::Align::Center);
    let label = gtk::Label::builder().xalign(0.0).ellipsize(pango::EllipsizeMode::End).build();
    let detail = gtk::Label::builder().xalign(0.0).ellipsize(pango::EllipsizeMode::Middle).build();
    detail.add_css_class("caption");
    detail.add_css_class("dimmed");
    texts.append(&label);
    texts.append(&detail);
    row.append(&gtk::Image::new());
    row.append(&texts);
    row
}

fn fill(row: &gtk::Box, choice: &Choice) -> Option<()> {
    let icon = row.first_child().and_downcast::<gtk::Image>()?;
    icon.set_visible(choice.icon.is_some());
    icon.set_icon_name(choice.icon);
    let texts = icon.next_sibling()?;
    texts.first_child().and_downcast::<gtk::Label>()?.set_label(&choice.label);
    let detail = texts.last_child().and_downcast::<gtk::Label>()?;
    detail.set_visible(choice.detail.is_some());
    detail.set_label(choice.detail.as_deref().unwrap_or(""));
    Some(())
}

impl ChoiceList {
    pub fn new(name: &str) -> Self {
        let shown = gio::ListStore::new::<glib::BoxedAnyObject>();
        let marks = gtk::SingleSelection::builder().model(&shown).autoselect(false).can_unselect(true).build();
        let factory = gtk::SignalListItemFactory::new();
        let list = gtk::ListView::builder()
            .name(format!("{name}-list"))
            .model(&marks)
            .factory(&factory)
            .single_click_activate(true)
            .can_focus(false)
            .build();
        list.add_css_class("choices");
        list.set_tab_behavior(gtk::ListTabBehavior::Item);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(320)
            .child(&list)
            .build();
        // A status page would be larger than the popover.
        let nothing = gtk::Label::builder().name(format!("{name}-nothing")).label("No Results Found").build();
        nothing.add_css_class("dimmed");
        nothing.set_margin_top(18);
        nothing.set_margin_bottom(18);
        let root = gtk::Stack::builder().vhomogeneous(false).build();
        root.add_named(&scroll, Some("list"));
        root.add_named(&nothing, Some("nothing"));

        let me = Self(Rc::new(ListInner {
            root,
            list,
            marks,
            shown,
            all: RefCell::default(),
            index: RefCell::default(),
            field: RefCell::default(),
            rows: RefCell::default(),
            eager: Cell::new(true),
            picked: RefCell::default(),
        }));
        factory.connect_setup(|_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
            item.set_focusable(false);
            item.set_child(Some(&row()));
        });
        let (weak, prefix) = (Rc::downgrade(&me.0), format!("{name}-row-"));
        factory.connect_bind(move |_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
            let (Some(choice), Some(child)) = (choice_of(item), item.child().and_downcast::<gtk::Box>()) else {
                return;
            };
            fill(&child, &choice);
            child.set_widget_name(&format!("{prefix}{}", choice.id));
            item.set_accessible_label(&choice.label);
            item.set_accessible_description(choice.detail.as_deref().unwrap_or(""));
            if let Some(me) = weak.upgrade() {
                me.rows.borrow_mut().push((item.position(), child.upcast::<gtk::Widget>().downgrade()));
                me.announce();
            }
        });
        let weak = Rc::downgrade(&me.0);
        factory.connect_unbind(move |_, item| {
            let child = item.downcast_ref::<gtk::ListItem>().and_then(|i| i.child());
            if let Some(me) = weak.upgrade() {
                me.rows.borrow_mut().retain(|(_, row)| row.upgrade().is_some_and(|r| Some(r) != child));
            }
        });
        let weak = Rc::downgrade(&me.0);
        me.0.list.connect_activate(move |_, position| {
            if let Some(me) = weak.upgrade() {
                me.pick(position);
            }
        });
        let weak = Rc::downgrade(&me.0);
        me.0.marks.connect_selected_notify(move |_| {
            if let Some(me) = weak.upgrade() {
                me.announce();
            }
        });
        me
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.root.upcast_ref()
    }

    /// The text field that keeps the focus and passes on its keys.
    pub fn set_field(&self, field: &impl IsA<gtk::Editable>) {
        let field = focus_of(field);
        field.update_relation(&[gtk::accessible::Relation::Controls(&[self.0.list.upcast_ref()])]);
        self.0.field.replace(Some(field.downgrade()));
    }

    /// Mark no row until an arrow is pressed: for a field whose own text is an
    /// answer too.
    pub fn mark_late(&self) {
        self.0.eager.set(false);
    }

    /// What can be chosen, all of it shown.
    pub fn set_choices(&self, choices: Vec<Choice>) {
        let index = FuzzyIndex::new(
            choices.iter().map(|c| [c.label.clone(), c.id.clone(), c.detail.clone().unwrap_or_default()]),
        );
        self.0.index.replace(index);
        self.0.show(choices.iter());
        self.0.all.replace(choices);
    }

    /// Show what matches, best first.
    pub fn search(&self, query: &str) {
        let found = self.0.index.borrow().rank(query);
        let all = self.0.all.borrow();
        self.0.show(found.into_iter().filter_map(|i| all.get(i)));
    }

    pub fn on_pick(&self, f: impl Fn(&Choice) + 'static) {
        self.0.picked.replace(Some(Rc::new(f)));
    }

    /// How many are shown.
    pub fn len(&self) -> u32 {
        self.0.shown.n_items()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn marked(&self) -> Option<u32> {
        Some(self.0.marks.selected()).filter(|p| *p != gtk::INVALID_LIST_POSITION)
    }

    /// Mark the entry with this id, if it is shown, and scroll to it.
    pub fn mark_id(&self, id: &str) {
        let position = (0..self.len()).find(|p| self.0.at(*p).is_some_and(|c| c.id == id));
        if let Some(position) = position {
            self.0.mark(position);
        }
    }

    /// Choose the entry at this place as a click does.
    pub fn pick(&self, position: u32) {
        self.0.pick(position);
    }

    /// What a key does to the list: arrows and Page keys move the mark and go
    /// round at the ends, Enter chooses. `false` for any other key.
    pub fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> bool {
        const PAGE: i64 = 8;
        let held = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK;
        if state.intersects(held) || self.is_empty() {
            return false;
        }
        let (last, now) = (i64::from(self.len()) - 1, self.marked().map(i64::from));
        let to = match key {
            gdk::Key::Down | gdk::Key::KP_Down => now.map_or(0, |n| if n == last { 0 } else { n + 1 }),
            gdk::Key::Up | gdk::Key::KP_Up => now.map_or(last, |n| if n == 0 { last } else { n - 1 }),
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => (now.unwrap_or(-1) + PAGE).min(last),
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => (now.unwrap_or(0) - PAGE).max(0),
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => {
                let Some(marked) = self.marked() else { return false };
                self.pick(marked);
                return true;
            }
            _ => return false,
        };
        self.0.mark(to as u32);
        true
    }
}

impl ListInner {
    fn at(&self, position: u32) -> Option<Choice> {
        let boxed = self.shown.item(position).and_downcast::<glib::BoxedAnyObject>()?;
        Some(boxed.borrow::<Choice>().clone())
    }

    fn show<'a>(&self, choices: impl Iterator<Item = &'a Choice>) {
        let items: Vec<glib::BoxedAnyObject> = choices.cloned().map(glib::BoxedAnyObject::new).collect();
        let any = !items.is_empty();
        self.shown.splice(0, self.shown.n_items(), &items);
        self.root.set_visible_child_name(if any { "list" } else { "nothing" });
        if any && self.eager.get() {
            self.mark(0);
        } else {
            self.marks.set_selected(gtk::INVALID_LIST_POSITION);
        }
    }

    fn mark(&self, position: u32) {
        self.list.scroll_to(position, gtk::ListScrollFlags::SELECT, None);
    }

    fn pick(&self, position: u32) {
        let (choice, handler) = (self.at(position), self.picked.borrow().clone());
        if let (Some(choice), Some(handler)) = (choice, handler) {
            handler(&choice);
        }
    }

    /// The focus is in the field, so the field says which row is marked.
    fn announce(&self) {
        let Some(field) = self.field.borrow().as_ref().and_then(glib::WeakRef::upgrade) else { return };
        let marked = self.marks.selected();
        let row = self.rows.borrow().iter().find(|(p, _)| *p == marked).and_then(|(_, row)| row.upgrade());
        // The accessible object of the row is the list item around our child.
        match row.and_then(|r| r.parent()) {
            Some(row) => {
                field.update_relation(&[gtk::accessible::Relation::ActiveDescendant(row.upcast_ref())]);
            }
            None => field.reset_relation(gtk::AccessibleRelation::ActiveDescendant),
        }
    }
}

/// A popover with a search entry and a [`ChoiceList`], for a choice too long
/// for a `GtkDropDown` or one that belongs to a place in a text. Named `name`,
/// its entry `<name>-search`.
///
/// ```ignore
/// let picker = Picker::new("model-picker", "Search Models");
/// picker.set_choices(models);
/// picker.on_pick(move |model| input.emit(Msg::Model(model.id.clone())));
/// menu_button.set_popover(Some(picker.popover()));
/// ```
#[derive(Clone)]
pub struct Picker {
    popover: gtk::Popover,
    entry: gtk::SearchEntry,
    list: ChoiceList,
    current: Rc<RefCell<Option<String>>>,
}

impl Picker {
    /// `placeholder` says what is searched: "Search Models".
    pub fn new(name: &str, placeholder: &str) -> Self {
        let list = ChoiceList::new(name);
        let entry = gtk::SearchEntry::builder()
            .name(format!("{name}-search"))
            .placeholder_text(placeholder)
            // A list in memory needs no pause for typing.
            .search_delay(0)
            .build();
        focus_of(&entry).update_property(&[
            gtk::accessible::Property::Label(placeholder),
            gtk::accessible::Property::Autocomplete(gtk::AccessibleAutocomplete::List),
        ]);
        list.set_field(&entry);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
        entry.set_margin_top(6);
        entry.set_margin_start(6);
        entry.set_margin_end(6);
        content.append(&entry);
        content.append(list.widget());
        let popover = gtk::Popover::builder().name(name).child(&content).width_request(300).build();
        popover.add_css_class("menu");
        popover.add_css_class("picker");

        let shown = list.clone();
        entry.connect_search_changed(move |e| shown.search(&e.text()));
        let keys = gtk::EventControllerKey::new();
        // Before the entry, which would move its caret.
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (l, p) = (list.clone(), popover.downgrade());
        keys.connect_key_pressed(move |_, key, _, state| {
            if key == gdk::Key::Escape {
                if let Some(popover) = p.upgrade() {
                    popover.popdown();
                }
                return glib::Propagation::Stop;
            }
            if l.key(key, state) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        entry.add_controller(keys);

        let current = Rc::<RefCell<Option<String>>>::default();
        let (e, l, c) = (entry.downgrade(), list.clone(), current.clone());
        popover.connect_show(move |_| {
            let Some(e) = e.upgrade() else { return };
            e.set_text("");
            l.search("");
            if let Some(id) = &*c.borrow() {
                l.mark_id(id);
            }
            e.grab_focus();
        });
        Self { popover, entry, list, current }
    }

    pub fn popover(&self) -> &gtk::Popover {
        &self.popover
    }

    pub fn entry(&self) -> &gtk::SearchEntry {
        &self.entry
    }

    pub fn set_choices(&self, choices: Vec<Choice>) {
        self.list.set_choices(choices);
    }

    /// The entry marked when the popover opens.
    pub fn set_current(&self, id: Option<&str>) {
        self.current.replace(id.map(Into::into));
    }

    /// Called after the popover closed, so the handler may move the focus.
    pub fn on_pick(&self, f: impl Fn(&Choice) + 'static) {
        let popover = self.popover.downgrade();
        self.list.on_pick(move |choice| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
            f(choice);
        });
    }

    /// Open at a place of `parent`, for a picker that no button opens. The
    /// picker belongs to the first `parent` it is shown on.
    pub fn popup_at(&self, parent: &impl IsA<gtk::Widget>, place: &gdk::Rectangle) {
        if self.popover.parent().is_none() {
            super::menu::belong_to(&self.popover, parent.upcast_ref());
        }
        self.popover.set_pointing_to(Some(place));
        self.popover.popup();
    }

    /// A button that shows the choice and opens the picker. The caller sets
    /// its label when something was picked.
    pub fn button(&self, name: &str, label: &str) -> gtk::MenuButton {
        let button = gtk::MenuButton::builder().name(name).label(label).popover(&self.popover).build();
        button.set_can_shrink(true);
        button
    }
}
