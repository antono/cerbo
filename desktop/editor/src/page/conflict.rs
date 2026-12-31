//! Another program changed the page while it has unsaved edits: which text
//! stays?

use adw::prelude::*;
use cerbo_ui::AreaCx;
use cerbo_ui::widgets::{DiffView, word_diff};
use gtk::{gdk, glib};
use std::rc::Rc;

pub const NAME: &str = "external-change-dialog";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Diff,
    Load,
    Overwrite,
    /// Both texts stay as they are; the draft is not saved.
    Later,
}

fn dialog(responses: &[(&str, &str)], answer: impl Fn(Choice) + 'static) -> adw::AlertDialog {
    // hig: `ask` and `compare` present it.
    let dialog = adw::AlertDialog::new(
        Some("External Changes Detected"),
        Some(
            "This page changed on disk. Load the updated version or overwrite it with your current draft. \
             Until you choose, the draft is not saved.",
        ),
    );
    dialog.add_response("cancel", "_Cancel");
    responses.iter().for_each(|(id, label)| dialog.add_response(id, label));
    dialog.set_response_appearance("overwrite", adw::ResponseAppearance::Destructive);
    // Either answer throws a text away, so closing gives none.
    dialog.set_close_response("cancel");
    dialog.connect_response(None, move |_, response| {
        answer(match response {
            "diff" => Choice::Diff,
            "load" => Choice::Load,
            "overwrite" => Choice::Overwrite,
            _ => Choice::Later,
        });
    });
    dialog
}

pub fn ask(cx: &AreaCx, answer: impl Fn(Choice) + 'static) {
    let answers = [("diff", "_Preview Diff"), ("load", "_Load Changes"), ("overwrite", "_Overwrite")];
    let dialog = dialog(&answers, answer);
    dialog.set_default_response(Some("diff"));
    let keys = gtk::EventControllerKey::new();
    let weak = dialog.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        let Some(dialog) = weak.upgrade() else { return glib::Propagation::Proceed };
        if key != gdk::Key::p || state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
            return glib::Propagation::Proceed;
        }
        dialog.set_close_response("diff");
        dialog.close();
        glib::Propagation::Stop
    });
    dialog.add_controller(keys);
    cx.dialogs.present_blocking(NAME, &dialog);
}

/// The same question with both texts to look at: the draft as the old one.
pub fn compare(cx: &AreaCx, draft: Rc<str>, disk: String, answer: impl Fn(Choice) + 'static) {
    let dialog = dialog(&[("load", "_Load Changes"), ("overwrite", "_Overwrite")], answer);
    let diff = DiffView::new("external-change-diff", "Your draft", "On disk", Some(3));
    let frame = gtk::ScrolledWindow::builder()
        .name("external-change-diff-scroll")
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(120)
        .max_content_height(420)
        .propagate_natural_height(true)
        .child(diff.widget())
        .build();
    dialog.set_extra_child(Some(&frame));
    dialog.set_content_width(720);
    let draft = draft.to_string();
    cx.ask_always(move |_| word_diff(&draft, &disk), move |runs| diff.show(runs));
    cx.dialogs.present_blocking(NAME, &dialog);
}
