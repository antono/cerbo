//! Search by meaning with core's stand-in for the model. One test only: it
//! sets an environment variable of the whole process.
#![cfg(feature = "test-utils")]

use cerbo_core::CerboContext;
use cerbo_services::local::SemanticPhase;
use cerbo_services::{AppEvent, IndexError, Services};
use std::sync::{Arc, Mutex};

#[test]
fn embeddings_report_their_progress_and_find_similar_pages() {
    // SAFETY: nothing else in this process reads or writes the environment yet.
    unsafe { std::env::set_var(cerbo_core::semantic::MOCK_EMBEDDER_ENV, "1") };
    let dir = tempfile::tempdir().unwrap();
    let ctx = CerboContext { config_dir: dir.path().join("config"), cache_dir: dir.path().join("cache") };
    std::fs::create_dir_all(&ctx.config_dir).unwrap();
    std::fs::create_dir_all(&ctx.cache_dir).unwrap();
    let steps = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&steps);
    let sink = Arc::new(move |event| {
        if let AppEvent::Semantic { progress, .. } = event {
            seen.lock().unwrap().push(progress);
        }
    });
    let s = Services::start_in(ctx.clone(), sink).unwrap();
    let path = dir.path().join("n.cerbo");
    let vault = cerbo_core::vault::vault_create(&ctx, &path, "n".into(), false).unwrap().0.id;
    let mut pages = Vec::new();
    for title in ["Berlin", "Rome", "Paris"] {
        let page = s.page_create(&vault, title, None).unwrap();
        s.page_write(&vault, &page, &format!("# {title}\n\nA city with museums and trains.\n")).unwrap();
        pages.push(page);
    }

    assert_eq!(s.similar(&vault, &pages[0], 137).unwrap_err(), IndexError::NoEmbeddings);
    assert_eq!(s.embeddings_refresh(&vault).unwrap().embedded, 3);
    let told = std::mem::take(&mut *steps.lock().unwrap());
    assert!(told.iter().any(|p| p.phase == SemanticPhase::Embed && (p.done, p.total) == (3, 3)), "{told:?}");
    assert_eq!(told.last().unwrap().phase, SemanticPhase::Similarity);

    let near = s.similar(&vault, &pages[0], 137).unwrap();
    assert!(!near.is_empty() && near.iter().all(|hit| hit.uuid != pages[0]), "{near:?}");
    assert_eq!(s.embeddings_refresh(&vault).unwrap().embedded, 0, "nothing changed");
    assert_eq!(s.search_text(&vault, "museums", 137).unwrap().note, None);
    s.shutdown();
}
