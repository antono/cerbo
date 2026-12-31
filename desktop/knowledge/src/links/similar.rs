//! What the section "Similar Notes" shows. Similar notes need embeddings, which
//! a vault may not have, a model that is downloaded once, and the index, which
//! another process may hold. Every step is a plain function.

use cerbo_core::semantic::SearchHit;
use cerbo_services::IndexError;
use cerbo_services::local::{SemanticPhase, SemanticProgress};

pub const LIMIT: usize = 10;
pub const OFF: &str = "Semantic search is off for this vault. Enable it to compute embeddings and see notes close \
                       in meaning. The first time, this downloads the embedding model.";
const BUSY: &str = "Similar notes are temporarily unavailable: another Cerbo process is using the index.";

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Status {
    /// No page is open.
    #[default]
    Idle,
    Loading,
    /// The list may be empty.
    Ready(Vec<SearchHit>),
    /// The vault has no embeddings.
    Off,
    /// They are being made.
    Enabling,
    ModelUnavailable(String),
    Busy(&'static str),
    Failed(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Similar {
    /// The page asked for last.
    pub page: Option<String>,
    pub status: Status,
    /// The newest step while something runs.
    pub progress: Option<SemanticProgress>,
}

impl Similar {
    /// A question about `page` starts. While embeddings are made only the page
    /// is noted: its list loads when they are done. A list of the same page
    /// stays until the answer comes, and so does the button that enables them:
    /// it must not go away under the pointer.
    pub fn asked(&mut self, page: &str) {
        let same = self.page.as_deref() == Some(page) && matches!(self.status, Status::Ready(_) | Status::Off);
        self.page = Some(page.into());
        if self.status != Status::Enabling && !same {
            self.status = Status::Loading;
            self.progress = None;
        }
    }

    /// The answer for `page`; whether it still matters. `open` is the page that
    /// is open now.
    pub fn answered(&mut self, open: Option<&str>, page: &str, answer: Result<Vec<SearchHit>, IndexError>) -> bool {
        let current = open == Some(page) && self.page.as_deref() == Some(page) && self.status != Status::Enabling;
        // The newer question answers.
        if !current || answer == Err(IndexError::Superseded) {
            return false;
        }
        self.status = answer.map_or_else(failure, Status::Ready);
        self.progress = None;
        true
    }

    /// Embeddings are being made now; `false` when they were already.
    pub fn enable(&mut self) -> bool {
        if self.status == Status::Enabling {
            return false;
        }
        self.status = Status::Enabling;
        self.progress = None;
        true
    }

    /// They are made, or that failed. The caller then asks for the open page.
    pub fn enabled(&mut self, result: Result<(), IndexError>) {
        self.progress = None;
        self.status = match result {
            Ok(()) => Status::Idle,
            Err(e) => failure(e),
        };
    }

    /// Whether the step is shown.
    pub fn progressed(&mut self, progress: SemanticProgress) -> bool {
        let runs = matches!(self.status, Status::Loading | Status::Enabling);
        if runs {
            self.progress = Some(progress);
        }
        runs
    }
}

fn failure(error: IndexError) -> Status {
    match error {
        IndexError::NoEmbeddings => Status::Off,
        IndexError::Building => Status::Loading,
        IndexError::Busy => Status::Busy(BUSY),
        IndexError::ModelUnavailable { message } => {
            // The section says that much itself.
            let why = message.strip_prefix("embedding model unavailable: ").unwrap_or(&message);
            Status::ModelUnavailable(why.into())
        }
        other => Status::Failed(format!("Similar notes are unavailable: {other}")),
    }
}

/// `0.137` is `14%`.
pub fn percent(score: f32) -> String {
    format!("{}%", (score.clamp(0.0, 1.0) * 100.0).round())
}

pub fn step_label(progress: Option<SemanticProgress>) -> String {
    let Some(SemanticProgress { phase, done, total }) = progress else { return "Starting…".into() };
    let count = if total > 0 { format!(" {done} / {total}") } else { String::new() };
    match phase {
        SemanticPhase::Download => format!("Downloading the embedding model (one time){count}"),
        SemanticPhase::Embed => format!("Embedding pages{count}"),
        SemanticPhase::Similarity => "Linking similar pages…".into(),
    }
}

/// `None` for a step without a count.
pub fn step_fraction(progress: Option<SemanticProgress>) -> Option<f64> {
    let p = progress.filter(|p| p.total > 0)?;
    Some((p.done as f64 / p.total as f64).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "00000000-0000-4000-8000-000000000137";
    const B: &str = "00000000-0000-4000-8000-000000000138";

    fn hits() -> Vec<SearchHit> {
        vec![SearchHit { uuid: B.into(), title: "Berlin trip".into(), score: 0.137, section: None }]
    }

    fn step(phase: SemanticPhase, done: usize, total: usize) -> SemanticProgress {
        SemanticProgress { phase, done, total }
    }

    fn asked(page: &str) -> Similar {
        let mut s = Similar::default();
        s.asked(page);
        s
    }

    #[test]
    fn the_list_of_the_open_page_is_shown_also_when_empty() {
        let mut s = asked(A);
        assert_eq!(s.status, Status::Loading);
        assert!(s.answered(Some(A), A, Ok(hits())));
        assert_eq!(s.status, Status::Ready(hits()));
        s.asked(A);
        assert_eq!(s.status, Status::Ready(hits()), "the same page again: no flicker");
        assert!(s.answered(Some(A), A, Ok(Vec::new())));
        assert_eq!(s.status, Status::Ready(Vec::new()));
        s.asked(B);
        assert_eq!(s.status, Status::Loading);
    }

    #[test]
    fn the_button_stays_while_the_page_is_asked_for_again() {
        let mut s = asked("a");
        assert!(s.answered(Some("a"), "a", Err(IndexError::NoEmbeddings)));
        s.asked("a");
        assert_eq!(s.status, Status::Off);
        s.asked("b");
        assert_eq!(s.status, Status::Loading);
    }

    #[test]
    fn a_late_answer_for_another_page_is_dropped() {
        let mut s = asked(A);
        assert!(!s.answered(Some(B), A, Ok(hits())), "A is not open any more");
        s.asked(B);
        assert!(!s.answered(Some(B), A, Ok(hits())));
        assert!(!s.answered(Some(B), A, Err(IndexError::Busy)));
        assert!(!s.answered(Some(B), B, Err(IndexError::Superseded)));
        assert_eq!(s, asked(B));
        assert!(s.answered(Some(B), B, Ok(Vec::new())));
    }

    #[test]
    fn each_failure_has_its_state() {
        for (error, status) in [
            (IndexError::NoEmbeddings, Status::Off),
            (IndexError::Busy, Status::Busy(BUSY)),
            (IndexError::Building, Status::Loading),
            (
                IndexError::ModelUnavailable { message: "embedding model unavailable: download failed".into() },
                Status::ModelUnavailable("download failed".into()),
            ),
            (
                IndexError::Unavailable { message: "disk full".into() },
                Status::Failed("Similar notes are unavailable: disk full".into()),
            ),
        ] {
            let mut s = asked(A);
            assert!(s.answered(Some(A), A, Err(error)));
            assert_eq!(s.status, status);
        }
    }

    #[test]
    fn enabling_shows_its_steps_and_survives_navigation() {
        let mut s = asked(A);
        s.answered(Some(A), A, Err(IndexError::NoEmbeddings));
        assert!(s.enable());
        assert!(!s.enable(), "a second press does nothing");
        assert!(s.progressed(step(SemanticPhase::Download, 2, 5)));
        s.asked(B);
        assert_eq!((s.page.as_deref(), &s.status), (Some(B), &Status::Enabling));
        assert_eq!(s.progress, Some(step(SemanticPhase::Download, 2, 5)));
        assert!(!s.answered(Some(B), B, Ok(hits())), "a late answer does not hide the progress");
        s.enabled(Ok(()));
        s.asked(B);
        assert_eq!((&s.status, s.progress), (&Status::Loading, None));
        assert!(s.answered(Some(B), B, Ok(hits())));
    }

    #[test]
    fn a_failed_enable_says_why() {
        let mut s = asked(A);
        s.enable();
        s.enabled(Err(IndexError::ModelUnavailable { message: "offline".into() }));
        assert_eq!(s.status, Status::ModelUnavailable("offline".into()));
        assert!(!s.progressed(step(SemanticPhase::Embed, 1, 137)), "nothing runs");
        assert_eq!(s.progress, None);
    }

    #[test]
    fn scores_and_steps_read_well() {
        assert_eq!([0.137, 1.0, -0.2, 1.2].map(percent), ["14%", "100%", "0%", "100%"]);
        assert_eq!(step_label(None), "Starting…");
        let download = Some(step(SemanticPhase::Download, 1, 5));
        assert_eq!(step_label(download), "Downloading the embedding model (one time) 1 / 5");
        assert_eq!(step_label(Some(step(SemanticPhase::Embed, 37, 137))), "Embedding pages 37 / 137");
        let linking = Some(step(SemanticPhase::Similarity, 0, 0));
        assert_eq!(step_label(linking), "Linking similar pages…");
        assert_eq!(step_fraction(linking), None);
        assert_eq!(step_fraction(Some(step(SemanticPhase::Embed, 137, 137))), Some(1.0));
    }
}
