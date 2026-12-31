use super::{KeyPlace, KeyPress};
use crate::{AreaCx, Mode};
use gtk::glib;
use gtk::prelude::*;

/// Handle every hotkey of the window and its dialogs, before the focused
/// widget sees the key. A key that means an action is taken even when that
/// action does not apply now. No GTK accelerators: they would miss the rules
/// on layouts, dialogs and text fields.
pub fn install_keys(cx: &AreaCx) {
    cx.window.add_controller(hotkeys(cx));
    // Both live as long as the app.
    let all = cx.clone();
    cx.dialogs.set_keys(move || hotkeys(&all));
}

fn hotkeys(cx: &AreaCx) -> gtk::EventControllerKey {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let cx = cx.clone();
    let win = cx.window.downgrade();
    keys.connect_key_pressed(move |_, key, keycode, state| {
        let Some(window) = win.upgrade() else { return glib::Propagation::Proceed };
        let press = KeyPress::new(key, keycode, state);
        let focus = gtk::prelude::GtkWindowExt::focus(&window);
        let own_letters = focus.as_ref().is_some_and(has_own_letters);
        let place = KeyPlace {
            dialog_open: cx.dialogs.is_open(),
            dialog_blocks: cx.dialogs.is_blocking(),
            in_input: focus.is_some_and(|w| takes_text(&w)),
            mode: if own_letters { Mode::Write } else { cx.state.read().mode },
        };
        match cx.actions.for_key(&press, place) {
            Some(action) => {
                cx.run_action(action.id);
                glib::Propagation::Stop
            }
            None => glib::Propagation::Proceed,
        }
    });
    keys
}

/// Whether the widget is in one with the class `own-letters`: a list whose rows
/// have plain letters as keys of their own, so those of the page must wait.
fn has_own_letters(widget: &gtk::Widget) -> bool {
    std::iter::successors(Some(widget.clone()), |w| w.parent()).any(|w| w.has_css_class("own-letters"))
}

/// Whether typing in this widget writes text.
fn takes_text(widget: &gtk::Widget) -> bool {
    match widget.downcast_ref::<gtk::TextView>() {
        Some(view) => view.is_editable(),
        None => widget.is::<gtk::Text>() || widget.is::<gtk::SpinButton>(),
    }
}
