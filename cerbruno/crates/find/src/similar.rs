//! Notes close in meaning to the open one, and switching that on.

use std::sync::{Arc, Mutex};

use cerbo_core::semantic::SearchHit;
use cerbruno_backend::index::{self, EmbeddingStep, IndexError};
use cerbruno_shell::{How, Lane, Shell, Target, widgets};
use rune::{El, Tx, col, el, text};
use rune_kit::{Kit, Progress};

use crate::links::{self, busy, said};
use crate::titles;

const LIMIT: usize = 10;
/// How core starts the message about a model it cannot get.
const NO_MODEL: &str = "embedding model unavailable: ";

#[derive(Default)]
enum State {
    #[default]
    Loading,
    Ready(Vec<SearchHit>),
    /// The vault has no embeddings: offer them.
    Off,
    /// They are being made.
    Enabling,
    NoModel(String),
    Busy,
    Failed(String),
}

impl State {
    fn failed(e: IndexError) -> State {
        match e {
            IndexError::Busy => State::Busy,
            IndexError::NoEmbeddings => State::Off,
            IndexError::Failed(e) => match e.strip_prefix(NO_MODEL) {
                Some(why) => State::NoModel(why.to_owned()),
                None => State::Failed(e),
            },
        }
    }
}

#[derive(Default)]
pub struct Similar {
    /// The page the state is of.
    uuid: Option<String>,
    state: State,
    stale: bool,
    asking: bool,
    step: Option<EmbeddingStep>,
    /// Written by the job that makes the embeddings.
    progress: Arc<Mutex<Option<EmbeddingStep>>>,
}

pub fn changed(s: &mut Shell) {
    s.get_mut::<Similar>().stale = true;
}

pub fn tick(s: &mut Shell, _: f64, _: &mut Tx) -> bool {
    let similar = s.get_mut::<Similar>();
    if matches!(similar.state, State::Enabling) {
        let step = *similar.progress.lock().unwrap_or_else(|e| e.into_inner());
        let moved = step != similar.step;
        similar.step = step;
        return moved;
    }
    let shown = links::shown(s).filter(|uuid| s.objects().entry(uuid).is_some_and(titles::is_page));
    let Some(uuid) = shown.map(str::to_owned) else {
        return false;
    };
    let similar = s.get_mut::<Similar>();
    let is_new = similar.uuid.as_ref() != Some(&uuid);
    if is_new {
        similar.state = State::Loading;
    } else if similar.asking || !similar.stale {
        return false;
    }
    load(s, uuid);
    is_new
}

fn load(s: &mut Shell, uuid: String) {
    let similar = s.get_mut::<Similar>();
    similar.uuid = Some(uuid.clone());
    similar.stale = false;
    similar.asking = true;
    let asked = uuid.clone();
    s.spawn_vault(
        Lane::Index,
        move |_, vault| index::similar(vault, &uuid, LIMIT),
        move |s, answer, _| {
            let similar = s.get_mut::<Similar>();
            let enabling = matches!(similar.state, State::Enabling);
            // The person went on to another page, or wants embeddings first.
            if similar.uuid.as_ref() != Some(&asked) || enabling {
                return;
            }
            similar.asking = false;
            similar.state = answer.map_or_else(State::failed, State::Ready);
        },
    );
}

fn retry(s: &mut Shell, _: &mut Tx) {
    // The next tick loads it, as for a page that was just opened.
    s.get_mut::<Similar>().uuid = None;
}

fn enable(s: &mut Shell, _: &mut Tx) {
    let similar = s.get_mut::<Similar>();
    similar.state = State::Enabling;
    similar.step = None;
    similar.progress = Arc::default();
    let progress = similar.progress.clone();
    s.spawn_vault(
        Lane::Index,
        move |backend, vault| {
            index::enable_embeddings(vault, &|step| {
                *progress.lock().unwrap_or_else(|e| e.into_inner()) = Some(step);
                backend.wake();
            })
        },
        |s, done, _| {
            let similar = s.get_mut::<Similar>();
            similar.asking = false;
            match done {
                // The page open now loads, whichever it is.
                Ok(()) => {
                    similar.state = State::Loading;
                    similar.uuid = None;
                }
                Err(e) => similar.state = State::failed(e),
            }
        },
    );
}

pub fn view(s: &Shell, k: &Kit) -> El {
    let similar = s.get::<Similar>();
    match &similar.state {
        State::Loading => said("Loading similar notes…", k),
        State::Ready(notes) if notes.is_empty() => said("No similar notes yet.", k),
        State::Ready(notes) => col()
            .role("list")
            .label("Similar notes")
            .w_full()
            .children(notes.iter().enumerate().map(|(i, n)| note(i, n, k))),
        State::Off => offer(
            "Semantic search is off for this vault. Enable it to compute embeddings and see \
             notes close in meaning. The first time, this downloads the embedding model.",
            "Enable",
            enable,
            k,
        ),
        State::Enabling => {
            let (what, part) = step_text(similar.step);
            col().w_full().gap(8.0).child(said(what, k)).child(
                el().w_full().px(8.0).child(
                    Progress::new(part)
                        .height(4.0)
                        .build(k)
                        .label("Semantic search progress")
                        .key("find-embedding"),
                ),
            )
        }
        State::NoModel(why) => offer(
            &format!("The embedding model is unavailable. {why}"),
            "Retry",
            enable,
            k,
        ),
        State::Busy => offer(&busy("Similar notes"), "Retry", retry, k),
        State::Failed(e) => said(format!("Similar notes are unavailable: {e}"), k),
    }
}

/// What a step is called and how far it is, when that is known.
fn step_text(step: Option<EmbeddingStep>) -> (String, Option<f32>) {
    let part = |done: usize, total: usize| (total > 0).then(|| done as f32 / total as f32);
    match step {
        None => ("Starting…".to_owned(), None),
        Some(EmbeddingStep::Download { done, total }) => (
            format!("Downloading the embedding model (one time) {done} / {total}"),
            part(done, total),
        ),
        Some(EmbeddingStep::Embed { done, total }) => (
            format!("Embedding pages {done} / {total}"),
            part(done, total),
        ),
        Some(EmbeddingStep::Compare) => ("Linking similar pages…".to_owned(), None),
    }
}

fn offer(words: &str, button: &str, press: fn(&mut Shell, &mut Tx), k: &Kit) -> El {
    col()
        .w_full()
        .gap(8.0)
        .items_start()
        .child(said(words, k))
        .child(
            el().px(8.0).child(
                widgets::secondary(button)
                    .on_press(press)
                    .build(k)
                    .key("find-similar-button"),
            ),
        )
}

fn percent(score: f32) -> String {
    format!("{}%", (score.clamp(0.0, 1.0) * 100.0).round())
}

fn note(i: usize, note: &SearchHit, k: &Kit) -> El {
    let percent = percent(note.score);
    let uuid = note.uuid.clone();
    links::line(k)
        .key(format!("find-similar-{i}"))
        .label(format!("{} {percent}", note.title))
        .help(format!("{} ({percent} similar)", note.title))
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            s.open(Target::object(uuid.clone()), How::Push, tx)
        })
        .child(
            text(note.title.clone())
                .font(k.ty.ui)
                .color(k.c.text_base)
                .truncate()
                .grow(1.0),
        )
        .child(
            text(percent)
                .font(k.ty.small)
                .color(k.c.text_muted)
                .nowrap(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_says_how_far_it_is() {
        let said = |step| step_text(step).0;
        assert_eq!(said(None), "Starting…");
        let step = EmbeddingStep::Download { done: 1, total: 4 };
        let (words, part) = step_text(Some(step));
        assert_eq!(words, "Downloading the embedding model (one time) 1 / 4");
        assert_eq!(part, Some(0.25));
        let step = EmbeddingStep::Embed { done: 0, total: 0 };
        assert_eq!(
            step_text(Some(step)),
            ("Embedding pages 0 / 0".into(), None)
        );
        assert_eq!(said(Some(EmbeddingStep::Compare)), "Linking similar pages…");
    }

    #[test]
    fn a_failure_offers_what_helps() {
        let failed = |e: &str| State::failed(IndexError::Failed(e.to_owned()));
        // The words of core, so that a change there is noticed.
        let no_model = cerbo_core::semantic::SemanticError::ModelUnavailable("offline".into());
        assert!(matches!(failed(&no_model.to_string()), State::NoModel(why) if why == "offline"));
        assert!(matches!(failed("broken"), State::Failed(why) if why == "broken"));
        assert!(matches!(State::failed(IndexError::Busy), State::Busy));
        assert!(matches!(
            State::failed(IndexError::NoEmbeddings),
            State::Off
        ));
    }

    #[test]
    fn a_score_reads_as_a_percentage() {
        assert_eq!(
            [percent(0.137), percent(1.2), percent(-0.5)],
            ["14%", "100%", "0%"]
        );
    }
}
