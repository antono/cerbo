//! The bar over a viewer: what kind of object it is, its title, which a click
//! turns into an entry, and the viewer's own buttons.

use adw::prelude::*;
use cerbo_ui::{AreaCx, Change, News, WidthClass, icons, widgets};
use gtk::{glib, pango};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

pub struct Header(Rc<Inner>);

struct Inner {
    cx: AreaCx,
    root: gtk::Box,
    tools: gtk::Box,
    stack: gtk::Stack,
    /// What kind of object it is.
    icon: gtk::Image,
    title: gtk::Label,
    /// In the place of the title where the window is narrow: the header bar of
    /// the window has the title too.
    pencil: gtk::Image,
    entry: gtk::Entry,
    /// The vault and the object whose title this is.
    object: RefCell<Option<(String, String)>>,
    /// Escape was pressed: leaving the entry saves nothing.
    dropped: Cell<bool>,
}

impl Header {
    pub fn new(cx: &AreaCx, icon: &str) -> Self {
        let title = gtk::Label::builder().ellipsize(pango::EllipsizeMode::End).xalign(0.0).build();
        title.add_css_class("heading");
        let pencil = gtk::Image::from_icon_name(icons::EDIT);
        let named = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        named.append(&title);
        named.append(&pencil);
        let button = gtk::Button::builder().name("viewer-title").child(&named).tooltip_text("Rename").build();
        button.add_css_class("flat");
        button.set_halign(gtk::Align::Start);
        let entry = gtk::Entry::builder().name("viewer-title-input").hexpand(true).max_width_chars(48).build();
        entry.update_property(&[gtk::accessible::Property::Label("Title")]);
        let stack = gtk::Stack::builder().hexpand(true).hhomogeneous(false).build();
        stack.add_named(&button, Some("title"));
        stack.add_named(&entry, Some("entry"));
        let icon = gtk::Image::builder().icon_name(icon).margin_start(6).build();

        let root = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        root.add_css_class("viewer-header");
        root.append(&icon);
        root.append(&stack);
        let tools = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        root.append(&tools);

        let me = Rc::new(Inner {
            cx: cx.clone(),
            root,
            tools,
            stack,
            icon,
            title,
            pencil,
            entry,
            object: RefCell::default(),
            dropped: Cell::new(false),
        });
        let weak = Rc::downgrade(&me);
        button.connect_clicked(move |_| with(&weak, Inner::edit));
        let weak = Rc::downgrade(&me);
        me.entry.connect_activate(move |_| with(&weak, Inner::close));
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(&me);
        focus.connect_leave(move |_| with(&weak, Inner::close));
        me.entry.add_controller(focus);
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(&me);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key != gtk::gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            with(&weak, |me| {
                me.dropped.set(true);
                me.close();
            });
            glib::Propagation::Stop
        });
        me.entry.add_controller(keys);

        me.fit_width();
        let weak = Rc::downgrade(&me);
        let news = cx.events.subscribe(move |news| match news {
            News::State(Change::Layout) => with(&weak, Inner::fit_width),
            News::State(Change::Lists) => with(&weak, Inner::read_title),
            _ => {}
        });
        widgets::keep_with(&me.root, news);
        Self(me)
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.0.root
    }

    /// Where the viewer puts its buttons.
    pub fn tools(&self) -> &gtk::Box {
        &self.0.tools
    }

    /// This object is open now; `edit` starts with its title in the entry.
    pub fn show(&self, vault: &str, uuid: &str, title: &str, edit: bool) {
        let me = &self.0;
        me.dropped.set(true);
        me.close();
        me.object.replace(Some((vault.into(), uuid.into())));
        me.set_title(title);
        if edit {
            // After the shell brought the viewer on screen.
            let weak = Rc::downgrade(me);
            glib::idle_add_local_once(move || with(&weak, Inner::edit));
        }
    }
}

fn with(me: &Weak<Inner>, run: impl FnOnce(&Inner)) {
    if let Some(me) = me.upgrade() {
        run(&me);
    }
}

impl Inner {
    fn set_title(&self, title: &str) {
        self.title.set_label(if title.trim().is_empty() { "Untitled" } else { title });
    }

    fn read_title(&self) {
        let title = {
            let (object, state) = (self.object.borrow(), self.cx.state.read());
            object.as_ref().and_then(|(_, uuid)| state.title(uuid)).map(str::to_owned)
        };
        if let Some(title) = title {
            self.set_title(&title);
        }
    }

    /// One row at every width: a narrow window says the title only once, and
    /// an open entry gets the room of the buttons.
    fn fit_width(&self) {
        let narrow = self.cx.state.read().width == WidthClass::Narrow;
        let edited = self.stack.visible_child_name().as_deref() == Some("entry");
        self.icon.set_visible(!narrow);
        self.title.set_visible(!narrow);
        self.pencil.set_visible(narrow);
        self.tools.set_visible(!(narrow && edited));
    }

    fn edit(&self) {
        self.dropped.set(false);
        self.entry.set_text(&self.title.label());
        self.stack.set_visible_child_name("entry");
        self.entry.grab_focus();
        self.entry.select_region(0, -1);
        self.fit_width();
    }

    /// Save what was typed, unless it was dropped, is empty or says the same.
    fn close(&self) {
        if self.stack.visible_child_name().as_deref() != Some("entry") {
            return;
        }
        let (typed, before) = (self.entry.text().trim().to_owned(), self.title.label());
        // The entry loses the focus here, which comes back to this function.
        self.stack.set_visible_child_name("title");
        self.fit_width();
        if self.dropped.replace(false) || typed.is_empty() || typed == before {
            return;
        }
        let Some((vault, uuid)) = self.object.borrow().clone() else { return };
        self.set_title(&typed);
        let (cx, title) = (self.cx.clone(), self.title.downgrade());
        self.cx.write(
            move |s| s.object_rename(&vault, &uuid, &typed),
            move |result| {
                if let Err(e) = result {
                    cx.failed("rename it", &e);
                    title.upgrade().iter().for_each(|t| t.set_label(&before));
                }
            },
        );
    }
}
