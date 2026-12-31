//! Messages written while the agent works. They wait, oldest first, per
//! session, and go out one a turn.

use super::attachments::Attachment;
use super::compose;
use cerbo_core::rpc::{PageRef, SessionState};
use std::collections::HashMap;

/// A message as the composer holds it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub text: String,
    pub context: Vec<PageRef>,
    pub files: Vec<Attachment>,
}

impl Draft {
    /// Context or files alone are a message too.
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.context.is_empty() && self.files.is_empty()
    }

    /// The message in a few words: its text, or what it is about.
    pub fn label(&self) -> String {
        let text = compose::plain(&self.text);
        if !text.trim().is_empty() {
            return text.trim().into();
        }
        let first = self.context.first().map(|r| r.comment.as_ref().or(r.quote.as_ref()).unwrap_or(&r.title));
        first.cloned().or_else(|| self.files.first().map(|f| f.name().into())).unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    pub id: u64,
    pub draft: Draft,
}

#[derive(Debug, Default)]
pub struct Queues {
    by_session: HashMap<String, Vec<Waiting>>,
    last: u64,
}

impl Queues {
    pub fn of(&self, session: &str) -> &[Waiting] {
        self.by_session.get(session).map_or(&[], Vec::as_slice)
    }

    /// The sessions with waiting messages.
    pub fn sessions(&self) -> Vec<String> {
        self.by_session.keys().cloned().collect()
    }

    pub fn push(&mut self, session: &str, draft: Draft) {
        self.last += 1;
        self.by_session.entry(session.into()).or_default().push(Waiting { id: self.last, draft });
    }

    /// Back to the head: it could not be sent.
    pub fn push_front(&mut self, session: &str, waiting: Waiting) {
        self.by_session.entry(session.into()).or_default().insert(0, waiting);
    }

    pub fn pop(&mut self, session: &str) -> Option<Waiting> {
        let first = self.of(session).first()?.id;
        self.remove(session, first)
    }

    pub fn remove(&mut self, session: &str, id: u64) -> Option<Waiting> {
        let queue = self.by_session.get_mut(session)?;
        let found = queue.iter().position(|w| w.id == id).map(|at| queue.remove(at));
        if queue.is_empty() {
            self.by_session.remove(session);
        }
        found
    }

    pub fn take(&mut self, session: &str) -> Vec<Waiting> {
        self.by_session.remove(session).unwrap_or_default()
    }

    /// A resumed session has a new id; its messages go behind any there.
    pub fn move_to(&mut self, from: &str, to: &str) {
        if from != to {
            let moved = self.take(from);
            if !moved.is_empty() {
                self.by_session.entry(to.into()).or_default().extend(moved);
            }
        }
    }

    pub fn clear(&mut self) {
        self.by_session.clear();
    }
}

/// Whether a new message waits: the agent is busy, or older ones wait.
pub fn must_wait(state: Option<SessionState>, waiting: usize) -> bool {
    waiting > 0 || matches!(state, Some(SessionState::Working | SessionState::Starting))
}

/// What the composer shows when waiting messages come back to it: their texts,
/// then what is typed; context once each; the files.
pub fn restore(waiting: Vec<Waiting>, typed: Draft) -> Draft {
    let mut all = Draft::default();
    let mut texts = Vec::new();
    for draft in waiting.into_iter().map(|w| w.draft).chain([typed]) {
        if !draft.text.trim().is_empty() {
            texts.push(draft.text);
        }
        for r in draft.context {
            if !all.context.iter().any(|known| compose::same(known, &r)) {
                all.context.push(r);
            }
        }
        all.files.extend(draft.files);
    }
    all.text = texts.join("\n\n");
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(text: &str, context: &[PageRef]) -> Draft {
        Draft { text: text.into(), context: context.to_vec(), files: vec![] }
    }

    fn texts(queues: &Queues, session: &str) -> Vec<String> {
        queues.of(session).iter().map(|w| w.draft.text.clone()).collect()
    }

    fn page() -> PageRef {
        PageRef { path: "p137".into(), title: "Page 137".into(), ..Default::default() }
    }

    #[test]
    fn messages_wait_in_order_per_session() {
        let mut q = Queues::default();
        for (session, text) in [("s1", "m1"), ("s1", "m2"), ("s2", "m3")] {
            q.push(session, draft(text, &[]));
        }
        assert_eq!((texts(&q, "s1"), texts(&q, "s2")), (vec!["m1".into(), "m2".into()], vec!["m3".into()]));
        let first = q.pop("s1").unwrap();
        assert_eq!(texts(&q, "s1"), ["m2"]);
        q.push_front("s1", first);
        assert_eq!(texts(&q, "s1"), ["m1", "m2"]);
        q.move_to("s1", "s3");
        assert_eq!((texts(&q, "s1").len(), texts(&q, "s3").len()), (0, 2));
        let second = q.of("s3")[1].id;
        assert_eq!(q.remove("s3", second).map(|w| w.draft.text), Some("m2".into()));
        q.pop("s3");
        assert_eq!(q.sessions(), ["s2"], "an empty queue is forgotten");
    }

    #[test]
    fn a_message_waits_while_the_agent_is_busy() {
        assert!(must_wait(Some(SessionState::Working), 0));
        assert!(must_wait(Some(SessionState::Starting), 0));
        assert!(must_wait(Some(SessionState::Idle), 1));
        assert!(!must_wait(Some(SessionState::Idle), 0));
        assert!(!must_wait(Some(SessionState::Ended), 0));
        assert!(!must_wait(None, 0));
    }

    #[test]
    fn waiting_messages_come_back_before_what_is_typed() {
        let quote = PageRef { quote: Some("net 137 days".into()), ..page() };
        let waiting = vec![
            Waiting { id: 1, draft: draft("first", &[page(), quote.clone()]) },
            Waiting { id: 2, draft: draft(" ", &[quote.clone()]) },
            Waiting { id: 3, draft: draft("second", &[page()]) },
        ];
        let all = restore(waiting, draft("typed", &[]));
        assert_eq!(all, draft("first\n\nsecond\n\ntyped", &[page(), quote]));
    }

    #[test]
    fn a_message_without_text_is_named_by_its_context() {
        assert!(draft(" \n", &[]).is_empty());
        assert!(!draft("", &[page()]).is_empty());
        assert_eq!(draft("", &[page()]).label(), "Page 137");
        let commented = PageRef { quote: Some("q".into()), comment: Some("why?".into()), ..page() };
        assert_eq!(draft("", &[commented]).label(), "why?");
    }
}
