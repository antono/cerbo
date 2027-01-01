//! Search in the texts of pages, while somebody types.

use cerbo_core::semantic::hybrid::{HybridHit, HybridResults};
use cerbruno_backend::index::{self, IndexError, Latest};
use cerbruno_shell::{Lane, Shell};
use rune::Tx;

use crate::search::Search;

/// How many pages are listed.
pub const LIMIT: usize = 20;
/// The pause in typing that starts a search, in seconds.
const PAUSE: f64 = 0.15;

#[derive(Default)]
pub struct Text {
    latest: Latest,
    /// What to search for, and when.
    due: Option<(f64, String)>,
    /// An answer is on its way. The hits of the one before stay until then.
    pub busy: bool,
    pub hits: Vec<HybridHit>,
    pub note: Option<String>,
}

impl Text {
    /// The person typed `term`.
    pub fn typed(&mut self, term: &str, tx: &mut Tx) {
        // Whatever is on its way answers another question.
        self.latest.ask();
        self.busy = !term.is_empty();
        if self.busy {
            let at = tx.clock() + PAUSE;
            tx.wake_at(at);
            self.due = Some((at, term.to_owned()));
        } else {
            self.due = None;
            self.hits.clear();
            self.note = None;
        }
    }

    fn answered(&mut self, answer: Result<HybridResults, IndexError>) {
        self.busy = false;
        match answer {
            Ok(found) => {
                self.hits = found.hits;
                self.note = found.note;
            }
            Err(e) => self.note = Some(format!("Search failed: {e}")),
        }
    }
}

/// Start the search whose time has come.
pub fn tick(s: &mut Shell, clock: f64) {
    let text = &mut s.get_mut::<Search>().text;
    let Some((_, term)) = text.due.take_if(|(at, _)| clock >= *at) else {
        return;
    };
    let question = text.latest.ask();
    s.spawn_vault(
        Lane::Index,
        move |_, vault| {
            let answer = question
                .is_latest()
                .then(|| index::search(vault, &term, LIMIT));
            (question, answer)
        },
        |s, (question, answer), _| {
            if let Some(answer) = answer.filter(|_| question.is_latest()) {
                s.get_mut::<Search>().text.answered(answer);
            }
        },
    );
}
