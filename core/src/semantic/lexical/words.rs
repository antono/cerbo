//! The word index of an open [`SemanticIndex`]: building it, keeping it
//! current with the graph, and word search (change `improve-search`, design
//! D3).

use super::tokenize;
use super::{LexicalIndex, PageFields};
use crate::rdf::{self, NS_SCHEMA};
use crate::semantic::passage::{self, PageLabels};
use crate::semantic::query::QueryOutput;
use crate::semantic::session::{IndexOptions, SemanticIndex};
use crate::semantic::vectors::SectionMatch;
use crate::semantic::{GraphIndex, SearchOptions, SemanticError};
use crate::VaultContext;
use oxigraph::model::Term;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

/// Characters of a snippet before its match.
const SNIPPET_BEFORE: usize = 40;
/// Characters of a snippet from its match on.
const SNIPPET_AFTER: usize = 80;

/// One word search result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WordHit {
    pub uuid: String,
    pub title: String,
    /// BM25F score: higher is a better hit, comparable within one query only.
    pub score: f32,
    /// About a line of the page's text around the best match, or its opening
    /// when only the title or the annotations matched.
    pub snippet: String,
}

impl SemanticIndex {
    /// The word index of the live generation, read on first use. A missing,
    /// damaged or outdated file is built again from the graph and the pages.
    pub(crate) fn lexical(&mut self) -> Result<&LexicalIndex, SemanticError> {
        if self.lexical.is_none() {
            let path = self.location.lexical_path(self.state.generation);
            let loaded = LexicalIndex::load(&path).unwrap_or_else(|e| {
                eprintln!("Warning: rebuilding the word index: {e}");
                None
            });
            let index = match loaded {
                Some(index) => index,
                None => self.build_lexical()?,
            };
            self.lexical = Some(index);
        }
        Ok(self.lexical.as_ref().expect("loaded above"))
    }

    /// Build the word index of every page and memory of the live generation
    /// and save it.
    pub(crate) fn build_lexical(&mut self) -> Result<LexicalIndex, SemanticError> {
        let mut pages: Vec<String> = self
            .fingerprints
            .iter()
            .filter(|(_, stamp)| stamp[2].is_some())
            .map(|(uuid, _)| uuid.clone())
            .collect();
        pages.sort();
        let mut index = LexicalIndex::new();
        let (fields, unreadable) = self.page_fields(&pages, None)?;
        for (uuid, fields) in fields {
            if let Some(fields) = fields {
                index.index(&uuid, &fields);
            }
        }
        index.save(&self.location.lexical_path(self.state.generation))?;
        self.retry_later(&unreadable)?;
        Ok(index)
    }

    /// Forget the fingerprints of the pages in `unreadable`, whose `page.md`
    /// could not be read, and save the table: the next catch-up sees them as
    /// changed and indexes them again, though their files did not change.
    fn retry_later(&mut self, unreadable: &[String]) -> Result<(), SemanticError> {
        if unreadable.is_empty() {
            return Ok(());
        }
        for uuid in unreadable {
            self.fingerprints.remove(uuid);
        }
        self.save_fingerprints()
    }

    /// Bring the word index up to date after the graph took `changed` and
    /// dropped `removed`. With `all` (an ontology changed, and with it the
    /// type labels of any page), every page is indexed again. An index that
    /// was never read in this operation is read first, so its file holds the
    /// change when this returns.
    pub(crate) fn update_lexical(&mut self, changed: &[String], removed: &[String], all: bool) -> Result<(), SemanticError> {
        if changed.is_empty() && removed.is_empty() {
            return Ok(());
        }
        let path = self.location.lexical_path(self.state.generation);
        if all || !path.exists() {
            let index = self.build_lexical()?;
            self.lexical = Some(index);
            return Ok(());
        }
        let (fields, unreadable) = self.page_fields(changed, self.lexical.as_ref())?;
        self.lexical()?;
        let index = self.lexical.as_mut().expect("loaded above");
        for uuid in removed {
            index.remove(uuid);
        }
        for (uuid, fields) in fields {
            match fields {
                Some(fields) => index.index(&uuid, &fields),
                None => index.remove(&uuid),
            }
        }
        index.save(&path)?;
        self.retry_later(&unreadable)
    }

    /// The indexed fields of each of `uuids`: `None` for an object without a
    /// `page.md`. A page that cannot be read is left out, keeping what
    /// `current` has for it, and listed second: the caller hands it to
    /// [`Self::retry_later`], so the next catch-up tries again.
    #[allow(clippy::type_complexity)]
    fn page_fields(
        &self,
        uuids: &[String],
        current: Option<&LexicalIndex>,
    ) -> Result<(Vec<(String, Option<PageFields>)>, Vec<String>), SemanticError> {
        // A long list is cheaper to answer with one query over every page.
        let only = (uuids.len() <= 1000).then_some(uuids);
        let titles = self.titles_of(only)?;
        let labels = self.page_labels(only)?;
        let mut out = Vec::with_capacity(uuids.len());
        let mut unreadable = Vec::new();
        for uuid in uuids {
            let path = self.objects_dir.join(uuid).join("page.md");
            let body = match std::fs::read_to_string(&path) {
                Ok(body) => body,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    out.push((uuid.clone(), None));
                    continue;
                }
                Err(e) => {
                    eprintln!("Warning: {} not in the word index: {e}", path.display());
                    if current.is_some_and(|c| !c.contains(uuid)) {
                        out.push((uuid.clone(), None));
                    }
                    unreadable.push(uuid.clone());
                    continue;
                }
            };
            let title = titles.get(uuid).cloned().unwrap_or_default();
            out.push((uuid.clone(), Some(fields(title, labels.get(uuid), &body))));
        }
        Ok((out, unreadable))
    }

    /// Title of each object (of `only`, when given): the first `schema:name`
    /// in sort order.
    fn titles_of(&self, only: Option<&[String]>) -> Result<HashMap<String, String>, SemanticError> {
        let vault = &self.location.vault_id;
        let values = match only {
            Some([]) => return Ok(HashMap::new()),
            Some(uuids) => format!(
                "VALUES ?s {{ {} }} ",
                uuids.iter().map(|u| format!("<{}>", rdf::object_iri_in(vault, u).as_str())).collect::<Vec<_>>().join(" ")
            ),
            None => String::new(),
        };
        let sparql = format!("SELECT ?s ?title WHERE {{ {values}?s <{NS_SCHEMA}name> ?title }}");
        let QueryOutput::Solutions { rows, .. } = self.live_graph().query(&sparql, &[])? else {
            unreachable!("a SELECT always yields solutions");
        };
        let mut titles: HashMap<String, String> = HashMap::new();
        for row in rows {
            let (Some(Term::NamedNode(s)), Some(Term::Literal(title))) = (&row[0], &row[1]) else {
                continue;
            };
            let Some(uuid) = rdf::uuid_in_vault(s.as_str(), vault) else {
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

    /// Every indexed page and memory that holds a word of `query`, best
    /// first, with its BM25F score; no filter applied. Hybrid search merges
    /// this ranking with the meaning ranking.
    pub fn word_ranking(&mut self, query: &str) -> Result<Vec<(String, f32)>, SemanticError> {
        Ok(self.lexical()?.search(query))
    }

    /// Word search (spec `full-text-search`): the pages holding any word of
    /// `query`, ranked by BM25F, through the filters of `options` before the
    /// limit. A query in double quotes matches only the pages whose title or
    /// text holds it literally, case-insensitive.
    pub fn search_words(&mut self, query: &str, options: &SearchOptions) -> Result<Vec<WordHit>, SemanticError> {
        if options.limit == 0 {
            return Ok(Vec::new());
        }
        let query = query.trim();
        if let Some(literal) = quoted(query) {
            return self.search_literal(literal, options);
        }
        let terms = tokenize::terms(query);
        let ranked = self.lexical()?.rank(&terms);
        let hits = self.filtered(as_matches(ranked), options, false)?;
        let wanted: BTreeSet<&str> = terms.iter().map(String::as_str).collect();
        Ok(hits
            .into_iter()
            .map(|hit| {
                let body = std::fs::read_to_string(self.objects_dir.join(&hit.uuid).join("page.md")).unwrap_or_default();
                let snippet = word_snippet(&visible_text(&body), &wanted);
                WordHit { uuid: hit.uuid, title: hit.title, score: hit.score, snippet }
            })
            .collect())
    }

    /// The quoted path: every indexed page whose title or `page.md` holds
    /// `literal` (case-insensitive), ranked by the BM25F score of its words,
    /// then title matches first, then by title. Link targets are not in the
    /// word index (`cerbo:///…`), so the pages are checked by substring.
    fn search_literal(&mut self, literal: &str, options: &SearchOptions) -> Result<Vec<WordHit>, SemanticError> {
        let needle = literal.to_lowercase();
        if needle.is_empty() {
            return Ok(Vec::new());
        }
        let scores: HashMap<String, f32> = self.lexical()?.search(literal).into_iter().collect();
        let pages: Vec<String> = self.lexical()?.uuids().cloned().collect();
        let titles = self.titles_of(None)?;
        let mut matches: Vec<(f32, bool, &str, String)> = Vec::new();
        for uuid in pages {
            let title = titles.get(&uuid).map(String::as_str).unwrap_or("");
            let in_title = title.to_lowercase().contains(&needle);
            let in_text = std::fs::read_to_string(self.objects_dir.join(&uuid).join("page.md"))
                .is_ok_and(|body| body.to_lowercase().contains(&needle));
            if in_title || in_text {
                matches.push((scores.get(&uuid).copied().unwrap_or(0.0), in_title, title, uuid));
            }
        }
        matches.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(b.2)).then(a.3.cmp(&b.3)));
        let ranked = matches.into_iter().map(|(score, _, _, uuid)| (uuid, score)).collect();
        let hits = self.filtered(as_matches(ranked), options, false)?;
        Ok(hits
            .into_iter()
            .map(|hit| {
                let body = std::fs::read_to_string(self.objects_dir.join(&hit.uuid).join("page.md")).unwrap_or_default();
                let snippet = literal_snippet(&body, &needle);
                WordHit { uuid: hit.uuid, title: hit.title, score: hit.score, snippet }
            })
            .collect())
    }
}

/// The indexed fields of a page titled `title` with `labels` and text `body`.
fn fields(title: String, labels: Option<&PageLabels>, body: &str) -> PageFields {
    let mut about = passage::annotation_words(body);
    if let Some(labels) = labels {
        about.extend(labels.types.iter().cloned());
        about.extend(labels.about.iter().cloned());
    }
    PageFields { title, about: about.join("\n"), text: visible_text(body) }
}

/// The visible text of a page (design D1): what the word index holds as its
/// `text` field and what snippets are cut from.
fn visible_text(body: &str) -> String {
    passage::blocks(body).into_iter().map(|b| b.text).collect::<Vec<_>>().join("\n")
}

fn as_matches(ranked: Vec<(String, f32)>) -> Vec<SectionMatch> {
    ranked.into_iter().map(|(uuid, score)| SectionMatch { uuid, score, section: 0 }).collect()
}

/// The text between the double quotes of a quoted query.
fn quoted(query: &str) -> Option<&str> {
    let inner = query.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner)
}

/// About a line of `text` around the stretch that holds the most distinct
/// words of `wanted` (index terms), the earliest of equals; the opening of
/// `text` when no word of it matches.
fn word_snippet(text: &str, wanted: &BTreeSet<&str>) -> String {
    let tokens = tokenize::tokens(text);
    let hits: Vec<&tokenize::Token> = tokens.iter().filter(|t| wanted.contains(t.term.as_str())).collect();
    let mut best: Option<(usize, usize)> = None;
    for (i, first) in hits.iter().enumerate() {
        let window_end = char_offset(text, first.start, SNIPPET_AFTER);
        let distinct: BTreeSet<&str> =
            hits[i..].iter().take_while(|t| t.end <= window_end).map(|t| t.term.as_str()).collect();
        if best.is_none_or(|(count, _)| distinct.len() > count) {
            best = Some((distinct.len(), first.start));
        }
    }
    match best {
        Some((_, at)) => {
            let until = hits.iter().find(|t| t.start == at).map_or(at, |t| t.end);
            cut(text, at, until)
        }
        None => cut(text, 0, 0),
    }
}

/// About a line of `body` around the first occurrence of `needle` (already
/// lowercased with `str::to_lowercase`).
fn literal_snippet(body: &str, needle: &str) -> String {
    // Find the match on lowercased characters one by one, so the offset is a
    // position in `body` even where lowercasing changes a character's length.
    // `str::to_lowercase` (the match check) turns a word-final `Σ` into `ς`,
    // `char::to_lowercase` always into `σ`: both sides compare `ς` as `σ`
    // (the same length in UTF-8).
    let sigma = |piece: String| piece.replace('ς', "σ");
    let needle = sigma(needle.to_string());
    let mut flat = String::new();
    // (offset in `flat`, offset in `body`) of every character of `body`.
    let mut starts = Vec::new();
    for (i, c) in body.char_indices() {
        starts.push((flat.len(), i));
        flat.push_str(&sigma(c.to_lowercase().collect()));
    }
    starts.push((flat.len(), body.len()));
    let in_body = |f: usize| starts.iter().rev().find(|(flat_at, _)| *flat_at <= f).map_or(0, |(_, i)| *i);
    match flat.find(&needle) {
        Some(f) => cut(body, in_body(f), in_body(f + needle.len())),
        None => cut(body, 0, 0),
    }
}

/// The byte offset `n` characters after `from` in `text`, or its end.
fn char_offset(text: &str, from: usize, n: usize) -> usize {
    text[from..].char_indices().nth(n).map_or(text.len(), |(i, _)| from + i)
}

/// [`SNIPPET_BEFORE`] characters before byte offset `at` and
/// [`SNIPPET_AFTER`] from it, on one line, for a match from `at` to `until`.
/// Where the text is cut, the snippet starts and ends at word boundaries,
/// but only outside the match: a match without a space in it, or running
/// past the window, is cut mid-word rather than left out.
fn cut(text: &str, at: usize, until: usize) -> String {
    let mut start = text[..at].char_indices().rev().nth(SNIPPET_BEFORE - 1).map_or(0, |(i, _)| i);
    let end = char_offset(text, at, SNIPPET_AFTER);
    if start > 0
        && let Some(space) = text[start..at].find(char::is_whitespace)
    {
        start += space;
    }
    let mut stop = end;
    let until = until.clamp(at, end);
    if end < text.len()
        && let Some(space) = text[until..end].rfind(char::is_whitespace)
    {
        stop = until + space;
    }
    text[start..stop].split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Open the index, catch up with the vault files, and search it by words:
/// `cerbo search --mode words` and the `search_text` tool. Needs no model.
pub fn search_words(
    vault_ctx: &VaultContext,
    text: &str,
    search: &SearchOptions,
    options: IndexOptions<'_>,
) -> Result<Vec<WordHit>, SemanticError> {
    let mut index = SemanticIndex::open(vault_ctx, options)?;
    index.catch_up(options.progress)?;
    index.search_words(text, search)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_query_is_recognised() {
        assert_eq!(quoted("\"cerbo:///36f4\""), Some("cerbo:///36f4"));
        assert_eq!(quoted("\"\""), Some(""));
        assert_eq!(quoted("logic analyzer"), None);
        assert_eq!(quoted("\"half"), None);
        assert_eq!(quoted("\""), None);
    }

    #[test]
    fn word_snippet_shows_the_densest_match() {
        let filler = "lorem ipsum dolor sit amet ".repeat(10);
        let text = format!("A logic probe. {filler} The logic analyzer arrived today. {filler}");
        let wanted: Vec<String> = tokenize::terms("logic analyzer");
        let wanted: BTreeSet<&str> = wanted.iter().map(String::as_str).collect();
        let snippet = word_snippet(&text, &wanted);
        assert!(snippet.contains("logic analyzer arrived"), "{snippet}");
        assert!(!snippet.contains("probe"), "{snippet}");
        assert!(snippet.chars().count() <= SNIPPET_BEFORE + SNIPPET_AFTER, "{snippet}");

        // No word of the text matches (a title hit): its opening.
        let none: BTreeSet<&str> = BTreeSet::from(["zzz"]);
        assert!(word_snippet(&text, &none).starts_with("A logic probe."));
    }

    /// A match with no space after it inside the window stays in its own
    /// snippet, cut mid-word at the end rather than left out.
    #[test]
    fn a_long_match_without_spaces_stays_in_the_snippet() {
        let url = format!("https://example.com/{}", "very/long/path/".repeat(8));
        let body = format!("{}See {url} for the rest of it.", "Opening words. ".repeat(10));
        let snippet = literal_snippet(&body, &url.to_lowercase());
        assert!(snippet.contains("https://example.com/very/long"), "{snippet:?}");
        assert!(snippet.chars().count() <= SNIPPET_BEFORE + SNIPPET_AFTER, "{snippet:?}");

        let token = "x".repeat(100);
        let text = format!("{} {token} tail", "lead ".repeat(20));
        let wanted = BTreeSet::from([token.as_str()]);
        let snippet = word_snippet(&text, &wanted);
        assert!(snippet.contains(&"x".repeat(80)), "{snippet:?}");
    }

    /// Where the window ends after the match, it ends at a word boundary.
    #[test]
    fn a_snippet_ends_at_a_word_boundary_after_the_match() {
        let body = format!("{}needle {}", "a ".repeat(30), "abcdefgh ".repeat(20));
        let snippet = literal_snippet(&body, "needle");
        assert!(snippet.contains("needle"), "{snippet:?}");
        assert!(snippet.ends_with("abcdefgh"), "{snippet:?}");
    }

    /// `str::to_lowercase` lowercases a word-final `Σ` to `ς`, a lone
    /// character to `σ`: the snippet still finds the match the page check
    /// found.
    #[test]
    fn literal_snippet_finds_a_final_sigma() {
        let body = format!("{}Η ΟΔΟΣ είναι εδώ.", "Αρχή του κειμένου. ".repeat(10));
        let needle = "ΟΔΟΣ".to_lowercase();
        assert!(body.to_lowercase().contains(&needle), "the page matches");
        let snippet = literal_snippet(&body, &needle);
        assert!(snippet.contains("ΟΔΟΣ είναι εδώ."), "{snippet:?}");
    }

    #[test]
    fn literal_snippet_finds_the_text_across_case_and_scripts() {
        let body = format!("{}Ссылка на cerbo:///36F4 здесь.\n{}", "Длинный текст. ".repeat(10), "Хвост. ".repeat(20));
        let snippet = literal_snippet(&body, "cerbo:///36f4");
        assert!(snippet.contains("cerbo:///36F4 здесь."), "{snippet}");
        assert!(!snippet.contains('\n'));
    }
}

/// The word index in a vault: kept current by saves and catch-ups, rebuilt
/// with the graph, and searched through the filters (spec
/// `full-text-search`).
#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod vault_tests {
    use super::*;
    use crate::object::{object_create, object_delete, ObjectType};
    use crate::rdf::{object_iri, NS_CERBO};
    use crate::semantic::{IndexLocation, IndexState};
    use crate::CerboContext;
    use oxigraph::model::{Literal, NamedNode, Triple};
    use std::fs;
    use tempfile::TempDir;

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

        /// Write a page as plain files, the way file sync delivers one, with
        /// `classes` (IRIs) as its types. UUIDs are sequential.
        fn write(&mut self, title: &str, body: &str, classes: &[&str]) -> String {
            self.next += 1;
            let uuid = format!("00000000-0000-4000-8000-{:012}", self.next);
            self.rewrite(&uuid, title, body, classes);
            uuid
        }

        fn rewrite(&self, uuid: &str, title: &str, body: &str, classes: &[&str]) {
            let dir = self.ctx.object_path(uuid);
            fs::create_dir_all(&dir).unwrap();
            let mut triples =
                vec![Triple::new(object_iri(uuid), rdf::schema("name"), Term::from(Literal::new_simple_literal(title)))];
            for class in classes {
                triples.push(Triple::new(object_iri(uuid), rdf::rdf_type(), Term::from(NamedNode::new(*class).unwrap())));
            }
            fs::write(dir.join("meta.ttl"), rdf::serialize(&triples)).unwrap();
            fs::write(dir.join("page.md"), body).unwrap();
        }

        /// Create and save a page through Cerbo, as the app and the CLI do.
        fn save(&self, title: &str, body: &str) -> String {
            let uuid = object_create(&self.ctx.page_ctx(), None, ObjectType::Product, title.into()).unwrap();
            crate::page::page_write(&self.ctx.page_ctx(), uuid.clone(), body.into()).unwrap();
            uuid
        }

        /// Word search as `search_text` runs it: open, catch up, search.
        fn words(&self, query: &str) -> Vec<WordHit> {
            search_words(&self.ctx, query, &SearchOptions::default(), IndexOptions::default()).unwrap()
        }

        fn found(&self, query: &str) -> Vec<String> {
            self.words(query).into_iter().map(|h| h.uuid).collect()
        }

        /// The word ranking of the index as it stands, without a catch-up.
        fn indexed(&self, query: &str) -> Vec<String> {
            let mut index = SemanticIndex::open(&self.ctx, IndexOptions::default()).unwrap();
            index.word_ranking(query).unwrap().into_iter().map(|(uuid, _)| uuid).collect()
        }

        fn location(&self) -> IndexLocation {
            IndexLocation::for_vault(&self.ctx.global.cache_dir, &self.ctx.vault_path).unwrap()
        }

        fn generation(&self) -> u64 {
            IndexState::load(&self.location().state_path()).unwrap().unwrap().generation
        }

        /// The word index file of the live generation.
        fn file(&self) -> LexicalIndex {
            LexicalIndex::load(&self.location().lexical_path(self.generation())).unwrap().expect("a word index file")
        }
    }

    const NOTE: &str = "https://schema.org/NoteDigitalDocument";

    /// Spec "Fresh page is found", and a trashed page leaves the index.
    #[test]
    fn a_saved_page_is_found_at_once_and_a_trashed_one_disappears() {
        let vault = Vault::new();
        let bread = vault.save("Sourdough", "Flour and water.");
        assert_eq!(vault.found("sourdough"), std::slice::from_ref(&bread));

        // Saved through Cerbo: the save updates the word index itself.
        let berlin = vault.save("Berlin", "Museums on the Spree.");
        assert_eq!(vault.indexed("museum"), std::slice::from_ref(&berlin), "the save must update the word index");

        object_delete(&vault.ctx.page_ctx(), &berlin).unwrap();
        assert!(vault.indexed("museum").is_empty(), "a trashed page must leave the word index");
        assert!(vault.found("berlin").is_empty());

        // Edited behind Cerbo's back: the catch-up of the search sees it.
        fs::write(vault.ctx.object_path(&bread).join("page.md"), "Rye and spelt.").unwrap();
        assert_eq!(vault.found("rye"), std::slice::from_ref(&bread));
        assert!(vault.found("flour").is_empty());
    }

    /// Task 6.2: incremental updates and a rebuild give the same index.
    #[test]
    fn a_rebuild_ranks_like_the_incremental_updates() {
        let mut vault = Vault::new();
        let a = vault.write("Logic analyzer", "Eight channels, USB.", &[NOTE]);
        let b = vault.write("Bench", "The analyzers and the oscilloscope sit on the bench.", &[NOTE]);
        let c = vault.write("Дневник", "Купил логический анализатор и паяльник.", &[NOTE]);
        assert_eq!(vault.found("analyzer"), [a.clone(), b.clone()]);
        let first = vault.generation();

        // Several catch-ups: a new page, an edit, a removal.
        let d = vault.write("Shopping", "Probe hooks for the logic analyzer.", &[NOTE]);
        vault.found("x");
        vault.rewrite(&b, "Bench", "Only the oscilloscope is left on the bench.", &[NOTE]);
        vault.found("x");
        fs::remove_dir_all(vault.ctx.object_path(&c)).unwrap();
        vault.found("x");
        let incremental = vault.file();
        let queries = ["logic analyzer", "oscilloscope bench", "анализатор", "usb probe"];
        let rankings: Vec<Vec<String>> = queries.iter().map(|q| vault.found(q)).collect();
        assert_eq!(rankings[0], [a.clone(), d.clone()]);
        assert_eq!(vault.generation(), first, "catch-ups stay in one generation");

        let mut index = SemanticIndex::open(&vault.ctx, IndexOptions::default()).unwrap();
        index.rebuild(None).unwrap();
        drop(index);
        assert_eq!(vault.generation(), first + 1);
        assert_eq!(vault.file(), incremental, "a rebuild must give the index the updates gave");
        assert_eq!(queries.iter().map(|q| vault.found(q)).collect::<Vec<_>>(), rankings);
        assert!(!vault.location().lexical_path(first).exists(), "the old generation's word index is removed");
    }

    /// An index built before the word index existed gets one when opened, and
    /// a damaged file is built again.
    #[test]
    fn a_missing_or_damaged_word_index_is_built_again() {
        let mut vault = Vault::new();
        let page = vault.write("Sourdough", "Flour.", &[NOTE]);
        assert_eq!(vault.found("flour"), std::slice::from_ref(&page));
        let path = vault.location().lexical_path(vault.generation());

        fs::remove_file(&path).unwrap();
        drop(SemanticIndex::open(&vault.ctx, IndexOptions::default()).unwrap());
        assert!(path.exists(), "opening the index builds the missing word index");

        fs::write(&path, b"CERBOLEX damaged").unwrap();
        assert_eq!(vault.found("flour"), [page]);
        assert!(LexicalIndex::load(&path).is_ok(), "the damaged file is replaced");
    }

    /// The `about` field: annotation words and type labels, with the label
    /// from the ontology; an ontology change re-indexes the pages.
    #[test]
    fn type_labels_and_annotations_are_searchable() {
        let mut vault = Vault::new();
        let ontology = "00000000-0000-4000-8000-000000000555";
        let dir = vault.ctx.object_path(ontology);
        fs::create_dir_all(&dir).unwrap();
        let class = format!("cerbo:///{ontology}#KitchenScale");
        let vocabulary = |label: &str| {
            format!("<{class}> a <http://www.w3.org/2000/01/rdf-schema#Class> ;\n  <http://www.w3.org/2000/01/rdf-schema#label> \"{label}\" .\n")
        };
        fs::write(dir.join("ontology.ttl"), vocabulary("Kitchen scale")).unwrap();
        let triples = [Triple::new(object_iri(ontology), rdf::schema("name"), Term::from(Literal::new_simple_literal("Vocabulary")))];
        fs::write(dir.join("meta.ttl"), rdf::serialize(&triples)).unwrap();

        let page = vault.write("Widget 137", "Weighs [Pinecil]{ex:Tool} flour.", &[&class]);
        let annotation = format!(
            "@prefix schema: <https://schema.org/> .\n\
             <cerbo:///{page}> schema:mentions [ a <https://example.com/ns/SolderingIron> ; schema:name \"Pinecil\" ] .\n"
        );
        fs::write(vault.ctx.object_path(&page).join("annotations.ttl"), annotation).unwrap();
        let other = vault.write("Kettle", "Boils water for tea.", &[NOTE]);

        assert_eq!(vault.found("kitchen scale"), std::slice::from_ref(&page), "the ontology label is indexed");
        assert_eq!(vault.found("soldering iron"), std::slice::from_ref(&page), "the annotation type's label is indexed");
        assert_eq!(vault.found("widget 137"), std::slice::from_ref(&page));
        assert_eq!(vault.found("water"), [other]);

        fs::write(dir.join("ontology.ttl"), vocabulary("Weighing device")).unwrap();
        assert_eq!(vault.found("weighing device"), std::slice::from_ref(&page), "an ontology change re-indexes its pages");
        assert!(vault.found("kitchen").is_empty());
    }

    /// Spec "Title beats text" and "Ranked hits": ordered by score, each with
    /// a snippet.
    #[test]
    fn hits_are_ranked_with_a_score_and_a_snippet() {
        let mut vault = Vault::new();
        let filler = "Notes on the week. ".repeat(12);
        let weekend = vault.write("Weekend", &format!("{filler}Fed the sourdough and baked rye bread.\n\n{filler}"), &[NOTE]);
        let sourdough = vault.write("Sourdough", "Flour, water and time.", &[NOTE]);
        vault.write("Cats", "They purr.", &[NOTE]);

        let hits = vault.words("sourdough");
        assert_eq!(hits.iter().map(|h| h.uuid.as_str()).collect::<Vec<_>>(), [sourdough.as_str(), weekend.as_str()]);
        assert!(hits[0].score > hits[1].score && hits[1].score > 0.0, "{hits:?}");
        assert_eq!(hits[0].title, "Sourdough");
        assert_eq!(hits[0].snippet, "Flour, water and time.", "a title hit shows the opening of the text");
        assert!(hits[1].snippet.contains("Fed the sourdough and baked rye bread."), "{:?}", hits[1].snippet);

        let limited = search_words(&vault.ctx, "sourdough", &SearchOptions { limit: 1, ..Default::default() }, IndexOptions::default());
        assert_eq!(limited.unwrap().len(), 1);
    }

    /// Spec "Quoted literal": only pages holding the exact text, link targets
    /// included, which the word index leaves out.
    #[test]
    fn a_quoted_query_matches_the_literal_text_only() {
        let mut vault = Vault::new();
        let target = vault.write("Target", "Nothing here.", &[NOTE]);
        let short = &target[..13];
        let linking = vault.write("Linking", &format!("See [the target](cerbo:///{target}) for more."), &[NOTE]);
        vault.write("Mention", "The word cerbo alone.", &[NOTE]);
        vault.write("Order", "Words: more for see.", &[NOTE]);

        let hits = vault.words(&format!("\"cerbo:///{short}\""));
        assert_eq!(hits.iter().map(|h| h.uuid.as_str()).collect::<Vec<_>>(), [linking.as_str()]);
        assert!(hits[0].snippet.contains(&format!("cerbo:///{target}")), "{:?}", hits[0].snippet);

        // A phrase: these words in this order, case-insensitive.
        assert_eq!(vault.found("\"FOR MORE\""), std::slice::from_ref(&linking));
        assert_eq!(vault.found("for more").len(), 2, "unquoted, the words match in any order");
        assert!(vault.found("\"\"").is_empty());
    }

    /// A page that cannot be read as text is left as it was in the word
    /// index, and every catch-up tries it again until it can be read.
    #[test]
    fn an_unreadable_page_is_tried_again_by_the_next_catch_up() {
        let mut vault = Vault::new();
        let page = vault.write("Sourdough", "Flour.", &[NOTE]);
        assert_eq!(vault.found("flour"), std::slice::from_ref(&page));

        // Caught mid-rewrite: not UTF-8, so it cannot be read as text.
        fs::write(vault.ctx.object_path(&page).join("page.md"), b"Rye \xff").unwrap();
        let catch_up = || {
            let mut index = SemanticIndex::open(&vault.ctx, IndexOptions::default()).unwrap();
            index.catch_up(None).unwrap()
        };
        assert_eq!(catch_up().upserted, 1);
        assert_eq!(catch_up().upserted, 1, "the unreadable page must be tried again");
        assert_eq!(vault.indexed("flour"), std::slice::from_ref(&page), "its old words stay meanwhile");

        fs::write(vault.ctx.object_path(&page).join("page.md"), "Rye and spelt.").unwrap();
        assert_eq!(vault.found("rye"), std::slice::from_ref(&page));
        assert_eq!(catch_up().upserted, 0, "a readable page is not indexed again");
    }

    /// A rebuild into a generation number whose old word index file is still
    /// there (its state was lost) removes that file before the switch, so it
    /// is never taken for the new generation's.
    #[test]
    fn a_rebuild_removes_an_old_word_index_of_its_generation() {
        use crate::semantic::session::BuildProgress;
        use std::sync::atomic::{AtomicBool, Ordering};
        let mut vault = Vault::new();
        let page = vault.write("Sourdough", "Flour.", &[NOTE]);
        assert_eq!(vault.found("flour"), std::slice::from_ref(&page));

        let mut index = SemanticIndex::open(&vault.ctx, IndexOptions::default()).unwrap();
        let path = vault.location().lexical_path(vault.generation() + 1);
        let mut old = LexicalIndex::new();
        let ghost = PageFields { title: "Ghost".into(), about: String::new(), text: "ghost".into() };
        old.index("00000000-0000-4000-8000-000000000137", &ghost);
        old.save(&path).unwrap();
        let left_at_switch = AtomicBool::new(true);
        let progress = |p: BuildProgress| {
            if let BuildProgress::Loaded { .. } = p {
                left_at_switch.store(path.exists(), Ordering::SeqCst);
            }
        };
        index.rebuild(Some(&progress)).unwrap();
        drop(index);
        assert!(!left_at_switch.load(Ordering::SeqCst), "the old word index must be gone before the switch");
        assert!(vault.found("ghost").is_empty());
        assert_eq!(vault.found("flour"), [page]);
    }

    /// Memories are in the word index but left out before the limit (design D5).
    #[test]
    fn memories_are_left_out_before_the_limit() {
        let mut vault = Vault::new();
        let memory = vault.write("Sourdough", "sourdough sourdough", &[&format!("{NS_CERBO}AgentMemory")]);
        let pages: Vec<String> = (0..3).map(|i| vault.write(&format!("Bread {i}"), "sourdough loaf", &[NOTE])).collect();

        let two = SearchOptions { limit: 2, ..SearchOptions::default() };
        let hits = search_words(&vault.ctx, "sourdough", &two, IndexOptions::default()).unwrap();
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert!(hits.iter().all(|h| pages.contains(&h.uuid)), "{hits:?}");
        let with = SearchOptions { exclude_memories: false, ..two };
        let hits = search_words(&vault.ctx, "sourdough", &with, IndexOptions::default()).unwrap();
        assert_eq!(hits[0].uuid, memory);
    }
}
