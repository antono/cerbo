//! Where the content lies, and drawing it there. A drawing is a layer of all
//! of it and a sharper one of the part in view.

use crate::paint::checkerboard;
use crate::zoom_math::View;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, OnceCell, RefCell};

/// All of a drawing is drawn at once up to this many pixels on a side.
const WHOLE_SIDE: f64 = 4096.0;

/// A part of the content, in its own units, and the pixels to a unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
}

impl Part {
    pub fn layer(self, texture: gdk::Texture) -> Layer {
        Layer { part: self, texture }
    }

    fn holds(&self, other: &Part) -> bool {
        const NEAR: f64 = 0.01;
        self.x <= other.x + NEAR
            && self.y <= other.y + NEAR
            && self.x + self.w >= other.x + other.w - NEAR
            && self.y + self.h >= other.y + other.h - NEAR
    }
}

/// What can be seen of content of `size`, with `more` around it; `None` when
/// it is outside the room.
fn seen(view: View, size: (f64, f64), room: (f64, f64), more: f64) -> Option<Part> {
    let side = |at: f64, size: f64, room: f64| {
        let from = ((-at - room * more) / view.scale).clamp(0.0, size);
        let to = ((-at + room * (1.0 + more)) / view.scale).clamp(0.0, size);
        (to > from).then_some((from, to - from))
    };
    let ((x, w), (y, h)) = (side(view.x, size.0, room.0)?, side(view.y, size.1, room.1)?);
    Some(Part { x, y, w, h, scale: view.scale })
}

#[derive(Debug, Clone)]
pub struct Layer {
    part: Part,
    texture: gdk::Texture,
}

mod imp {
    use super::*;

    pub struct Stage {
        pub view: Cell<View>,
        pub size: Cell<(f64, f64)>,
        pub picture: RefCell<Option<gdk::Texture>>,
        pub whole: RefCell<Option<Layer>>,
        pub sharp: RefCell<Option<Layer>>,
        pub resized: OnceCell<Box<dyn Fn()>>,
        pub room: Cell<(i32, i32)>,
    }

    impl Default for Stage {
        fn default() -> Self {
            Self {
                view: Cell::new(View { scale: 1.0, x: 0.0, y: 0.0 }),
                size: Cell::new((1.0, 1.0)),
                picture: RefCell::default(),
                whole: RefCell::default(),
                sharp: RefCell::default(),
                resized: OnceCell::new(),
                room: Cell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stage {
        const NAME: &'static str = "CerboZoomStage";
        type Type = super::Stage;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Stage {}

    impl WidgetImpl for Stage {
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if self.room.replace((width, height)) != (width, height)
                && let Some(resized) = self.resized.get()
            {
                resized();
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (view, size) = (self.view.get(), self.size.get());
            let rect = |x: f64, y: f64, w: f64, h: f64| {
                let to = |at: f64, from: f64| (from + at * view.scale) as f32;
                let of = |v: f64| (v * view.scale) as f32;
                graphene::Rect::new(to(x, view.x), to(y, view.y), of(w), of(h))
            };
            let bounds = graphene::Rect::new(0.0, 0.0, widget.width() as f32, widget.height() as f32);
            snapshot.push_clip(&bounds);
            if let Some(texture) = self.picture.borrow().as_ref() {
                let area = rect(0.0, 0.0, size.0, size.1);
                if let Some(seen) = area.intersection(&bounds) {
                    checkerboard(&*widget, snapshot, &seen);
                }
                // Large pixels are what a person zooms in to see.
                let filter =
                    if view.scale >= 2.0 { gsk::ScalingFilter::Nearest } else { gsk::ScalingFilter::Trilinear };
                snapshot.append_scaled_texture(texture, filter, &area);
            }
            let (whole, sharp) = (self.whole.borrow(), self.sharp.borrow());
            let sharp = sharp.as_ref().filter(|l| widget.seen(0.0).is_some_and(|s| l.part.holds(&s)));
            if let Some(Layer { part, texture }) = sharp.or(whole.as_ref()) {
                // As large as its pixels, which were rounded up.
                let (w, h) = (texture.width() as f64 / part.scale, texture.height() as f64 / part.scale);
                snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Linear, &rect(part.x, part.y, w, h));
            }
            snapshot.pop();
        }
    }
}

glib::wrapper! {
    pub struct Stage(ObjectSubclass<imp::Stage>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Stage {
    pub fn new(name: &str, resized: impl Fn() + 'static) -> Self {
        let stage: Self = glib::Object::builder().property("name", name).property("focusable", true).build();
        stage.set_cursor_from_name(Some("grab"));
        let _ = stage.imp().resized.set(Box::new(resized));
        stage
    }

    /// `picture` is `None` for a drawing, whose layers come later.
    pub fn set_content(&self, size: (f64, f64), picture: Option<gdk::Texture>) {
        let imp = self.imp();
        imp.size.set(size);
        imp.picture.replace(picture);
        imp.whole.take();
        imp.sharp.take();
        self.queue_draw();
    }

    pub fn is_empty(&self) -> bool {
        self.imp().whole.borrow().is_none() && self.imp().picture.borrow().is_none()
    }

    pub fn room(&self) -> (f64, f64) {
        (self.width() as f64, self.height() as f64)
    }

    pub fn view(&self) -> View {
        self.imp().view.get()
    }

    pub fn set_view(&self, view: View) {
        self.imp().view.set(view);
        self.queue_draw();
    }

    pub fn is_on_content(&self, at: (f64, f64)) -> bool {
        let (view, size) = (self.view(), self.imp().size.get());
        let on = |at: f64, from: f64, size: f64| at >= from && at < from + size * view.scale;
        on(at.0, view.x, size.0) && on(at.1, view.y, size.1)
    }

    fn seen(&self, more: f64) -> Option<Part> {
        seen(self.view(), self.imp().size.get(), self.room(), more)
    }

    /// What to draw so that this view is sharp; `None` when it is.
    pub fn missing_area(&self, density: f64) -> Option<Part> {
        let (view, (w, h)) = (self.view(), self.imp().size.get());
        let scale = view.scale * density;
        let now = self.seen(0.0)?;
        let imp = self.imp();
        let sharp = |l: &Layer| (l.part.scale - scale).abs() < 1e-6 && l.part.holds(&now);
        if imp.sharp.borrow().as_ref().is_some_and(sharp) || imp.whole.borrow().as_ref().is_some_and(sharp) {
            return None;
        }
        if w.max(h) * scale <= WHOLE_SIDE {
            return Some(Part { x: 0.0, y: 0.0, w, h, scale });
        }
        let part = if self.is_empty() {
            // Something to see while the sharper parts are drawn.
            Part { x: 0.0, y: 0.0, w, h, scale: WHOLE_SIDE / w.max(h) }
        } else {
            Part { scale, ..self.seen(0.5)? }
        };
        Some(part)
    }

    pub fn add_layer(&self, layer: Layer) {
        let (w, h) = self.imp().size.get();
        let whole = layer.part.holds(&Part { x: 0.0, y: 0.0, w, h, scale: 1.0 });
        if whole {
            self.imp().sharp.take();
            self.imp().whole.replace(Some(layer));
        } else {
            self.imp().sharp.replace(Some(layer));
        }
        self.queue_draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_part_in_view_is_drawn() {
        let view = View { scale: 2.0, x: -200.0, y: 50.0 };
        let part = seen(view, (1000.0, 137.0), (400.0, 300.0), 0.0).unwrap();
        assert_eq!(part, Part { x: 100.0, y: 0.0, w: 200.0, h: 125.0, scale: 2.0 });
        let more = seen(view, (1000.0, 137.0), (400.0, 300.0), 0.5).unwrap();
        assert!(more.holds(&part) && !part.holds(&more));
        assert_eq!((more.x, more.w, more.h), (0.0, 400.0, 137.0));
        assert!(seen(View { x: 500.0, ..view }, (1000.0, 137.0), (400.0, 300.0), 0.0).is_none());
    }
}
