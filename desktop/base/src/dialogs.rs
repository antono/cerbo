use crate::bus::{EventBus, News};
use crate::state::Change;
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// What the app's hotkeys do while a dialog is open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Hotkeys {
    /// Those marked for it still work (`actions::OverDialogs`).
    #[default]
    Marked,
    /// None: a question, or work that must be answered first.
    Blocked,
}

struct Open {
    name: String,
    dialog: adw::Dialog,
    hotkeys: Hotkeys,
}

/// Shows every `AdwDialog` of the app, so that hotkeys know what is open.
/// libadwaita does the rest: focus, Esc, stacking, the bottom sheet in a
/// narrow window.
#[derive(Clone)]
// hig: a list of AdwDialogs
pub struct Dialogs {
    window: glib::WeakRef<gtk::Window>,
    /// The front one last.
    open: Rc<RefCell<Vec<Open>>>,
    /// [`Self::set_covered`].
    covered: Rc<Cell<bool>>,
    events: EventBus,
    keys: Rc<RefCell<Option<MakeKeys>>>,
}

type MakeKeys = Box<dyn Fn() -> gtk::EventControllerKey>;

impl Dialogs {
    pub fn new(window: &impl IsA<gtk::Window>, events: EventBus) -> Self {
        let window = window.clone().upcast::<gtk::Window>();
        let me = Self {
            window: window.downgrade(),
            open: Rc::default(),
            covered: Rc::default(),
            events,
            keys: Rc::default(),
        };
        let dialogs = me.clone();
        window.connect_focus_widget_notify(move |window| {
            if gtk::prelude::GtkWindowExt::focus(window).is_none() && !dialogs.open.borrow().is_empty() {
                dialogs.focus_soon();
            }
        });
        me
    }

    /// A dialog without the focus does not hear Esc. It loses it when the
    /// widget that had it, or was to get it back from another dialog, is gone.
    fn focus_soon(&self) {
        let me = self.clone();
        // libadwaita and the areas move the focus themselves first.
        glib::timeout_add_local_once(Duration::from_millis(100), move || {
            let lost = me.window.upgrade().is_some_and(|w| gtk::prelude::GtkWindowExt::focus(&w).is_none());
            let front = me.open.borrow().last().map(|o| o.dialog.clone());
            if let Some(front) = front.filter(|d| lost && d.is_mapped()) {
                front.child_focus(gtk::DirectionType::TabForward);
            }
        });
    }

    /// Give every dialog a controller for the hotkeys: libadwaita keeps the
    /// events of a dialog from the window (`limit-events`).
    pub(crate) fn set_keys(&self, make: impl Fn() -> gtk::EventControllerKey + 'static) {
        self.keys.replace(Some(Box::new(make)));
    }

    /// Show a dialog, over the ones that are open. `name` becomes its widget
    /// name: `commit-dialog`.
    pub fn present(&self, name: &str, dialog: &impl IsA<adw::Dialog>) {
        self.present_with(name, dialog, Hotkeys::Marked);
    }

    /// [`Self::present`] for a dialog the hotkeys must not close.
    pub fn present_blocking(&self, name: &str, dialog: &impl IsA<adw::Dialog>) {
        self.present_with(name, dialog, Hotkeys::Blocked);
    }

    fn present_with(&self, name: &str, dialog: &impl IsA<adw::Dialog>, hotkeys: Hotkeys) {
        let dialog = dialog.clone().upcast::<adw::Dialog>();
        dialog.set_widget_name(name);
        if let Some(make) = &*self.keys.borrow() {
            dialog.add_controller(make());
        }
        let me = self.clone();
        dialog.connect_closed(move |d| me.forget(d));
        self.open.borrow_mut().push(Open { name: name.into(), dialog: dialog.clone(), hotkeys });
        dialog.present(self.window.upgrade().as_ref());
        self.events.publish(News::State(Change::Dialogs));
    }

    fn forget(&self, dialog: &adw::Dialog) {
        let mut open = self.open.borrow_mut();
        let before = open.len();
        open.retain(|o| o.dialog != *dialog);
        let changed = open.len() != before;
        drop(open);
        if changed {
            self.events.publish(News::State(Change::Dialogs));
        }
    }

    /// Something of [`crate::Slot::Cover`] lies over the whole window: like a
    /// question, it keeps every hotkey away.
    pub fn set_covered(&self, covered: bool) {
        if self.covered.replace(covered) != covered {
            self.events.publish(News::State(Change::Dialogs));
        }
    }

    pub fn is_open(&self) -> bool {
        self.covered.get() || !self.open.borrow().is_empty()
    }

    /// Whether the front dialog keeps every hotkey away.
    pub fn is_blocking(&self) -> bool {
        self.covered.get() || self.open.borrow().last().is_some_and(|o| o.hotkeys == Hotkeys::Blocked)
    }

    /// The name of the dialog in front.
    pub fn front(&self) -> Option<String> {
        self.open.borrow().last().map(|o| o.name.clone())
    }

    /// Close the dialog of this name, wherever it is; `false` when it is not
    /// open or does not let itself be closed. A toggle is
    /// `if !cx.dialogs.close("x-dialog") { cx.dialogs.present(...) }`.
    pub fn close(&self, name: &str) -> bool {
        let dialog = self.open.borrow().iter().find(|o| o.name == name).map(|o| o.dialog.clone());
        dialog.is_some_and(|d| self.close_one(&d))
    }

    /// Close every dialog, the front one first; `false` as soon as one stays.
    pub fn close_all(&self) -> bool {
        loop {
            let Some(front) = self.open.borrow().last().map(|o| o.dialog.clone()) else { return true };
            if !self.close_one(&front) {
                return false;
            }
        }
    }

    fn close_one(&self, dialog: &adw::Dialog) -> bool {
        // With `can-close` off this emits `close-attempt` and answers false.
        let closed = dialog.close();
        if closed {
            // `closed` may come only after the animation.
            self.forget(dialog);
        }
        closed
    }

    /// Ask and wait for the answer; closing the dialog means no.
    ///
    /// ```ignore
    /// let q = Question::new("remove-vault", "Remove Vault From List?", "Remove").destructive().body("…");
    /// relm4::spawn_local(async move { if cx.dialogs.ask(q).await { input.emit(Msg::Remove) } });
    /// ```
    pub async fn ask(&self, question: Question) -> bool {
        self.choose(question).await == Question::CONFIRM
    }

    /// [`Self::ask`] with the id of the response: of the confirming button, of
    /// one added with [`Question::or`], or [`Question::CANCEL`].
    pub async fn choose(&self, question: Question) -> String {
        let (tx, rx) = relm4::tokio::sync::oneshot::channel();
        let dialog = question.build();
        let tx = RefCell::new(Some(tx));
        dialog.connect_response(None, move |_, response| {
            if let Some(tx) = tx.take() {
                let _ = tx.send(response.to_string());
            }
        });
        self.present_blocking(&format!("{}-dialog", question.name), &dialog);
        // Dropped without a response only with the window.
        rx.await.unwrap_or_else(|_| Question::CANCEL.into())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Suggested,
    /// Something is lost for good.
    Destructive,
}

/// An `AdwAlertDialog` with Cancel and one button that does it. Ask only what
/// cannot be undone; otherwise do it and offer Undo in a [`crate::Toast`].
pub struct Question {
    /// The dialog's widget name is `<name>-dialog`.
    pub name: &'static str,
    /// In Header Capitalization.
    pub heading: String,
    pub body: String,
    /// A verb: "Discard", never "OK".
    pub confirm: String,
    pub tone: Tone,
    others: Vec<(&'static str, String)>,
    extra: Option<gtk::Widget>,
}

impl Question {
    pub const CONFIRM: &'static str = "confirm";
    pub const CANCEL: &'static str = "cancel";

    pub fn new(name: &'static str, heading: impl Into<String>, confirm: impl Into<String>) -> Self {
        Self {
            name,
            heading: heading.into(),
            body: String::new(),
            confirm: confirm.into(),
            tone: Tone::Suggested,
            others: Vec::new(),
            extra: None,
        }
    }

    pub fn body(mut self, text: impl Into<String>) -> Self {
        self.body = text.into();
        self
    }

    pub fn destructive(mut self) -> Self {
        self.tone = Tone::Destructive;
        self
    }

    /// One more way out, between Cancel and the confirming button.
    pub fn or(mut self, id: &'static str, label: impl Into<String>) -> Self {
        self.others.push((id, label.into()));
        self
    }

    /// A widget under the text: a list, an entry.
    pub fn extra(mut self, child: &impl IsA<gtk::Widget>) -> Self {
        self.extra = Some(child.clone().upcast());
        self
    }

    fn build(&self) -> adw::AlertDialog {
        // hig: `choose` presents it.
        let dialog = adw::AlertDialog::new(Some(&self.heading), Some(&self.body));
        dialog.add_response(Self::CANCEL, "_Cancel");
        for (id, label) in &self.others {
            dialog.add_response(id, label);
        }
        dialog.add_response(Self::CONFIRM, &self.confirm);
        dialog.set_response_appearance(
            Self::CONFIRM,
            match self.tone {
                Tone::Suggested => adw::ResponseAppearance::Suggested,
                Tone::Destructive => adw::ResponseAppearance::Destructive,
            },
        );
        dialog.set_close_response(Self::CANCEL);
        // Enter must not destroy anything.
        dialog.set_default_response(Some(match self.tone {
            Tone::Suggested => Self::CONFIRM,
            Tone::Destructive => Self::CANCEL,
        }));
        dialog.set_extra_child(self.extra.as_ref());
        dialog
    }
}
