//! Search by meaning, similar notes and SPARQL.

use super::lock;
use crate::{AppEvent, IndexError, Services};
use cerbo_core::VaultContext;
use cerbo_core::semantic::model::{self, ModelFile};
use cerbo_core::semantic::{
    self as core_semantic, Embedder, EmbeddingRefresh, FastEmbedder, HybridResults, IndexOptions, LazyEmbedder,
    QueryOutput, SearchHit, SearchOptions, SemanticError, SemanticIndex,
};
use std::cell::Cell;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

const SIMILAR_MAX_LIMIT: usize = 100;
const TEXT_SEARCH_MAX_LIMIT: usize = 50;
/// SELECT rows, or CONSTRUCT and DESCRIBE triples, the console receives.
const SPARQL_ROW_LIMIT: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticPhase {
    /// Model files fetched so far, on first use only.
    Download,
    /// Pages embedded so far.
    Embed,
    /// Every page is embedded; the similarity links are being updated.
    Similarity,
}

/// `total` is 0 for a step without a count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticProgress {
    pub phase: SemanticPhase,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SparqlResult {
    /// SELECT and ASK, in the SPARQL 1.1 JSON results format.
    Results { json: serde_json::Value, truncated: bool, limit: usize },
    /// CONSTRUCT and DESCRIBE, as Turtle.
    Graph { turtle: String, truncated: bool, limit: usize },
}

/// Queues this process's index work.
///
/// The index lock refuses a second handle even within one process and gives up
/// after a while, so without this queue a question asked while embeddings are
/// made (minutes, with the first download) would fail as if another process
/// held the index. Here it simply takes longer.
#[derive(Default)]
pub(crate) struct IndexGate {
    turn: Mutex<()>,
    pub(super) similar: Latest,
    pub(super) search: Latest,
}

impl IndexGate {
    /// Wait for this process's other index work to finish.
    pub fn hold(&self) -> MutexGuard<'_, ()> {
        lock(&self.turn)
    }

    /// The turn at once, or `None` while other index work has it.
    pub fn try_hold(&self) -> Option<MutexGuard<'_, ()>> {
        match self.turn.try_lock() {
            Ok(guard) => Some(guard),
            Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
    }
}

/// Numbers the questions of one kind: only the newest is worth its work.
#[derive(Default)]
pub(super) struct Latest(AtomicU64);

impl Latest {
    fn ticket(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn is(&self, ticket: u64) -> bool {
        self.0.load(Ordering::SeqCst) == ticket
    }
}

impl From<SemanticError> for IndexError {
    fn from(e: SemanticError) -> Self {
        let message = e.to_string();
        match e {
            SemanticError::IndexBusy => Self::Busy,
            SemanticError::NoEmbeddings => Self::NoEmbeddings,
            SemanticError::ModelUnavailable(_) => Self::ModelUnavailable { message },
            SemanticError::ReadOnlyQuery => Self::ReadOnlyQuery { message },
            SemanticError::QuerySyntax(_) => Self::QuerySyntax { message },
            SemanticError::QueryEvaluation(_) => Self::QueryEvaluation { message },
            SemanticError::ObjectNotFound(_) => Self::NotFound { message },
            _ => Self::Unavailable { message },
        }
    }
}

type Report = Arc<dyn Fn(SemanticProgress) + Send + Sync>;

/// The reports for one embedding callback: the last batch also announces the
/// step that follows it.
fn embed_reports(done: usize, total: usize) -> Vec<SemanticProgress> {
    let mut reports = vec![SemanticProgress { phase: SemanticPhase::Embed, done, total }];
    if done == total {
        reports.push(SemanticProgress { phase: SemanticPhase::Similarity, done: 0, total: 0 });
    }
    reports
}

/// Embed the pages changed since their last embedding, without a word. Only
/// for a vault that has embeddings: the person enabled them, so the model is on
/// disk. Whether a pass ran.
pub(crate) fn refresh_embeddings_quietly(gate: &IndexGate, vault_ctx: &VaultContext) -> Result<bool, SemanticError> {
    let _turn = gate.hold();
    // The handle must be closed again before the refresh opens its own.
    let enabled = SemanticIndex::open_existing(vault_ctx, IndexOptions::default())?.is_some_and(|i| i.has_embeddings());
    if !enabled {
        return Ok(false);
    }
    let mut embedder = embedder(vault_ctx.global.cache_dir.clone(), Arc::new(|_| {}));
    core_semantic::refresh_embeddings(vault_ctx, &mut embedder, IndexOptions::default())?;
    Ok(true)
}

/// The stand-in for the model that tests ask for with an environment variable.
#[cfg(feature = "test-utils")]
fn mock_embedder(cache_dir: &Path) -> Option<LazyEmbedder> {
    std::env::var_os(core_semantic::MOCK_EMBEDDER_ENV)
        .is_some_and(|v| !v.is_empty())
        .then(|| core_semantic::default_embedder(cache_dir))
}

#[cfg(not(feature = "test-utils"))]
fn mock_embedder(_cache_dir: &Path) -> Option<LazyEmbedder> {
    None
}

fn model_dir_is_given() -> bool {
    std::env::var_os(model::MODEL_DIR_ENV).is_some_and(|v| !v.is_empty())
}

/// The embedder of `cerbo similar`, loaded on first use, which also reports
/// the one download of the model.
fn embedder(cache_dir: PathBuf, report: Report) -> LazyEmbedder {
    if let Some(mock) = mock_embedder(&cache_dir) {
        return mock;
    }
    LazyEmbedder::new(model::MODEL_DIM, move || {
        // A model folder from the environment is never downloaded into.
        if !model_dir_is_given() {
            download_missing(&model::cached_model_dir(&cache_dir), &*report)?;
        }
        Ok(Box::new(FastEmbedder::load(&cache_dir)?) as Box<dyn Embedder>)
    })
}

/// An embedder that never downloads: for typing in the search box.
fn cached_embedder(cache_dir: PathBuf) -> LazyEmbedder {
    if let Some(mock) = mock_embedder(&cache_dir) {
        return mock;
    }
    LazyEmbedder::new(model::MODEL_DIM, move || {
        if !model_dir_is_given() && !model_cached(&model::cached_model_dir(&cache_dir)) {
            return Err(SemanticError::ModelUnavailable("it is not downloaded yet".into()));
        }
        Ok(Box::new(FastEmbedder::load(&cache_dir)?) as Box<dyn Embedder>)
    })
}

fn model_cached(dir: &Path) -> bool {
    model::MODEL_FILES.iter().all(|f| dir.join(f.path).exists())
}

/// Fetch the model files missing from `dir`, reporting each. The loader
/// verifies them all again.
fn download_missing(dir: &Path, report: &dyn Fn(SemanticProgress)) -> Result<(), SemanticError> {
    let total = model::MODEL_FILES.len();
    let present = model::MODEL_FILES.iter().filter(|f| dir.join(f.path).exists()).count();
    if present == total {
        return Ok(());
    }
    let tell = |done| report(SemanticProgress { phase: SemanticPhase::Download, done, total });
    tell(present);
    let done = Cell::new(present);
    let fetch = |file: &ModelFile, out: &mut File| {
        model::http_fetch(file, out)?;
        done.set(done.get() + 1);
        tell(done.get());
        Ok(())
    };
    model::ensure_cached_model(dir, &model::MODEL_FILES, &fetch)
}

impl Services {
    fn semantic_report(&self, vault: &str) -> Report {
        let (sink, vault) = (Arc::clone(&self.sink), vault.to_string());
        Arc::new(move |progress| sink(AppEvent::Semantic { vault: vault.clone(), progress }))
    }

    /// Search the text of pages by words and by meaning, at most 50. A newer
    /// search supersedes this one. Never downloads the model or embeds pages: a
    /// vault without either gets word hits and a note.
    pub fn search_text(&self, vault: &str, query: &str, limit: usize) -> Result<HybridResults, IndexError> {
        let gate = &self.local.gate;
        let ticket = gate.search.ticket();
        let vault_ctx = self.index_ctx(vault)?;
        let _turn = gate.hold();
        if !gate.search.is(ticket) {
            return Err(IndexError::Superseded);
        }
        let options = IndexOptions { refresh_embeddings: false, ..IndexOptions::default() };
        let search = SearchOptions { limit: limit.clamp(1, TEXT_SEARCH_MAX_LIMIT), ..SearchOptions::default() };
        let mut embedder = cached_embedder(vault_ctx.global.cache_dir.clone());
        Ok(core_semantic::hybrid::search(&vault_ctx, query, &search, &mut embedder, options)?)
    }

    /// Pages near `uuid` in meaning, best first, at most 100. A newer question
    /// supersedes this one. Changed pages count with their last embedding.
    pub fn similar(&self, vault: &str, uuid: &str, limit: usize) -> Result<Vec<SearchHit>, IndexError> {
        let gate = &self.local.gate;
        let ticket = gate.similar.ticket();
        let vault_ctx = self.index_ctx(vault)?;
        let _turn = gate.hold();
        if !gate.similar.is(ticket) {
            return Err(IndexError::Superseded);
        }
        let report = self.semantic_report(vault);
        let on_embed = |done: usize, total: usize| embed_reports(done, total).into_iter().for_each(|p| report(p));
        let options =
            IndexOptions { embed_progress: Some(&on_embed), refresh_embeddings: false, ..IndexOptions::default() };
        let search = SearchOptions { limit: limit.clamp(1, SIMILAR_MAX_LIMIT), ..SearchOptions::default() };
        let mut embedder = embedder(vault_ctx.global.cache_dir.clone(), Arc::clone(&report));
        Ok(core_semantic::similar(&vault_ctx, uuid, &search, &mut embedder, options)?)
    }

    /// Embed what is new; `AppEvent::Semantic` tells how far it is.
    pub fn embeddings_refresh(&self, vault: &str) -> Result<EmbeddingRefresh, IndexError> {
        let vault_ctx = self.index_ctx(vault)?;
        let _turn = self.local.gate.hold();
        let report = self.semantic_report(vault);
        let on_embed = |done: usize, total: usize| embed_reports(done, total).into_iter().for_each(|p| report(p));
        let options = IndexOptions { embed_progress: Some(&on_embed), ..IndexOptions::default() };
        let mut embedder = embedder(vault_ctx.global.cache_dir.clone(), Arc::clone(&report));
        Ok(core_semantic::refresh_embeddings(&vault_ctx, &mut embedder, options)?)
    }

    /// Run a read-only query; at most 1000 rows or triples come back.
    pub fn sparql(&self, vault: &str, query: &str) -> Result<SparqlResult, IndexError> {
        let vault_ctx = self.index_ctx(vault)?;
        let _turn = self.local.gate.hold();
        sparql_result(core_semantic::query(&vault_ctx, query, IndexOptions::default())?, SPARQL_ROW_LIMIT)
    }
}

fn sparql_result(output: QueryOutput, limit: usize) -> Result<SparqlResult, IndexError> {
    match output {
        QueryOutput::Graph(mut triples) => {
            let truncated = triples.len() > limit;
            triples.truncate(limit);
            Ok(SparqlResult::Graph { turtle: QueryOutput::Graph(triples).to_text(), truncated, limit })
        }
        QueryOutput::Solutions { variables, mut rows } => {
            let truncated = rows.len() > limit;
            rows.truncate(limit);
            let json = results_json(&QueryOutput::Solutions { variables, rows })?;
            Ok(SparqlResult::Results { json, truncated, limit })
        }
        boolean @ QueryOutput::Boolean(_) => {
            Ok(SparqlResult::Results { json: results_json(&boolean)?, truncated: false, limit })
        }
    }
}

fn results_json(output: &QueryOutput) -> Result<serde_json::Value, IndexError> {
    serde_json::from_str(&output.to_json()).map_err(|e| IndexError::Unavailable { message: e.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_keep_their_kind_and_the_core_message() {
        assert_eq!(IndexError::from(SemanticError::IndexBusy), IndexError::Busy);
        assert_eq!(IndexError::from(SemanticError::NoEmbeddings), IndexError::NoEmbeddings);
        assert_eq!(
            IndexError::from(SemanticError::QuerySyntax("line 1 column 137".into())),
            IndexError::QuerySyntax { message: "SPARQL syntax error: line 1 column 137".into() }
        );
        assert!(matches!(
            IndexError::from(SemanticError::ModelUnavailable("offline".into())),
            IndexError::ModelUnavailable { .. }
        ));
        assert!(matches!(IndexError::from(SemanticError::ReadOnlyQuery), IndexError::ReadOnlyQuery { .. }));
    }

    #[test]
    fn the_last_embed_batch_announces_the_similarity_step() {
        let embed = |done| SemanticProgress { phase: SemanticPhase::Embed, done, total: 137 };
        assert_eq!(embed_reports(32, 137), vec![embed(32)]);
        let similarity = SemanticProgress { phase: SemanticPhase::Similarity, done: 0, total: 0 };
        assert_eq!(embed_reports(137, 137), vec![embed(137), similarity]);
    }

    #[test]
    fn select_is_cut_to_the_limit_and_flagged() {
        let output = QueryOutput::Solutions { variables: vec!["p".into()], rows: vec![vec![None]; 3] };
        let Ok(SparqlResult::Results { json, truncated: true, limit: 2 }) = sparql_result(output.clone(), 2) else {
            panic!("a results document cut to 2");
        };
        assert_eq!(json["head"]["vars"], serde_json::json!(["p"]));
        assert_eq!(json["results"]["bindings"].as_array().unwrap().len(), 2);
        assert!(matches!(sparql_result(output, 3), Ok(SparqlResult::Results { truncated: false, .. })));
    }

    #[test]
    fn ask_and_construct_keep_their_form() {
        let Ok(SparqlResult::Results { json, truncated: false, .. }) = sparql_result(QueryOutput::Boolean(true), 2)
        else {
            panic!("ASK is a results document");
        };
        assert_eq!(json["boolean"], serde_json::json!(true));
        let graph = sparql_result(QueryOutput::Graph(Vec::new()), 137);
        assert!(matches!(graph, Ok(SparqlResult::Graph { truncated: false, limit: 137, .. })));
    }

    #[test]
    fn only_the_latest_question_of_a_kind_runs() {
        let gate = IndexGate::default();
        let first = gate.search.ticket();
        let similar = gate.similar.ticket();
        let second = gate.search.ticket();
        assert!(!gate.search.is(first));
        assert!(gate.search.is(second));
        assert!(gate.similar.is(similar), "searches and similar notes are counted apart");
    }

    /// Any vector will do: nothing is compared.
    struct Flat;

    impl Embedder for Flat {
        fn dim(&self) -> usize {
            model::MODEL_DIM
        }

        fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, SemanticError> {
            Ok(texts.iter().map(|_| vec![1.0; model::MODEL_DIM]).collect())
        }
    }

    #[test]
    fn the_background_pass_never_turns_embeddings_on() {
        let tmp = tempfile::tempdir().unwrap();
        let global =
            cerbo_core::CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        std::fs::create_dir_all(&global.config_dir).unwrap();
        std::fs::create_dir_all(&global.cache_dir).unwrap();
        let vault_path = tmp.path().join("v.cerbo");
        cerbo_core::vault::vault_create(&global, &vault_path, "V".into(), false).unwrap();
        let pages = cerbo_core::CerboContext { config_dir: vault_path.clone(), cache_dir: global.cache_dir.clone() };
        cerbo_core::page::page_create_with_metadata(&pages, "Berlin".into(), None, None).unwrap();
        let vault = VaultContext { vault_path, global };
        let gate = IndexGate::default();
        assert!(!refresh_embeddings_quietly(&gate, &vault).unwrap(), "there is no index yet");
        drop(SemanticIndex::open(&vault, IndexOptions::default()).unwrap());
        assert!(!refresh_embeddings_quietly(&gate, &vault).unwrap(), "nobody turned embeddings on");
        core_semantic::refresh_embeddings(&vault, &mut Flat, IndexOptions::default()).unwrap();
        // No page changed, so the model is not needed.
        assert!(refresh_embeddings_quietly(&gate, &vault).unwrap(), "a vault with embeddings is looked at");
    }

    #[test]
    fn model_cached_needs_every_file() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(!model_cached(tmp.path()));
        for f in model::MODEL_FILES.iter() {
            let path = tmp.path().join(f.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        assert!(model_cached(tmp.path()));
    }

    #[test]
    fn index_work_of_one_process_waits_instead_of_failing() {
        let gate = Arc::new(IndexGate::default());
        let turn = gate.hold();
        assert!(gate.try_hold().is_none());
        let (tx, rx) = std::sync::mpsc::channel();
        let waiter = Arc::clone(&gate);
        let handle = std::thread::spawn(move || {
            let _turn = waiter.hold();
            tx.send(()).unwrap();
        });
        assert!(rx.recv_timeout(std::time::Duration::from_millis(137)).is_err());
        drop(turn);
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        handle.join().unwrap();
    }
}
