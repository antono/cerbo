//! A text view gives an anchored child its smallest size. [`Fit`] asks for
//! the width of the text column instead, or for the child's own up to it.

use super::Env;
use gtk::glib;
use gtk::graphene;
use gtk::gsk;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Width {
    /// As wide as the text.
    #[default]
    Fill,
    /// As wide as the child wants, up to the width of the text.
    Own,
    /// As wide as the child wants, whatever the room: it is in a scroller.
    Whole,
}

/// The zoom of the interface, which a picture follows. Its own size does not
/// depend on the person's font.
fn zoom(settings: &gtk::Settings) -> f64 {
    let dpi = settings.gtk_xft_dpi();
    // -1 is "not set": 96 dpi, in 1024ths.
    if dpi > 0 { dpi as f64 / (96.0 * 1024.0) } else { 1.0 }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Fit {
        pub env: OnceCell<Rc<Env>>,
        pub inset: Cell<u16>,
        pub mode: Cell<Width>,
        /// How far it reaches below the line it stands on.
        pub hang: Cell<u16>,
        pub child: RefCell<Option<gtk::Widget>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Fit {
        const NAME: &'static str = "CerboMarkdownFit";
        type Type = super::Fit;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Fit {
        fn dispose(&self) {
            if let Some(child) = self.child.take() {
                child.unparent();
            }
        }
    }

    impl Fit {
        fn width(&self, child: &gtk::Widget) -> i32 {
            let env = self.env.get().expect("set in new");
            let room = (env.width.get() - env.px(self.inset.get())).max(24);
            let own = child.measure(gtk::Orientation::Horizontal, -1).1;
            match self.mode.get() {
                Width::Fill => room,
                Width::Own => own.min(room),
                Width::Whole => own,
            }
        }
    }

    impl WidgetImpl for Fit {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let child = self.child.borrow();
            let Some(child) = child.as_ref() else { return (0, 0, -1, -1) };
            let width = self.width(child);
            if orientation == gtk::Orientation::Horizontal {
                return (width, width, -1, -1);
            }
            let width = if for_size < 0 || self.mode.get() == Width::Whole { width } else { for_size };
            let width = width.max(child.measure(gtk::Orientation::Horizontal, -1).0);
            let height = child.measure(gtk::Orientation::Vertical, width).1;
            let hang = self.env.get().expect("set in new").px(self.hang.get());
            let height = (height - hang).max(1);
            (height, height, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = self.child.borrow().as_ref() {
                let width = width.max(child.measure(gtk::Orientation::Horizontal, -1).0);
                let height = height.max(child.measure(gtk::Orientation::Vertical, width).0);
                child.allocate(width, height, baseline, None);
            }
        }
    }

    #[derive(Default)]
    pub struct Paint {
        pub env: OnceCell<Rc<Env>>,
        pub texture: RefCell<Option<gtk::gdk::Texture>>,
        pub size: Cell<(f64, f64)>,
        /// It has text in it, so it is as large as the text around it.
        pub with_text: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Paint {
        const NAME: &'static str = "CerboMarkdownPaint";
        type Type = super::Paint;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Paint {}

    impl Paint {
        fn scaled(&self) -> (f64, f64) {
            let factor = match self.env.get() {
                Some(env) if self.with_text.get() => env.factor.get(),
                _ => zoom(&self.obj().settings()),
            };
            let (w, h) = self.size.get();
            ((w * factor).max(1.0), (h * factor).max(1.0))
        }
    }

    impl WidgetImpl for Paint {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let (w, h) = self.scaled();
            if orientation == gtk::Orientation::Horizontal {
                return (1, w.ceil() as i32, -1, -1);
            }
            let width = if for_size < 0 { w } else { w.min(for_size as f64) };
            let height = (h * width / w.max(1.0)).ceil().max(1.0) as i32;
            (height, height, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let ((w, h), texture) = (self.scaled(), self.texture.borrow());
            let Some(texture) = texture.as_ref() else { return };
            let (aw, ah) = (widget.width() as f64, widget.height() as f64);
            let scale = (aw / w).min(ah / h).min(1.0);
            let (w, h) = (w * scale, h * scale);
            // On whole pixels, or it gets blurred.
            let (x, y) = (((aw - w) / 2.0).round(), ((ah - h) / 2.0).round());
            let bounds = graphene::Rect::new(x as f32, y as f32, w as f32, h as f32);
            snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Trilinear, &bounds);
        }
    }
}

glib::wrapper! {
    pub struct Fit(ObjectSubclass<imp::Fit>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Fit {
    /// `inset` is how far its paragraph is indented.
    pub fn new(env: &Rc<Env>, inset: u16, mode: Width, child: &impl IsA<gtk::Widget>) -> Self {
        let fit: Self = glib::Object::new();
        let imp = fit.imp();
        let _ = imp.env.set(env.clone());
        imp.inset.set(inset);
        imp.mode.set(mode);
        child.set_parent(&fit);
        imp.child.replace(Some(child.clone().upcast()));
        fit
    }

    /// A text view puts the lower edge of a child on the baseline. Let this
    /// one reach below it.
    pub fn hang(&self, by: u16) {
        self.imp().hang.set(by);
    }
}

glib::wrapper! {
    /// A texture at its own size, at the zoom of the interface, or smaller where there is less room.
    pub struct Paint(ObjectSubclass<imp::Paint>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Paint {
    pub fn new(env: &Rc<Env>, texture: &gtk::gdk::Texture, width: u32, height: u32) -> Self {
        let paint: Self = glib::Object::new();
        let imp = paint.imp();
        imp.texture.replace(Some(texture.clone()));
        imp.size.set((width as f64, height as f64));
        let _ = imp.env.set(env.clone());
        let mut paints = env.paints.borrow_mut();
        paints.retain(|p| p.upgrade().is_some());
        paints.push(paint.downgrade());
        paint
    }

    /// For a drawing with text in it: as large as the text of the page.
    pub fn follow_text(&self) {
        self.imp().with_text.set(true);
        self.queue_resize();
    }

    /// The next picture of an animation, of the same size.
    pub fn set_texture(&self, texture: &gtk::gdk::Texture) {
        self.imp().texture.replace(Some(texture.clone()));
        self.queue_draw();
    }
}
