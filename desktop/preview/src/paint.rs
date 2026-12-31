//! What GTK has no widget for: a checkerboard behind clear pictures, and a
//! picture that is either fitted or as large as it is.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, RefCell};

const SQUARE: f32 = 8.0;

/// Squares in the colour of `widget`'s text, very pale.
pub fn checkerboard(widget: &impl IsA<gtk::Widget>, snapshot: &gtk::Snapshot, area: &graphene::Rect) {
    let dark = {
        let text = widget.color();
        gdk::RGBA::builder().red(text.red()).green(text.green()).blue(text.blue()).alpha(0.1).build()
    };
    let (x, y) = (area.x(), area.y());
    snapshot.push_repeat(area, Some(&graphene::Rect::new(x, y, 2.0 * SQUARE, 2.0 * SQUARE)));
    snapshot.append_color(&dark, &graphene::Rect::new(x, y, SQUARE, SQUARE));
    snapshot.append_color(&dark, &graphene::Rect::new(x + SQUARE, y + SQUARE, SQUARE, SQUARE));
    snapshot.pop();
}

/// Where a picture of `size` lies in a room: in the middle, never enlarged,
/// and as small as it must be when `fit`.
pub fn place(size: (f64, f64), room: (f64, f64), fit: bool) -> (f64, f64, f64, f64) {
    let scale = if fit { (room.0 / size.0).min(room.1 / size.1).min(1.0) } else { 1.0 };
    let (w, h) = (size.0 * scale, size.1 * scale);
    (((room.0 - w) / 2.0).max(0.0).round(), ((room.1 - h) / 2.0).max(0.0).round(), w, h)
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Sheet {
        pub texture: RefCell<Option<gdk::Texture>>,
        pub size: Cell<(f64, f64)>,
        pub fit: Cell<bool>,
        pub number: Cell<u64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Sheet {
        const NAME: &'static str = "CerboPictureSheet";
        type Type = super::Sheet;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Sheet {}

    impl WidgetImpl for Sheet {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let (w, h) = self.size.get();
            let own = (if orientation == gtk::Orientation::Horizontal { w } else { h }).max(1.0) as i32;
            (if self.fit.get() { 1 } else { own }, own, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let texture = self.texture.borrow();
            let Some(texture) = texture.as_ref() else { return };
            let (x, y, w, h) = widget.place();
            let area = graphene::Rect::new(x as f32, y as f32, w as f32, h as f32);
            checkerboard(&*widget, snapshot, &area);
            snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Trilinear, &area);
        }
    }
}

glib::wrapper! {
    /// The picture viewer's picture.
    pub struct Sheet(ObjectSubclass<imp::Sheet>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Sheet {
    pub fn new(name: &str) -> Self {
        let sheet: Self = glib::Object::builder().property("name", name).build();
        sheet.imp().fit.set(true);
        sheet
    }

    /// Show another picture; `size` is its own.
    pub fn set_picture(&self, texture: Option<&gdk::Texture>, size: (f64, f64)) {
        self.imp().texture.replace(texture.cloned());
        self.imp().size.set(size);
        self.imp().number.set(self.number() + 1);
        self.queue_resize();
    }

    /// Another one for each picture that was set.
    pub fn number(&self) -> u64 {
        self.imp().number.get()
    }

    /// The next one of an animation.
    pub fn set_texture(&self, texture: &gdk::Texture) {
        self.imp().texture.replace(Some(texture.clone()));
        self.queue_draw();
    }

    pub fn set_fit(&self, fit: bool) {
        self.imp().fit.set(fit);
        self.queue_resize();
    }

    fn place(&self) -> (f64, f64, f64, f64) {
        let imp = self.imp();
        place(imp.size.get(), (self.width() as f64, self.height() as f64), imp.fit.get())
    }

    /// Whether this point is on the picture, not beside it.
    pub fn is_on_picture(&self, at: (f64, f64)) -> bool {
        let (x, y, w, h) = self.place();
        self.imp().texture.borrow().is_some() && (x..x + w).contains(&at.0) && (y..y + h).contains(&at.1)
    }
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn a_picture_is_fitted_but_never_enlarged() {
        assert_eq!(place((137.0, 137.0), (537.0, 337.0), true), (200.0, 100.0, 137.0, 137.0));
        assert_eq!(place((1000.0, 500.0), (500.0, 500.0), true), (0.0, 125.0, 500.0, 250.0));
        assert_eq!(place((1000.0, 500.0), (500.0, 600.0), false), (0.0, 50.0, 1000.0, 500.0));
    }
}
