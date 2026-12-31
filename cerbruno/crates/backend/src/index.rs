//! Questions to the index of a vault: SPARQL, links, search. Each call opens
//! the index, catches up with the files, answers and lets go of it, so call
//! them only on the `Index` lane.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use cerbo_core::VaultContext;
use cerbo_core::class_pages::{self, ClassPages};
use cerbo_core::prefix_map::PrefixMap;
use cerbo_core::semantic::hybrid::{self, HybridResults};
use cerbo_core::semantic::model::{self, ModelFile};
use cerbo_core::semantic::{
    self, BacklinkEntry, Embedder, IndexOptions, LazyEmbedder, QueryOutput, SearchHit,
    SearchOptions, SemanticError, SemanticIndex,
};
use uuid::Uuid;

use crate::VaultSession;

/// When to ask again after [`IndexError::Busy`].
pub const ASK_AGAIN: Duration = Duration::from_secs(2);

/// Keeps only the newest of questions that replace each other, such as the
/// searches while somebody types. Ask on the window's thread, and look in the
/// job, before the work, whether the question still counts.
#[derive(Debug, Clone, Default)]
pub struct Latest(Arc<AtomicU64>);

pub struct Question {
    latest: Arc<AtomicU64>,
    number: u64,
}

impl Latest {
    pub fn ask(&self) -> Question {
        Question {
            latest: self.0.clone(),
            number: self.0.fetch_add(1, Ordering::SeqCst) + 1,
        }
    }
}

impl Question {
    pub fn is_latest(&self) -> bool {
        self.latest.load(Ordering::SeqCst) == self.number
    }
}

/// Why the index did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexError {
    /// Another program uses the index: ask again later.
    Busy,
    /// The person has not switched embeddings on for this vault.
    NoEmbeddings,
    Failed(String),
}

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IndexError::Busy => f.write_str("The index is temporarily unavailable."),
            IndexError::NoEmbeddings => f.write_str("This vault has no embeddings yet."),
            IndexError::Failed(e) => f.write_str(e),
        }
    }
}

impl From<SemanticError> for IndexError {
    fn from(e: SemanticError) -> Self {
        match e {
            SemanticError::IndexBusy => IndexError::Busy,
            SemanticError::NoEmbeddings => IndexError::NoEmbeddings,
            other => IndexError::Failed(other.to_string()),
        }
    }
}

/// How far switching embeddings on has come: files of the model, then pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddingStep {
    Download { done: usize, total: usize },
    Embed { done: usize, total: usize },
    Compare,
}

pub fn sparql(vault: &VaultSession, text: &str) -> Result<QueryOutput, IndexError> {
    Ok(semantic::query(
        &vault.index_ctx(),
        text,
        IndexOptions::default(),
    )?)
}

/// Keep at most `limit` rows or triples. True when there were more.
pub fn cut(output: &mut QueryOutput, limit: usize) -> bool {
    fn cut<T>(all: &mut Vec<T>, limit: usize) -> bool {
        let more = all.len() > limit;
        all.truncate(limit);
        more
    }
    match output {
        QueryOutput::Solutions { rows, .. } => cut(rows, limit),
        QueryOutput::Graph(triples) => cut(triples, limit),
        QueryOutput::Boolean(_) => false,
    }
}

/// The prefixes a query can use and what they stand for. Reads one file, not
/// the index, so it is for the `Files` lane.
pub fn prefixes(vault: &VaultSession) -> Result<BTreeMap<String, String>, String> {
    let map = PrefixMap::load_vault(&vault.index_ctx())?;
    // A prefix of the vault comes later than the built-in one it replaces.
    Ok(semantic::query_prefixes(&map, &vault.id)
        .into_iter()
        .collect())
}

/// The pages of `class`, or every page with a note when the index is not free
/// at once. It never waits, so it is for the `Free` lane: on this one it would
/// stand behind the work it must not wait for.
pub fn pages_of_class(vault: &VaultSession, class: &str) -> Result<ClassPages, String> {
    class_pages::pages_of_class(&vault.index_ctx(), &vault.ctx(), class)
}

/// The objects that link to `uuid`.
pub fn links_to(vault: &VaultSession, uuid: &str) -> Result<Vec<BacklinkEntry>, IndexError> {
    Ok(semantic::backlinks(
        &vault.index_ctx(),
        uuid,
        IndexOptions::default(),
    )?)
}

/// The objects `uuid` links to.
pub fn links_from(vault: &VaultSession, uuid: &str) -> Result<Vec<BacklinkEntry>, IndexError> {
    let ctx = vault.index_ctx();
    // The form the index uses.
    let uuid = Uuid::parse_str(uuid)
        .map(|u| u.to_string())
        .ok()
        .filter(|u| ctx.object_path(u).is_dir())
        .ok_or_else(|| SemanticError::ObjectNotFound(uuid.to_owned()))?;
    let mut index = SemanticIndex::open(&ctx, IndexOptions::default())?;
    index.catch_up(None)?;
    Ok(index.outgoing_links(&uuid)?)
}

/// The pages closest in meaning to `uuid`, best first. A page changed lately is
/// compared as it was at the last embedding, which happens in the background.
pub fn similar(
    vault: &VaultSession,
    uuid: &str,
    limit: usize,
) -> Result<Vec<SearchHit>, IndexError> {
    let ctx = vault.index_ctx();
    let mut model = Model::on_disk(&ctx.global.cache_dir);
    Ok(semantic::similar(
        &ctx,
        uuid,
        &up_to(limit),
        &mut model,
        as_embedded(),
    )?)
}

/// Pages by words and, where the vault has embeddings and the model is here, by
/// meaning. Otherwise the results carry a note that says so.
pub fn search(vault: &VaultSession, text: &str, limit: usize) -> Result<HybridResults, IndexError> {
    let ctx = vault.index_ctx();
    let mut model = Model::on_disk(&ctx.global.cache_dir);
    Ok(hybrid::search(
        &ctx,
        text,
        &up_to(limit),
        &mut model,
        as_embedded(),
    )?)
}

fn up_to(limit: usize) -> SearchOptions {
    SearchOptions {
        limit,
        ..SearchOptions::default()
    }
}

/// Answer with the embeddings there are: the model would take too long.
fn as_embedded() -> IndexOptions<'static> {
    IndexOptions {
        refresh_embeddings: false,
        ..IndexOptions::default()
    }
}

/// Download the model when it is missing and embed every changed page.
pub fn enable_embeddings(
    vault: &VaultSession,
    progress: &dyn Fn(EmbeddingStep),
) -> Result<(), IndexError> {
    let embedded = |done, total| {
        progress(EmbeddingStep::Embed { done, total });
        if done == total {
            progress(EmbeddingStep::Compare);
        }
    };
    let options = IndexOptions {
        embed_progress: Some(&embedded),
        ..IndexOptions::default()
    };
    let ctx = vault.index_ctx();
    let dir = model::cached_model_dir(&ctx.global.cache_dir);
    let mut model = Model {
        embedder: semantic::default_embedder(&ctx.global.cache_dir),
        prepare: Some(Box::new(move || download_missing(&dir, progress))),
    };
    semantic::refresh_embeddings(&ctx, &mut model, options)?;
    Ok(())
}

/// Embed the changed pages of a vault that has embeddings already.
pub(crate) fn embed_changed(ctx: &VaultContext) -> Result<(), IndexError> {
    let enabled = SemanticIndex::open_existing(ctx, IndexOptions::default())?
        .is_some_and(|index| index.has_embeddings());
    if enabled {
        let mut model = Model::on_disk(&ctx.global.cache_dir);
        semantic::refresh_embeddings(ctx, &mut model, IndexOptions::default())?;
    }
    Ok(())
}

/// The model of core, with something to do before it is loaded. Alone it would
/// download its files without telling anybody.
struct Model<'a> {
    embedder: LazyEmbedder,
    prepare: Option<Box<dyn Fn() -> Result<(), SemanticError> + 'a>>,
}

impl Model<'_> {
    /// Fails instead of downloading.
    fn on_disk(cache_dir: &Path) -> Model<'static> {
        let dir = model::cached_model_dir(cache_dir);
        Model {
            embedder: semantic::default_embedder(cache_dir),
            prepare: Some(Box::new(move || match missing_files(&dir) {
                0 => Ok(()),
                _ => Err(SemanticError::ModelUnavailable(
                    "it is not downloaded yet".into(),
                )),
            })),
        }
    }
}

impl Embedder for Model<'_> {
    fn dim(&self) -> usize {
        self.embedder.dim()
    }

    fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, SemanticError> {
        // The environment can name a model, which is taken as it is, or in
        // tests a stand-in, told by its width.
        let given = std::env::var_os(model::MODEL_DIR_ENV).is_some_and(|dir| !dir.is_empty())
            || self.dim() != model::MODEL_DIM;
        if let Some(prepare) = &self.prepare
            && !given
        {
            prepare()?;
        }
        self.prepare = None;
        self.embedder.embed(texts)
    }
}

fn missing_files(dir: &Path) -> usize {
    let files = model::MODEL_FILES.iter();
    files.filter(|f| !dir.join(f.path).exists()).count()
}

fn download_missing(dir: &Path, progress: &dyn Fn(EmbeddingStep)) -> Result<(), SemanticError> {
    let total = model::MODEL_FILES.len();
    let done = Cell::new(total - missing_files(dir));
    if done.get() == total {
        return Ok(());
    }
    let tell = || {
        let done = done.get();
        progress(EmbeddingStep::Download { done, total });
    };
    tell();
    let fetch = |file: &ModelFile, out: &mut File| {
        model::http_fetch(file, out)?;
        done.set(done.get() + 1);
        tell();
        Ok(())
    };
    model::ensure_cached_model(dir, &model::MODEL_FILES, &fetch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_question_replaces_the_older_ones() {
        let searches = Latest::default();
        let first = searches.ask();
        assert!(first.is_latest());
        let second = searches.ask();
        assert!(!first.is_latest());
        assert!(second.is_latest());
        // Other questions have a count of their own.
        Latest::default().ask();
        assert!(second.is_latest());
    }

    #[test]
    fn long_answers_are_cut_and_say_so() {
        let mut rows = QueryOutput::Solutions {
            variables: vec!["page".into()],
            rows: vec![vec![None]; 137],
        };
        assert!(!cut(&mut rows, 137));
        assert!(cut(&mut rows, 100));
        let QueryOutput::Solutions { rows, .. } = rows else {
            unreachable!()
        };
        assert_eq!(rows.len(), 100);
        assert!(!cut(&mut QueryOutput::Boolean(true), 0));
    }
}
