//! What a picture, table or task box sits in over the text. `GtkTextView`
//! cannot take an overlay away again, so holders are hidden and used again.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::{Cell, RefCell};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Holder {
        pub child: RefCell<Option<gtk::Widget>>,
        /// The child gets narrower rather than higher than this; 0 is no limit.
        pub limit: Cell<i32>,
        pub place: Cell<Option<(i32, i32)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Holder {
        const NAME: &'static str = "CerboEditorHolder";
        type Type = super::Holder;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Holder {
        fn dispose(&self) {
            if let Some(child) = self.child.take() {
                child.unparent();
            }
        }
    }

    impl Holder {
        pub fn size(&self) -> (i32, i32) {
            let child = self.child.borrow();
            let Some(child) = child.as_ref() else { return (0, 0) };
            let (least, width, ..) = child.measure(gtk::Orientation::Horizontal, -1);
            let height = child.measure(gtk::Orientation::Vertical, width).1;
            let limit = self.limit.get();
            if limit == 0 || height <= limit {
                return (width, height);
            }
            let width = ((width as f64 * limit as f64 / height as f64).round() as i32).max(least);
            (width, child.measure(gtk::Orientation::Vertical, width).1)
        }
    }

    impl WidgetImpl for Holder {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let (width, height) = self.size();
            let size = if orientation == gtk::Orientation::Horizontal { width } else { height };
            (size, size, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = self.child.borrow().as_ref() {
                let width = width.max(child.measure(gtk::Orientation::Horizontal, -1).0.min(width.max(1)));
                child.allocate(width, height.max(child.measure(gtk::Orientation::Vertical, width).0), baseline, None);
            }
        }
    }
}

glib::wrapper! {
    pub struct Holder(ObjectSubclass<imp::Holder>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Holder {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn set_child(&self, child: Option<&gtk::Widget>) {
        let imp = self.imp();
        if let Some(old) = imp.child.take() {
            old.unparent();
        }
        if let Some(child) = child {
            child.set_parent(self);
            imp.child.replace(Some(child.clone()));
        }
    }

    /// Show it here in the text. Moving asks for a new layout, so only when it
    /// is somewhere else.
    pub fn place(&self, view: &impl IsA<gtk::TextView>, x: i32, y: i32) {
        if self.imp().place.replace(Some((x, y))) != Some((x, y)) {
            view.move_overlay(self, x, y);
        }
        self.set_visible(true);
    }

    pub fn set_limit(&self, height: i32) {
        self.imp().limit.set(height);
    }

    /// The text view places overlays without asking for their size first, so
    /// ask here after every change.
    pub fn room(&self) -> (i32, i32) {
        self.measure(gtk::Orientation::Horizontal, -1);
        self.measure(gtk::Orientation::Vertical, -1);
        self.imp().size()
    }
}
