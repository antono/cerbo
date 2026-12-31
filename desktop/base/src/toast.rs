use crate::{AppMsg, AreaCx};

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
        if self.text.chars().count() > 50 {
            let label = gtk::Label::builder().label(&self.text).wrap(true).lines(8).max_width_chars(34).xalign(0.0).build();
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
