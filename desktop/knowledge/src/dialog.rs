//! What the search window and the SPARQL console share.

use adw::prelude::*;
use cerbo_ui::AreaCx;
use gtk::{gdk, glib};

/// Close the dialog named `name` when the person presses outside of `content`,
/// as they are used to. `AdwDialog` does it for a bottom sheet only.
pub fn close_on_press_outside(cx: &AreaCx, name: &'static str, dialog: &adw::Dialog, content: &gtk::Widget) {
    let press = gtk::GestureClick::builder().button(0).propagation_phase(gtk::PropagationPhase::Capture).build();
    let (dialogs, content) = (cx.dialogs.clone(), content.downgrade());
    press.connect_pressed(move |press, _, x, y| {
        // The dialog covers the window; `content` is what one sees of it.
        let (Some(dialog), Some(content)) = (press.widget(), content.upgrade()) else { return };
        // A menu of the dialog lies on a surface of its own.
        let here = press.last_event(press.current_sequence().as_ref()).and_then(|e| e.surface());
        if here != dialog.native().and_then(|n| n.surface()) {
            return;
        }
        let inside = content.compute_bounds(&dialog).is_some_and(|b| b.contains_point(&point(x, y)));
        if !inside {
            press.set_state(gtk::EventSequenceState::Claimed);
            dialogs.close(name);
        }
    });
    dialog.add_controller(press);
}

fn point(x: f64, y: f64) -> gtk::graphene::Point {
    gtk::graphene::Point::new(x as f32, y as f32)
}

/// The name of a widget for assistive technology. (The bindings do not know
/// that libadwaita's and GtkSourceView's widgets are accessible.)
pub fn name_it(widget: &impl IsA<gtk::Widget>, name: &str) {
    widget.upcast_ref::<gtk::Widget>().update_property(&[gtk::accessible::Property::Label(name)]);
}

/// Whether the key is Enter, on any keyboard block.
pub fn is_enter(key: gdk::Key) -> bool {
    matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter)
}

/// A caption such as `Ctrl+Enter to run`; `keys` as GTK writes them.
pub fn key_hint(keys: &str, does: &str) -> gtk::Box {
    let hint = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    hint.append(&adw::ShortcutLabel::new(keys));
    hint.append(&gtk::Label::builder().label(does).css_classes(["caption", "dimmed"]).build());
    hint
}

/// Text for a property that is read as markup.
pub fn escape(text: &str) -> glib::GString {
    glib::markup_escape_text(text)
}
