//! The caret between hidden marks. GTK steps over text it does not show, but
//! here every place of the text can be reached: what the caret touches shows
//! its marks, so the place it goes to is always seen.

use super::Inner;
use super::looks::Tags;
use cerbo_ui_markdown::{Look, OverlayKind};
use gtk::prelude::*;
use std::rc::Rc;

impl Inner {
    fn hides(tags: &Tags, at: &gtk::TextIter) -> bool {
        at.has_tag(&tags.get(Look::Hidden))
    }

    /// Whether the move was done here.
    pub fn step(self: &Rc<Self>, step: gtk::MovementStep, count: i32, extend: bool) -> bool {
        use gtk::MovementStep as M;
        let doc = self.doc.borrow().clone();
        if self.scheduled.get() {
            self.refresh();
        }
        let mut at = doc.caret_iter();
        let rtl = self.text.direction() == gtk::TextDirection::Rtl;
        match step {
            M::LogicalPositions | M::VisualPositions => {
                if (rtl && step == M::VisualPositions) || (!extend && doc.buffer.has_selection()) {
                    return false;
                }
                for _ in 0..count.abs() {
                    let moved = if count > 0 { at.forward_cursor_position() } else { at.backward_cursor_position() };
                    if !moved {
                        // At the last place `forward` answers false but goes there.
                        break;
                    }
                }
            }
            M::DisplayLineEnds if count < 0 => {
                self.text.backward_display_line_start(&mut at);
                while !at.starts_line() {
                    let mut before = at;
                    before.backward_char();
                    if !Self::hides(&self.tags, &before) {
                        break;
                    }
                    at = before;
                }
            }
            M::DisplayLineEnds => {
                self.text.forward_display_line_end(&mut at);
                while !at.ends_line() && Self::hides(&self.tags, &at) {
                    at.forward_char();
                }
            }
            M::ParagraphEnds if count < 0 => at.set_line_offset(0),
            M::ParagraphEnds => {
                if !at.ends_line() {
                    at.forward_to_line_end();
                }
            }
            M::DisplayLines if count == 1 && !extend => return self.line_down(),
            _ => return false,
        }
        if extend {
            doc.buffer.move_mark(&doc.buffer.get_insert(), &at);
        } else {
            doc.buffer.place_cursor(&at);
        }
        self.refresh();
        self.text.scroll_mark_onscreen(&doc.buffer.get_insert());
        true
    }

    /// Down into a table goes to its first line, not to the last one, which
    /// is the only one that GTK sees.
    fn line_down(self: &Rc<Self>) -> bool {
        let doc = self.doc.borrow().clone();
        let live = doc.live();
        let from = doc.caret();
        if doc.buffer.has_selection() {
            return false;
        }
        let next = live.line_of(from) + 1;
        let Some(start) = live.lines.get(next).copied() else { return false };
        let revealed = self.revealed.borrow().clone();
        let covered = live.overlays.iter().any(|o| {
            matches!(o.what, OverlayKind::Table(_))
                && live.line_of(o.range.start) == next
                && (revealed.start > o.reveal.end || revealed.end < o.reveal.start)
        });
        // Only from the last row of the line above.
        let mut end = doc.caret_iter();
        self.text.forward_display_line_end(&mut end);
        while !end.ends_line() && Self::hides(&self.tags, &end) {
            end.forward_char();
        }
        if !covered || !end.ends_line() {
            return false;
        }
        doc.buffer.place_cursor(&doc.iter_at(start));
        self.refresh();
        self.text.scroll_mark_onscreen(&doc.buffer.get_insert());
        true
    }

    /// Words are deleted as they are in the text, not as they are shown.
    pub fn delete_words(&self, kind: gtk::DeleteType, count: i32) -> bool {
        if kind != gtk::DeleteType::WordEnds || !self.text.is_editable() {
            return false;
        }
        let doc = self.doc.borrow().clone();
        if doc.buffer.has_selection() {
            return false;
        }
        let mut from = doc.caret_iter();
        let mut to = from;
        for _ in 0..count.abs() {
            if count > 0 {
                to.forward_word_end();
            } else if !from.backward_word_start() {
                from = doc.buffer.start_iter();
            }
        }
        doc.buffer.begin_user_action();
        doc.buffer.delete_interactive(&mut from, &mut to, true);
        doc.buffer.end_user_action();
        self.text.scroll_mark_onscreen(&doc.buffer.get_insert());
        true
    }
}
