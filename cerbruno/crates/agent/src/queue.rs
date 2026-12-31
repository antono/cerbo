//! Messages written while the agent works. They wait, oldest first, and go out
//! one by one, each after the turn before it ends.

use std::collections::HashMap;

use cerbo_core::rpc::{PageRef, SessionState};

use crate::attachments::Attachment;
use crate::message::add_context;

#[derive(Clone, Default)]
pub struct Message {
    /// Unique among the messages of this window.
    pub id: u64,
    pub text: String,
    pub context: Vec<PageRef>,
    pub files: Vec<Attachment>,
}

/// The messages that wait, by session.
#[derive(Default)]
pub struct Queues(HashMap<String, Vec<Message>>);

impl Queues {
    pub fn of(&self, session: &str) -> &[Message] {
        self.0.get(session).map_or(&[], Vec::as_slice)
    }

    /// The sessions with messages that wait.
    pub fn sessions(&self) -> impl Iterator<Item = &String> {
        let waiting = self.0.iter().filter(|(_, messages)| !messages.is_empty());
        waiting.map(|(session, _)| session)
    }

    pub fn add(&mut self, session: &str, message: Message) {
        self.0.entry(session.to_owned()).or_default().push(message);
    }

    /// Put a message that could not be sent back to the front.
    pub fn put_back(&mut self, session: &str, message: Message) {
        let messages = self.0.entry(session.to_owned()).or_default();
        messages.insert(0, message);
    }

    /// The oldest message, no longer waiting.
    pub fn next(&mut self, session: &str) -> Option<Message> {
        let messages = self.0.get_mut(session)?;
        (!messages.is_empty()).then(|| messages.remove(0))
    }

    pub fn remove(&mut self, session: &str, id: u64) {
        if let Some(messages) = self.0.get_mut(session) {
            messages.retain(|m| m.id != id);
        }
    }

    /// All messages of the session, no longer waiting.
    pub fn take(&mut self, session: &str) -> Vec<Message> {
        self.0.remove(session).unwrap_or_default()
    }

    /// `to` resumed `from` and gets its messages.
    pub fn hand_over(&mut self, from: &str, to: &str) {
        let messages = self.take(from);
        self.0.entry(to.to_owned()).or_default().extend(messages);
    }
}

/// Whether a new message has to wait. Older ones go first.
pub fn must_wait(state: Option<SessionState>, waiting: usize) -> bool {
    let busy = matches!(state, Some(SessionState::Working | SessionState::Starting));
    busy || waiting > 0
}

/// One message of those that waited and of what the person typed meanwhile.
pub fn join(waited: Vec<Message>, typed: Message) -> Message {
    let mut texts = Vec::new();
    let mut all = Message {
        id: typed.id,
        ..Message::default()
    };
    // What was typed has its context first, as it was added.
    for item in &typed.context {
        add_context(&mut all.context, item.clone());
    }
    let mut files = Vec::new();
    for message in waited {
        texts.push(message.text);
        for item in message.context {
            add_context(&mut all.context, item);
        }
        files.extend(message.files);
    }
    texts.push(typed.text);
    texts.retain(|text| !text.trim().is_empty());
    all.text = texts.join("\n\n");
    all.files = typed.files;
    all.files.extend(files);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: u64, text: &str, pages: &[&str]) -> Message {
        let context = pages.iter().map(|page| PageRef {
            path: (*page).into(),
            ..PageRef::default()
        });
        Message {
            id,
            text: text.into(),
            context: context.collect(),
            files: vec![Attachment {
                id,
                name: format!("{id}.txt"),
                mime: "",
                bytes: Vec::new().into(),
                picture: None,
            }],
        }
    }

    fn ids(messages: &[Message]) -> Vec<u64> {
        messages.iter().map(|m| m.id).collect()
    }

    #[test]
    fn messages_wait_in_order_by_session() {
        let mut queues = Queues::default();
        for id in [1, 2, 3] {
            queues.add("a", message(id, "", &[]));
        }
        queues.add("b", message(4, "", &[]));
        assert_eq!(ids(queues.of("a")), [1, 2, 3]);
        queues.remove("a", 2);
        let first = queues.next("a").expect("a message");
        assert_eq!(ids(queues.of("a")), [3]);
        queues.put_back("a", first);
        assert_eq!(ids(queues.of("a")), [1, 3]);
        queues.hand_over("a", "b");
        assert_eq!(ids(queues.of("b")), [4, 1, 3]);
        assert_eq!(queues.sessions().collect::<Vec<_>>(), ["b"]);
        assert_eq!(ids(&queues.take("b")), [4, 1, 3]);
        assert_eq!(queues.sessions().count(), 0);
    }

    #[test]
    fn a_message_waits_for_a_busy_agent_and_for_older_ones() {
        assert!(must_wait(Some(SessionState::Working), 0));
        assert!(must_wait(Some(SessionState::Starting), 0));
        assert!(must_wait(Some(SessionState::Idle), 1));
        assert!(!must_wait(Some(SessionState::Idle), 0));
        assert!(!must_wait(Some(SessionState::Ended), 0));
        assert!(!must_wait(None, 0));
    }

    #[test]
    fn what_waited_comes_back_before_what_was_typed() {
        let waited = vec![
            message(1, "first", &["a"]),
            message(2, "second", &["a", "b"]),
        ];
        let all = join(waited, message(3, "typed", &["c"]));
        assert_eq!(all.text, "first\n\nsecond\n\ntyped");
        let pages: Vec<_> = all.context.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(pages, ["c", "a", "b"]);
        let files: Vec<_> = all.files.iter().map(|f| f.id).collect();
        assert_eq!(files, [3, 1, 2]);
        let only = join(vec![message(1, "only", &[])], message(2, "  ", &[]));
        assert_eq!(only.text, "only");
    }
}
