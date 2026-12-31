//! The text view behind [`super::MarkdownView`]: what needs a subclass.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};
use std::cell::RefCell;

/// What the subclass asks its owner for.
pub trait Owner {
    /// The text column has this width now. True if it had another.
    fn resized(&self, width: i32) -> bool;
    /// Once in every frame that lays out, before it is painted.
    fn before_paint(&self);
    /// Move the focus on to the next link or widget. False at the end.
    fn step(&self, back: bool) -> bool;
    /// The bars of quotes, in buffer coordinates.
    fn bars(&self) -> Vec<gdk::Rectangle>;
    fn scrolls(&self) -> bool;
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct PageText {
        pub owner: RefCell<Option<std::rc::Weak<dyn Owner>>>,
        clock: RefCell<Option<(gdk::FrameClock, glib::SignalHandlerId)>>,
    }

    impl PageText {
        fn owner(&self) -> Option<std::rc::Rc<dyn Owner>> {
            self.owner.borrow().as_ref()?.upgrade()
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PageText {
        const NAME: &'static str = "CerboMarkdownText";
        type Type = super::PageText;
        type ParentType = gtk::TextView;
    }

    impl ObjectImpl for PageText {}

    impl WidgetImpl for PageText {
        /// The children are as wide as the column, so they must not keep the
        /// window from getting narrower.
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let size = self.parent_measure(orientation, for_size);
            if orientation == gtk::Orientation::Horizontal { (120, 600, -1, -1) } else { size }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let view = self.obj();
            if let Some(owner) = self.owner() {
                let column = width - view.left_margin() - view.right_margin();
                if owner.resized(column) {
                    let mut child = view.first_child();
                    while let Some(c) = child {
                        c.queue_resize();
                        child = c.next_sibling();
                    }
                }
            }
            self.parent_size_allocate(width, height, baseline);
        }

        fn realize(&self) {
            self.parent_realize();
            let Some(clock) = self.obj().frame_clock() else { return };
            let weak = self.obj().downgrade();
            // GTK lays out again in the same frame if this changes a size, so
            // no frame shows a page without its tables.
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

        fn focus(&self, direction: gtk::DirectionType) -> bool {
            let back = match direction {
                gtk::DirectionType::TabForward => false,
                gtk::DirectionType::TabBackward => true,
                _ => return self.parent_focus(direction),
            };
            let view = self.obj();
            if !view.has_focus() && view.focus_child().is_none() && !back {
                return view.grab_focus();
            }
            self.owner().is_some_and(|o| o.step(back))
        }
    }

    impl TextViewImpl for PageText {
        fn snapshot_layer(&self, layer: gtk::TextViewLayer, snapshot: gtk::Snapshot) {
            self.parent_snapshot_layer(layer, snapshot.clone());
            let Some(owner) = self.owner().filter(|_| layer == gtk::TextViewLayer::BelowText) else { return };
            let color = self.obj().color();
            let color = color.with_alpha(color.alpha() * 0.25);
            for r in owner.bars() {
                let bar = graphene::Rect::new(r.x() as f32, r.y() as f32, r.width() as f32, r.height() as f32);
                snapshot.append_color(&color, &bar);
            }
        }

        /// There is no caret to move: the keys that would, scroll. With Shift
        /// they still select.
        fn move_cursor(&self, step: gtk::MovementStep, count: i32, extend: bool) {
            if extend || !self.owner().is_some_and(|o| o.scrolls()) {
                return self.parent_move_cursor(step, count, extend);
            }
            let Some(v) = self.obj().vadjustment() else { return };
            let by = match step {
                gtk::MovementStep::DisplayLines => v.step_increment() * count as f64,
                gtk::MovementStep::Pages => v.page_increment() * count as f64,
                gtk::MovementStep::BufferEnds => v.upper() * count as f64,
                _ => return,
            };
            v.set_value(v.value() + by);
        }
    }
}

glib::wrapper! {
    pub struct PageText(ObjectSubclass<imp::PageText>)
        @extends gtk::TextView, gtk::Widget,
        @implements gtk::Accessible, gtk::AccessibleText, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

impl PageText {
    pub fn new(name: &str) -> Self {
        let view: Self = glib::Object::builder()
            .property("name", name)
            .property("editable", false)
            .property("cursor-visible", false)
            .property("accepts-tab", false)
            .property("wrap-mode", gtk::WrapMode::WordChar)
            .build();
        view.add_css_class("markdown-text");
        view.buffer().set_enable_undo(false);
        view
    }

    pub fn set_owner(&self, owner: std::rc::Weak<dyn Owner>) {
        self.imp().owner.replace(Some(owner));
    }
}
