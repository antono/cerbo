//! Embeddings inside the index: the lazy refresh (design D6), implicit
//! similarity links (D7) and graph-filtered nearest-neighbour search (D8).
//!
//! Saving a page never runs the model. Commands that load the model anyway
//! first re-embed the pages whose passage (title, type labels, text) changed, drop the vectors
//! of vanished pages, and rewrite the similarity links those pages touch.

use super::embed::{query_text, EmbedProgress, Embedder};
use super::fingerprints::Fingerprints;
use super::graph::OxigraphIndex;
use super::passage::Passage;
use super::query::{query_prefixes, QueryOutput};
use super::session::{IndexOptions, SemanticIndex};
use super::vectors::{FlatVectors, PageVectors, SectionMatch, VectorIndex};
use super::{GraphIndex, SemanticError};
use crate::prefix_map::PrefixMap;
use crate::rdf::{self, NS_CERBO, NS_SCHEMA};
use crate::VaultContext;
use oxigraph::model::{NamedNode, Term};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

/// Similarity links kept per page (design D7).
pub const SIMILARITY_NEIGHBOURS: usize = 5;
/// A link needs a cosine at least this many standard deviations above the
/// mean score of random page pairs (change `improve-search`, design D6).
pub const SIMILARITY_SIGMAS: f32 = 3.0;
/// Vaults with fewer pages get no similarity links: their pair statistics
/// mean nothing (change `improve-search`, design D6).
pub const SIMILARITY_MIN_PAGES: usize = 20;
/// Page pairs sampled for the statistics; a vault with fewer pairs uses all.
pub const SIMILARITY_SAMPLE_PAIRS: usize = 2000;
/// Seed of the pair sample, fixed so a refresh is repeatable.
const SIMILARITY_SEED: u64 = 137;
/// How far the threshold of new statistics may move from the one the links
/// were made with before every link is computed again; below it, links are
/// updated only around the changed pages, with the old statistics.
const SIMILARITY_RELINK_TOLERANCE: f32 = 0.01;

/// Texts (sections) embedded per model call.
const EMBED_BATCH: usize = 32;
/// Candidates fetched per wanted result, and the widening factor (design D8).
const CANDIDATE_FACTOR: usize = 10;
/// Candidates per `VALUES` block, to keep each filter query small.
const VALUES_CHUNK: usize = 1000;
/// Threads computing similarity links after a large refresh.
const SIMILARITY_THREADS: usize = 8;

/// What an embedding refresh changed.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct EmbeddingRefresh {
    /// Pages embedded because they are new or their content changed.
    pub embedded: usize,
    /// Vectors dropped because their page is gone.
    pub removed: usize,
}

/// One search result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchHit {
    pub uuid: String,
    pub title: String,
    /// Cosine similarity to the query, higher is closer.
    pub score: f32,
    /// The heading path (` › `-joined) of the section that matched, for a
    /// page embedded in sections (change `improve-search`, design D2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

/// The spread of cosine scores between random page pairs of a vault, which
/// sets the similarity-link threshold (change `improve-search`, design D6).
/// Stored in the index state with the links it made.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SimilarityStats {
    /// Pages (page vectors) when the statistics were taken.
    pub pages: usize,
    /// Pairs the statistics were taken over.
    pub pairs: usize,
    /// Mean cosine of the pairs.
    pub mean: f32,
    /// Standard deviation of their cosines.
    pub std_dev: f32,
}

impl SimilarityStats {
    /// The lowest score of a similarity link, μ + 3σ, and always above μ, so
    /// pages that all score alike (σ = 0) are not linked; `None` below
    /// [`SIMILARITY_MIN_PAGES`] pages, where no page is linked.
    pub fn threshold(&self) -> Option<f32> {
        (self.pages >= SIMILARITY_MIN_PAGES)
            .then(|| (self.mean + SIMILARITY_SIGMAS * self.std_dev).max(self.mean.next_up()))
    }

    /// The statistics of `vectors`: every pair when there are at most
    /// [`SIMILARITY_SAMPLE_PAIRS`], otherwise that many random pairs drawn with
    /// a fixed seed.
    pub fn sample(vectors: &FlatVectors) -> Self {
        let mut uuids = vectors.uuids();
        uuids.sort();
        let rows: Vec<&[f32]> = uuids.iter().filter_map(|u| vectors.get(u)).collect();
        let n = rows.len();
        let all = n * n.saturating_sub(1) / 2;
        let mut scores: Vec<f64> = Vec::with_capacity(all.min(SIMILARITY_SAMPLE_PAIRS));
        let cosine = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum::<f64>();
        if all <= SIMILARITY_SAMPLE_PAIRS {
            for i in 0..n {
                for j in i + 1..n {
                    scores.push(cosine(rows[i], rows[j]));
                }
            }
        } else {
            let mut state = SIMILARITY_SEED;
            for _ in 0..SIMILARITY_SAMPLE_PAIRS {
                let i = (splitmix64(&mut state) % n as u64) as usize;
                let mut j = (splitmix64(&mut state) % (n as u64 - 1)) as usize;
                if j >= i {
                    j += 1;
                }
                scores.push(cosine(rows[i], rows[j]));
            }
        }
        let pairs = scores.len();
        let (mean, std_dev) = if pairs == 0 {
            (0.0, 0.0)
        } else {
            let mean = scores.iter().sum::<f64>() / pairs as f64;
            let variance = scores.iter().map(|s| (s - mean).powi(2)).sum::<f64>() / pairs as f64;
            (mean, variance.sqrt())
        };
        Self { pages: n, pairs, mean: mean as f32, std_dev: std_dev as f32 }
    }

    /// True when links made with `self` must all be made again with `new`:
    /// one of them links pages and the other does not, or their thresholds
    /// differ by more than [`SIMILARITY_RELINK_TOLERANCE`].
    fn needs_relink(&self, new: &Self) -> bool {
        match (self.threshold(), new.threshold()) {
            (Some(old), Some(new)) => (old - new).abs() > SIMILARITY_RELINK_TOLERANCE,
            (None, None) => false,
            _ => true,
        }
    }
}

/// The next number of the SplitMix64 sequence at `state`.
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// What a search returns and which pages it may return.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOptions {
    /// At most this many results.
    pub limit: usize,
    /// Keep only objects with every one of these `rdf:type`s
    /// (`prefix:Class` or an IRI).
    pub types: Vec<String>,
    /// Keep only pages carrying an annotation of every one of these types.
    pub annotated: Vec<String>,
    /// Leave agent memories (`cerbo:AgentMemory`) out, before the limit is
    /// taken, so they never take a result slot (change `improve-search`,
    /// design D5). True by default.
    pub exclude_memories: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self { limit: 10, types: Vec::new(), annotated: Vec::new(), exclude_memories: true }
    }
}

/// What [`SemanticIndex::embedding_status`] counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingStatus {
    /// Live pages, memories left out.
    pub pages: usize,
    /// Live memories.
    pub memories: usize,
    /// Pages that have vectors, current or not.
    pub embedded_pages: usize,
    /// Memories that have vectors, current or not.
    pub embedded_memories: usize,
    /// Pages whose passage changed since their last embedding, or that have
    /// none yet, in a vault with embeddings.
    pub stale_pages: usize,
}

impl SemanticIndex {
    /// True once `cerbo index --embeddings` has run on this vault: the live
    /// generation has a vector file.
    pub fn has_embeddings(&self) -> bool {
        self.location.vectors_path(self.state.generation).exists()
    }

    /// The live generation's vectors, or an empty table of width `dim`.
    fn load_vectors(&self, dim: usize) -> PageVectors {
        let path = self.location.vectors_path(self.state.generation);
        match PageVectors::load(&path) {
            Ok(Some(vectors)) if vectors.dim() == dim => vectors,
            Ok(Some(vectors)) => {
                eprintln!(
                    "Warning: re-embedding every page, the vectors have width {} instead of {dim}",
                    vectors.dim()
                );
                PageVectors::new(dim)
            }
            Ok(None) => PageVectors::new(dim),
            Err(e) => {
                eprintln!("Warning: re-embedding every page: {e}");
                PageVectors::new(dim)
            }
        }
    }

    /// Re-embed every page whose passage (design D1 of `improve-search`) changed since its last
    /// embedding, drop the vectors of vanished pages, and update the
    /// similarity links (design D6, D7). Creates the vault's embeddings on
    /// first use. Call after a catch-up, so titles and pages are current.
    pub fn refresh_embeddings(
        &mut self,
        embedder: &mut dyn Embedder,
        progress: EmbedProgress<'_>,
    ) -> Result<EmbeddingRefresh, SemanticError> {
        self.refresh(embedder, progress).map(|(report, _)| report)
    }

    fn refresh(
        &mut self,
        embedder: &mut dyn Embedder,
        progress: EmbedProgress<'_>,
    ) -> Result<(EmbeddingRefresh, PageVectors), SemanticError> {
        let mut vectors = self.load_vectors(embedder.dim());
        let titles = self.titles()?;
        let headers = self.passage_headers()?;

        let pages = self.page_uuids();

        let mut hashes = BTreeMap::new();
        let mut headings: BTreeMap<String, Vec<String>> = BTreeMap::new();
        // Page, its section texts, its passage hash and its section headings.
        let mut todo: Vec<(String, Vec<String>, String, Vec<String>)> = Vec::new();
        for uuid in &pages {
            let path = self.objects_dir.join(uuid).join("page.md");
            let body = match std::fs::read_to_string(&path) {
                Ok(body) => body,
                Err(e) => {
                    // Keep what the page had; the next refresh tries again.
                    eprintln!("Warning: {} not embedded: {e}", path.display());
                    if let Some(old) = self.state.content_hashes.get(uuid) {
                        hashes.insert(uuid.clone(), old.clone());
                    }
                    if let Some(old) = self.state.section_headings.get(uuid) {
                        headings.insert(uuid.clone(), old.clone());
                    }
                    continue;
                }
            };
            let passage = page_passage(uuid, &titles, &headers, &body);
            let hash = passage.hash();
            if self.state.content_hashes.get(uuid) == Some(&hash) && vectors.has_page(uuid) {
                hashes.insert(uuid.clone(), hash);
                if let Some(old) = self.state.section_headings.get(uuid) {
                    headings.insert(uuid.clone(), old.clone());
                }
            } else {
                todo.push((uuid.clone(), passage.texts(), hash, passage.headings()));
            }
        }

        let live: HashSet<&String> = pages.iter().collect();
        let removed: Vec<String> = vectors.page_ids().into_iter().filter(|u| !live.contains(u)).collect();
        // Pages a removed page may have been among the closest of: their
        // lists get a replacement. The trash already dropped the links
        // themselves, so the graph no longer names these pages.
        let mut neighbours = BTreeSet::new();
        let page_vectors = vectors.pages();
        let old_threshold = link_threshold(self.state.similarity_stats.as_ref());
        for uuid in &removed {
            if let Some(v) = page_vectors.get(uuid) {
                neighbours.extend(page_vectors.above(v, old_threshold, Some(uuid)).into_iter().map(|(n, _)| n));
            }
        }
        for uuid in &removed {
            vectors.remove_page(uuid);
        }

        // Whole pages per model call, about EMBED_BATCH sections each, so a
        // page's sections and its mean are stored together.
        let total = todo.len();
        let mut done = 0;
        let mut start = 0;
        while start < todo.len() {
            let mut end = start;
            let mut count = 0;
            while end < todo.len() && (end == start || count + todo[end].1.len() <= EMBED_BATCH) {
                count += todo[end].1.len();
                end += 1;
            }
            let batch = &todo[start..end];
            let texts: Vec<String> = batch.iter().flat_map(|(_, texts, _, _)| texts.iter().cloned()).collect();
            let mut embedded = embedder.embed(&texts)?.into_iter();
            for (uuid, texts, hash, page_headings) in batch {
                let sections: Vec<Vec<f32>> = embedded.by_ref().take(texts.len()).collect();
                if sections.len() != texts.len() {
                    return Err(SemanticError::ModelUnavailable("the model returned too few vectors".into()));
                }
                vectors.set_page(uuid, &sections);
                hashes.insert(uuid.clone(), hash.clone());
                if page_headings.iter().any(|h| !h.is_empty()) {
                    headings.insert(uuid.clone(), page_headings.clone());
                }
            }
            done += batch.len();
            start = end;
            if let Some(report) = progress {
                report(done, total);
            }
        }

        // Links, then vectors, then hashes: until the hashes are saved, a
        // failure or crash only makes the next refresh embed these pages and
        // drop those vectors again, and so retry their links too.
        let changed: Vec<String> = todo.into_iter().map(|(uuid, _, _, _)| uuid).collect();
        let (stats, relink) = self.similarity_plan(vectors.pages(), &changed, &removed);
        let threshold = link_threshold(stats.as_ref());
        self.update_similarity(vectors.pages(), &changed, &removed, &neighbours, threshold, relink)?;
        vectors.save(&self.location.vectors_path(self.state.generation))?;
        self.state.content_hashes = hashes;
        self.state.section_headings = headings;
        self.state.similarity_stats = stats;
        self.state.save(&self.location.state_path())?;
        Ok((EmbeddingRefresh { embedded: changed.len(), removed: removed.len() }, vectors))
    }

    /// The live objects with a `page.md` (pages and memories), sorted; the
    /// fingerprint table knows both (slot 2 is `page.md`).
    fn page_uuids(&self) -> Vec<String> {
        let mut pages: Vec<String> = self
            .fingerprints
            .iter()
            .filter(|(_, stamp)| stamp[2].is_some())
            .map(|(uuid, _)| uuid.clone())
            .collect();
        pages.sort();
        pages
    }

    /// The live objects of type `cerbo:AgentMemory`.
    fn memory_uuids(&self) -> Result<HashSet<String>, SemanticError> {
        let sparql = format!("SELECT DISTINCT ?m WHERE {{ ?m a <{NS_CERBO}AgentMemory> }}");
        let QueryOutput::Solutions { rows, .. } = self.live_graph().query(&sparql, &[])? else {
            unreachable!("a SELECT always yields solutions");
        };
        Ok(rows
            .iter()
            .filter_map(|row| match &row[0] {
                Some(Term::NamedNode(node)) => rdf::uuid_in_vault(node.as_str(), &self.location.vault_id).map(|uuid| uuid.to_string()),
                _ => None,
            })
            .collect())
    }

    /// How the embeddings stand against the pages as last indexed: pages and
    /// memories counted apart, and the pages whose passage changed since its
    /// last embedding (change `improve-search`, task 4.2). Reads the pages but
    /// embeds nothing. A vault without embeddings has no stale pages.
    pub fn embedding_status(&self) -> Result<EmbeddingStatus, SemanticError> {
        let memories = self.memory_uuids()?;
        let with_embeddings = self.has_embeddings();
        let (titles, headers) =
            if with_embeddings { (self.titles()?, self.passage_headers()?) } else { Default::default() };
        let mut status = EmbeddingStatus::default();
        for uuid in self.page_uuids() {
            let embedded = self.state.content_hashes.get(&uuid);
            if memories.contains(&uuid) {
                status.memories += 1;
                status.embedded_memories += usize::from(embedded.is_some());
                continue;
            }
            status.pages += 1;
            status.embedded_pages += usize::from(embedded.is_some());
            if !with_embeddings {
                continue;
            }
            // An unreadable page keeps its old vectors at a refresh, so it is
            // not counted as stale.
            let Ok(body) = std::fs::read_to_string(self.objects_dir.join(&uuid).join("page.md")) else {
                continue;
            };
            if embedded != Some(&page_passage(&uuid, &titles, &headers, &body).hash()) {
                status.stale_pages += 1;
            }
        }
        Ok(status)
    }

    /// The pair statistics the links should use after a refresh that changed
    /// `changed` and dropped `removed`, and whether every link must be made
    /// again (change `improve-search`, design D6). A refresh that changes
    /// vectors samples new statistics; they replace the stored ones, with a
    /// relink, only when their threshold moved by more than
    /// [`SIMILARITY_RELINK_TOLERANCE`] or the vault crossed
    /// [`SIMILARITY_MIN_PAGES`], so all links keep one threshold. An index
    /// without statistics yet relinks once.
    fn similarity_plan(
        &self,
        vectors: &FlatVectors,
        changed: &[String],
        removed: &[String],
    ) -> (Option<SimilarityStats>, bool) {
        let old = self.state.similarity_stats;
        if changed.is_empty() && removed.is_empty() && old.is_some() {
            return (old, false);
        }
        let new = SimilarityStats::sample(vectors);
        match old {
            Some(old) if !old.needs_relink(&new) => (Some(old), false),
            _ => (Some(new), true),
        }
    }

    /// Recompute the similarity links that `changed` and `removed` pages can
    /// affect: those of the changed pages, of pages that linked to a changed or
    /// removed page or are among `neighbours`, and of pages a changed page is
    /// now similar to. With `relink`, every page's links are made again.
    /// A link needs a score of at least `threshold`.
    fn update_similarity(
        &mut self,
        vectors: &FlatVectors,
        changed: &[String],
        removed: &[String],
        neighbours: &BTreeSet<String>,
        threshold: f32,
        relink: bool,
    ) -> Result<(), SemanticError> {
        if changed.is_empty() && removed.is_empty() && !relink {
            return Ok(());
        }
        #[cfg(test)]
        if tests::FAIL_SIMILARITY.with(|fail| fail.replace(false)) {
            return Err(SemanticError::Io("simulated similarity failure".into()));
        }
        if relink {
            let mut all = vectors.uuids();
            all.sort();
            let mut sources: BTreeSet<String> = all.iter().cloned().collect();
            sources.extend(self.graph().similarity_edges()?.into_iter().map(|(source, _)| source));
            sources.extend(removed.iter().cloned());
            let sources: Vec<String> = sources.into_iter().collect();
            let edges = edges(similar_pages(vectors, &all, threshold));
            return self.graph().replace_similarity(&sources, &edges);
        }
        let touched: HashSet<&str> = changed.iter().chain(removed).map(String::as_str).collect();
        let mut affected: BTreeSet<String> = changed.iter().cloned().collect();
        affected.extend(neighbours.iter().cloned());
        for (source, target) in self.graph().similarity_edges()? {
            if touched.contains(target.as_str()) {
                affected.insert(source);
            }
        }

        let mut lists = similar_pages(vectors, changed, threshold);
        for (_, list) in &lists {
            affected.extend(list.iter().map(|(uuid, _)| uuid.clone()));
        }
        for uuid in removed {
            affected.remove(uuid);
        }
        let changed_set: HashSet<&String> = changed.iter().collect();
        let others: Vec<String> = affected.iter().filter(|u| !changed_set.contains(u)).cloned().collect();
        lists.extend(similar_pages(vectors, &others, threshold));

        let edges = edges(lists);
        let sources: Vec<String> = affected.into_iter().chain(removed.iter().cloned()).collect();
        self.graph().replace_similarity(&sources, &edges)
    }

    /// Title of every object, from the graph: the first `schema:name` in sort
    /// order when an object has several.
    fn titles(&self) -> Result<HashMap<String, String>, SemanticError> {
        // Full IRIs: a vault's prefix map may redefine `schema:`.
        let sparql = format!("SELECT ?s ?title WHERE {{ ?s <{NS_SCHEMA}name> ?title }}");
        let QueryOutput::Solutions { rows, .. } = self.live_graph().query(&sparql, &[])? else {
            unreachable!("a SELECT always yields solutions");
        };
        let mut titles: HashMap<String, String> = HashMap::new();
        for row in rows {
            let (Some(Term::NamedNode(s)), Some(Term::Literal(title))) = (&row[0], &row[1]) else {
                continue;
            };
            let Some(uuid) = rdf::uuid_in_vault(s.as_str(), &self.location.vault_id) else {
                continue;
            };
            let title = title.value();
            titles
                .entry(uuid.to_string())
                .and_modify(|t| {
                    if title < t.as_str() {
                        *t = title.to_string()
                    }
                })
                .or_insert_with(|| title.to_string());
        }
        Ok(titles)
    }

    /// The pages whose page vector is nearest to `query`, best first, without
    /// `exclude`, through the graph filters of `options` (see [`Self::filtered`]).
    pub fn nearest(
        &self,
        vectors: &PageVectors,
        query: &[f32],
        options: &SearchOptions,
        exclude: Option<&str>,
    ) -> Result<Vec<SearchHit>, SemanticError> {
        if options.limit == 0 {
            return Ok(Vec::new());
        }
        let pages = vectors.pages();
        let ranked = pages
            .top_k(query, pages.len(), exclude)
            .into_iter()
            .map(|(uuid, score)| SectionMatch { uuid, score, section: 0 })
            .collect();
        self.filtered(ranked, options, false)
    }

    /// The pages whose best section is nearest to `query`, best first, each
    /// once and naming that section (change `improve-search`, design D2),
    /// through the graph filters of `options` (see [`Self::filtered`]).
    pub fn nearest_sections(
        &self,
        vectors: &PageVectors,
        query: &[f32],
        options: &SearchOptions,
    ) -> Result<Vec<SearchHit>, SemanticError> {
        if options.limit == 0 {
            return Ok(Vec::new());
        }
        self.filtered(vectors.rank_by_sections(query), options, true)
    }

    /// The first `options.limit` of `ranked` that pass the graph filters of
    /// `options`. The filters are checked on a window of candidates that widens
    /// until enough pages pass or none are left, so a filter never shrinks the
    /// result count (design D8). With `sections`, a hit names its section.
    pub(crate) fn filtered(
        &self,
        ranked: Vec<SectionMatch>,
        options: &SearchOptions,
        sections: bool,
    ) -> Result<Vec<SearchHit>, SemanticError> {
        let mut hits = Vec::new();
        let patterns = self.filter_patterns(options)?;
        let mut window = options.limit.saturating_mul(CANDIDATE_FACTOR);
        let mut start = 0;
        while start < ranked.len() {
            let end = ranked.len().min(start.saturating_add(window));
            for chunk in ranked[start..end].chunks(VALUES_CHUNK) {
                let passing = self.passing_pages(chunk.iter().map(|m| m.uuid.as_str()), &patterns)?;
                for candidate in chunk {
                    let Some(title) = passing.get(&candidate.uuid) else {
                        continue;
                    };
                    let section = sections
                        .then(|| self.state.section_headings.get(&candidate.uuid)?.get(candidate.section))
                        .flatten()
                        .filter(|heading| !heading.is_empty())
                        .cloned();
                    hits.push(SearchHit { uuid: candidate.uuid.clone(), title: title.clone(), score: candidate.score, section });
                    if hits.len() == options.limit {
                        return Ok(hits);
                    }
                }
            }
            start = end;
            window = window.saturating_mul(CANDIDATE_FACTOR);
        }
        Ok(hits)
    }

    /// SPARQL patterns on `?page` for the `--type` and `--annotated` filters,
    /// and the one that leaves memories out.
    fn filter_patterns(&self, options: &SearchOptions) -> Result<String, SemanticError> {
        let map = PrefixMap::load(&self.vault_root).unwrap_or_else(|e| {
            eprintln!("Warning: filtering without the vault's prefixes: {e}");
            PrefixMap::default()
        });
        let prefixes = query_prefixes(&map, &self.location.vault_id);
        let mut patterns = String::new();
        for class in &options.types {
            let iri = expand(class, &prefixes)?;
            patterns.push_str(&format!("  ?page a <{iri}> .\n"));
        }
        for (i, class) in options.annotated.iter().enumerate() {
            let iri = expand(class, &prefixes)?;
            patterns.push_str(&format!("  ?page <{NS_SCHEMA}mentions> ?a{i} . ?a{i} a <{iri}> .\n"));
        }
        if options.exclude_memories {
            patterns.push_str(&format!("  FILTER NOT EXISTS {{ ?page a <{NS_CERBO}AgentMemory> }}\n"));
        }
        Ok(patterns)
    }

    /// Which of `uuids` match `patterns`, with their titles ("" if none).
    fn passing_pages<'a>(
        &self,
        uuids: impl Iterator<Item = &'a str>,
        patterns: &str,
    ) -> Result<HashMap<String, String>, SemanticError> {
        let values: Vec<String> = uuids.map(|u| format!("<{}>", rdf::object_iri_in(&self.location.vault_id, u).as_str())).collect();
        if values.is_empty() {
            return Ok(HashMap::new());
        }
        let sparql = format!(
            "SELECT ?page ?title WHERE {{\n  VALUES ?page {{ {} }}\n{patterns}  OPTIONAL {{ ?page <{NS_SCHEMA}name> ?title }}\n}}",
            values.join(" ")
        );
        let QueryOutput::Solutions { rows, .. } = self.live_graph().query(&sparql, &[])? else {
            unreachable!("a SELECT always yields solutions");
        };
        let mut passing: HashMap<String, String> = HashMap::new();
        for row in rows {
            let Some(Term::NamedNode(page)) = &row[0] else {
                continue;
            };
            let Some(uuid) = rdf::uuid_in_vault(page.as_str(), &self.location.vault_id) else {
                continue;
            };
            let title = match &row[1] {
                Some(Term::Literal(l)) => l.value().to_string(),
                _ => String::new(),
            };
            passing
                .entry(uuid.to_string())
                .and_modify(|t| {
                    if t.is_empty() || (!title.is_empty() && title < *t) {
                        *t = title.clone()
                    }
                })
                .or_insert(title);
        }
        Ok(passing)
    }
}

/// The passage of page `uuid` with `body`, titled and headed from the index.
fn page_passage(uuid: &str, titles: &HashMap<String, String>, headers: &HashMap<String, String>, body: &str) -> Passage {
    let title = titles.get(uuid).map(String::as_str).unwrap_or("");
    let header = headers.get(uuid).map(String::as_str).unwrap_or("");
    Passage::build(title, header, body)
}

/// The similarity links of `lists`: each page's closest
/// [`SIMILARITY_NEIGHBOURS`], as `(source, target, score)`.
fn edges(lists: Vec<(String, Vec<(String, f32)>)>) -> Vec<(String, String, f32)> {
    lists
        .into_iter()
        .flat_map(|(source, list)| {
            list.into_iter()
                .take(SIMILARITY_NEIGHBOURS)
                .map(move |(target, score)| (source.clone(), target, score))
        })
        .collect()
}

/// Link every page in `live` that has a vector in `vectors_path` to its
/// closest pages, into a `graph` that has no similarity links yet, with pair
/// statistics taken now; returns them. Used when a rebuild keeps the vectors
/// but lost the store that held the links. A vector file that cannot be read
/// is left for the next refresh to replace, and gives no statistics.
pub(super) fn link_all(
    graph: &mut OxigraphIndex,
    vectors_path: &Path,
    live: &Fingerprints,
) -> Result<Option<SimilarityStats>, SemanticError> {
    let mut vectors = match PageVectors::load(vectors_path) {
        Ok(Some(vectors)) => vectors,
        Ok(None) => return Ok(None),
        Err(e) => {
            eprintln!("Warning: similarity links not restored: {e}");
            return Ok(None);
        }
    };
    for uuid in vectors.page_ids() {
        if !live.contains_key(&uuid) {
            vectors.remove_page(&uuid);
        }
    }
    let stats = SimilarityStats::sample(vectors.pages());
    let mut pages = vectors.pages().uuids();
    pages.sort();
    let threshold = link_threshold(Some(&stats));
    graph.replace_similarity(&[], &edges(similar_pages(vectors.pages(), &pages, threshold)))?;
    Ok(Some(stats))
}

/// The lowest score of a link under `stats`: no score is high enough without
/// statistics or below [`SIMILARITY_MIN_PAGES`] pages.
fn link_threshold(stats: Option<&SimilarityStats>) -> f32 {
    stats.and_then(SimilarityStats::threshold).unwrap_or(f32::INFINITY)
}

/// Every page each of `uuids` is similar to (page vectors scoring at least
/// `threshold`), best first, on [`SIMILARITY_THREADS`] threads. A UUID without
/// a vector gets an empty list, which clears its links.
fn similar_pages(vectors: &FlatVectors, uuids: &[String], threshold: f32) -> Vec<(String, Vec<(String, f32)>)> {
    let list = |uuid: &String| {
        let similar = vectors
            .get(uuid)
            .map(|v| vectors.above(v, threshold, Some(uuid)))
            .unwrap_or_default();
        (uuid.clone(), similar)
    };
    if uuids.len() < 2 * SIMILARITY_THREADS {
        return uuids.iter().map(list).collect();
    }
    let chunk_size = uuids.len().div_ceil(SIMILARITY_THREADS);
    std::thread::scope(|scope| {
        let workers: Vec<_> = uuids
            .chunks(chunk_size)
            .map(|chunk| scope.spawn(move || chunk.iter().map(list).collect::<Vec<_>>()))
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("similarity worker panicked"))
            .collect()
    })
}

/// The IRI of a filter value: `prefix:Name` with the query prefixes (later
/// entries override earlier ones), `<iri>`, or an absolute IRI.
fn expand(value: &str, prefixes: &[(String, String)]) -> Result<String, SemanticError> {
    let invalid = |why: &str| SemanticError::InvalidFilter(format!("`{value}`: {why}"));
    let iri = if let Some(inner) = value.strip_prefix('<').and_then(|v| v.strip_suffix('>')) {
        inner.to_string()
    } else if value.contains("://") {
        value.to_string()
    } else {
        let (prefix, local) = value.split_once(':').ok_or_else(|| invalid("expected prefix:Name"))?;
        let (_, namespace) = prefixes
            .iter()
            .rev()
            .find(|(p, _)| p == prefix)
            .ok_or_else(|| invalid(&format!("unknown prefix `{prefix}:`")))?;
        format!("{namespace}{local}")
    };
    NamedNode::new(&iri).map_err(|e| invalid(&e.to_string()))?;
    Ok(iri)
}

/// Open the index, catch up with the vault files, and refresh the embeddings:
/// `cerbo index --embeddings`. Creates the vault's embeddings on first use.
pub fn refresh_embeddings(
    vault_ctx: &VaultContext,
    embedder: &mut dyn Embedder,
    options: IndexOptions<'_>,
) -> Result<EmbeddingRefresh, SemanticError> {
    let mut index = SemanticIndex::open(vault_ctx, options)?;
    index.catch_up(options.progress)?;
    index.refresh_embeddings(embedder, options.embed_progress)
}

/// Open the index, catch up, and refresh the embeddings of a vault that has
/// them; [`SemanticError::NoEmbeddings`] otherwise.
fn open_refreshed(
    vault_ctx: &VaultContext,
    embedder: &mut dyn Embedder,
    options: IndexOptions<'_>,
) -> Result<(SemanticIndex, PageVectors), SemanticError> {
    let mut index = SemanticIndex::open(vault_ctx, options)?;
    index.catch_up(options.progress)?;
    let vectors = index.meaning_vectors(embedder, options)?;
    Ok((index, vectors))
}

impl SemanticIndex {
    /// The vectors to search by meaning, refreshed first unless `options`
    /// says not to; [`SemanticError::NoEmbeddings`] in a vault without
    /// embeddings. Call after a catch-up.
    pub(crate) fn meaning_vectors(
        &mut self,
        embedder: &mut dyn Embedder,
        options: IndexOptions<'_>,
    ) -> Result<PageVectors, SemanticError> {
        if !self.has_embeddings() {
            return Err(SemanticError::NoEmbeddings);
        }
        if !options.refresh_embeddings {
            // Pages changed since their last embedding keep their old vectors (or
            // have none yet) until the next refresh.
            return Ok(self.load_vectors(embedder.dim()));
        }
        let (_, vectors) = self.refresh(embedder, options.embed_progress)?;
        Ok(vectors)
    }
}

/// The query vector of `text`.
pub(crate) fn embed_query(embedder: &mut dyn Embedder, text: &str) -> Result<Vec<f32>, SemanticError> {
    embedder
        .embed(&[query_text(text)])?
        .pop()
        .ok_or_else(|| SemanticError::ModelUnavailable("the model returned no vector".into()))
}

/// The pages closest in meaning to `text`, best first, each scored by its
/// best section: `cerbo search`.
pub fn search(
    vault_ctx: &VaultContext,
    text: &str,
    search: &SearchOptions,
    embedder: &mut dyn Embedder,
    options: IndexOptions<'_>,
) -> Result<Vec<SearchHit>, SemanticError> {
    let (index, vectors) = open_refreshed(vault_ctx, embedder, options)?;
    let query = embed_query(embedder, text)?;
    index.nearest_sections(&vectors, &query, search)
}

/// The pages closest in meaning to page `uuid`, best first, without the page
/// itself: `cerbo similar`. An id that is not a live object is
/// [`SemanticError::ObjectNotFound`]; an object without a page has no
/// similar pages.
pub fn similar(
    vault_ctx: &VaultContext,
    uuid: &str,
    search: &SearchOptions,
    embedder: &mut dyn Embedder,
    options: IndexOptions<'_>,
) -> Result<Vec<SearchHit>, SemanticError> {
    let not_found = || SemanticError::ObjectNotFound(uuid.to_string());
    let uuid = uuid::Uuid::parse_str(uuid).map_err(|_| not_found())?.hyphenated().to_string();
    if !vault_ctx.object_path(&uuid).is_dir() {
        return Err(not_found());
    }
    let (index, vectors) = open_refreshed(vault_ctx, embedder, options)?;
    match vectors.pages().get(&uuid) {
        Some(query) => index.nearest(&vectors, query, search, Some(&uuid)),
        None => Ok(Vec::new()),
    }
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::super::embed::MockEmbedder;
    use super::super::{IndexLocation, IndexState};
    use super::*;
    use crate::rdf::{object_iri, schema};
    use crate::CerboContext;
    use oxigraph::model::{Literal, Triple};
    use std::cell::Cell;
    use std::fs;
    use std::path::PathBuf;
    use tempfile::TempDir;

    thread_local! {
        /// Makes the next similarity update on this thread fail.
        pub(super) static FAIL_SIMILARITY: Cell<bool> = const { Cell::new(false) };
    }

    /// A vault whose objects are written as plain files, plus a private cache.
    struct Vault {
        _tmp: TempDir,
        ctx: VaultContext,
        next: usize,
        /// [`MockEmbedder`] buckets of every word written so far, which
        /// [`Vault::background`] keeps clear of.
        used: HashSet<usize>,
    }

    /// The [`MockEmbedder`] bucket of each word of `text`, split as it does.
    fn buckets(text: &str) -> Vec<usize> {
        let mock = MockEmbedder::default();
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| mock.vector(w).iter().position(|x| *x > 0.0).unwrap())
            .collect()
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
            Self { _tmp: tmp, ctx, next: 0, used: HashSet::new() }
        }

        /// Write a page of `class` with `body`; `place` adds a `schema:Place`
        /// annotation. UUIDs are sequential, so pages sort by creation.
        fn add(&mut self, class: &str, title: &str, body: &str, place: bool) -> String {
            self.next += 1;
            self.used.extend(buckets(title));
            self.used.extend(buckets(body));
            let uuid = format!("00000000-0000-4000-8000-{:012}", self.next);
            let dir = self.ctx.object_path(&uuid);
            fs::create_dir_all(&dir).unwrap();
            let meta = rdf::serialize(&[
                Triple::new(object_iri(&uuid), rdf::rdf_type(), Term::from(schema(class))),
                Triple::new(object_iri(&uuid), schema("name"), Term::from(Literal::new_simple_literal(title))),
            ]);
            fs::write(dir.join("meta.ttl"), meta).unwrap();
            fs::write(dir.join("page.md"), body).unwrap();
            if place {
                let annotation = format!(
                    "@prefix schema: <https://schema.org/> .\n\
                     <cerbo:///{uuid}> schema:mentions [ a schema:Place ; schema:name \"Berlin\" ] .\n"
                );
                fs::write(dir.join("annotations.ttl"), annotation).unwrap();
            }
            uuid
        }

        /// The vault's id, from its `cerbo.toml`.
        fn id(&self) -> String {
            crate::vault_identity::read(&self.ctx.vault_path).unwrap().unwrap()
        }

        fn page(&mut self, title: &str, body: &str) -> String {
            self.add("NoteDigitalDocument", title, body, false)
        }

        /// A word in a [`MockEmbedder`] bucket no other word of the vault uses.
        fn fresh_word(&mut self) -> String {
            loop {
                self.next += 1;
                let word = format!("q{}z", self.next);
                if self.used.insert(buckets(&word)[0]) {
                    return word;
                }
            }
        }

        /// `n` pages unrelated to each other and to every page so far: each
        /// is nine words found nowhere else, so its cosine to any page is 0.
        /// They lift a vault over [`SIMILARITY_MIN_PAGES`] and give it a
        /// background for the pair statistics (design D6).
        fn background(&mut self, n: usize) -> Vec<String> {
            (0..n)
                .map(|_| {
                    let title = self.fresh_word();
                    let body: Vec<String> = (0..8).map(|_| self.fresh_word()).collect();
                    self.page(&title, &body.join(" "))
                })
                .collect()
        }

        /// Keep [`Vault::background`] clear of the words of `text`, which a
        /// later [`Vault::rewrite`] writes.
        fn reserve(&mut self, text: &str) {
            self.used.extend(buckets(text));
        }

        /// Give page `uuid` a new title and text, as an edit in the app would.
        fn rewrite(&mut self, uuid: &str, title: &str, body: &str) {
            let dir = self.ctx.object_path(uuid);
            let meta = rdf::serialize(&[
                Triple::new(object_iri(uuid), rdf::rdf_type(), Term::from(schema("NoteDigitalDocument"))),
                Triple::new(object_iri(uuid), schema("name"), Term::from(Literal::new_simple_literal(title))),
            ]);
            fs::write(dir.join("meta.ttl"), meta).unwrap();
            fs::write(dir.join("page.md"), body).unwrap();
        }

        /// The stored pair statistics of the similarity links.
        fn stats(&self) -> Option<SimilarityStats> {
            IndexState::load(&self.location().state_path()).unwrap().unwrap().similarity_stats
        }

        /// Every similarity link, as `(source, target)`.
        fn links(&self) -> Vec<(String, String)> {
            self.pairs("SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }")
        }

        fn refresh(&self, mock: &mut MockEmbedder) -> EmbeddingRefresh {
            refresh_embeddings(&self.ctx, mock, IndexOptions::default()).unwrap()
        }

        fn location(&self) -> IndexLocation {
            IndexLocation::for_vault(&self.ctx.global.cache_dir, &self.ctx.vault_path).unwrap()
        }

        fn pairs(&self, sparql: &str) -> Vec<(String, String)> {
            let QueryOutput::Solutions { rows, .. } = super::super::query(&self.ctx, sparql, IndexOptions::default()).unwrap()
            else {
                panic!("expected solutions");
            };
            let name = |t: &Option<Term>| match t {
                Some(Term::NamedNode(n)) => crate::uri::parse_object(n.as_str()).map(|r| r.uuid).unwrap_or_else(|| n.as_str().to_string()),
                Some(Term::Literal(l)) => l.value().to_string(),
                other => format!("{other:?}"),
            };
            let mut pairs: Vec<(String, String)> = rows.iter().map(|r| (name(&r[0]), name(&r[1]))).collect();
            pairs.sort();
            pairs
        }
    }

    fn uuids(hits: &[SearchHit]) -> Vec<&str> {
        hits.iter().map(|h| h.uuid.as_str()).collect()
    }

    /// Every file under `dir` whose bytes contain `needle`.
    fn files_containing(dir: &Path, needle: &str) -> Vec<PathBuf> {
        walkdir::WalkDir::new(dir)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
            .filter(|e| String::from_utf8_lossy(&fs::read(e.path()).unwrap()).contains(needle))
            .map(|e| e.path().to_path_buf())
            .collect()
    }

    // ── 5.3 lazy refresh ───────────────────────────────────────

    /// Spec `vault-guide-files`, "Guide files are not pages": a word that is
    /// only in `README.md` or `AGENTS.md` is never embedded, found or in the graph.
    #[test]
    fn guide_files_are_not_searched_or_in_the_graph() {
        let mut vault = Vault::new();
        let bread = vault.page("Bread", "sourdough");
        crate::guide::update_file(&vault.ctx.vault_path.join("README.md"), "zanzibar lighthouse\n").unwrap();
        crate::guide::update_file(&vault.ctx.vault_path.join("AGENTS.md"), "zanzibar lighthouse\n").unwrap();
        let mut mock = MockEmbedder::default();

        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh { embedded: 1, removed: 0 });
        let hits = search(&vault.ctx, "zanzibar", &SearchOptions::default(), &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(uuids(&hits), [bread.as_str()]);
        assert!(hits[0].score <= 0.0, "only the unrelated page, with no similarity: {hits:?}");
        assert!(!mock.embedded.iter().any(|t| t.starts_with("passage: ") && t.contains("zanzibar")), "{:?}", mock.embedded);

        let QueryOutput::Boolean(found) = super::super::query(
            &vault.ctx,
            "ASK { ?s ?p ?o FILTER(CONTAINS(STR(?o), \"zanzibar\") || CONTAINS(STR(?s), \"README\")) }",
            IndexOptions::default(),
        )
        .unwrap() else {
            panic!("expected a boolean");
        };
        assert!(!found);
    }

    #[test]
    fn second_refresh_embeds_only_the_edited_page() {
        let mut vault = Vault::new();
        let berlin = vault.page("Berlin", "museums");
        vault.page("Bread", "sourdough");
        let gone = vault.page("Draft", "to be deleted");
        let mut mock = MockEmbedder::default();

        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh { embedded: 3, removed: 0 });
        assert_eq!(mock.embedded.len(), 3);
        assert!(mock.embedded.iter().all(|t| t.starts_with("passage: ")), "{:?}", mock.embedded);

        // Nothing changed: nothing is embedded.
        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh::default());

        fs::write(vault.ctx.object_path(&berlin).join("page.md"), "museums and the Spree").unwrap();
        fs::remove_dir_all(vault.ctx.object_path(&gone)).unwrap();
        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh { embedded: 1, removed: 1 });
        assert_eq!(mock.embedded.len(), 4);
        assert_eq!(mock.embedded[3], "passage: Berlin\nmuseums and the Spree");

        let state = IndexState::load(&vault.location().state_path()).unwrap().unwrap();
        assert_eq!(state.content_hashes.len(), 2, "{:?}", state.content_hashes);
        assert_eq!(state.content_hashes[&berlin], Passage::build("Berlin", "", "museums and the Spree").hash());
    }

    /// Write `meta.ttl` of `uuid` with `title` and the class IRIs `classes`.
    fn write_meta(vault: &Vault, uuid: &str, title: &str, classes: &[&str]) {
        let mut triples: Vec<Triple> = classes
            .iter()
            .map(|c| Triple::new(object_iri(uuid), rdf::rdf_type(), Term::from(NamedNode::new_unchecked(*c))))
            .collect();
        triples.push(Triple::new(object_iri(uuid), schema("name"), Term::from(Literal::new_simple_literal(title))));
        fs::write(vault.ctx.object_path(uuid).join("meta.ttl"), rdf::serialize(&triples)).unwrap();
    }

    /// Spec `semantic-search`, "Type change re-embeds"; a save that changes
    /// nothing embedded does not.
    #[test]
    fn type_change_re_embeds_and_a_no_op_save_does_not() {
        let mut vault = Vault::new();
        let page = vault.page("Widget 137", "[Widget 137]{ex:KitchenScale} [shop](https://shop.example.com/137)");
        vault.page("Bread", "sourdough");
        let mut mock = MockEmbedder::default();
        assert_eq!(vault.refresh(&mut mock).embedded, 2);
        assert!(mock.embedded.contains(&"passage: Widget 137\nWidget 137 shop".to_string()), "{:?}", mock.embedded);

        // The same files written again, and a changed link target: nothing
        // that is embedded changed.
        let note = format!("{NS_SCHEMA}NoteDigitalDocument");
        write_meta(&vault, &page, "Widget 137", &[&note]);
        let md = vault.ctx.object_path(&page).join("page.md");
        fs::write(&md, "[Widget 137]{ex:KitchenScale} [shop](https://shop.example.com/other)").unwrap();
        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh::default());

        // Only the type changes.
        write_meta(&vault, &page, "Widget 137", &[&note, &format!("{NS_SCHEMA}Product")]);
        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh { embedded: 1, removed: 0 });
        assert_eq!(mock.embedded.last().unwrap(), "passage: Widget 137\nType: Product.\nWidget 137 shop");
    }

    /// A class's `rdfs:label` in a vault ontology names it in the header, and
    /// changing the label re-embeds the pages that carry it.
    #[test]
    fn ontology_label_names_the_type_and_its_change_re_embeds() {
        let mut vault = Vault::new();
        let ontology = "00000000-0000-4000-8000-000000000555";
        let dir = vault.ctx.object_path(ontology);
        fs::create_dir_all(&dir).unwrap();
        let class = format!("cerbo:///{ontology}#KitchenScale");
        write_meta(&vault, ontology, "Vocabulary: ex", &[&format!("{NS_SCHEMA}DefinedTermSet")]);
        let vocabulary = |label: &str| {
            format!("<{class}> a <http://www.w3.org/2000/01/rdf-schema#Class> ;\n  <http://www.w3.org/2000/01/rdf-schema#label> \"{label}\" .\n")
        };
        fs::write(dir.join("ontology.ttl"), vocabulary("Kitchen scale")).unwrap();

        let page = vault.page("Widget 137", "Weighs flour.");
        write_meta(&vault, &page, "Widget 137", &[&class]);
        let annotation = format!(
            "@prefix schema: <https://schema.org/> .\n\
             <cerbo:///{page}> schema:mentions [ a <https://schema.org/Place> ; schema:name \"Berlin\" ;\n\
             <cerbo://system/ontology/position> \"1:0\" ] ,\n\
             [ a <https://example.com/ns/SoundLevelMeter> ; schema:name \"meter\" ; <cerbo://system/ontology/position> \"3:7\" ] ,\n\
             [ <cerbo://system/ontology/unresolvedType> \"zz:Kettle\" ; schema:name \"kettle\" ; <cerbo://system/ontology/position> \"2:0\" ] .\n"
        );
        fs::write(vault.ctx.object_path(&page).join("annotations.ttl"), annotation).unwrap();

        let mut mock = MockEmbedder::default();
        assert_eq!(vault.refresh(&mut mock).embedded, 1, "the ontology has no page.md");
        assert_eq!(
            mock.embedded.last().unwrap(),
            "passage: Widget 137\nType: Kitchen scale. About: Place, Kettle, Sound level meter.\nWeighs flour."
        );

        fs::write(dir.join("ontology.ttl"), vocabulary("Scale for the kitchen")).unwrap();
        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh { embedded: 1, removed: 0 });
        assert!(mock.embedded.last().unwrap().contains("Type: Scale for the kitchen."), "{:?}", mock.embedded.last());
    }

    /// Spec `semantic-search`, "Text past the model window is found" and "One
    /// hit per page": a long page is embedded in sections, found through its
    /// last one, named by its heading, and listed once.
    #[test]
    fn a_match_in_the_last_section_is_found_once_and_named() {
        let mut vault = Vault::new();
        let mut journal_body = String::new();
        for day in 1..=19 {
            journal_body.push_str(&format!("## Day {day}\n\n{}\n\n", "Walked the dog and fixed the bike. ".repeat(14)));
        }
        journal_body.push_str(&format!("## Baking\n\n{}\n", "Fed the sourdough starter with rye flour. ".repeat(12)));
        let journal = vault.page("Journal", &journal_body);
        let kitchen_body: String = ["Morning", "Noon", "Evening"]
            .iter()
            .map(|h| format!("## {h}\n\n{}\n\n", "The kettle boiled water for tea. ".repeat(18)))
            .collect();
        let kitchen = vault.page("Kitchen", &kitchen_body);
        let garden = vault.page("Garden", "Tomatoes and basil on the balcony.");
        let mut mock = MockEmbedder::default();

        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh { embedded: 3, removed: 0 });
        let journal_texts: Vec<&String> = mock.embedded.iter().filter(|t| t.starts_with("passage: Journal")).collect();
        assert_eq!(journal_texts.len(), 20, "{journal_texts:?}");
        assert!(journal_texts[19].starts_with("passage: Journal › Baking\nFed the sourdough"), "{}", journal_texts[19]);
        assert_eq!(mock.embedded.iter().filter(|t| t.starts_with("passage: Kitchen › ")).count(), 3);
        let state = IndexState::load(&vault.location().state_path()).unwrap().unwrap();
        assert_eq!(state.section_headings[&journal].last().map(String::as_str), Some("Baking"));
        assert!(!state.section_headings.contains_key(&garden), "a page of one section has no headings");

        let all = SearchOptions { limit: 137, ..SearchOptions::default() };
        let hits = search(&vault.ctx, "sourdough", &all, &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(hits[0].uuid, journal);
        assert_eq!(hits[0].section.as_deref(), Some("Baking"));
        assert_eq!(hits.len(), 3, "each page once: {hits:?}");

        let hits = search(&vault.ctx, "kettle", &all, &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(hits[0].uuid, kitchen);
        assert_eq!(hits.iter().filter(|h| h.uuid == kitchen).count(), 1, "three matching sections, one hit");
        assert!(matches!(hits[0].section.as_deref(), Some("Morning" | "Noon" | "Evening")), "{hits:?}");
        assert_eq!(hits.iter().find(|h| h.uuid == garden).and_then(|h| h.section.clone()), None);

        // `similar` compares whole pages and names no section.
        let hits = similar(&vault.ctx, &kitchen, &SearchOptions::default(), &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|h| h.section.is_none()), "{hits:?}");
        let json = serde_json::to_value(&hits).unwrap();
        assert!(json[0].get("section").is_none(), "{json}");

        // A shorter page keeps no stale sections or headings.
        fs::write(vault.ctx.object_path(&journal).join("page.md"), "Fed the sourdough starter.").unwrap();
        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh { embedded: 1, removed: 0 });
        let state = IndexState::load(&vault.location().state_path()).unwrap().unwrap();
        assert!(!state.section_headings.contains_key(&journal));
        let hits = search(&vault.ctx, "sourdough", &all, &mut mock, IndexOptions::default()).unwrap();
        assert_eq!((hits[0].uuid.as_str(), hits[0].section.as_deref()), (journal.as_str(), None));
        let stored = FlatVectors::load(&vault.location().vectors_path(state.generation)).unwrap().unwrap();
        let mut keys: Vec<String> = stored.uuids().into_iter().filter(|k| k.starts_with(&journal)).collect();
        keys.sort();
        assert_eq!(keys, [journal.clone(), format!("{journal}#0")]);
    }

    /// Spec "Text past the model window is found" when the sections are
    /// short: merged into neighbours, the match still names its heading.
    #[test]
    fn a_match_in_a_merged_short_section_names_its_heading() {
        let mut vault = Vault::new();
        let mut body = String::new();
        for day in 1..=20 {
            let text = if day == 3 { "Fed the sourdough starter." } else { "Walked the dog and fixed the bike. Then tea and a nap, and a long walk in the park." };
            body.push_str(&format!("## Day {day}\n\n{text} Day {day} is over.\n\n"));
        }
        let journal = vault.page("Journal", &body);
        vault.page("Garden", "Tomatoes and basil on the balcony.");
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);

        let hits = search(&vault.ctx, "sourdough", &SearchOptions::default(), &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(hits[0].uuid, journal);
        let section = hits[0].section.clone().unwrap_or_default();
        assert!(section.split("; ").any(|h| h == "Day 3"), "{section:?}");
    }

    #[test]
    fn saving_a_page_does_not_embed_but_the_next_search_sees_it() {
        let mut vault = Vault::new();
        vault.page("Bread", "sourdough starter");
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        let before = mock.embedded.len();

        let fresh = vault.page("Berlin", "trip to Berlin");
        assert_eq!(mock.embedded.len(), before, "a save must not embed");

        let hits = search(&vault.ctx, "Berlin", &SearchOptions::default(), &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(hits.first().map(|h| h.uuid.as_str()), Some(fresh.as_str()));
        assert_eq!(hits[0].title, "Berlin");
        assert_eq!(mock.embedded.len(), before + 2, "the new page and the query");
        assert_eq!(mock.embedded.last().unwrap(), "query: Berlin");
    }

    #[test]
    fn search_before_embeddings_exist_asks_for_index_embeddings() {
        let mut vault = Vault::new();
        let page = vault.page("Berlin", "trip");
        let mut mock = MockEmbedder::default();

        let err = search(&vault.ctx, "trip", &SearchOptions::default(), &mut mock, IndexOptions::default()).unwrap_err();
        assert_eq!(err, SemanticError::NoEmbeddings);
        assert!(err.to_string().contains("cerbo index --embeddings"), "{err}");
        let err = similar(&vault.ctx, &page, &SearchOptions::default(), &mut mock, IndexOptions::default()).unwrap_err();
        assert_eq!(err, SemanticError::NoEmbeddings);
        assert!(mock.embedded.is_empty(), "nothing may be embedded before opting in");
    }

    #[test]
    fn embeddings_survive_a_rebuild() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        vault.background(20);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        let stats = vault.stats();
        assert!(stats.is_some());

        let mut index = SemanticIndex::open(&vault.ctx, IndexOptions::default()).unwrap();
        let generation = index.state().generation;
        index.rebuild(None).unwrap();
        assert_eq!(index.state().similarity_stats, stats, "a rebuild keeps the statistics with the links");
        assert!(index.has_embeddings());
        assert!(!vault.location().vectors_path(generation).exists(), "old vectors left behind");
        drop(index);

        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh::default(), "a rebuild must not force re-embedding");
        let pairs = vault.pairs("SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }");
        assert_eq!(pairs, [(a.clone(), b.clone()), (b, a)]);
    }

    #[test]
    fn embeddings_survive_lost_fingerprints() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        vault.background(20);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        let generation = IndexState::load(&vault.location().state_path()).unwrap().unwrap().generation;
        fs::remove_file(vault.location().fingerprints_path(generation)).unwrap();

        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh::default(), "embeddings were dropped");
        let state = IndexState::load(&vault.location().state_path()).unwrap().unwrap();
        assert_eq!(state.generation, generation + 1, "no rebuild happened");
        assert_eq!(state.content_hashes.len(), 22);
        assert_eq!(vault.pairs("SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }"), [(a.clone(), b.clone()), (b, a)]);
    }

    #[test]
    fn embeddings_and_links_survive_an_unreadable_store() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        vault.page("Sourdough", "Feed the starter 137 g of flour");
        vault.background(20);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        let stats = vault.stats();
        let generation = IndexState::load(&vault.location().state_path()).unwrap().unwrap().generation;
        let graph = vault.location().graph_dir(generation);
        fs::remove_dir_all(&graph).unwrap();
        fs::create_dir_all(&graph).unwrap();
        fs::write(graph.join("CURRENT"), "MANIFEST-000137\n").unwrap();

        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh::default(), "embeddings were dropped");
        assert_eq!(vault.pairs("SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }"), [(a.clone(), b.clone()), (b, a)]);
        assert_eq!(vault.pairs("SELECT ?s ?t WHERE { ?s cerbo:target ?t }").len(), 2);
        // The links were made again from the vectors, with fresh statistics.
        assert_eq!(vault.stats(), stats);
    }

    #[test]
    fn failed_similarity_update_is_retried_by_the_next_refresh() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        let c = vault.page("Berlin", "Berlin museums and the Spree bridge");
        vault.reserve("Sourdough starter flour");
        vault.background(20);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        let before = IndexState::load(&vault.location().state_path()).unwrap().unwrap().content_hashes;

        vault.rewrite(&a, "Sourdough", "Sourdough starter flour");
        FAIL_SIMILARITY.with(|fail| fail.set(true));
        refresh_embeddings(&vault.ctx, &mut mock, IndexOptions::default()).unwrap_err();
        let after = IndexState::load(&vault.location().state_path()).unwrap().unwrap().content_hashes;
        assert_eq!(after, before, "hashes saved although the links were not updated");

        assert_eq!(vault.refresh(&mut mock), EmbeddingRefresh { embedded: 1, removed: 0 });
        assert_eq!(
            vault.pairs("SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }"),
            [(b.clone(), c.clone()), (c, b)]
        );
    }

    // ── 5.4 similarity links ───────────────────────────────────

    #[test]
    fn trashed_page_leaves_the_similarity_graph_before_the_next_refresh() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        let c = vault.page("Berlin", "Berlin museums and the Spree bridge");
        vault.background(20);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        fs::remove_dir_all(vault.ctx.object_path(&c)).unwrap();

        // The catch-up before the query drops C's graph and its links.
        let links = "SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }";
        assert_eq!(vault.pairs(links), [(a.clone(), b.clone()), (b.clone(), a.clone())]);
        assert_eq!(vault.pairs("SELECT ?s ?t WHERE { ?s cerbo:target ?t }").len(), 2, "score nodes left behind");
        let c = crate::uri::absolute(&vault.id(), &c);
        let mentions_c = format!("ASK {{ GRAPH ?g {{ {{ <{c}> ?p ?o }} UNION {{ ?s ?p <{c}> }} }} }}");
        let ask = |sparql: &str| super::super::query(&vault.ctx, sparql, IndexOptions::default()).unwrap();
        assert_eq!(ask(&mentions_c), QueryOutput::Boolean(false));

        // A rebuild does not bring them back.
        SemanticIndex::open(&vault.ctx, IndexOptions::default()).unwrap().rebuild(None).unwrap();
        assert_eq!(vault.pairs(links), [(a.clone(), b.clone()), (b, a)]);
        assert_eq!(ask(&mentions_c), QueryOutput::Boolean(false));
    }

    #[test]
    fn rebuild_drops_links_of_pages_trashed_since_the_last_catch_up() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        let c = vault.page("Berlin", "Berlin museums and the Spree bridge");
        vault.background(20);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        fs::remove_dir_all(vault.ctx.object_path(&c)).unwrap();

        let mut index = SemanticIndex::open(&vault.ctx, IndexOptions::default()).unwrap();
        index.rebuild(None).unwrap();
        let output = index.query("SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }").unwrap();
        let QueryOutput::Solutions { rows, .. } = output else { panic!("expected solutions") };
        assert_eq!(rows.len(), 2, "links of the trashed page were copied: {rows:?}");
        let mentions_c = format!("ASK {{ GRAPH ?g {{ ?s ?p <{}> }} }}", crate::uri::absolute(&vault.id(), &c));
        assert_eq!(index.query(&mentions_c).unwrap(), QueryOutput::Boolean(false));
        drop(index);
        assert_eq!(vault.pairs("SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }"), [(a.clone(), b.clone()), (b, a)]);
    }

    #[test]
    fn neighbours_of_a_trashed_page_get_a_replacement_link() {
        let mut vault = Vault::new();
        let pages: Vec<String> = (0..7).map(|i| vault.page("Berlin", &format!("Berlin museums Spree {i}"))).collect();
        vault.background(20);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        fs::remove_dir_all(vault.ctx.object_path(&pages[0])).unwrap();

        vault.refresh(&mut mock);
        for page in &pages[1..] {
            let page = crate::uri::absolute(&vault.id(), page);
            let links = vault.pairs(&format!("SELECT ?p ?b WHERE {{ <{page}> cerbo:similarTo ?b . BIND(1 AS ?p) }}"));
            assert_eq!(links.len(), SIMILARITY_NEIGHBOURS, "{page}: {links:?}");
        }
    }


    #[test]
    fn similar_pages_are_linked_in_the_index_only() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        vault.page("Sourdough", "Feed the starter 137 g of flour");
        vault.background(20);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);

        let pairs = vault.pairs("SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }");
        assert_eq!(pairs, [(a.clone(), b.clone()), (b.clone(), a.clone())]);

        // The score node carries the cosine.
        let source = crate::uri::absolute(&vault.id(), &a);
        let scored = vault.pairs(&format!(
            "SELECT ?t ?score WHERE {{ ?s a cerbo:Similarity ; cerbo:source <{source}> ; \
             cerbo:target ?t ; cerbo:score ?score }}"
        ));
        assert_eq!(scored.len(), 1);
        assert_eq!(scored[0].0, b);
        let score: f32 = scored[0].1.parse().unwrap();
        let threshold = vault.stats().unwrap().threshold().unwrap();
        assert!((threshold..=1.0).contains(&score), "{score} below {threshold}");

        assert!(files_containing(&vault.ctx.vault_path, "similarTo").is_empty());
        assert!(files_containing(&vault.ctx.vault_path, "Similarity").is_empty());
    }

    #[test]
    fn similarity_follows_edits_and_deletions() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        let c = vault.page("Berlin", "Berlin museums and the Spree bridge");
        vault.reserve("Sourdough starter flour");
        vault.background(20);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        assert_eq!(vault.pairs("SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }").len(), 6);

        // A is rewritten about bread: every link to and from it goes.
        vault.rewrite(&a, "Sourdough", "Sourdough starter flour");
        vault.refresh(&mut mock);
        assert_eq!(
            vault.pairs("SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }"),
            [(b.clone(), c.clone()), (c.clone(), b.clone())]
        );
        assert_eq!(vault.pairs("SELECT ?s ?t WHERE { ?s cerbo:target ?t }").len(), 2, "score nodes left behind");

        // C is deleted: B's link to it goes with it.
        fs::remove_dir_all(vault.ctx.object_path(&c)).unwrap();
        vault.refresh(&mut mock);
        assert!(vault.links().is_empty(), "{:?} {:?}", vault.links(), vault.stats());
        let graph = crate::uri::similarity_graph(&vault.id());
        assert!(vault.pairs(&format!("SELECT ?s ?p WHERE {{ GRAPH <{graph}> {{ ?s ?p ?o }} }}")).is_empty());
    }

    #[test]
    fn a_page_keeps_at_most_five_similar_pages() {
        let mut vault = Vault::new();
        let pages: Vec<String> = (0..7).map(|i| vault.page("Berlin", &format!("Berlin museums Spree {i}"))).collect();
        vault.background(20);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);

        for page in &pages {
            // Each link has its score node.
            let page = crate::uri::absolute(&vault.id(), page);
            let links = vault.pairs(&format!(
                "SELECT ?b ?s WHERE {{ <{page}> cerbo:similarTo ?b . \
                 ?n cerbo:source <{page}> ; cerbo:target ?b ; cerbo:score ?s }}"
            ));
            assert_eq!(links.len(), SIMILARITY_NEIGHBOURS, "{page}: {links:?}");
        }
    }

    // ── improve-search D6: calibrated threshold ───────────────

    /// Spec `semantic-search`, "Unrelated pages are not linked": pages about
    /// Berlin, sourdough and keyboards, three of each, among 20 pages on
    /// other topics. All pages share eight everyday words, so any two
    /// unrelated pages score 0.80 (above the old fixed 0.80 threshold); two
    /// pages on one topic score 0.90.
    #[test]
    fn clustered_vault_links_only_within_clusters() {
        let mut vault = Vault::new();
        let common = "today wrote down some thoughts about this";
        let mut topics: Vec<(String, Vec<String>)> = Vec::new();
        for topic in ["berlin", "sourdough", "keyboards"] {
            let pages = (0..3)
                .map(|_| {
                    let unique = vault.fresh_word();
                    vault.page("Note", &format!("{common} {topic} {unique}"))
                })
                .collect();
            topics.push((topic.to_string(), pages));
        }
        for _ in 0..20 {
            let (topic, unique) = (vault.fresh_word(), vault.fresh_word());
            vault.page("Note", &format!("{common} {topic} {unique}"));
        }
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);

        let stats = vault.stats().unwrap();
        assert_eq!((stats.pages, stats.pairs), (29, 29 * 28 / 2), "a small vault uses every pair");
        let threshold = stats.threshold().unwrap();
        assert!(threshold > 0.81 && threshold < 0.89, "{stats:?}");

        let topic_of: HashMap<&String, &String> =
            topics.iter().flat_map(|(topic, pages)| pages.iter().map(move |p| (p, topic))).collect();
        let links = vault.links();
        for (a, b) in &links {
            assert_eq!(topic_of.get(a), topic_of.get(b), "cross-topic link {a} -> {b}");
            assert!(topic_of.contains_key(a), "link from a page on another topic: {a} -> {b}");
        }
        // Each page keeps its two pages on the same topic.
        assert_eq!(links.len(), 3 * 3 * 2, "{links:?}");
    }

    /// Spec "Small vault has no links" and "Similar pages queryable by
    /// SPARQL": the 20-page minimum, while `similar` still ranks.
    #[test]
    fn no_links_below_twenty_pages_and_links_once_the_vault_grows() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        vault.page("Sourdough", "Feed the starter 137 g of flour");
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        let stats = vault.stats().unwrap();
        assert_eq!((stats.pages, stats.threshold()), (3, None));
        assert!(vault.links().is_empty(), "{:?}", vault.links());
        let hits = similar(&vault.ctx, &a, &SearchOptions::default(), &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(hits[0].uuid, b, "`similar` ranks a small vault all the same");

        // At 20 pages the statistics mean something: every link is made.
        vault.background(17);
        vault.refresh(&mut mock);
        assert_eq!(vault.stats().unwrap().pages, 20);
        assert_eq!(vault.links(), [(a.clone(), b.clone()), (b.clone(), a.clone())]);

        // Back below 20 pages: every link goes.
        fs::remove_dir_all(vault.ctx.object_path(&a)).unwrap();
        vault.refresh(&mut mock);
        assert_eq!(vault.stats().unwrap().threshold(), None);
        assert!(vault.links().is_empty(), "{:?}", vault.links());
    }

    #[test]
    fn statistics_sample_a_fixed_number_of_pairs_repeatably() {
        let mut vectors = FlatVectors::new(4);
        for i in 0..137u32 {
            let x = i as f32;
            vectors.upsert(&format!("{i:08}-0000-4000-8000-000000000137"), &[1.0, x.sin(), x.cos(), (x * 0.5).sin()]);
        }
        let stats = SimilarityStats::sample(&vectors);
        assert_eq!((stats.pages, stats.pairs), (137, SIMILARITY_SAMPLE_PAIRS));
        assert_eq!(SimilarityStats::sample(&vectors), stats, "the sample is repeatable");
        assert!(stats.std_dev > 0.0 && stats.mean > 0.0 && stats.mean < 1.0, "{stats:?}");
        assert_eq!(stats.threshold(), Some(stats.mean + 3.0 * stats.std_dev));

        // Close to the statistics over every pair.
        let mut uuids = vectors.uuids();
        uuids.sort();
        let mut all = Vec::new();
        for i in 0..uuids.len() {
            for j in i + 1..uuids.len() {
                let (a, b) = (vectors.get(&uuids[i]).unwrap(), vectors.get(&uuids[j]).unwrap());
                all.push(a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>());
            }
        }
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        assert!((stats.mean - mean).abs() < 0.02, "{} vs {mean}", stats.mean);
    }

    // ── 5.5 graph-filtered kNN ─────────────────────────────────

    /// 137 pages mention "city" once among more and more filler, so page `i`
    /// ranks `i`-th; the 20 `schema:Place` pages are the least similar, so a
    /// filtered search must widen past the first candidates.
    fn city_vault() -> (Vault, Vec<String>, Vec<String>) {
        let mut vault = Vault::new();
        let (mut plain, mut places) = (Vec::new(), Vec::new());
        for i in 0..137 {
            let place = i >= 117;
            let filler = "filler ".repeat(if place { 1000 } else { i });
            let class = if i % 10 == 3 { "WebPage" } else { "NoteDigitalDocument" };
            let uuid = vault.add(class, &format!("Page {i}"), &format!("city {filler}"), place);
            if place { places.push(uuid) } else { plain.push(uuid) }
        }
        (vault, plain, places)
    }

    #[test]
    fn filters_do_not_shrink_the_result_count() {
        let (vault, _, places) = city_vault();
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);

        // Unfiltered, the Place pages rank last: the first 100 candidates
        // (limit × 10) hold none of them.
        let all = SearchOptions { limit: 137, ..SearchOptions::default() };
        let ranked = search(&vault.ctx, "city", &all, &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(ranked.len(), 137);
        assert!(ranked[..100].iter().all(|h| !places.contains(&h.uuid)));

        let options = SearchOptions { limit: 10, annotated: vec!["schema:Place".into()], ..SearchOptions::default() };
        let hits = search(&vault.ctx, "city", &options, &mut mock, IndexOptions::default()).unwrap();

        assert_eq!(hits.len(), 10);
        assert!(hits.iter().all(|h| places.contains(&h.uuid)), "{hits:?}");
        assert!(hits.windows(2).all(|w| w[0].score >= w[1].score), "results must stay in kNN order");
        assert!(hits.iter().all(|h| h.title.starts_with("Page ")));
        let expected: Vec<&str> = ranked.iter().filter(|h| places.contains(&h.uuid)).take(10).map(|h| h.uuid.as_str()).collect();
        assert_eq!(uuids(&hits), expected);
    }

    /// Change `improve-search`, design D5: a memory that matches best is
    /// left out before the limit, and only when asked.
    #[test]
    fn memories_are_left_out_before_the_limit() {
        let mut vault = Vault::new();
        let pages: Vec<String> = (0..6).map(|i| vault.page(&format!("Bread {i}"), &format!("sourdough loaf {i}"))).collect();
        let memory = vault.page("Sourdough", "sourdough sourdough");
        write_meta(&vault, &memory, "Sourdough", &[&format!("{NS_CERBO}AgentMemory")]);
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);

        let five = SearchOptions { limit: 5, ..SearchOptions::default() };
        assert!(five.exclude_memories, "memories are left out by default");
        let hits = search(&vault.ctx, "sourdough", &five, &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(hits.len(), 5, "{hits:?}");
        assert!(hits.iter().all(|h| pages.contains(&h.uuid)), "{hits:?}");
        let similar_hits = similar(&vault.ctx, &pages[0], &five, &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(similar_hits.len(), 5, "{similar_hits:?}");
        assert!(similar_hits.iter().all(|h| h.uuid != memory), "{similar_hits:?}");

        let with = SearchOptions { exclude_memories: false, ..five };
        let hits = search(&vault.ctx, "sourdough", &with, &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(hits[0].uuid, memory, "{hits:?}");
        assert_eq!(hits.len(), 5);
    }

    /// Change `improve-search`, task 4.2: pages and memories counted apart; a
    /// new or changed page is stale until the next refresh.
    #[test]
    fn embedding_status_counts_pages_and_memories_apart() {
        let mut vault = Vault::new();
        let cats = vault.page("Cats", "purr");
        vault.page("Dogs", "bark");
        let memory = vault.page("Rule", "remember this");
        write_meta(&vault, &memory, "Rule", &[&format!("{NS_CERBO}AgentMemory")]);
        let status = |vault: &Vault| {
            let mut index = SemanticIndex::open(&vault.ctx, IndexOptions::default()).unwrap();
            index.catch_up(None).unwrap();
            index.embedding_status().unwrap()
        };
        // No embeddings yet: nothing is stale.
        assert_eq!(status(&vault), EmbeddingStatus { pages: 2, memories: 1, ..Default::default() });

        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        let embedded = EmbeddingStatus { pages: 2, memories: 1, embedded_pages: 2, embedded_memories: 1, stale_pages: 0 };
        assert_eq!(status(&vault), embedded);

        vault.page("Fish", "swim");
        fs::write(vault.ctx.object_path(&cats).join("page.md"), "purr and sleep").unwrap();
        assert_eq!(status(&vault), EmbeddingStatus { pages: 3, stale_pages: 2, ..embedded });
        vault.refresh(&mut mock);
        assert_eq!(status(&vault), EmbeddingStatus { pages: 3, embedded_pages: 3, ..embedded });
    }

    #[test]
    fn type_filter_limit_and_exhausted_vault() {
        let (vault, _, _) = city_vault();
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);

        let three = SearchOptions { limit: 3, ..SearchOptions::default() };
        assert_eq!(search(&vault.ctx, "city", &three, &mut mock, IndexOptions::default()).unwrap().len(), 3);

        // 14 of 137 pages are web pages: asking for 137 returns all 14.
        let web = SearchOptions { limit: 137, types: vec!["schema:WebPage".into()], ..SearchOptions::default() };
        let hits = search(&vault.ctx, "city", &web, &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(hits.len(), 14);
        let full_iri = SearchOptions { types: vec!["<https://schema.org/WebPage>".into()], ..web.clone() };
        assert_eq!(search(&vault.ctx, "city", &full_iri, &mut mock, IndexOptions::default()).unwrap(), hits);

        let both = SearchOptions { annotated: vec!["schema:Place".into()], ..web };
        let hits = search(&vault.ctx, "city", &both, &mut mock, IndexOptions::default()).unwrap();
        assert_eq!(hits.len(), 2, "pages 123 and 133 are web pages with a Place");

        let unknown = SearchOptions { types: vec!["nope:Thing".into()], ..SearchOptions::default() };
        let err = search(&vault.ctx, "city", &unknown, &mut mock, IndexOptions::default()).unwrap_err();
        assert!(matches!(err, SemanticError::InvalidFilter(_)), "{err:?}");
        assert!(err.to_string().contains("nope:"), "{err}");
    }

    #[test]
    fn similar_without_refresh_embeds_nothing_until_the_next_refresh() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);
        // A page saved after the last embedding pass, and a new one.
        fs::write(vault.ctx.object_path(&a).join("page.md"), "Sourdough starter").unwrap();
        let fresh = vault.page("New", "Brand new page");
        mock.embedded.clear();

        let lazy = IndexOptions { refresh_embeddings: false, ..IndexOptions::default() };
        let hits = similar(&vault.ctx, &b, &SearchOptions::default(), &mut mock, lazy).unwrap();
        assert!(mock.embedded.is_empty(), "no text may be embedded: {:?}", mock.embedded);
        // The new page has no vector yet, so it is not among the answers.
        assert!(!uuids(&hits).contains(&fresh.as_str()));
        assert_eq!(similar(&vault.ctx, &fresh, &SearchOptions::default(), &mut mock, lazy).unwrap().len(), 0);

        // The background pass embeds both changed pages.
        let report = vault.refresh(&mut mock);
        assert_eq!(report.embedded, 2);
    }

    #[test]
    fn similar_excludes_the_page_and_rejects_unknown_ids() {
        let mut vault = Vault::new();
        let a = vault.page("Berlin", "Berlin museums and the Spree");
        let b = vault.page("Berlin", "Berlin museums and the Spree river");
        let c = vault.page("Sourdough", "Feed the starter");
        let mut mock = MockEmbedder::default();
        vault.refresh(&mut mock);

        let hits = similar(&vault.ctx, &a.to_uppercase(), &SearchOptions::default(), &mut mock, IndexOptions::default())
            .unwrap();
        assert_eq!(uuids(&hits), [b.as_str(), c.as_str()]);
        assert!(hits[0].score > hits[1].score);

        for unknown in ["00000000-0000-0000-0000-000000000000", "not-a-uuid"] {
            let err = similar(&vault.ctx, unknown, &SearchOptions::default(), &mut mock, IndexOptions::default())
                .unwrap_err();
            assert_eq!(err, SemanticError::ObjectNotFound(unknown.into()));
            assert!(err.to_string().contains("Object not found"));
        }
    }
}
