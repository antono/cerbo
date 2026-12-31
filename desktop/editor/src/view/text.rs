//! The text view behind [`super::Editor`]: what needs a subclass.

use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use sourceview5::prelude::*;
use sourceview5::subclass::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What the subclass asks its owner for. A `bool` says whether it was done;
/// otherwise the view does what it always does.
pub trait Owner {
    /// The text column has this width now.
    fn resized(&self, width: i32);
    /// Once in every frame that lays out, before it is painted.
    fn before_paint(&self);
    /// What to draw behind the text.
    fn marks(&self) -> Rc<Marks>;
    /// Where a drop would go.
    fn drop_line(&self) -> Option<gdk::Rectangle>;
    fn move_caret(&self, step: gtk::MovementStep, count: i32, extend: bool) -> bool;
    fn delete(&self, kind: gtk::DeleteType, count: i32) -> bool;
    fn copy(&self, cut: bool) -> bool;
    fn paste(&self) -> bool;
}

/// In buffer coordinates.
#[derive(Default)]
pub struct Marks {
    /// The bars beside quotes.
    pub bars: Vec<gdk::Rectangle>,
    /// The cards behind code.
    pub cards: Vec<gdk::Rectangle>,
    /// The squares around the dots of a list.
    pub bullets: Vec<gdk::Rectangle>,
    pub zoom: f64,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct WriteText {
        pub owner: RefCell<Option<Weak<dyn Owner>>>,
        pub column: Cell<i32>,
        clock: RefCell<Option<(gdk::FrameClock, glib::SignalHandlerId)>>,
    }

    impl WriteText {
        fn owner(&self) -> Option<Rc<dyn Owner>> {
            self.owner.borrow().as_ref()?.upgrade()
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WriteText {
        const NAME: &'static str = "CerboWriteText";
        type Type = super::WriteText;
        type ParentType = sourceview5::View;
    }

    impl ObjectImpl for WriteText {}

    impl WidgetImpl for WriteText {
        /// The pictures and tables are as wide as the column, so they must not
        /// keep the window from getting narrower.
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let size = self.parent_measure(orientation, for_size);
            if orientation == gtk::Orientation::Horizontal { (120, 600, -1, -1) } else { size }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if self.column.replace(width) != width
                && let Some(owner) = self.owner()
            {
                owner.resized(width);
            }
            self.parent_size_allocate(width, height, baseline);
        }

        fn realize(&self) {
            self.parent_realize();
            let Some(clock) = self.obj().frame_clock() else { return };
            let weak = self.obj().downgrade();
            // GTK lays out again in the same frame if this changes a size.
            let id = clock.connect_layout(move |_| {
                if let Some(owner) = weak.upgrade().and_then(|v| v.imp().owner()) {
                    owner.before_paint();
                }
            });
            self.clock.replace(Some((clock, id)));
        }

        fn unrealize(&self) {
            if let Some((clock, id)) = self.clock.take() {
                clock.disconnect(id);
            }
            self.parent_unrealize();
        }
    }

    fn rect(r: &gdk::Rectangle) -> graphene::Rect {
        graphene::Rect::new(r.x() as f32, r.y() as f32, r.width() as f32, r.height() as f32)
    }

    fn round(snapshot: &gtk::Snapshot, r: &gdk::Rectangle, radius: f32, color: &gdk::RGBA) {
        let bounds = rect(r);
        snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(bounds, radius));
        snapshot.append_color(color, &bounds);
        snapshot.pop();
    }

    impl WriteText {
        /// The quiet grid that tells write mode from the preview.
        fn dots(&self, snapshot: &gtk::Snapshot, color: &gdk::RGBA, zoom: f64) {
            let view = self.obj();
            let step = (16.0 * zoom).round() as f32;
            let dot = zoom.round().max(1.0) as f32;
            snapshot.push_repeat(&rect(&view.visible_rect()), Some(&graphene::Rect::new(0.0, 0.0, step, step)));
            let tint = color.with_alpha(color.alpha() * 0.12);
            snapshot.append_color(&tint, &graphene::Rect::new(step / 2.0, step / 2.0, dot, dot));
            snapshot.pop();
        }
    }

    impl TextViewImpl for WriteText {
        fn snapshot_layer(&self, layer: gtk::TextViewLayer, snapshot: gtk::Snapshot) {
            let Some(owner) = self.owner() else { return self.parent_snapshot_layer(layer, snapshot) };
            let color = self.obj().color();
            let faint = |alpha: f32| color.with_alpha(color.alpha() * alpha);
            if layer == gtk::TextViewLayer::BelowText {
                let marks = owner.marks();
                self.dots(&snapshot, &color, marks.zoom.max(0.5));
                marks.cards.iter().for_each(|r| round(&snapshot, r, (12.0 * marks.zoom) as f32, &faint(0.06)));
                marks.bars.iter().for_each(|r| snapshot.append_color(&faint(0.25), &rect(r)));
                marks.bullets.iter().for_each(|r| round(&snapshot, r, r.height() as f32 / 2.0, &color));
            }
            self.parent_snapshot_layer(layer, snapshot.clone());
            if layer == gtk::TextViewLayer::AboveText
                && let Some(line) = owner.drop_line()
            {
                snapshot.append_color(&super::super::looks::class_color("accent"), &rect(&line));
            }
        }

        fn move_cursor(&self, step: gtk::MovementStep, count: i32, extend: bool) {
            if !self.owner().is_some_and(|o| o.move_caret(step, count, extend)) {
                self.parent_move_cursor(step, count, extend);
            }
        }

        fn delete_from_cursor(&self, kind: gtk::DeleteType, count: i32) {
            if !self.owner().is_some_and(|o| o.delete(kind, count)) {
                self.parent_delete_from_cursor(kind, count);
            }
        }

        fn copy_clipboard(&self) {
            if !self.owner().is_some_and(|o| o.copy(false)) {
                self.parent_copy_clipboard();
            }
        }

        fn cut_clipboard(&self) {
            if !self.owner().is_some_and(|o| o.copy(true)) {
                self.parent_cut_clipboard();
            }
        }

        fn paste_clipboard(&self) {
            if !self.owner().is_some_and(|o| o.paste()) {
                self.parent_paste_clipboard();
            }
        }
    }

    impl ViewImpl for WriteText {}
}

glib::wrapper! {
    pub struct WriteText(ObjectSubclass<imp::WriteText>)
        @extends sourceview5::View, gtk::TextView, gtk::Widget,
        @implements gtk::Accessible, gtk::AccessibleText, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

impl WriteText {
    pub fn new(name: &str) -> Self {
        glib::Object::builder()
            .property("name", name)
            .property("wrap-mode", gtk::WrapMode::WordChar)
            .property("input-hints", gtk::InputHints::EMOJI)
            .build()
    }

    pub fn set_owner(&self, owner: Weak<dyn Owner>) {
        self.imp().owner.replace(Some(owner));
    }
}
