//! Choosing the value of a cell: a row, a page, an option or a file. A cell
//! that holds several shows them above the list, to take out and to sort.

use super::around::moved;
use super::values::one;
use super::world::{TRIES, World};
use adw::prelude::*;
use cerbo_core::database::{Column, Database};
use cerbo_ui::icons;
use cerbo_ui::widgets::{Choice, ChoiceList, icon_button};
use gtk::{gdk, glib, pango};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The answer: a value to store, or `None` when the person left it.
type Done = Box<dyn FnOnce(Option<String>)>;

struct Picking {
    me: Weak<Self>,
    world: Rc<World>,
    data: Rc<Database>,
    column: Column,
    popover: gtk::Popover,
    entry: gtk::SearchEntry,
    list: ChoiceList,
    chips: gtk::ListBox,
    note: gtk::Label,
    create: gtk::Button,
    clear: gtk::Button,
    error: gtk::Label,
    values: RefCell<Vec<String>>,
    /// What the list has now.
    offered: RefCell<Vec<Choice>>,
    /// Kept for [`World::follow`].
    renew: RefCell<Option<Rc<dyn Fn()>>>,
    /// Escape was pressed: nothing is kept.
    dropped: Cell<bool>,
    done: RefCell<Option<Done>>,
}

/// Open the list at a place of `parent`.
pub fn pick(
    world: &Rc<World>,
    data: &Rc<Database>,
    column: &Column,
    value: &str,
    (parent, place): (&gtk::Widget, Option<gdk::Rectangle>),
    done: impl FnOnce(Option<String>) + 'static,
) {
    let entry =
        gtk::SearchEntry::builder().name("ref-picker-search").placeholder_text("Search").search_delay(0).build();
    entry.update_property(&[gtk::accessible::Property::Label(&column.name)]);
    let label = |name: &str, class: &str| {
        let label = gtk::Label::builder().name(name).wrap(true).xalign(0.0).max_width_chars(36).visible(false).build();
        label.set_wrap_mode(pango::WrapMode::WordChar);
        label.add_css_class(class);
        label
    };
    let button = |name: &str, text: &str| {
        let button = gtk::Button::builder().name(name).label(text).build();
        button.add_css_class("flat");
        button
    };
    let list = ChoiceList::new("ref-picker");
    list.set_field(&entry);
    let chips = gtk::ListBox::builder().name("multi-picker").selection_mode(gtk::SelectionMode::None).build();
    chips.add_css_class("boxed-list");
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    content.add_css_class("database-picker");
    let popover = gtk::Popover::builder().name("ref-picker").child(&content).width_request(300).build();
    let me = Rc::new_cyclic(|weak| Picking {
        me: weak.clone(),
        world: world.clone(),
        data: data.clone(),
        column: column.clone(),
        popover,
        entry,
        list,
        chips,
        note: label("ref-picker-note", "dimmed"),
        create: button("ref-picker-create", ""),
        clear: button("ref-picker-none", "None"),
        error: label("ref-picker-error", "error"),
        offered: RefCell::default(),
        renew: RefCell::default(),
        values: RefCell::new(column.values(value).into_iter().map(Into::into).collect()),
        dropped: Cell::new(false),
        done: RefCell::new(Some(Box::new(done) as Done)),
    });
    content.append(&me.chips);
    content.append(&me.entry);
    content.append(&me.note);
    content.append(me.list.widget());
    content.append(&me.create);
    if column.column_type == "file" {
        let add = button("ref-picker-add-file", "Add a File…");
        let picking = me.clone();
        add.connect_clicked(move |_| picking.clone().add_file());
        content.append(&add);
    }
    content.append(&me.clear);
    content.append(&me.error);
    if column.multiple {
        let done = gtk::Button::builder().name("multi-done").label("Done").build();
        done.add_css_class("suggested-action");
        let popover = me.popover.downgrade();
        done.connect_clicked(move |_| popover.upgrade().iter().for_each(gtk::Popover::popdown));
        content.append(&done);
    }
    me.clone().listen();
    me.offer();
    if !column.multiple {
        me.list.mark_id(value);
    }
    // The list opens with what is known and follows what the index says.
    let weak = Rc::downgrade(&me);
    let renew: Rc<dyn Fn()> = Rc::new(move || weak.upgrade().iter().for_each(|me| me.renew()));
    world.follow(&renew);
    me.renew.replace(Some(renew));
    if let Some(class) = column.class.clone().filter(|c| column.column_type == "page" && !c.is_empty()) {
        world.read_class(class, TRIES);
    }

    me.popover.set_parent(parent);
    if let Some(place) = place {
        me.popover.set_pointing_to(Some(&place));
    }
    me.popover.popup();
    me.entry.grab_focus();
}

impl Picking {
    fn listen(self: Rc<Self>) {
        let me = Rc::downgrade(&self);
        self.entry.connect_search_changed(move |_| me.upgrade().iter().for_each(|me| me.search()));
        let me = Rc::downgrade(&self);
        self.list.on_pick(move |choice| me.upgrade().iter().for_each(|me| me.choose(&choice.id)));
        let me = Rc::downgrade(&self);
        self.clear.connect_clicked(move |_| me.upgrade().iter().for_each(|me| me.answer(Some(String::new()))));
        let me = Rc::downgrade(&self);
        self.create.connect_clicked(move |_| me.upgrade().into_iter().for_each(Self::create_page));
        let keys = gtk::EventControllerKey::new();
        // Before the entry, which would move its caret.
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = Rc::downgrade(&self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(me) = me.upgrade() else { return glib::Propagation::Proceed };
            let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
            if key == gdk::Key::Escape {
                me.dropped.set(true);
                me.popover.popdown();
            } else if enter && me.list.is_empty() && me.create.is_visible() {
                me.create_page();
            } else if enter && me.column.multiple && state.contains(gdk::ModifierType::CONTROL_MASK) {
                me.popover.popdown();
            } else if !me.list.key(key, state) {
                return glib::Propagation::Proceed;
            }
            glib::Propagation::Stop
        });
        self.entry.add_controller(keys);
        // The popover owns all of this until it is closed.
        let popover = self.popover.clone();
        let me = RefCell::new(Some(self));
        popover.connect_closed(move |popover| {
            let Some(me) = me.take() else { return };
            // Leaving a list of several keeps it; leaving one value unchosen does not.
            let kept = me.column.multiple && !me.dropped.get();
            me.answer(kept.then(|| me.values.borrow().join("\n")));
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
    }

    fn answer(&self, value: Option<String>) {
        let done = self.done.take();
        if let Some(done) = done {
            self.popover.popdown();
            done(value);
        }
    }

    fn options(&self) -> Vec<(String, String)> {
        self.world.around().options(&self.column, &self.data)
    }

    /// What can be chosen and is not yet.
    fn free(&self) -> Vec<Choice> {
        let values = self.values.borrow();
        let free = self.options().into_iter().filter(|(value, _)| !self.column.multiple || !values.contains(value));
        free.map(|(value, label)| Choice::new(value, label)).collect()
    }

    /// Why the list is not narrowed to the class.
    fn explain(&self) {
        let around = self.world.around();
        let note = around.class_of(&self.column).filter(|c| !c.filtered).and_then(|c| c.note.clone());
        self.note.set_label(note.as_deref().unwrap_or(""));
        self.note.set_visible(note.is_some());
    }

    /// The vault changed under the open list. What is typed, chosen and marked
    /// stays.
    fn renew(&self) {
        self.explain();
        let free = self.free();
        if *self.offered.borrow() == free {
            return;
        }
        let marked = self.list.marked_id();
        self.offered.replace(free.clone());
        self.list.set_choices(free);
        self.search();
        if let Some(marked) = marked {
            self.list.mark_id(&marked);
        }
    }

    /// The list, the chosen values and why the list is not narrowed.
    fn offer(&self) {
        let values = self.values.borrow().clone();
        let free = self.free();
        self.offered.replace(free.clone());
        self.list.set_choices(free);
        self.clear.set_visible(!self.column.multiple && !values.is_empty());
        self.explain();

        self.chips.remove_all();
        self.chips.set_visible(self.column.multiple && !values.is_empty());
        for (i, value) in values.iter().enumerate().filter(|_| self.column.multiple) {
            self.chips.append(&self.chip(i, value, values.len()));
        }
        self.search();
    }

    fn chip(&self, index: usize, value: &str, count: usize) -> gtk::ListBoxRow {
        let text = one(&self.column, value, &self.data, &self.world.around()).text;
        let row = gtk::Box::builder().spacing(0).margin_start(12).build();
        let label = gtk::Label::builder().label(&text).xalign(0.0).hexpand(true).build();
        label.set_ellipsize(pango::EllipsizeMode::End);
        row.append(&label);
        let values = Rc::new(self.values.borrow().clone());
        let act = |name: &str, icon: &str, tooltip: &str, change: Box<dyn Fn(&[String]) -> Vec<String>>| {
            let button = icon_button(&format!("{name}-{value}"), icon, tooltip);
            button.set_valign(gtk::Align::Center);
            let (values, me) = (values.clone(), self.me.clone());
            button.connect_clicked(move |_| {
                let Some(me) = me.upgrade() else { return };
                me.values.replace(change(&values));
                // The button goes with its row, after its own signal.
                glib::idle_add_local_once(move || {
                    me.offer();
                    me.entry.grab_focus();
                });
            });
            row.append(&button);
            button
        };
        let up = act("multi-chip-up", icons::UP, "Move Up", Box::new(move |v| moved(v, index, -1)));
        up.set_sensitive(index > 0);
        let down = act("multi-chip-down", icons::DOWN, "Move Down", Box::new(move |v| moved(v, index, 1)));
        down.set_sensitive(index + 1 < count);
        let gone =
            move |v: &[String]| v.iter().enumerate().filter(|(i, _)| *i != index).map(|(_, v)| v.clone()).collect();
        act("multi-chip-remove", icons::CLOSE, "Remove", Box::new(gone));
        gtk::ListBoxRow::builder().name(format!("multi-chip-{value}")).child(&row).activatable(false).build()
    }

    fn search(&self) {
        let query = self.entry.text();
        let title = query.trim();
        self.list.search(title);
        let class = self.column.class.as_deref().filter(|c| self.column.column_type == "page" && !c.is_empty());
        let known = || self.options().iter().any(|(_, label)| label.to_lowercase() == title.to_lowercase());
        let offered = class.filter(|_| !title.is_empty() && !known());
        self.create.set_visible(offered.is_some());
        if let Some(class) = offered {
            self.create.set_label(&format!("Create “{title}” as {class}"));
        }
    }

    fn choose(&self, value: &str) {
        self.say(None);
        if !self.column.multiple {
            return self.answer(Some(value.into()));
        }
        if !self.values.borrow().iter().any(|v| v == value) {
            self.values.borrow_mut().push(value.into());
        }
        self.entry.set_text("");
        self.offer();
        self.entry.grab_focus();
    }

    fn say(&self, error: Option<&str>) {
        self.error.set_label(error.unwrap_or(""));
        self.error.set_visible(error.is_some());
    }

    fn create_page(self: Rc<Self>) {
        let (title, class) = (self.entry.text().trim().to_owned(), self.column.class.clone().unwrap_or_default());
        relm4::spawn_local(async move {
            match self.world.create_page(title, class).await {
                Ok(value) => self.choose(&value),
                Err(e) => self.say(Some(&e)),
            }
        });
    }

    fn add_file(self: Rc<Self>) {
        // The file dialog takes the focus, which must not end the choice.
        self.popover.set_autohide(false);
        relm4::spawn_local(async move {
            let added = self.world.add_file().await;
            self.popover.set_autohide(true);
            match added {
                Ok(Some(value)) => self.choose(&value),
                Ok(None) => {}
                Err(e) => self.say(Some(&e)),
            }
        });
    }
}
