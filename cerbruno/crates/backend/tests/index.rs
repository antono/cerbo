//! Questions to the index of a real vault.

mod common;

use std::cell::RefCell;
use std::time::{Duration, Instant};

use cerbo_core::semantic::{IndexOptions, QueryOutput, Ranking, SemanticIndex};
use cerbruno_backend::index::{self, EmbeddingStep, IndexError};
use cerbruno_backend::{Saved, VaultSession};
use cerbruno_testkit::{TestHome, TestVault};

fn open(home: &TestHome, vault: &TestVault) -> VaultSession {
    home.backend().open(vault.entry()).unwrap()
}

#[test]
fn links_are_found_in_both_directions() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "a city");
    let trip = vault.page("Trip", &format!("to [Berlin](cerbo:///{berlin})"));
    let session = open(&home, &vault);
    let titles = |links: Result<Vec<_>, IndexError>| -> Vec<String> {
        let links: Vec<cerbo_core::semantic::BacklinkEntry> = links.unwrap();
        links.into_iter().map(|l| l.title).collect()
    };
    assert_eq!(titles(index::links_to(&session, &berlin)), ["Trip"]);
    let shouted = trip.to_uppercase();
    assert_eq!(titles(index::links_from(&session, &shouted)), ["Berlin"]);
    assert!(titles(index::links_from(&session, &berlin)).is_empty());

    // The next answer knows what another program wrote meanwhile.
    vault.write(&trip, "nowhere");
    assert!(titles(index::links_to(&session, &berlin)).is_empty());

    let nothing = "a1b2c3d4-0000-4000-8000-000000000137";
    for answer in [
        index::links_from(&session, nothing),
        index::links_to(&session, nothing),
    ] {
        assert!(matches!(answer, Err(IndexError::Failed(e)) if e.contains(nothing)));
    }
}

#[test]
fn sparql_answers_and_explains_mistakes() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Berlin", "a city");
    let session = open(&home, &vault);
    let by_name = "SELECT ?page WHERE { ?page schema:name \"Berlin\" }";
    let QueryOutput::Solutions { rows, .. } = index::sparql(&session, by_name).unwrap() else {
        panic!("a SELECT gives rows");
    };
    assert_eq!(rows.len(), 1);
    let Err(IndexError::Failed(why)) = index::sparql(&session, "SELECT ?page WHERE {") else {
        panic!("not a query");
    };
    assert!(why.contains("syntax"), "{why}");
    assert!(index::sparql(&session, "CLEAR ALL").is_err());

    let prefixes = index::prefixes(&session).unwrap();
    assert_eq!(prefixes["foaf"], "http://xmlns.com/foaf/0.1/");
}

#[test]
fn pages_of_a_class_do_not_wait_for_the_index() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Berlin", "a city");
    let session = open(&home, &vault);
    index::sparql(&session, "ASK {}").unwrap();
    assert!(
        index::pages_of_class(&session, "schema:City")
            .unwrap()
            .filtered
    );

    let held = SemanticIndex::open(&session.index_ctx(), IndexOptions::default()).unwrap();
    let start = Instant::now();
    let pages = index::pages_of_class(&session, "schema:City").unwrap();
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(!pages.filtered && pages.note.is_some());
    assert_eq!(pages.pages.len(), 1);
    drop(held);
}

#[test]
fn a_busy_index_says_so_and_does_not_hold_up_saves() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "a city");
    let trip = vault.page("Trip", "to somewhere");
    let session = open(&home, &vault);
    assert!(index::links_to(&session, &berlin).unwrap().is_empty());

    let held = SemanticIndex::open(&session.index_ctx(), IndexOptions::default()).unwrap();
    let start = Instant::now();
    let text = format!("to [Berlin](cerbo:///{berlin})");
    let saved = session.save(&trip, &text, "to somewhere");
    assert_eq!(saved, Ok(Saved::Yes));
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(index::links_to(&session, &berlin), Err(IndexError::Busy));

    drop(held);
    assert_eq!(index::links_to(&session, &berlin).unwrap().len(), 1);
}

#[test]
fn search_by_words_needs_no_model() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "trains and museums");
    vault.page("Oslo", "boats");
    let session = open(&home, &vault);
    let found = index::search(&session, "museums", 10).unwrap();
    let hits: Vec<_> = found.hits.iter().map(|h| &*h.uuid).collect();
    assert_eq!(hits, [&*berlin]);
    assert!(found.note.is_some());
    let similar = index::similar(&session, &berlin, 10);
    assert_eq!(similar, Err(IndexError::NoEmbeddings));
}

#[test]
fn embeddings_add_similar_notes_and_search_by_meaning() {
    let home = TestHome::new();
    // The stand-in for the model.
    // SAFETY: no other thread runs yet.
    unsafe { std::env::set_var("CERBO_TEST_MOCK_EMBEDDER", "1") };
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "trains and museums");
    let lisbon = vault.page("Lisbon", "trains and museums");
    vault.page("Taxes", "forms");
    let session = open(&home, &vault);

    let steps = RefCell::new(Vec::new());
    index::enable_embeddings(&session, &|step| steps.borrow_mut().push(step)).unwrap();
    let steps = steps.into_inner();
    let embedded = |s: &EmbeddingStep| matches!(s, EmbeddingStep::Embed { done, total } if done == total && *done >= 3);
    assert!(steps.iter().any(embedded), "{steps:?}");
    assert_eq!(steps.last(), Some(&EmbeddingStep::Compare));

    let similar = index::similar(&session, &berlin, 1).unwrap();
    assert_eq!(similar.len(), 1);
    assert_eq!(similar[0].uuid, lisbon);
    let found = index::search(&session, "museums", 10).unwrap();
    assert!(found.hits[0].matched.contains(&Ranking::Meaning));
}
