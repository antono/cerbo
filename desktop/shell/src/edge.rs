//! The edge between two panes, which the person drags to make one wider.
//! `AdwOverlaySplitView` has none of its own.

use gtk::prelude::*;

/// A strip at the start of `beside`, which must lie inside `whole`. `dragged`
/// hears where the pointer is in `whole`, and whether that is the end of it.
/// Answers the strip and what takes the place of `beside`.
pub fn with_edge(
    name: &str,
    beside: &impl IsA<gtk::Widget>,
    whole: &impl IsA<gtk::Widget>,
    dragged: impl Fn(f64, bool) + 'static,
) -> (gtk::Box, gtk::Overlay) {
    let strip = gtk::Box::builder().name(name).width_request(6).halign(gtk::Align::Start).build();
    strip.set_cursor_from_name(Some("col-resize"));
    let drag = gtk::GestureDrag::new();
    drag.set_propagation_phase(gtk::PropagationPhase::Capture);
    let whole = whole.clone().upcast::<gtk::Widget>().downgrade();
    let dragged = std::rc::Rc::new(dragged);
    let tell = move |drag: &gtk::GestureDrag, end: bool| {
        // The strip moves with the pane, so its own coordinates mean nothing.
        let at = drag.point(None).zip(drag.widget()).zip(whole.upgrade()).and_then(|(((x, y), strip), whole)| {
            strip.compute_point(&whole, &gtk::graphene::Point::new(x as f32, y as f32))
        });
        if let Some(at) = at {
            dragged(at.x().into(), end);
        }
    };
    let update = tell.clone();
    drag.connect_drag_begin(|drag, _, _| {
        drag.set_state(gtk::EventSequenceState::Claimed);
    });
    drag.connect_drag_update(move |drag, _, _| update(drag, false));
    drag.connect_drag_end(move |drag, x, _| {
        // A press alone moves nothing.
        if x != 0.0 {
            tell(drag, true);
        }
    });
    strip.add_controller(drag);
    let both = gtk::Overlay::builder().child(beside).build();
    both.add_overlay(&strip);
    (strip, both)
}
