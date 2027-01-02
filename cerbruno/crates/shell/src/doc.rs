//! The text of the open page: autosave, changes of other programs, undo.

use std::collections::VecDeque;
use std::ops::Range;

use cerbruno_backend::{Lane, Saved, VaultSession, no_panic};
use rune::{TextEdit, Tx};

use crate::{Event, Flush, Shell, Target};

/// How long typing pauses before the page is saved, in seconds.
const SAVE_AFTER: f64 = 0.6;
/// How many pages keep their undo history after they were left.
const UNDO_PAGES: usize = 8;
/// A time that has always come.
const NOW: f64 = f64::MIN;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocState {
    /// The file holds the text.
    Clean,
    Edited,
    Saving,
    /// Another program changed the page; the text here is not saved.
    ChangedOutside,
    Failed(String),
}

pub struct Doc {
    uuid: String,
    edit: TextEdit,
    /// The text known to be on disk.
    saved: String,
    state: DocState,
    /// When to save, on the window's clock.
    due: Option<f64>,
    revision: u64,
}

impl Doc {
    pub(crate) fn new(uuid: String, text: String, kept: Option<TextEdit>) -> Doc {
        let edit = kept.unwrap_or_else(|| {
            let mut edit = TextEdit::new(text.clone());
            edit.set_caret(0);
            edit
        });
        Doc {
            uuid,
            edit,
            saved: text,
            state: DocState::Clean,
            due: None,
            revision: 0,
        }
    }

    pub fn uuid(&self) -> &str {
        &self.uuid
    }

    pub fn text(&self) -> &str {
        &self.edit.text
    }

    pub fn edit(&self) -> &TextEdit {
        &self.edit
    }

    pub fn state(&self) -> &DocState {
        &self.state
    }

    /// Grows with every change of the text.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn has_problem(&self) -> bool {
        matches!(self.state, DocState::ChangedOutside | DocState::Failed(_))
    }

    /// Put the caret on the line after the first one, unless it is somewhere.
    pub(crate) fn leave_heading(&mut self) {
        if self.edit.range() == (0, 0) {
            let text = &self.edit.text;
            let end = text.find('\n').map_or(text.len(), |i| i + 1);
            self.edit.set_caret(end);
        }
    }

    fn is_edited(&self) -> bool {
        self.edit.text != self.saved
    }

    /// Take `text`, which another program wrote. The caret stays at its text.
    /// The undo history ends: an older step would put the old text over the
    /// work of that program.
    fn take(&mut self, text: String) {
        if self.edit.text != text {
            let (range, with) = difference(&self.edit.text, &text);
            let (from, to) = self.edit.range();
            self.edit.replace_text(text.clone());
            self.edit
                .set_selection(moved(from, &range, with), moved(to, &range, with));
            self.revision += 1;
        }
        self.saved = text;
        self.state = DocState::Clean;
        self.due = None;
    }
}

/// The part of `old` that differs in `new`, and how long it is there.
fn difference(old: &str, new: &str) -> (Range<usize>, usize) {
    fn same(a: impl Iterator<Item = u8>, b: impl Iterator<Item = u8>) -> usize {
        a.zip(b).take_while(|(a, b)| a == b).count()
    }
    let mut start = same(old.bytes(), new.bytes());
    while !old.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = old.len() - same(old[start..].bytes().rev(), new[start..].bytes().rev());
    while !old.is_char_boundary(end) {
        end += 1;
    }
    (start..end, new.len() - (old.len() - end) - start)
}

/// Where the place `at` is after `range` was replaced by `with` bytes.
fn moved(at: usize, range: &Range<usize>, with: usize) -> usize {
    match at {
        _ if at <= range.start => at,
        _ if at >= range.end => at - range.len() + with,
        _ => range.start + with,
    }
}

/// The undo histories of pages the person left, the last one at the back.
#[derive(Default)]
pub(crate) struct Undo(VecDeque<(String, TextEdit)>);

impl Undo {
    pub fn keep(&mut self, doc: Doc) {
        self.0.retain(|(uuid, _)| *uuid != doc.uuid);
        self.0.push_back((doc.uuid, doc.edit));
        if self.0.len() > UNDO_PAGES {
            self.0.pop_front();
        }
    }

    /// The history of the page, if it still leads to `text`.
    pub fn take(&mut self, uuid: &str, text: &str) -> Option<TextEdit> {
        let i = self.0.iter().position(|(id, _)| id == uuid)?;
        let (_, edit) = self.0.remove(i)?;
        (edit.text == text).then_some(edit)
    }
}

impl Shell {
    /// The open page; `None` when the target is not a page.
    pub fn doc(&self) -> Option<&Doc> {
        self.doc.as_ref()
    }

    /// The open page, if `target` is this page: for [`crate::Viewer::fits`].
    pub fn doc_for(&self, target: &Target) -> Option<&Doc> {
        self.doc
            .as_ref()
            .filter(|d| target.uuid() == Some(d.uuid()))
    }

    /// For `El::on_edit_opt`.
    pub fn doc_edit(&mut self) -> Option<&mut TextEdit> {
        self.doc.as_mut().map(|d| &mut d.edit)
    }

    /// For `El::on_input_change`.
    pub fn doc_typed(&mut self, tx: &mut Tx) {
        let due = tx.clock() + SAVE_AFTER;
        let Some(doc) = &mut self.doc else {
            return;
        };
        doc.revision += 1;
        // After a change of another program the person decides first.
        if doc.state != DocState::ChangedOutside {
            doc.due = Some(due);
            if doc.state != DocState::Saving {
                doc.state = DocState::Edited;
            }
            tx.wake_at(due);
        }
        self.emit(Event::DocChanged, tx);
    }

    /// A change that does not come from the keyboard: a task box, a picker, a
    /// table cell. The caret stays at its text.
    pub fn doc_replace(&mut self, range: Range<usize>, with: &str, tx: &mut Tx) {
        let Some(doc) = &mut self.doc else {
            return;
        };
        let moved = |at| moved(at, &range, with.len());
        let caret = doc.edit.range();
        let mut text = doc.edit.text.clone();
        text.replace_range(range.clone(), with);
        doc.edit.replace_text_recorded(text);
        doc.edit.set_selection(moved(caret.0), moved(caret.1));
        self.doc_typed(tx);
    }

    /// Write the text here over what another program wrote.
    pub fn doc_keep_mine(&mut self, _tx: &mut Tx) {
        if !self.saves_held() {
            return self.write_doc(|vault, uuid, text, _| vault.overwrite(uuid, text));
        }
        let Some(doc) = &mut self.doc else {
            return;
        };
        // The person decided about what is on disk now, not about what git
        // writes until the save may run: that save compares with this text.
        doc.state = DocState::Saving;
        let uuid = doc.uuid.clone();
        self.spawn_vault(
            Lane::Files,
            move |_, vault| (no_panic(|| vault.read(&uuid)), uuid),
            |s, (text, uuid), _| {
                let Some(doc) = s.doc.as_mut().filter(|d| d.uuid == uuid) else {
                    return;
                };
                match text {
                    Ok(text) => {
                        doc.saved = text;
                        doc.state = DocState::Edited;
                        doc.due = Some(NOW);
                    }
                    Err(e) => doc.state = DocState::Failed(e),
                }
            },
        );
    }

    /// Drop the text here for what is on disk.
    pub fn doc_take_theirs(&mut self, _tx: &mut Tx) {
        self.read_disk(|doc, text| {
            doc.take(text);
            true
        });
    }

    /// Try to save again after a failure.
    pub fn doc_retry(&mut self, _tx: &mut Tx) {
        self.doc_save_now();
    }

    /// Give up a text that cannot be saved, such as that of a page somebody
    /// deleted: until then the person cannot leave it. Undo brings it back.
    pub fn doc_discard(&mut self, tx: &mut Tx) {
        let Some(doc) = self.doc.as_mut().filter(|d| d.has_problem()) else {
            return;
        };
        doc.edit.replace_text_recorded(doc.saved.clone());
        doc.edit.set_caret(0);
        doc.revision += 1;
        doc.state = DocState::Clean;
        doc.due = None;
        self.emit(Event::DocChanged, tx);
    }

    /// Save if there is something to save. One save at a time; its answer
    /// starts the next one when more was typed meanwhile.
    pub(crate) fn doc_save_now(&mut self) {
        let held = self.saves_held();
        let Some(doc) = &mut self.doc else {
            return;
        };
        if !doc.is_edited() {
            if doc.state == DocState::Edited {
                doc.state = DocState::Clean;
                doc.due = None;
            }
            return;
        }
        if held || doc.state == DocState::Saving {
            doc.due = Some(NOW);
            return;
        }
        self.write_doc(VaultSession::save);
    }

    fn write_doc(
        &mut self,
        write: impl FnOnce(&VaultSession, &str, &str, &str) -> Result<Saved, String> + Send + 'static,
    ) {
        let Some(doc) = &mut self.doc else {
            return;
        };
        doc.state = DocState::Saving;
        doc.due = None;
        let (uuid, text, base) = (doc.uuid.clone(), doc.edit.text.clone(), doc.saved.clone());
        self.spawn_vault(
            Lane::Files,
            move |_, vault| {
                // Without an answer the page would be "Saving" for good.
                let result = no_panic(|| write(vault, &uuid, &text, &base));
                (result, uuid, text)
            },
            |s, (result, uuid, text), tx| s.doc_written(uuid, text, result, tx),
        );
    }

    fn doc_written(
        &mut self,
        uuid: String,
        text: String,
        result: Result<Saved, String>,
        tx: &mut Tx,
    ) {
        let Some(doc) = self.doc.as_mut().filter(|d| d.uuid == uuid) else {
            return;
        };
        match result {
            Ok(Saved::Yes) => {
                doc.saved = text;
                doc.state = if doc.is_edited() {
                    DocState::Edited
                } else {
                    doc.due = None;
                    DocState::Clean
                };
                self.emit(Event::DocSaved(uuid), tx);
            }
            // Stay on the page: leaving it would lose the text.
            Ok(Saved::ChangedElsewhere) => {
                doc.state = DocState::ChangedOutside;
                doc.due = None;
            }
            Err(e) => {
                doc.state = DocState::Failed(e);
                doc.due = None;
            }
        }
    }

    /// The open page was written by something else than its editor: another
    /// program, or a feature that gave it another title. Read it now. A job on
    /// [`Lane::Files`] that is sent after this runs when the text is here.
    pub fn doc_look_at_disk(&mut self, _tx: &mut Tx) {
        self.read_disk(|doc, text| {
            // A running save compares by itself.
            if doc.state == DocState::Saving || text == doc.saved {
                return false;
            }
            if doc.is_edited() && doc.edit.text != text {
                doc.state = DocState::ChangedOutside;
                doc.due = None;
                false
            } else {
                doc.take(text);
                true
            }
        });
    }

    /// Give the open page its text on disk. `then` says whether it changed the
    /// text here.
    fn read_disk(&mut self, then: impl FnOnce(&mut Doc, String) -> bool + Send + 'static) {
        let Some(uuid) = self.doc.as_ref().map(|d| d.uuid.clone()) else {
            return;
        };
        self.spawn_vault(
            Lane::Files,
            move |_, vault| (vault.read(&uuid), uuid),
            |s, (text, uuid), tx| match text {
                Ok(text) => {
                    let doc = s.doc.as_mut().filter(|d| d.uuid == uuid);
                    if doc.is_some_and(|d| then(d, text)) {
                        s.emit(Event::DocChanged, tx);
                    }
                }
                Err(e) => s.fail("Could not read the page", e),
            },
        );
    }

    /// Save when the pause after typing is over. True when it began.
    pub(crate) fn tick_doc(&mut self) -> bool {
        let clock = self.clock;
        let ready = !self.saves_held()
            && self.doc.as_ref().is_some_and(|d| {
                d.state != DocState::Saving && d.due.is_some_and(|due| clock >= due)
            });
        if ready {
            self.doc_save_now();
        }
        ready
    }

    /// How far saving the page is. A problem is shown beside the page.
    pub(crate) fn doc_flush(&mut self) -> Flush {
        match self.doc.as_ref().map(|d| &d.state) {
            None | Some(DocState::Clean) => Flush::Clean,
            Some(DocState::Saving) => Flush::Saving,
            Some(DocState::Edited) => {
                self.doc_save_now();
                match self.doc.as_ref().map(|d| &d.state) {
                    Some(DocState::Clean) => Flush::Clean,
                    _ => Flush::Saving,
                }
            }
            Some(DocState::ChangedOutside) => {
                Flush::Failed("The page changed elsewhere.".to_owned())
            }
            Some(DocState::Failed(e)) => Flush::Failed(e.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use cerbruno_testkit::TestHome;
    use rune::Env;

    use super::*;
    use crate::{Start, VaultChoice, app};

    #[test]
    fn a_save_that_panics_can_be_tried_again() {
        let home = TestHome::new();
        let vault = home.vault("notes");
        let id = vault.page("Page", "one");
        let start = Start {
            vault: VaultChoice::Folder(vault.path().into()),
            page: Some(id.clone()),
            wait: true,
            mobile: false,
        };
        let shell = Shell::new(home.backend(), &[], start);
        let mut rt = app(shell).headless_runtime((800.0, 600.0), Env::new(true, 1.0));
        let start = Instant::now();
        let until = |rt: &mut rune::Runtime<Shell>, state: fn(&DocState) -> bool| {
            while !rt.state.doc().is_some_and(|d| state(d.state())) {
                assert!(start.elapsed() < Duration::from_secs(20), "it never came");
                rt.frame(0.0);
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        until(&mut rt, |s| *s == DocState::Clean);
        rt.update(|s, tx| s.doc_replace(0..3, "137", tx));
        rt.update(|s, _| s.write_doc(|_, _, _, _| panic!("no luck")));
        until(
            &mut rt,
            |s| matches!(s, DocState::Failed(why) if why.contains("no luck")),
        );
        rt.update(|s, tx| s.doc_retry(tx));
        until(&mut rt, |s| *s == DocState::Clean);
        assert_eq!(vault.read(&id), "137");
    }

    #[test]
    fn the_caret_stays_at_its_text() {
        let after = |old: &str, new: &str, at: &str| {
            let (range, with) = difference(old, new);
            assert_eq!(
                format!(
                    "{}{}{}",
                    &old[..range.start],
                    &new[range.start..range.start + with],
                    &old[range.end..]
                ),
                new
            );
            new[moved(old.find(at).unwrap(), &range, with)..].to_owned()
        };
        assert_eq!(after("one two", "zero one two", "two"), "two");
        assert_eq!(
            after("one two three", "one 137 three", "one"),
            "one 137 three"
        );
        assert_eq!(after("one two three", "one 137 three", "wo"), " three");
        assert_eq!(after("aaa", "aa", "aaa"), "aa");
        // Letters that share their first or their last byte.
        assert_eq!(after("xéy", "xèy", "y"), "y");
        assert_eq!(after("xéy", "xĩy", "y"), "y");
        assert_eq!(after("", "137", ""), "137");
    }
}
