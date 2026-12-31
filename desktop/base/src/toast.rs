use crate::{AppMsg, AreaCx};
use adw::prelude::*;

/// About what one line of an `AdwToast` holds.
const LINE: usize = 50;

/// How long a message with a Details button stays, in seconds.
const TIME_TO_REACH: u32 = 10;

/// A short message at the bottom of the window. The shell shows it as an
/// `AdwToast`; there is no other way to show one.
#[derive(Debug, Clone, PartialEq)]
// hig: becomes an AdwToast
pub struct Toast {
    pub text: String,
    /// One button and what it does: `("Undo", AppMsg::RestoreObject { .. })`.
    pub button: Option<(String, Box<AppMsg>)>,
    /// Stays until the person closes it: an error they must not miss.
    pub stays: bool,
}

impl Toast {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), button: None, stays: false }
    }

    pub fn button(mut self, label: impl Into<String>, does: AppMsg) -> Self {
        self.button = Some((label.into(), Box::new(does)));
        self
    }

    /// The HIG's way to delete: do it, say so, offer to undo it.
    pub fn undo(self, does: AppMsg) -> Self {
        self.button("Undo", does)
    }

    pub fn stays(mut self) -> Self {
        self.stays = true;
        self
    }

    /// For the shell, which has the `AdwToastOverlay`.
    pub fn into_widget(self, cx: &AreaCx) -> adw::Toast {
        let shown = adw::Toast::builder().title(&self.text).use_markup(false).build();
        // An AdwToast cuts its title at one line; a reason must be readable.
        let long = self.text.chars().count() > LINE;
        if long && self.button.is_none() {
            shown.set_button_label(Some("Details"));
            shown.set_timeout(TIME_TO_REACH);
            let (cx, text) = (cx.clone(), self.text.clone());
            shown.connect_button_clicked(move |_| details(&cx, &text));
        } else if long {
            let label =
                gtk::Label::builder().label(&self.text).wrap(true).lines(2).max_width_chars(34).xalign(0.0).build();
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            shown.set_custom_title(Some(&label));
        }
        if self.stays {
            shown.set_timeout(0);
        }
        if let Some((label, does)) = self.button {
            shown.set_button_label(Some(&label));
            let cx = cx.clone();
            shown.connect_button_clicked(move |_| cx.send((*does).clone()));
        }
        shown
    }
}

/// "Could not add the vault: the folder ..." as a heading and a sentence.
fn parts(text: &str) -> (&str, String) {
    let (heading, rest) = text.split_once(": ").filter(|(h, _)| h.chars().count() <= LINE).unwrap_or(("Message", text));
    let mut chars = rest.chars();
    let body = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
    (heading, body)
}

/// The whole of a message that one line does not hold.
fn details(cx: &AreaCx, text: &str) {
    let (heading, body) = parts(text);
    // hig: shown with `cx.dialogs`; there is nothing to ask, so no Question.
    let dialog = adw::AlertDialog::new(Some(heading), Some(&body));
    dialog.add_response("close", "_Close");
    dialog.set_close_response("close");
    dialog.set_default_response(Some("close"));
    cx.dialogs.present_blocking("message-dialog", &dialog);
}

impl From<String> for Toast {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

impl From<&str> for Toast {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

/// A message of the desktop, for someone who is not looking at the window. The
/// app sends it as a `GNotification`; one with the same `id` replaces it.
#[derive(Debug, Clone, PartialEq)]
pub struct Notification {
    pub id: String,
    pub title: String,
    pub body: String,
    /// Sent when the person clicks it, after the window was raised.
    pub clicked: Box<AppMsg>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_message_has_a_heading_and_its_reason() {
        assert_eq!(
            parts("Could not add the vault: the folder is gone"),
            ("Could not add the vault", "The folder is gone".into())
        );
        let no_reason = "The link points to a vault that is not registered here (137).";
        assert_eq!(parts(no_reason), ("Message", no_reason.into()));
        let late = "Not everything is saved. The page of the year before could not be written: no space";
        assert_eq!(parts(late), ("Message", late.into()));
    }
}
