//! Questions and messages to the person.

use rune::{Key, KeyEvent, Tx};

use crate::{Act, Event, Shell};

/// How long a message that needs no answer stays, in seconds.
const TOAST_TIME: f64 = 6.0;

/// The keys of the two answers of the question before quitting.
const NO: &str = "quit-no";
const YES: &str = "quit-yes";

/// The key of the element with the messages, which the kit gives it.
const TOASTS: &str = "toast-region";

/// A question with one way forward and "Cancel".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Confirm {
    pub title: String,
    pub text: String,
    /// The button that goes on, such as "Move to trash".
    pub yes: String,
    /// The button is red.
    pub danger: bool,
}

pub(crate) type Then = Box<dyn FnOnce(&mut Shell, &mut Tx)>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToastKind {
    /// Goes away by itself.
    #[default]
    Info,
    /// Stays until closed, like an error.
    Warning,
    Error,
}

#[derive(Debug, Clone, Default)]
pub struct Toast {
    pub kind: ToastKind,
    pub title: String,
    pub detail: String,
    /// The label of a button and what it does; it also closes the toast.
    pub action: Option<(String, Act)>,
}

pub(crate) struct Shown {
    pub id: u64,
    pub toast: Toast,
    /// When it goes away, on the window's clock.
    pub until: Option<f64>,
}

#[derive(Default)]
pub(crate) struct Talk {
    pub confirm: Option<(Confirm, Then)>,
    /// The question before quitting is on screen.
    pub quitting: bool,
    /// The way forward is selected in the question, not "Cancel".
    pub yes: bool,
    pub toasts: Vec<Shown>,
    /// The details of the message whose button was pressed last.
    pub pressed: String,
    /// What had the focus before a press on a message took it.
    focus_before: Option<String>,
    /// The person closed a message, so the focus goes back there.
    give_focus_back: bool,
    /// Dialogs of features, and those of them that block every shortcut.
    pub modals: usize,
    pub blocking: usize,
    next_id: u64,
}

impl Shell {
    /// Ask `ask`, and run `yes` if the person agrees.
    pub fn confirm(&mut self, ask: Confirm, yes: impl FnOnce(&mut Shell, &mut Tx) + 'static) {
        self.talk.yes = false;
        self.talk.confirm = Some((ask, Box::new(yes)));
    }

    pub fn toast(&mut self, toast: Toast) {
        // Told again, a message moves to the end instead of standing there twice.
        let words = |t: &Toast| (t.kind, t.title.clone(), t.detail.clone());
        let new = words(&toast);
        let toasts = &mut self.talk.toasts;
        // One with a button may be about something else all the same.
        toasts.retain(|t| t.toast.action.is_some() || words(&t.toast) != new);
        self.talk.next_id += 1;
        let until = (toast.kind == ToastKind::Info).then_some(self.clock + TOAST_TIME);
        self.talk.toasts.push(Shown {
            id: self.talk.next_id,
            toast,
            until,
        });
    }

    /// Tell that `what` failed: "Could not rename the page".
    pub fn fail(&mut self, what: &str, error: impl std::fmt::Display) {
        self.toast(Toast {
            kind: ToastKind::Error,
            title: what.to_owned(),
            detail: error.to_string(),
            action: None,
        });
    }

    /// A feature opened (true) or closed (false) a dialog of its own. While one
    /// is open, only shortcuts marked `over_dialogs` run.
    pub fn modal(&mut self, open: bool) {
        count(&mut self.talk.modals, open);
    }

    /// Like [`Shell::modal`], for a dialog that must be answered first: no
    /// shortcut runs at all.
    pub fn blocking_modal(&mut self, open: bool) {
        count(&mut self.talk.blocking, open);
        if self.talk.blocking == 0 {
            // It may have been about the end of the app.
            self.stay();
        }
    }

    pub fn dialog_open(&self) -> bool {
        self.talk.modals > 0 || self.talk.blocking > 0 || self.is_asking()
    }

    /// Only one dialog is open at a time: call this before opening one.
    pub fn close_dialogs(&mut self, tx: &mut Tx) {
        self.talk.confirm = None;
        self.talk.quitting = false;
        self.window.menu = None;
        self.emit(Event::CloseDialogs, tx);
    }

    /// Ask whether to quit, whatever there is to say about it.
    pub fn ask_quit(&mut self, tx: &mut Tx) {
        self.close_dialogs(tx);
        self.talk.yes = false;
        self.talk.quitting = true;
        if self.quit_checks().next().is_some() {
            // The focus marks the answer then, see `answer_key`.
            tx.focus_when_shown(NO, true);
        }
    }

    pub(crate) fn is_asking(&self) -> bool {
        self.talk.confirm.is_some() || self.talk.quitting
    }

    pub(crate) fn answer(&mut self, yes: bool, tx: &mut Tx) {
        let asked = self.talk.confirm.take();
        let quitting = asked.is_none() && std::mem::take(&mut self.talk.quitting);
        if !yes {
            self.stay();
        } else if let Some((_, then)) = asked {
            then(self, tx);
        } else if quitting {
            self.leave(self.services().quit, tx);
        }
    }

    /// The keyboard of a question. Everything else is swallowed, so nothing
    /// happens behind it.
    pub(crate) fn answer_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        // What features show before quitting may have buttons of its own to
        // reach, so the focus says which one it is. The arrows still go from one
        // answer to the other.
        if self.talk.quitting && self.quit_checks().next().is_some() {
            let arrow = matches!(ev.key, Key::Left | Key::Right | Key::Up | Key::Down);
            let other = match tx.focused() {
                Some(NO) => YES,
                Some(YES) | None => NO,
                Some(_) => return false,
            };
            if arrow {
                tx.focus(other, true);
            }
            return arrow;
        }
        match ev.key {
            Key::Escape => self.answer(false, tx),
            Key::Enter => self.answer(self.talk.yes, tx),
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Tab => {
                self.talk.yes = !self.talk.yes;
            }
            _ => {}
        }
        true
    }

    pub(crate) fn close_toast(&mut self, id: u64) {
        self.talk.toasts.retain(|t| t.id != id);
        self.talk.give_focus_back = true;
        // For what `tick_toasts` does then.
        self.backend.wake();
    }

    /// The button of a message was pressed: it closes, and `run` may put the
    /// focus somewhere of its own.
    pub(crate) fn act_on_toast(&mut self, id: u64, run: Act, tx: &mut Tx) {
        let toasts = &mut self.talk.toasts;
        if let Some(i) = toasts.iter().position(|t| t.id == id) {
            self.talk.pressed = toasts.remove(i).toast.detail;
        }
        run(self, tx);
        if let Some(key) = self.talk.focus_before.take() {
            tx.return_focus(key, tx.by_keys());
        }
    }

    /// Give the focus back after a message was closed; until then remember
    /// where it is. True when it goes back.
    fn tick_focus(&mut self, tx: &mut Tx) -> bool {
        if std::mem::take(&mut self.talk.give_focus_back) {
            // Rune would choose the nearest button instead.
            match self.talk.focus_before.clone() {
                Some(key) => tx.focus(key, tx.focus_visible()),
                None => tx.blur(),
            }
            return true;
        }
        if self.talk.toasts.is_empty() {
            self.talk.focus_before = None;
        } else if !tx.focus_within(TOASTS) {
            // An element without a key reads as `#3`, which nobody can go back to.
            let key = tx.focused().filter(|key| !key.starts_with('#'));
            self.talk.focus_before = key.map(str::to_owned);
        }
        false
    }

    /// Drop the toasts whose time is over. True when something changed.
    pub(crate) fn tick_toasts(&mut self, tx: &mut Tx) -> bool {
        let given = self.tick_focus(tx);
        let before = self.talk.toasts.len();
        let clock = self.clock;
        self.talk
            .toasts
            .retain(|t| t.until.is_none_or(|until| clock < until));
        for until in self.talk.toasts.iter().filter_map(|t| t.until) {
            tx.wake_at(until);
        }
        given || self.talk.toasts.len() != before
    }
}

fn count(open: &mut usize, more: bool) {
    *open = if more {
        *open + 1
    } else {
        open.saturating_sub(1)
    };
}
