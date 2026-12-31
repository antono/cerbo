//! The pickers that open while one types `[`, `:` or `[text]{`. The text keeps
//! the focus and the caret; the list only follows.

use crate::text::edit::Edit;
use crate::text::offer::{self, LinkIndex};
use crate::text::trigger::{Kind, Trigger, detect};
use crate::view::Editor;
use adw::prelude::*;
use cerbo_ui::widgets::{Choice, ChoiceList};
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

/// Leaving the text for less than this keeps a picker open.
const BLINK: Duration = Duration::from_millis(150);

pub struct Pickers {
    view: Editor,
    popover: gtk::Popover,
    field: gtk::SearchEntry,
    list: ChoiceList,
    open: RefCell<Option<Trigger>>,
    /// Where the caret was when the list was filled.
    caret: Cell<usize>,
    /// There is something to show at the caret.
    wanted: Cell<bool>,
    following: Cell<bool>,
    /// A picker that began here was closed with Escape.
    dismissed: Cell<Option<usize>>,
    links: RefCell<LinkIndex>,
    prefixes: RefCell<BTreeMap<String, String>>,
}

impl Pickers {
    pub fn new(view: &Editor) -> Rc<Self> {
        let field = gtk::SearchEntry::builder()
            .name("page-picker-query")
            .placeholder_text("Search objects")
            .editable(false)
            .can_focus(false)
            .can_target(false)
            .build();
        let list = ChoiceList::new("page-picker");
        if let Some(nothing) = list.widget().last_child().and_downcast::<gtk::Label>() {
            nothing.set_label("No Objects Found");
        }
        let inside = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).width_request(280).build();
        inside.append(&field);
        inside.append(list.widget());
        // hig: it belongs to the caret, and the text keeps the focus.
        let popover = gtk::Popover::builder()
            .autohide(false)
            .has_arrow(false)
            .can_focus(false)
            .halign(gtk::Align::Start)
            .position(gtk::PositionType::Bottom)
            .child(&inside)
            .build();
        popover.set_parent(view.text_view());
        let gone = popover.clone();
        view.text_view().connect_destroy(move |_| gone.unparent());

        let me = Rc::new(Self {
            view: view.clone(),
            popover,
            field,
            list,
            open: RefCell::default(),
            caret: Cell::new(0),
            wanted: Cell::new(false),
            following: Cell::new(false),
            dismissed: Cell::new(None),
            links: RefCell::default(),
            prefixes: RefCell::default(),
        });
        let weak = Rc::downgrade(&me);
        me.list.on_pick(move |choice| {
            if let Some(me) = weak.upgrade() {
                me.accept(choice);
            }
        });
        let (weak, rows) = (Rc::downgrade(&me), me.list.widget());
        rows.set_has_tooltip(true);
        rows.connect_query_tooltip(move |rows, x, y, _, tip| {
            let Some(me) = weak.upgrade() else { return false };
            let mut under = rows.pick(x.into(), y.into(), gtk::PickFlags::DEFAULT);
            while let Some(widget) = under {
                if let Some(uuid) = widget.widget_name().strip_prefix("page-picker-row-") {
                    let place = me.links.borrow().place(uuid);
                    tip.set_text(place.as_deref());
                    return place.is_some();
                }
                under = widget.parent();
            }
            false
        });
        me
    }

    pub fn set_links(self: &Rc<Self>, links: LinkIndex) {
        self.links.replace(links);
        self.fill();
    }

    pub fn set_prefixes(self: &Rc<Self>, prefixes: BTreeMap<String, String>) {
        self.prefixes.replace(prefixes);
        self.fill();
    }

    /// The text changed. Only typing opens a picker.
    pub fn text_changed(self: &Rc<Self>, typed: bool) {
        let doc = self.view.doc();
        let at = doc.selection();
        let found = if typed && at.is_empty() { detect(&doc.text(), at.end) } else { None };
        let Some(trigger) = found else {
            self.dismissed.set(None);
            return self.close();
        };
        if self.dismissed.get() == Some(trigger.start) {
            return;
        }
        self.dismissed.set(None);
        self.caret.set(at.end);
        self.open.replace(Some(trigger));
        self.fill();
    }

    /// The caret moved without a change of the text.
    pub fn caret_moved(&self) {
        if self.open.borrow().is_some() && self.view.doc().selection() != (self.caret.get()..self.caret.get()) {
            self.close();
        }
    }

    pub fn focus_left(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(BLINK, move || {
            if let Some(me) = weak.upgrade()
                && !me.view.text_view().has_focus()
            {
                me.close();
            }
        });
    }

    pub fn close(&self) {
        self.open.replace(None);
        self.wanted.set(false);
        self.popover.popdown();
    }

    /// Show the list below the caret as long as it is open. The view scrolls to
    /// what is typed only later, and a list outside of the window never opens.
    fn follow(self: &Rc<Self>) {
        self.wanted.set(true);
        self.place();
        if self.following.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        self.view.text_view().add_tick_callback(move |_, _| {
            let Some(me) = weak.upgrade() else { return glib::ControlFlow::Break };
            if me.wanted.get() {
                me.place();
                return glib::ControlFlow::Continue;
            }
            me.following.set(false);
            glib::ControlFlow::Break
        });
    }

    fn place(&self) {
        let rect = self.view.rect_of(self.caret.get());
        let in_sight = rect.y() + rect.height() > 0 && rect.y() < self.view.text_view().height();
        if !in_sight {
            return self.popover.popdown();
        }
        let (known, before) = self.popover.pointing_to();
        if !known || before != rect {
            self.popover.set_pointing_to(Some(&rect));
        }
        if !self.popover.is_visible() {
            self.popover.popup();
        }
    }

    fn fill(self: &Rc<Self>) {
        let open = self.open.borrow().clone();
        let Some(trigger) = open else { return };
        let choices: Vec<Choice> = match trigger.kind {
            Kind::Link | Kind::Address => {
                let links = self.links.borrow();
                let found = links.search(&trigger.query);
                found
                    .into_iter()
                    .map(|t| {
                        let place =
                            if t.path.is_empty() { t.kind.clone() } else { format!("{} · {}", t.kind, t.path) };
                        Choice::new(t.uuid.clone(), t.title.clone()).detail(place)
                    })
                    .collect()
            }
            Kind::Emoji => offer::emoji(&trigger.query)
                .into_iter()
                .map(|(name, e)| Choice::new(name, format!("{e}  :{name}:")))
                .collect(),
            Kind::Prefix => {
                let all = self.prefixes.borrow();
                offer::prefixes(&all, &trigger.query)
                    .into_iter()
                    .map(|(p, iri)| Choice::new(p, format!("{p}:")).detail(iri))
                    .collect()
            }
        };
        let links = matches!(trigger.kind, Kind::Link | Kind::Address);
        let name = match trigger.kind {
            Kind::Link | Kind::Address => "page-link-picker",
            Kind::Emoji => "page-emoji-picker",
            Kind::Prefix => "page-mention-picker",
        };
        if choices.is_empty() && !links {
            self.wanted.set(false);
            return self.popover.popdown();
        }
        self.popover.set_widget_name(name);
        self.field.set_visible(links);
        self.field.set_text(&trigger.query);
        self.list.set_choices(choices);
        self.follow();
    }

    /// Whether a picker used the key.
    pub fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> bool {
        let Some(start) = self.open.borrow().as_ref().map(|t| t.start) else { return false };
        if !self.popover.is_visible() {
            return false;
        }
        let bare = !state
            .intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK);
        match key {
            gdk::Key::Escape => {
                self.dismissed.set(Some(start));
                self.close();
                true
            }
            gdk::Key::Tab | gdk::Key::KP_Tab if bare => match self.list.marked() {
                Some(marked) => {
                    self.list.pick(marked);
                    true
                }
                None => false,
            },
            _ => self.list.key(key, state),
        }
    }

    fn accept(&self, choice: &Choice) {
        let Some(trigger) = self.open.borrow().clone() else { return };
        self.close();
        let title = choice.label.as_str();
        let new = offer::insertion(trigger.kind, &choice.id, title);
        let caret = trigger.start + new.len();
        self.view.apply(&Edit::one(trigger.start..self.caret.get(), new, caret));
    }
}
