//! Searching the text of pages: which answer counts, and which words are bold.

use super::objects::{breaks_word, fold, fold_char};
use cerbo_core::semantic::HybridResults;
use cerbo_core::semantic::hybrid::NOTE_NO_EMBEDDINGS;
use cerbo_services::IndexError;
use std::ops::Range;
use std::time::Duration;

pub const LIMIT: usize = 20;
/// The pause after the last key before a search runs.
pub const PAUSE: Duration = Duration::from_millis(150);

pub const BUSY: &str = "The index is busy: another Cerbo process is using it. Try again in a moment.";

/// Core's own words for this name a command of the terminal; here a button does
/// it.
pub const WORDS_ONLY: &str = "Search by meaning is off for this vault, so these are word matches only.";
pub const ENABLING: &str = "Turning on search by meaning. The first time, this downloads the embedding model.";

/// What is done about search by meaning.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Meaning {
    #[default]
    Unchanged,
    Enabling,
    Failed(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Status {
    /// Nothing is typed.
    #[default]
    Idle,
    Busy,
    Done,
    Failed(String),
}

/// Only the newest question's answer counts. The last hits stay while the next
/// search runs and when it fails.
#[derive(Default)]
pub struct TextSearch {
    newest: u64,
    pub status: Status,
    pub last: Option<HybridResults>,
    pub meaning: Meaning,
}

impl TextSearch {
    /// Another text is typed. Answers the number of the question to ask after
    /// [`PAUSE`], if there is one.
    pub fn typed(&mut self, term: &str) -> Option<u64> {
        self.newest += 1;
        if term.is_empty() {
            self.last = None;
            self.status = Status::Idle;
            return None;
        }
        self.status = Status::Busy;
        Some(self.newest)
    }

    pub fn is_newest(&self, question: u64) -> bool {
        question == self.newest
    }

    /// Whether the answer changed anything.
    pub fn answered(&mut self, question: u64, answer: Result<HybridResults, IndexError>) -> bool {
        if !self.is_newest(question) {
            return false;
        }
        match answer {
            Ok(results) => {
                self.last = Some(results);
                self.status = Status::Done;
            }
            Err(IndexError::Superseded) => return false,
            Err(IndexError::Busy) => self.status = Status::Failed(BUSY.into()),
            Err(e) => self.status = Status::Failed(e.to_string()),
        }
        true
    }

    /// The line above the hits: why it failed, or why only words were used.
    pub fn note(&self) -> Option<String> {
        match (&self.status, &self.meaning) {
            (_, Meaning::Enabling) => Some(ENABLING.into()),
            (Status::Failed(message), _) => Some(format!("Search failed: {message}")),
            (_, Meaning::Failed(why)) => Some(format!("Could not turn on search by meaning: {why}")),
            _ if self.has_words_only() => Some(WORDS_ONLY.into()),
            _ => self.last.as_ref()?.note.clone(),
        }
    }

    fn has_words_only(&self) -> bool {
        self.last.as_ref().and_then(|last| last.note.as_deref()) == Some(NOTE_NO_EMBEDDINGS)
    }

    /// Whether the person can turn on search by meaning from here.
    pub fn can_enable(&self) -> bool {
        self.meaning != Meaning::Enabling && !matches!(self.status, Status::Failed(_)) && self.has_words_only()
    }
}

/// The bytes of `text` that hold a word of the query of two letters or more,
/// compared as titles are.
pub fn marked(text: &str, query: &str) -> Vec<Range<usize>> {
    // A folded letter may be longer or shorter than the original.
    let mut folded = String::new();
    let mut origin: Vec<Range<usize>> = Vec::new();
    for (at, c) in text.char_indices() {
        let before = folded.len();
        folded.extend(fold_char(c));
        origin.extend(std::iter::repeat_n(at..at + c.len_utf8(), folded.len() - before));
    }
    let query = fold(query);
    let mut found: Vec<Range<usize>> = Vec::new();
    for word in query.split(breaks_word).filter(|w| w.chars().nth(1).is_some()) {
        let mut from = 0;
        while let Some(at) = folded[from..].find(word).map(|i| from + i) {
            found.push(origin[at].start..origin[at + word.len() - 1].end);
            // One letter on: `aa` is in `aaa` twice.
            from = at + folded[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    found.sort_by_key(|r| (r.start, r.end));
    let mut joined: Vec<Range<usize>> = Vec::new();
    for range in found {
        match joined.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => joined.push(range),
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::semantic::HybridHit;

    fn results(title: &str) -> HybridResults {
        let hit = HybridHit {
            uuid: title.into(),
            title: title.into(),
            score: 1.0,
            matched: Vec::new(),
            section: None,
            snippet: None,
        };
        HybridResults { hits: vec![hit], note: None }
    }

    #[test]
    fn only_the_last_of_quick_keys_is_asked() {
        let mut search = TextSearch::default();
        let first = search.typed("b").unwrap();
        let last = search.typed("boiler").unwrap();
        assert!(!search.is_newest(first));
        assert!(search.is_newest(last));
    }

    #[test]
    fn an_older_answer_never_replaces_a_newer_one() {
        let mut search = TextSearch::default();
        let first = search.typed("boi").unwrap();
        let second = search.typed("boiler").unwrap();
        assert!(search.answered(second, Ok(results("boiler"))));
        assert!(!search.answered(first, Ok(results("boi"))));
        assert_eq!((search.status, search.last), (Status::Done, Some(results("boiler"))));
    }

    #[test]
    fn the_last_hits_stay_while_busy_and_superseded_says_nothing() {
        let mut search = TextSearch::default();
        let first = search.typed("aa").unwrap();
        search.answered(first, Ok(results("a")));
        let second = search.typed("aab").unwrap();
        assert_eq!((&search.status, &search.last), (&Status::Busy, &Some(results("a"))));
        assert!(!search.answered(second, Err(IndexError::Superseded)));
        assert_eq!((&search.status, &search.last), (&Status::Busy, &Some(results("a"))));
    }

    #[test]
    fn a_failure_is_named_and_clears_with_the_text() {
        let mut search = TextSearch::default();
        let first = search.typed("x1").unwrap();
        search.answered(first, Err(IndexError::Unavailable { message: "disk full".into() }));
        assert_eq!(search.note().unwrap(), "Search failed: disk full");
        let second = search.typed("x13").unwrap();
        search.answered(second, Err(IndexError::Busy));
        assert_eq!(search.note().unwrap(), format!("Search failed: {BUSY}"));
        assert_eq!(search.typed(""), None);
        assert_eq!((search.status.clone(), search.note()), (Status::Idle, None));
    }

    #[test]
    fn words_only_offers_the_meaning_and_says_how_that_goes() {
        let mut search = TextSearch::default();
        assert!(!search.can_enable());
        let first = search.typed("boiler").unwrap();
        let words = HybridResults { note: Some(NOTE_NO_EMBEDDINGS.into()), ..results("boiler") };
        search.answered(first, Ok(words));
        assert_eq!((search.note().as_deref(), search.can_enable()), (Some(WORDS_ONLY), true));
        search.meaning = Meaning::Enabling;
        assert_eq!((search.note().as_deref(), search.can_enable()), (Some(ENABLING), false));
        search.meaning = Meaning::Failed("disk full".into());
        assert_eq!(search.note().unwrap(), "Could not turn on search by meaning: disk full");
        assert!(search.can_enable(), "it can be tried again");
        search.meaning = Meaning::Unchanged;
        let second = search.typed("boilers").unwrap();
        search.answered(second, Ok(results("boiler")));
        assert_eq!((search.note(), search.can_enable()), (None, false));
    }

    fn strong<'a>(text: &'a str, query: &str) -> Vec<&'a str> {
        marked(text, query).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn query_words_are_marked_whatever_their_case() {
        assert_eq!(strong("The Boiler was serviced", "boiler service"), ["Boiler", "service"]);
        assert_eq!(strong("Ёлка", "елка"), ["Ёлка"]);
        assert_eq!(strong("boiler, Boiler", "\"boiler\""), ["boiler", "Boiler"]);
        assert_eq!(strong("notebook", "note book"), ["notebook"]);
        assert_eq!(strong("baaa", "aa"), ["aaa"]);
    }

    #[test]
    fn one_letter_words_and_empty_texts_are_not_marked() {
        assert!(strong("a cat", "a").is_empty());
        assert!(strong("", "cat").is_empty());
    }

    #[test]
    fn places_are_those_of_the_original_text() {
        // `İ` becomes two characters in lower case, `ẞ` a shorter one.
        assert_eq!(strong("İİ GROẞE boiler", "boiler"), ["boiler"]);
        assert_eq!(strong("İİ GROẞE boiler", "große"), ["GROẞE"]);
    }
}
