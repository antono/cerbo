//! Search quality check (change `improve-search`, design D8).
//!
//! `fixtures/search-eval/` is a small vault in Russian and English: thin
//! device pages, long journal pages whose answer sits in the last section,
//! and near-duplicate pages. `queries.toml` lists queries with the pages a
//! good search returns.
//!
//! `fixture_loads` always runs and checks that the fixture is consistent.
//! `search_quality` is ignored: it needs the real model and ONNX Runtime.
//! Run it inside the devshell with the model files at hand:
//!
//! ```text
//! CERBO_MODEL_DIR=<cache>/cerbo/models/<commit> \
//!   cargo test -p cerbo-core --features embeddings --test search_quality \
//!   -- --ignored --nocapture
//! ```
//!
//! It prints recall@5 and MRR per search mode, overall and per query kind,
//! and the rank of the first expected page for every query.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::{annotations, page, rdf, vault_identity, CerboContext, VaultContext};
use oxrdf::{Literal, NamedNode, Term, Triple};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// One page of the fixture: a Markdown file with a TOML header between `+++`
/// lines (`uuid`, `title` and an optional extra `type` such as `schema:Product`).
#[derive(Debug, Clone, Deserialize)]
struct FixturePage {
    uuid: String,
    title: String,
    #[serde(rename = "type")]
    class: Option<String>,
    #[serde(skip)]
    body: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Query {
    text: String,
    kind: String,
    /// The pages a good search returns, best first.
    expected: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct QueryFile {
    query: Vec<Query>,
}

/// What every query tests; see the head of `queries.toml`.
const KINDS: [&str; 6] = ["name", "form", "describe", "cross", "deep", "near"];

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/search-eval")
}

fn parse_page(path: &Path) -> FixturePage {
    let text = fs::read_to_string(path).unwrap();
    let name = path.display();
    let rest = text.strip_prefix("+++\n").unwrap_or_else(|| panic!("{name}: no `+++` header"));
    let (header, body) = rest.split_once("\n+++\n").unwrap_or_else(|| panic!("{name}: the header is not closed"));
    let mut page: FixturePage = toml::from_str(header).unwrap_or_else(|e| panic!("{name}: {e}"));
    page.body = body.to_string();
    page
}

/// The fixture's pages, in file order, and its queries.
fn load_fixture() -> (Vec<FixturePage>, Vec<Query>) {
    let dir = fixture_dir();
    let mut files: Vec<PathBuf> = fs::read_dir(dir.join("pages"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    files.sort();
    let pages = files.iter().map(|p| parse_page(p)).collect();
    let queries: QueryFile = toml::from_str(&fs::read_to_string(dir.join("queries.toml")).unwrap()).unwrap();
    (pages, queries.query)
}

/// `schema:Name` as an IRI; the fixture uses no other prefix.
fn class_iri(class: &str) -> NamedNode {
    let local = class.strip_prefix("schema:").unwrap_or_else(|| panic!("unknown prefix in type {class}"));
    rdf::schema(local)
}

/// Write the fixture as a vault under `root`, with a private cache, the way
/// Cerbo stores pages: `meta.ttl`, `page.md` and `annotations.ttl`.
fn build_vault(root: &Path, pages: &[FixturePage]) -> VaultContext {
    let vault_path = root.join("vault");
    fs::create_dir_all(cerbo_core::layout::objects_dir(&vault_path)).unwrap();
    vault_identity::write(&vault_path, &vault_identity::new_id()).unwrap();
    let ctx = VaultContext {
        vault_path,
        global: CerboContext { config_dir: root.join("config"), cache_dir: root.join("cache") },
    };
    for page in pages {
        let dir = ctx.object_path(&page.uuid);
        fs::create_dir_all(&dir).unwrap();
        let subject = rdf::object_iri(&page.uuid);
        let mut meta = vec![
            Triple::new(subject.clone(), rdf::rdf_type(), Term::from(rdf::schema("NoteDigitalDocument"))),
            Triple::new(subject.clone(), rdf::schema("name"), Term::from(Literal::new_simple_literal(&page.title))),
            Triple::new(subject.clone(), rdf::schema("dateCreated"), Term::from(rdf::date_time("2026-01-01T00:00:00Z"))),
            Triple::new(subject.clone(), rdf::schema("dateModified"), Term::from(rdf::date_time("2026-01-01T00:00:00Z"))),
        ];
        if let Some(class) = &page.class {
            meta.push(Triple::new(subject.clone(), rdf::rdf_type(), Term::from(class_iri(class))));
        }
        fs::write(dir.join("meta.ttl"), rdf::serialize(&meta)).unwrap();
        fs::write(dir.join("page.md"), &page.body).unwrap();
        let found = annotations::extract_annotations(&page.body);
        let warnings = annotations::annotations_write_vault(&ctx, &page.uuid, &found).unwrap();
        assert!(warnings.is_empty(), "{}: {warnings:?}", page.title);
    }
    ctx
}

/// The fixture parses, its ids are unique and valid, every expected page and
/// every `cerbo:///` link exists, and it builds into a vault with every page.
#[test]
fn fixture_loads() {
    let (pages, queries) = load_fixture();
    assert!(pages.len() >= 35, "expected about 40 pages, found {}", pages.len());
    assert!(queries.len() >= 25, "expected about 30 queries, found {}", queries.len());

    let ids: BTreeSet<&str> = pages.iter().map(|p| p.uuid.as_str()).collect();
    assert_eq!(ids.len(), pages.len(), "duplicate page uuids");
    for page in &pages {
        assert!(uuid::Uuid::parse_str(&page.uuid).is_ok(), "{}: bad uuid {}", page.title, page.uuid);
        assert!(!page.body.trim().is_empty(), "{}: empty page", page.title);
        if let Some(class) = &page.class {
            class_iri(class);
        }
        for target in cerbo_core::links::extract_object_refs(&page.body) {
            assert!(ids.contains(target.uuid.as_str()), "{}: link to a missing page {}", page.title, target.uuid);
        }
    }
    for query in &queries {
        assert!(!query.expected.is_empty(), "{:?}: no expected page", query.text);
        assert!(KINDS.contains(&query.kind.as_str()), "{:?}: unknown kind {}", query.text, query.kind);
        for uuid in &query.expected {
            assert!(ids.contains(uuid.as_str()), "{:?}: expects a missing page {uuid}", query.text);
        }
    }
    for kind in KINDS {
        assert!(queries.iter().any(|q| q.kind == kind), "no query of kind {kind}");
    }
    // Long pages exist whose last section is beyond the model's 512 tokens.
    let deep: Vec<&FixturePage> = pages.iter().filter(|p| p.body.chars().count() > 2_000).collect();
    assert!(deep.len() >= 4, "expected at least 4 long journal pages, found {}", deep.len());

    let tmp = tempfile::TempDir::new().unwrap();
    let ctx = build_vault(tmp.path(), &pages);
    let listed: BTreeSet<String> = page::page_list(&ctx.page_ctx()).unwrap().into_iter().map(|p| p.uuid).collect();
    assert_eq!(listed, ids.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>());
    let annotated = pages.iter().filter(|p| ctx.object_path(&p.uuid).join("annotations.ttl").exists()).count();
    assert!(annotated >= 15, "expected annotated pages, found {annotated}");
}

/// The quality run itself; it needs the model, so the `embeddings` feature.
#[cfg(feature = "embeddings")]
mod quality {
    use super::*;
    use cerbo_core::semantic::{self, FastEmbedder, IndexOptions, SearchOptions};
    use std::collections::BTreeMap;

    /// Pages a mode returns per query; ranks beyond it count as "not found".
    const DEPTH: usize = 10;
    /// The cut-off of recall@k.
    const RECALL_AT: usize = 5;

    /// recall@k and MRR of one mode over a set of queries.
    #[derive(Debug, Default, Clone, Copy)]
    struct Score {
        recall: f64,
        mrr: f64,
        queries: usize,
    }

    impl Score {
        fn add(&mut self, expected: &[String], ranked: &[String]) {
            let top: BTreeSet<&String> = ranked.iter().take(RECALL_AT).collect();
            let found = expected.iter().filter(|e| top.contains(e)).count();
            self.recall += found as f64 / expected.len().min(RECALL_AT) as f64;
            if let Some(rank) = first_rank(expected, ranked) {
                self.mrr += 1.0 / rank as f64;
            }
            self.queries += 1;
        }

        fn recall(&self) -> f64 {
            self.recall / self.queries.max(1) as f64
        }

        fn mrr(&self) -> f64 {
            self.mrr / self.queries.max(1) as f64
        }
    }

    /// The 1-based rank of the first expected page in `ranked`.
    fn first_rank(expected: &[String], ranked: &[String]) -> Option<usize> {
        ranked.iter().position(|u| expected.contains(u)).map(|i| i + 1)
    }

    /// The word search (change `improve-search`, design D3), as `search_text`
    /// and `cerbo search --mode words` run it.
    fn words(ctx: &VaultContext, query: &str) -> Vec<String> {
        let options = SearchOptions { limit: DEPTH, ..SearchOptions::default() };
        semantic::search_words(ctx, query, &options, IndexOptions::default())
            .unwrap()
            .into_iter()
            .map(|h| h.uuid)
            .collect()
    }

    /// Recall@5 and MRR per mode with the real model.
    #[test]
    #[ignore = "needs ORT_DYLIB_PATH and the model (CERBO_MODEL_DIR); prints the quality numbers"]
    fn search_quality() {
        let (pages, queries) = load_fixture();
        let tmp = tempfile::TempDir::new().unwrap();
        let ctx = build_vault(tmp.path(), &pages);
        let mut embedder = FastEmbedder::load(&ctx.global.cache_dir).expect("the model loads (CERBO_MODEL_DIR, ORT_DYLIB_PATH)");
        semantic::refresh_embeddings(&ctx, &mut embedder, IndexOptions::default()).unwrap();

        let options = SearchOptions { limit: DEPTH, ..SearchOptions::default() };
        let mut meaning = |text: &str| -> Vec<String> {
            semantic::search(&ctx, text, &options, &mut embedder, IndexOptions::default())
                .unwrap()
                .into_iter()
                .map(|h| h.uuid)
                .collect()
        };
        let mut meanings = Vec::new();
        for query in &queries {
            meanings.push(meaning(&query.text));
        }
        let mut hybrid = |text: &str| -> Vec<String> {
            let results = semantic::hybrid::search(&ctx, text, &options, &mut embedder, IndexOptions::default()).unwrap();
            assert_eq!(results.note, None, "hybrid search must use both rankings here");
            results.hits.into_iter().map(|h| h.uuid).collect()
        };

        // Modes in the order of the report. A mode without results (None) is
        // reported as n/a.
        let modes = ["words", "meaning", "hybrid"];
        let mut ranked: BTreeMap<&str, Vec<Option<Vec<String>>>> = BTreeMap::new();
        for (query, by_meaning) in queries.iter().zip(meanings) {
            ranked.entry("words").or_default().push(Some(words(&ctx, &query.text)));
            ranked.entry("meaning").or_default().push(Some(by_meaning));
            ranked.entry("hybrid").or_default().push(Some(hybrid(&query.text)));
        }

        let title: BTreeMap<&str, &str> = pages.iter().map(|p| (p.uuid.as_str(), p.title.as_str())).collect();
        println!("\nPer query: rank of the first expected page (- = not in the top {DEPTH})");
        println!("{:<46} {:<9} {:>6} {:>8} {:>7}  top meaning hit", "query", "kind", "words", "meaning", "hybrid");
        for (i, query) in queries.iter().enumerate() {
            let rank = |mode: &str| match &ranked[mode][i] {
                Some(r) => first_rank(&query.expected, r).map_or("-".to_string(), |n| n.to_string()),
                None => "n/a".to_string(),
            };
            let top = ranked["meaning"][i].as_ref().and_then(|r| r.first()).map_or("", |u| title[u.as_str()]);
            let text: String = query.text.chars().take(45).collect();
            println!(
                "{text:<46} {:<9} {:>6} {:>8} {:>7}  {top}",
                query.kind,
                rank("words"),
                rank("meaning"),
                rank("hybrid")
            );
        }

        println!("\n{:<8} {:<12} {:>9} {:>6}", "mode", "queries", "recall@5", "MRR");
        let mut overall: BTreeMap<&str, Score> = BTreeMap::new();
        for mode in modes {
            for group in std::iter::once("all").chain(KINDS) {
                let mut score = Score::default();
                let mut available = true;
                for (query, result) in queries.iter().zip(&ranked[mode]) {
                    if group != "all" && query.kind != group {
                        continue;
                    }
                    match result {
                        Some(r) => score.add(&query.expected, r),
                        None => available = false,
                    }
                }
                let label = format!("{group} ({})", queries.iter().filter(|q| group == "all" || q.kind == group).count());
                if available {
                    println!("{mode:<8} {label:<12} {:>9.3} {:>6.3}", score.recall(), score.mrr());
                    if group == "all" {
                        overall.insert(mode, score);
                    }
                } else if group == "all" {
                    println!("{mode:<8} {label:<12} {:>9} {:>6}", "n/a", "n/a");
                }
            }
        }

        if let Some(hybrid) = overall.get("hybrid") {
            for single in ["words", "meaning"] {
                assert!(
                    hybrid.mrr() > overall[single].mrr(),
                    "hybrid MRR {:.3} does not beat {single} MRR {:.3}",
                    hybrid.mrr(),
                    overall[single].mrr()
                );
            }
        }
    }
}
