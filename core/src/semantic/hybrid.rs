//! Hybrid search: the word ranking and the meaning ranking merged with
//! reciprocal rank fusion (change `improve-search`, design D4; spec
//! `hybrid-search`).
//!
//! Each ranking is filtered (types, annotations, memories) before its top
//! [`depth`] pages are taken, so the filters apply before the limit, and the
//! fused list is cut at the limit. Without embeddings, or when the model
//! cannot be loaded, the word ranking is returned alone with a note.

use super::embed::Embedder;
use super::lexical::WordHit;
use super::session::{IndexOptions, SemanticIndex};
use super::similarity::embed_query;
use super::{SearchHit, SearchOptions, SemanticError};
use crate::VaultContext;
use serde::Serialize;
use std::collections::HashMap;

/// The `k` of reciprocal rank fusion: a page at rank `r` of a ranking adds
/// `1 / (RRF_K + r)` to its score.
pub const RRF_K: f64 = 60.0;

/// Each ranking contributes at least this many pages to the fusion.
pub const RRF_MIN_DEPTH: usize = 50;

/// ... and at least this many times the limit.
pub const RRF_DEPTH_FACTOR: usize = 5;

/// The note of a hybrid search in a vault without embeddings.
pub const NOTE_NO_EMBEDDINGS: &str = "Embeddings are off in this vault, so these are word matches only. \
`cerbo index --embeddings` turns them on and adds matches by meaning.";

/// How many pages each ranking contributes: `N = max(50, 5·limit)`.
pub fn depth(limit: usize) -> usize {
    RRF_MIN_DEPTH.max(limit.saturating_mul(RRF_DEPTH_FACTOR))
}

/// A ranking that found a hybrid hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Ranking {
    /// The word index (BM25F, spec `full-text-search`).
    Words,
    /// The embeddings (closest in meaning).
    Meaning,
}

/// One hybrid search result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HybridHit {
    pub uuid: String,
    pub title: String,
    /// The fused score divided by the best one possible with the rankings
    /// used: 0–1, comparable within one query only.
    pub score: f32,
    /// The rankings that found the page, words first.
    pub matched: Vec<Ranking>,
    /// The heading path of the best section by meaning, for a page of
    /// several sections.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    /// About a line of text around the word match, for pages found by words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

/// What a hybrid search returns.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HybridResults {
    /// Best first, at most the limit.
    pub hits: Vec<HybridHit>,
    /// Set when only one ranking was used, saying why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl SemanticIndex {
    /// Hybrid search (spec `hybrid-search`) on an index that has caught up:
    /// the pages of the word and meaning rankings of `text`, fused, through
    /// the filters of `search` before its limit. A vault without embeddings,
    /// or a model that does not load, gives the word ranking alone and a
    /// `note`. A query in double quotes matches words literally (as
    /// `search_text`) and its unquoted text by meaning.
    pub fn search_hybrid(
        &mut self,
        text: &str,
        search: &SearchOptions,
        embedder: &mut dyn Embedder,
        options: IndexOptions<'_>,
    ) -> Result<HybridResults, SemanticError> {
        let text = text.trim();
        let meaning_text = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(text).trim();
        if search.limit == 0 || meaning_text.is_empty() {
            return Ok(HybridResults { hits: Vec::new(), note: None });
        }
        let deep = SearchOptions { limit: depth(search.limit), ..search.clone() };
        let words = self.search_words(text, &deep)?;
        let (meaning, note) = match self.meaning_hits(meaning_text, &deep, embedder, options) {
            Ok(hits) => (Some(hits), None),
            Err(SemanticError::NoEmbeddings) => (None, Some(NOTE_NO_EMBEDDINGS.to_string())),
            Err(SemanticError::ModelUnavailable(e)) => (
                None,
                Some(format!("The embedding model is unavailable ({e}), so these are word matches only.")),
            ),
            Err(e) => return Err(e),
        };
        Ok(HybridResults { hits: fuse(&words, meaning.as_deref(), search.limit), note })
    }

    /// The meaning ranking of `text`, filtered, its best `search.limit`.
    fn meaning_hits(
        &mut self,
        text: &str,
        search: &SearchOptions,
        embedder: &mut dyn Embedder,
        options: IndexOptions<'_>,
    ) -> Result<Vec<SearchHit>, SemanticError> {
        let vectors = self.meaning_vectors(embedder, options)?;
        let query = embed_query(embedder, text)?;
        self.nearest_sections(&vectors, &query, search)
    }
}

/// Merge the two rankings with reciprocal rank fusion and keep the best
/// `limit`. Ties go to the better word rank, then the better meaning rank,
/// then the UUID. `meaning` is `None` when only words were searched.
fn fuse(words: &[WordHit], meaning: Option<&[SearchHit]>, limit: usize) -> Vec<HybridHit> {
    struct Entry {
        title: String,
        word: Option<usize>,
        meaning: Option<usize>,
        section: Option<String>,
        snippet: Option<String>,
    }
    let mut entries: HashMap<&str, Entry> = HashMap::new();
    let empty = |title: &str| Entry { title: title.to_string(), word: None, meaning: None, section: None, snippet: None };
    for (rank, hit) in words.iter().enumerate() {
        let entry = entries.entry(hit.uuid.as_str()).or_insert_with(|| empty(&hit.title));
        entry.word = Some(rank + 1);
        entry.snippet = Some(hit.snippet.clone()).filter(|s| !s.is_empty());
    }
    for (rank, hit) in meaning.unwrap_or_default().iter().enumerate() {
        let entry = entries.entry(hit.uuid.as_str()).or_insert_with(|| empty(&hit.title));
        entry.meaning = Some(rank + 1);
        entry.section = hit.section.clone();
        if entry.title.is_empty() {
            entry.title = hit.title.clone();
        }
    }

    let rrf = |rank: Option<usize>| rank.map_or(0.0, |r| 1.0 / (RRF_K + r as f64));
    let rankings = if meaning.is_some() { 2.0 } else { 1.0 };
    let best = rankings / (RRF_K + 1.0);
    let mut fused: Vec<(f64, &str, Entry)> =
        entries.into_iter().map(|(uuid, e)| (rrf(e.word) + rrf(e.meaning), uuid, e)).collect();
    fused.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(a.2.word.unwrap_or(usize::MAX).cmp(&b.2.word.unwrap_or(usize::MAX)))
            .then(a.2.meaning.unwrap_or(usize::MAX).cmp(&b.2.meaning.unwrap_or(usize::MAX)))
            .then(a.1.cmp(b.1))
    });
    fused
        .into_iter()
        .take(limit)
        .map(|(score, uuid, e)| {
            let mut matched = Vec::new();
            if e.word.is_some() {
                matched.push(Ranking::Words);
            }
            if e.meaning.is_some() {
                matched.push(Ranking::Meaning);
            }
            HybridHit {
                uuid: uuid.to_string(),
                title: e.title,
                score: (score / best) as f32,
                matched,
                section: e.section,
                snippet: e.snippet,
            }
        })
        .collect()
}

/// Open the index, catch up with the vault files, and run a hybrid search:
/// `cerbo search` and the `search_hybrid` tool.
pub fn search(
    vault_ctx: &VaultContext,
    text: &str,
    search: &SearchOptions,
    embedder: &mut dyn Embedder,
    options: IndexOptions<'_>,
) -> Result<HybridResults, SemanticError> {
    let mut index = SemanticIndex::open(vault_ctx, options)?;
    index.catch_up(options.progress)?;
    index.search_hybrid(text, search, embedder, options)
}

#[cfg(test)]
mod fuse_tests {
    use super::*;

    fn word(uuid: &str) -> WordHit {
        WordHit { uuid: uuid.into(), title: uuid.to_uppercase(), score: 1.0, snippet: format!("about {uuid}") }
    }

    fn meaning(uuid: &str) -> SearchHit {
        SearchHit { uuid: uuid.into(), title: uuid.to_uppercase(), score: 0.5, section: None }
    }

    fn order(hits: &[HybridHit]) -> Vec<&str> {
        hits.iter().map(|h| h.uuid.as_str()).collect()
    }

    #[test]
    fn depth_is_at_least_fifty_and_five_times_the_limit() {
        assert_eq!(depth(1), 50);
        assert_eq!(depth(10), 50);
        assert_eq!(depth(137), 685);
    }

    /// Spec "Both agree": the best hit of both rankings is first, found by both.
    #[test]
    fn a_page_both_rankings_put_first_is_first_with_a_full_score() {
        let words = [word("a"), word("b"), word("c")];
        let meaning = [meaning("a"), meaning("d"), meaning("b")];
        let hits = fuse(&words, Some(&meaning), 10);
        assert_eq!(order(&hits), ["a", "b", "d", "c"]);
        assert_eq!(hits[0].matched, [Ranking::Words, Ranking::Meaning]);
        assert!((hits[0].score - 1.0).abs() < 1e-6, "{}", hits[0].score);
        assert_eq!(hits[2].matched, [Ranking::Meaning]);
        assert_eq!(hits[2].snippet, None);
        assert_eq!(hits[3].matched, [Ranking::Words]);
        assert_eq!(hits[3].snippet.as_deref(), Some("about c"));
        assert!(hits.windows(2).all(|w| w[0].score >= w[1].score));
        assert!(hits.iter().all(|h| (0.0..=1.0).contains(&h.score)));
    }

    /// Spec "Score of a hit": the fused sum over the best possible sum.
    #[test]
    fn the_score_is_the_fused_sum_over_the_best_possible() {
        let words = [word("a"), word("b")];
        let meaning = [meaning("c"), meaning("d"), meaning("a")];
        let hits = fuse(&words, Some(&meaning), 10);
        assert_eq!(hits[0].uuid, "a");
        let expected = (1.0 / 61.0 + 1.0 / 63.0) / (2.0 / 61.0);
        assert!((f64::from(hits[0].score) - expected).abs() < 1e-6, "{}", hits[0].score);
        assert!((hits[0].score - 0.984).abs() < 1e-3);
    }

    /// The order depends on ranks only; equal fused scores go to the better
    /// word rank.
    #[test]
    fn ties_go_to_the_better_word_rank() {
        let words = [word("w1"), word("w2")];
        let meaning = [meaning("m1"), meaning("m2")];
        let hits = fuse(&words, Some(&meaning), 3);
        assert_eq!(order(&hits), ["w1", "m1", "w2"]);
    }

    #[test]
    fn words_alone_score_against_one_ranking() {
        let hits = fuse(&[word("a"), word("b")], None, 10);
        assert_eq!(order(&hits), ["a", "b"]);
        assert!((hits[0].score - 1.0).abs() < 1e-6);
        assert!(hits.iter().all(|h| h.matched == [Ranking::Words]));
    }

    #[test]
    fn hits_serialise_with_lowercase_rankings_and_without_empty_fields() {
        let hits = fuse(&[], Some(&[meaning("a")]), 10);
        let json = serde_json::to_value(HybridResults { hits, note: None }).unwrap();
        assert_eq!(json["hits"][0]["matched"], serde_json::json!(["meaning"]));
        assert!(json["hits"][0].get("snippet").is_none() && json["hits"][0].get("section").is_none());
        assert!(json.get("note").is_none());
    }
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use crate::rdf::{self, object_iri};
    use crate::semantic::embed::MockEmbedder;
    use crate::semantic::{refresh_embeddings, LazyEmbedder};
    use crate::CerboContext;
    use oxigraph::model::{Literal, NamedNode, Term, Triple};
    use std::fs;
    use tempfile::TempDir;

    /// [`MockEmbedder`] with synonyms: each word of a group is embedded as
    /// the group's first word, so a description can match a page by meaning
    /// without sharing a word with it.
    struct Concepts {
        mock: MockEmbedder,
        groups: Vec<Vec<&'static str>>,
    }

    impl Concepts {
        fn new(groups: &[&[&'static str]]) -> Self {
            Self { mock: MockEmbedder::default(), groups: groups.iter().map(|g| g.to_vec()).collect() }
        }

        fn canonical(&self, text: &str) -> String {
            text.split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(|w| {
                    let w = w.to_lowercase();
                    self.groups.iter().find(|g| g.contains(&w.as_str())).map_or(w, |g| g[0].to_string())
                })
                .collect::<Vec<_>>()
                .join(" ")
        }
    }

    impl Embedder for Concepts {
        fn dim(&self) -> usize {
            self.mock.dim()
        }

        fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, SemanticError> {
            let texts: Vec<String> = texts.iter().map(|t| self.canonical(t)).collect();
            self.mock.embed(&texts)
        }
    }

    struct Vault {
        _tmp: TempDir,
        ctx: VaultContext,
        next: usize,
    }

    impl Vault {
        fn new() -> Self {
            let tmp = TempDir::new().unwrap();
            let vault_path = tmp.path().join("vault");
            fs::create_dir_all(crate::layout::objects_dir(&vault_path)).unwrap();
            crate::vault_identity::write(&vault_path, &crate::vault_identity::new_id()).unwrap();
            let ctx = VaultContext {
                vault_path,
                global: CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") },
            };
            Self { _tmp: tmp, ctx, next: 0 }
        }

        /// Write a page as plain files; `class` is an extra `rdf:type` IRI
        /// and `place` adds a `schema:Place` annotation. UUIDs are sequential.
        fn write(&mut self, title: &str, body: &str, class: Option<&str>, place: bool) -> String {
            self.next += 1;
            let uuid = format!("00000000-0000-4000-8000-{:012}", self.next);
            let dir = self.ctx.object_path(&uuid);
            fs::create_dir_all(&dir).unwrap();
            let mut triples = vec![
                Triple::new(object_iri(&uuid), rdf::rdf_type(), Term::from(rdf::schema("NoteDigitalDocument"))),
                Triple::new(object_iri(&uuid), rdf::schema("name"), Term::from(Literal::new_simple_literal(title))),
            ];
            if let Some(class) = class {
                triples.push(Triple::new(object_iri(&uuid), rdf::rdf_type(), Term::from(NamedNode::new(class).unwrap())));
            }
            fs::write(dir.join("meta.ttl"), rdf::serialize(&triples)).unwrap();
            fs::write(dir.join("page.md"), body).unwrap();
            if place {
                let annotation = format!(
                    "@prefix schema: <https://schema.org/> .\n\
                     <cerbo:///{uuid}> schema:mentions [ a schema:Place ; schema:name \"Somewhere\" ] .\n"
                );
                fs::write(dir.join("annotations.ttl"), annotation).unwrap();
            }
            uuid
        }

        fn page(&mut self, title: &str, body: &str) -> String {
            self.write(title, body, None, false)
        }

        /// Turn embeddings on, as `cerbo index --embeddings` does.
        fn embed(&self, embedder: &mut dyn Embedder) {
            refresh_embeddings(&self.ctx, embedder, IndexOptions::default()).unwrap();
        }

        fn search(&self, query: &str, embedder: &mut dyn Embedder) -> HybridResults {
            search(&self.ctx, query, &SearchOptions::default(), embedder, IndexOptions::default()).unwrap()
        }
    }

    fn uuids(results: &HybridResults) -> Vec<&str> {
        results.hits.iter().map(|h| h.uuid.as_str()).collect()
    }

    /// Spec "Exact name found" and "Both agree": meaning alone ranks a page
    /// about gadgets first, but the page named by the query wins.
    #[test]
    fn an_exact_name_is_first() {
        let mut vault = Vault::new();
        let gadgets = vault.page("Gadget shelf", "Gadget gadget gadget, every gadget on one shelf.");
        let widget = vault.page("Widget 137", "A small blue part.");
        vault.page("Sourdough", "Flour, water and salt.");
        let mut concepts = Concepts::new(&[&["gadget", "widget"]]);
        vault.embed(&mut concepts);

        let meaning = crate::semantic::search(
            &vault.ctx,
            "Widget 137",
            &SearchOptions::default(),
            &mut concepts,
            IndexOptions::default(),
        )
        .unwrap();
        assert_eq!(meaning[0].uuid, gadgets, "the test needs meaning to prefer the other page");

        let results = vault.search("Widget 137", &mut concepts);
        assert_eq!(results.note, None);
        assert_eq!(uuids(&results)[..2], [widget.as_str(), gadgets.as_str()]);
        assert_eq!(results.hits[0].matched, [Ranking::Words, Ranking::Meaning]);
        assert_eq!(results.hits[0].title, "Widget 137");
        assert!(results.hits[0].snippet.is_some());
        assert_eq!(results.hits[1].matched, [Ranking::Meaning]);
    }

    /// Spec "Description found": no word of the query is on the page.
    #[test]
    fn a_description_is_found_by_meaning() {
        let mut vault = Vault::new();
        vault.page("Berlin", "Museums on the Spree.");
        let scale = vault.page("Kitchen scale", "Digital, up to five kilograms, with a tare button.");
        vault.page("Cats", "They sleep most of the day.");
        let mut concepts = Concepts::new(&[&["kitchen", "weighing", "flour", "bread"]]);
        vault.embed(&mut concepts);

        let results = vault.search("weighing flour for bread", &mut concepts);
        assert_eq!(results.note, None);
        let hit = results.hits.iter().find(|h| h.uuid == scale).expect("the kitchen scale is found");
        assert_eq!(hit.matched, [Ranking::Meaning]);
        assert_eq!(results.hits[0].uuid, scale);
    }

    /// Spec "Vault without embeddings": words alone, with a note, no error.
    #[test]
    fn without_embeddings_it_falls_back_to_words() {
        let mut vault = Vault::new();
        let bread = vault.page("Sourdough", "Bread from flour, water and salt.");
        vault.page("Berlin", "Museums on the Spree.");
        let mut mock = MockEmbedder::default();

        let results = vault.search("bread", &mut mock);
        assert_eq!(uuids(&results), [bread.as_str()]);
        assert_eq!(results.hits[0].matched, [Ranking::Words]);
        assert!((results.hits[0].score - 1.0).abs() < 1e-6);
        let note = results.note.expect("a note says why");
        assert!(note.contains("cerbo index --embeddings"), "{note}");
        assert!(mock.embedded.is_empty(), "nothing is embedded without embeddings");
    }

    /// A vault with embeddings whose model does not load answers by words.
    #[test]
    fn a_model_that_does_not_load_falls_back_to_words() {
        let mut vault = Vault::new();
        let bread = vault.page("Sourdough", "Bread from flour, water and salt.");
        vault.embed(&mut MockEmbedder::default());
        let dim = MockEmbedder::default().dim();
        let mut broken =
            LazyEmbedder::new(dim, || Err(SemanticError::ModelUnavailable("no model files".into())));

        let results = vault.search("bread", &mut broken);
        assert_eq!(uuids(&results), [bread.as_str()]);
        assert_eq!(results.hits[0].matched, [Ranking::Words]);
        assert!(results.note.expect("a note").contains("no model files"));
    }

    /// Spec "Filtered hybrid search": the filters and the memory filter run
    /// before the limit, even when the pages that pass rank below the depth
    /// of both rankings.
    #[test]
    fn filters_apply_before_the_limit() {
        let mut vault = Vault::new();
        for i in 0..60 {
            vault.page(&format!("City {i}"), "city city city city");
        }
        let places: Vec<String> = (0..5)
            .map(|i| vault.write(&format!("Region {i}"), "A long text that names the city only once, among other words.", None, true))
            .collect();
        let memory = vault.write("City memory", "city city city city city", Some(&format!("{}AgentMemory", rdf::NS_CERBO)), true);
        vault.embed(&mut MockEmbedder::default());

        let options = SearchOptions { limit: 3, annotated: vec!["schema:Place".into()], ..SearchOptions::default() };
        let results =
            search(&vault.ctx, "city", &options, &mut MockEmbedder::default(), IndexOptions::default()).unwrap();
        assert_eq!(results.hits.len(), 3, "{results:?}");
        assert!(results.hits.iter().all(|h| places.contains(&h.uuid)), "{results:?}");
        assert!(results.hits.iter().all(|h| h.matched == [Ranking::Words, Ranking::Meaning]));

        let all = SearchOptions { limit: 100, ..SearchOptions::default() };
        let results = search(&vault.ctx, "city", &all, &mut MockEmbedder::default(), IndexOptions::default()).unwrap();
        assert_eq!(results.hits.len(), 65);
        assert!(!uuids(&results).contains(&memory.as_str()), "memories are left out");
    }

    #[test]
    fn an_empty_query_finds_nothing() {
        let mut vault = Vault::new();
        vault.page("Sourdough", "Bread.");
        vault.embed(&mut MockEmbedder::default());
        let mut mock = MockEmbedder::default();
        assert!(vault.search("  ", &mut mock).hits.is_empty());
        assert!(vault.search("\"\"", &mut mock).hits.is_empty());
        assert!(mock.embedded.is_empty());
    }
}
