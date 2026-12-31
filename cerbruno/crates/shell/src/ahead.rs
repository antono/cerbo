//! Typing ahead: what the person types while the object they asked for is still
//! being made or read belongs to that object, not to the one on the screen.

use std::collections::VecDeque;
use std::sync::Arc;

use cerbo_core::object;
use cerbruno_backend::{Lane, Saved, VaultSession, no_panic};
use rune::{Ime, Key, KeyEvent, Mods, Tx};

use crate::shell::Step;
use crate::{Doc, How, Mode, Shell, Target, Toast, ToastKind, header};

/// The text of a page, in the feature `write`.
const PAGE_FIELD: &str = "write-field";
/// How long an open object may take to show its field, and that field to take
/// the keys, in seconds.
const PATIENCE: f64 = 1.0;
/// How long to wait before looking again.
const AGAIN: f64 = 0.02;

/// The object that gets the keys.
struct Goal {
    uuid: String,
    /// It opens in this mode.
    mode: Mode,
    /// Everything is saved, so it is opening now. Another target that opens
    /// from then on was asked for later.
    opening: bool,
}

#[derive(Default)]
pub(crate) struct Ahead {
    /// Every [`TypingHold`] has a copy.
    making: Arc<()>,
    to: Option<Goal>,
    /// The object is open: until when its field may take what it does next.
    until: Option<f64>,
    /// The field that had the focus before has given it up.
    let_go: bool,
    keys: Vec<KeyEvent>,
    /// On their way to the field. What is typed meanwhile comes after them.
    sent: VecDeque<KeyEvent>,
    /// What no object could take while the app was leaving: the person is asked
    /// about it before the end.
    lost: Option<String>,
}

impl Ahead {
    fn is_waiting(&self) -> bool {
        let writes = self.to.as_ref().is_some_and(|to| to.mode == Mode::Write);
        writes || !self.sent.is_empty() || self.is_making()
    }

    fn is_making(&self) -> bool {
        Arc::strong_count(&self.making) > 1
    }

    /// The keys that did not reach a field yet, in order. They are gone here.
    fn take_keys(&mut self) -> Vec<KeyEvent> {
        let mut keys = Vec::from(std::mem::take(&mut self.sent));
        keys.append(&mut self.keys);
        keys
    }
}

/// An object is being made, see [`Shell::hold_typing`].
#[must_use = "typing goes into the open page again once this is dropped"]
pub struct TypingHold {
    _making: Arc<()>,
}

/// What the keys would have written.
fn written(keys: &[KeyEvent]) -> String {
    let mut text = String::new();
    for ev in keys {
        match &ev.key {
            Key::Text(typed) => text.push_str(typed),
            Key::Enter => text.push('\n'),
            Key::Backspace => {
                text.pop();
            }
            _ => {}
        }
    }
    text
}

/// Write `text` into the new object `uuid`, which was never shown: a page gets
/// it below its heading, another object as its title.
fn write_into(vault: &VaultSession, uuid: &str, text: &str) -> Result<(), String> {
    let Ok(old) = vault.read(uuid) else {
        let title = header::one_line(text);
        return object::object_rename(&vault.ctx_for(uuid), uuid, &title);
    };
    let mut doc = Doc::new(uuid.to_owned(), old.clone(), None);
    doc.leave_heading();
    let (before, after) = old.split_at(doc.edit().range().0);
    let line = if before.is_empty() || before.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    match vault.save(uuid, &format!("{before}{line}{text}{after}"), &old)? {
        Saved::Yes => Ok(()),
        Saved::ChangedElsewhere => Err("The page changed elsewhere.".to_owned()),
    }
}

impl Shell {
    /// Open `target` in `mode`, once everything is saved. The mode changes only
    /// when the target is open. In Write mode, what the person types until then
    /// goes into the target.
    pub fn open_in(&mut self, target: Target, how: How, mode: Mode, tx: &mut Tx) {
        self.let_field_go(tx);
        self.ahead.to = target.uuid().map(|uuid| Goal {
            uuid: uuid.to_owned(),
            mode,
            opening: false,
        });
        let then = move |s: &mut Shell, tx: &mut Tx| {
            match s.goal(&target) {
                Some(to) => to.opening = true,
                // Something else was asked for meanwhile.
                None if target.uuid().is_some() => return,
                None => {}
            }
            s.go(target, how, tx);
        };
        self.after_flush_step(Step::for_typing(then), tx);
    }

    /// The person asked for a new object, and what they type from now on belongs
    /// to it. Call this before the job that makes it, keep the hold in the
    /// answer of the job, and open the object there with [`Shell::open_in`].
    pub fn hold_typing(&mut self, tx: &mut Tx) -> TypingHold {
        self.let_field_go(tx);
        TypingHold {
            _making: self.ahead.making.clone(),
        }
    }

    /// Whether a new object is still being made or opened, so that what the
    /// person types waits for it. Who is asked for the same once more then can
    /// leave it at that one.
    pub fn awaits_new_object(&self) -> bool {
        self.ahead.until.is_none() && self.ahead.is_waiting()
    }

    /// Whether something was typed that is in no object yet.
    pub(crate) fn has_typed_ahead(&self) -> bool {
        !self.ahead.keys.is_empty() || !self.ahead.sent.is_empty()
    }

    /// The words that are in no object when the app is about to end.
    pub(crate) fn undelivered(&mut self) -> Option<String> {
        let ahead = &mut self.ahead;
        let lost = ahead.lost.take();
        let keys: Vec<_> = ahead.sent.iter().chain(&ahead.keys).cloned().collect();
        let text = lost.unwrap_or_default() + &written(&keys);
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    /// Take the focus from the page that is still open.
    fn let_field_go(&mut self, tx: &mut Tx) {
        if !self.ahead.is_waiting() {
            self.ahead.let_go = false;
            tx.blur();
        }
    }

    /// The field that has the focus goes away. Rune would give the focus to the
    /// nearest button then, where the keys of the actions do not work.
    pub(crate) fn field_goes(&self, tx: &mut Tx) {
        if !self.ahead.is_waiting() {
            tx.blur();
        }
    }

    /// The page is shown for reading from now on.
    pub(crate) fn page_field_goes(&self, tx: &mut Tx) {
        if tx.focused() == Some(PAGE_FIELD) {
            self.field_goes(tx);
        }
    }

    /// Whether `target` is the one that waits for the keys.
    pub(crate) fn is_goal(&mut self, target: &Target) -> bool {
        self.goal(target).is_some()
    }

    fn goal(&mut self, target: &Target) -> Option<&mut Goal> {
        let to = self.ahead.to.as_mut();
        to.filter(|to| target.uuid() == Some(&to.uuid))
    }

    /// The caret of a new page starts below the heading, where the keys belong.
    pub(crate) fn place_caret(&mut self, target: &Target, doc: &mut Doc) {
        let writes = |to: &mut Goal| to.mode == Mode::Write;
        if self.goal(target).is_some_and(writes) {
            doc.leave_heading();
        }
    }

    /// The mode `target` opens in.
    pub(crate) fn mode_of(&mut self, target: &Target) -> Mode {
        let mode = self.goal(target).map(|to| to.mode);
        mode.unwrap_or(self.mode())
    }

    /// `target` is next. The object that waits for the keys may be another one.
    pub(crate) fn typing_is_for(&mut self, target: &Target) {
        let opening = self.ahead.to.as_ref().is_some_and(|to| to.opening);
        if opening && self.goal(target).is_none() {
            self.end_typing_ahead();
        }
    }

    /// `target` is open: its field gets the keys in [`Shell::tick_ahead`].
    pub(crate) fn typing_can_go_on(&mut self, target: &Target) {
        match self.goal(target).map(|to| to.mode) {
            Some(Mode::Write) => self.ahead.until = Some(self.clock + PATIENCE),
            Some(Mode::Read) => self.ahead.to = None,
            None => {}
        }
    }

    /// Nothing opens that could take the keys. The person learns what they were.
    pub(crate) fn end_typing_ahead(&mut self) {
        (self.ahead.to, self.ahead.until) = (None, None);
        let detail = written(&self.ahead.take_keys()).trim().to_owned();
        if detail.is_empty() {
            return;
        }
        if self.is_leaving() {
            // Nobody would see the message before the end.
            self.ahead.lost = Some(detail.clone());
        }
        self.toast(Toast {
            kind: ToastKind::Warning,
            title: "What you typed is in no page".into(),
            detail,
            action: Some(("Copy".to_owned(), |s, tx| {
                tx.copy(s.talk.pressed.clone());
            })),
        });
    }

    /// Put what was typed into the open object without its field, because the
    /// person is somewhere else or the app ends.
    fn put_typed_in(&mut self, tx: &mut Tx) {
        (self.ahead.to, self.ahead.until) = (None, None);
        let text = written(&self.ahead.take_keys());
        if self.title_edit.is_some() {
            return self.end_title_with(&text);
        }
        let Some(doc) = self.doc.as_ref().filter(|_| !text.is_empty()) else {
            return;
        };
        let (from, to) = doc.edit().range();
        self.doc_replace(from..to, &text, tx);
        if let Some(edit) = self.doc_edit() {
            edit.set_caret(from + text.len());
        }
    }

    /// The app ends without another frame: write what was typed into the new
    /// object. True while that one is still being made.
    pub(crate) fn last_keys(&mut self, tx: &mut Tx) -> bool {
        if !self.has_typed_ahead() {
            return false;
        }
        if self.ahead.until.is_some() && self.field_for_keys().is_some() {
            self.put_typed_in(tx);
            return false;
        }
        let Some(to) = self.ahead.to.take() else {
            return self.ahead.is_making();
        };
        let text = written(&self.ahead.take_keys());
        self.spawn_vault(
            Lane::Files,
            move |_, vault| {
                if let Err(e) = no_panic(|| write_into(vault, &to.uuid, &text)) {
                    // Nobody can see a message any more.
                    eprintln!("cerbruno: the last words for a new object are lost: {e}");
                }
            },
            |_, (), _| {},
        );
        false
    }

    /// Whether `ev`, which belongs to no action, was kept for the new object.
    pub(crate) fn keep_key(&mut self, ev: &KeyEvent, tx: &Tx) -> bool {
        if self.ahead.sent.front() == Some(ev) {
            self.ahead.sent.pop_front();
            return false;
        }
        if !self.ahead.is_waiting() || self.dialog_open() || ev.key == Key::Escape {
            return false;
        }
        let field = self.ahead.until.and_then(|_| self.field_for_keys());
        if self.is_elsewhere(field.unwrap_or(PAGE_FIELD), tx) {
            return false;
        }
        self.ahead.keys.push(ev.clone());
        true
    }

    /// An input method wrote something while no field has the focus.
    pub(crate) fn keep_ime(&mut self, ime: &Ime, tx: &mut Tx) -> bool {
        match ime {
            Ime::Commit(text) if !text.is_empty() => {
                let ev = KeyEvent {
                    key: Key::Text(text.clone()),
                    mods: Mods::NONE,
                };
                self.keep_key(&ev, tx)
            }
            _ => false,
        }
    }

    /// Whether the person went on in another field than `field` meanwhile, such
    /// as the chat.
    fn is_elsewhere(&self, field: &str, tx: &Tx) -> bool {
        self.ahead.let_go && tx.text_focused() && tx.focused() != Some(field)
    }

    /// Whether the title of the open object, which is new, must not take the
    /// focus.
    pub(crate) fn title_stays_behind(&self, tx: &Tx) -> bool {
        self.ahead.to.is_some() && self.is_elsewhere(header::FIELD, tx)
    }

    /// The field of the open target that takes the keys.
    fn field_for_keys(&self) -> Option<&'static str> {
        if self.title_edit.is_some() {
            Some(header::FIELD)
        } else {
            let writes = self.doc.is_some() && self.mode() == Mode::Write;
            writes.then_some(PAGE_FIELD)
        }
    }

    /// Give the keys to the new object as soon as it can take them. True when
    /// that changed something.
    pub(crate) fn tick_ahead(&mut self, tx: &mut Tx) -> bool {
        if !self.ahead.is_waiting() {
            // Whoever made the object gave up.
            let left = !self.ahead.keys.is_empty();
            if left {
                self.end_typing_ahead();
            }
            return left;
        }
        let Some(until) = self.ahead.until else {
            if !tx.text_focused() {
                self.ahead.let_go = true;
            } else if !self.ahead.let_go || tx.focused() == Some(PAGE_FIELD) {
                tx.blur();
            }
            return false;
        };
        if self.dialog_open() {
            self.ahead.until = Some(self.clock + PATIENCE);
            return false;
        }
        tx.wake_at(self.clock + AGAIN);
        let field = self.field_for_keys().filter(|_| self.clock < until);
        let Some(field) = field else {
            self.end_typing_ahead();
            return true;
        };
        if !self.ahead.sent.is_empty() {
            return false;
        }
        if self.is_elsewhere(field, tx) {
            self.put_typed_in(tx);
            // Who shows the object may have asked for the focus already.
            if let Some(key) = tx.focused().map(str::to_owned) {
                tx.focus(key, tx.focus_visible());
            }
            return true;
        }
        let nothing = self.ahead.keys.is_empty();
        if tx.focused() != Some(field) {
            // Rune forgets such a request when a key is pressed.
            tx.focus_when_shown(field, false);
        } else if nothing {
            (self.ahead.to, self.ahead.until) = (None, None);
        } else {
            self.ahead.until = Some(self.clock + PATIENCE);
            self.ahead.sent = std::mem::take(&mut self.ahead.keys).into();
            for ev in &self.ahead.sent {
                tx.send_key(ev.clone());
            }
        }
        false
    }
}
