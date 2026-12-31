//! `Services` starts in an empty home, finds a vault and keeps writes in order.
use cerbo_core::CerboContext;
use cerbo_services::{ServiceError, Services};
use std::sync::{Arc, Mutex};

fn home() -> (tempfile::TempDir, CerboContext) {
    let dir = tempfile::tempdir().unwrap();
    let ctx = CerboContext { config_dir: dir.path().join("config"), cache_dir: dir.path().join("cache") };
    std::fs::create_dir_all(&ctx.config_dir).unwrap();
    std::fs::create_dir_all(&ctx.cache_dir).unwrap();
    (dir, ctx)
}

#[test]
fn an_object_is_read_from_the_vault_or_its_temporary_store() {
    let (dir, ctx) = home();
    let services = Services::start_in(ctx.clone(), Arc::new(|_| {})).unwrap();
    let (vault, _) = cerbo_core::vault::vault_create(&ctx, &dir.path().join("n.cerbo"), "n".into(), false).unwrap();
    let kept = cerbo_core::page::page_create(&services.vault_ctx(&vault.id).unwrap(), "Kept".into()).unwrap();
    let store = cerbo_core::temporary::ctx(&ctx.cache_dir, &vault.id).unwrap();
    let report = cerbo_core::page::page_create(&store, "Report".into()).unwrap();
    assert_eq!(services.object_ctx(&vault.id, &kept).unwrap().config_dir, vault.path);
    assert_eq!(services.object_ctx(&vault.id, &report).unwrap().config_dir, store.config_dir);
    assert_eq!(services.vault_root("nowhere").unwrap_err().code, cerbo_core::rpc::CODE_UNKNOWN_VAULT);
}

#[test]
fn writes_run_in_the_order_they_were_queued_and_survive_a_crash() {
    let (_dir, ctx) = home();
    let services = Services::start_in(ctx, Arc::new(|_| {})).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    for i in 0..137 {
        let seen = Arc::clone(&seen);
        services.queue_write(
            move |_| if i == 7 { panic!("a broken write") } else { Ok(i) },
            move |r: Result<i32, ServiceError>| seen.lock().unwrap().push(r.ok()),
        );
    }
    services.shutdown();
    let want: Vec<_> = (0..137).map(|i| (i != 7).then_some(i)).collect();
    assert_eq!(*seen.lock().unwrap(), want);
}
