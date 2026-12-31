//! When the lists of the Links tab load, and what each shows.

use cerbo_core::semantic::BacklinkEntry;
use cerbo_services::IndexError;

/// An object of a vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub vault: String,
    pub uuid: String,
}

/// Lets a question through once per object and once each time the tab is shown
/// again. A hidden tab has no subject and asks nothing.
#[derive(Default)]
pub struct Gate(Option<Subject>);

impl Gate {
    /// The object to ask about, when it is another one than before.
    pub fn turn(&mut self, now: Option<Subject>) -> Option<Subject> {
        if self.0 == now {
            return None;
        }
        self.0.clone_from(&now);
        now
    }

    /// The object shown now.
    pub fn now(&self) -> Option<&Subject> {
        self.0.as_ref()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum LinkList {
    #[default]
    Loading,
    Ready(Vec<BacklinkEntry>),
    /// Why there is no list.
    Unavailable(String),
}

impl LinkList {
    /// The answer to a question; `what` names the list ("Backlinks"). A build
    /// that still runs is loading: the list is asked for again when it ends.
    pub fn from_answer(answer: Result<Vec<BacklinkEntry>, IndexError>, what: &str) -> Self {
        match answer {
            Ok(entries) => LinkList::Ready(entries),
            Err(IndexError::Building | IndexError::Superseded) => LinkList::Loading,
            Err(IndexError::Busy) => LinkList::Unavailable(format!(
                "{what} are temporarily unavailable: another Cerbo process is using the index."
            )),
            Err(e) => LinkList::Unavailable(format!("{what} are unavailable: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subject(uuid: &str) -> Option<Subject> {
        Some(Subject { vault: "vault-137".into(), uuid: uuid.into() })
    }

    #[test]
    fn a_shown_tab_asks_once_per_object() {
        let mut gate = Gate::default();
        assert_eq!(gate.turn(subject("a")), subject("a"));
        assert_eq!(gate.turn(subject("a")), None, "another change of the state");
        assert_eq!(gate.turn(subject("b")), subject("b"));
        assert_eq!(gate.now(), subject("b").as_ref());
    }

    #[test]
    fn a_hidden_tab_asks_nothing_and_once_when_it_is_shown() {
        let mut gate = Gate::default();
        assert_eq!(gate.turn(None), None);
        assert_eq!(gate.turn(subject("a")), subject("a"));
        assert_eq!(gate.turn(None), None);
        assert_eq!(gate.turn(subject("a")), subject("a"));
    }

    #[test]
    fn each_failure_has_its_text() {
        let text = |error, what| LinkList::from_answer(Err(error), what);
        assert_eq!(text(IndexError::Building, "Backlinks"), LinkList::Loading);
        assert_eq!(
            text(IndexError::Busy, "Backlinks"),
            LinkList::Unavailable(
                "Backlinks are temporarily unavailable: another Cerbo process is using the index.".into()
            )
        );
        assert_eq!(
            text(IndexError::Busy, "Outgoing links"),
            LinkList::Unavailable(
                "Outgoing links are temporarily unavailable: another Cerbo process is using the index.".into()
            )
        );
        assert_eq!(
            text(IndexError::Unavailable { message: "disk full".into() }, "Outgoing links"),
            LinkList::Unavailable("Outgoing links are unavailable: disk full".into())
        );
    }
}
