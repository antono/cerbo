//! Commits, history and syncs with a bare repository on this disk.

use crate::support::{Machine, Setup};
use cerbo_core::git::ConflictKind;
use cerbo_core::rpc::{self, Event};
use cerbo_core::vault::Vault;
use cerbo_services::daemon::*;
use cerbo_services::{AppEvent, ServiceError};
use std::path::Path;

/// A machine with the vault "notes" in git.
fn with_git() -> (Machine, Vault) {
    let setup = Setup::new();
    let vault = setup.vault("notes");
    let machine = setup.start();
    machine.sign_commits();
    machine.services.git_init(&vault.id, Some("  ")).unwrap();
    (machine, vault)
}

fn sync(machine: &Machine, vault: &str) -> Result<SyncReport, ServiceError> {
    machine.services.git_sync(vault, RemoteAnswer::default())
}

fn clone_from(machine: &Machine, bare: &Path) -> Vault {
    let request = CloneRequest { url: bare.to_string_lossy().into_owned(), ..Default::default() };
    match machine.services.vault_clone(request).unwrap() {
        CloneAnswer::Cloned { vault, initialised: false, .. } => vault,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_vault_without_git_has_no_status_history_or_conflicts() {
    let setup = Setup::new();
    let vault = setup.vault("notes");
    let machine = setup.start();
    let services = &machine.services;
    assert_eq!(services.git_status(&vault.id).unwrap(), None);
    assert_eq!(services.git_conflicts(&vault.id).unwrap(), None);
    assert!(services.git_log(&vault.id, None, None).unwrap().is_empty());
    assert_eq!(services.git_exit_commit(&vault.id).unwrap(), CommitOutcome::default());
    assert_eq!(services.git_identity().unwrap(), None);
    let error = services.git_init(&vault.id, None).unwrap_err();
    assert!(error.message.to_lowercase().contains("name"), "nobody to sign the commit: {error}");
    let nameless = GitIdentity { name: " ".into(), email: "ann@example.com".into() };
    assert_eq!(services.git_identity_set(&nameless).unwrap_err().message, "both a name and an email are needed");
}

#[test]
fn a_commit_holds_what_the_person_saw() {
    let (machine, vault) = with_git();
    let (services, v) = (&machine.services, vault.id.as_str());
    let clean = services.git_status(v).unwrap().unwrap();
    assert!(clean.clean && !clean.has_remote && clean.head.is_some(), "{clean:?}");
    assert_eq!(services.git_draft_request(v).unwrap(), None);
    assert!(!services.git_commit(v, None, None).unwrap().committed);

    let page = machine.page(v, "Berlin trip", "day one\n");
    let status = services.git_status(v).unwrap().unwrap();
    assert!(!status.clean);
    assert_eq!((status.objects[0].uuid.as_str(), status.objects[0].title.as_str()), (page.as_str(), "Berlin trip"));
    let draft = services.git_draft_request(v).unwrap().unwrap();
    assert!(draft.subject.contains("Berlin trip") && draft.prompt.contains("day one"), "{draft:?}");

    // The page changes while the dialog is open.
    machine.write_page(v, &page, "day one\nday two\n");
    let error = services.git_commit(v, None, Some(&draft.fingerprint)).unwrap_err();
    assert!(error.is(rpc::CODE_CONFLICT), "{error:?}");
    let draft = services.git_draft_request(v).unwrap().unwrap();
    let made = services.git_commit(v, Some("Planned 137 days."), Some(&draft.fingerprint)).unwrap();
    assert!(made.committed && made.objects.len() == 1, "{made:?}");

    let log = services.git_log(v, Some(&page), None).unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!((log[0].commit.as_str(), log[0].author.as_str()), (made.commit.as_deref().unwrap(), "Ann"));
    assert_eq!(log[0].body.as_deref(), Some("Planned 137 days."));
    assert_eq!(
        (log[0].changes.as_slice(), log[0].trailers.trigger.as_deref()),
        (&["created".into()][..], Some("user"))
    );
    assert_eq!(services.git_log(v, None, Some(1)).unwrap().len(), 1);
    let shown = services.git_show(v, &log[0].commit).unwrap();
    assert_eq!((shown.subject, shown.objects.len()), (log[0].subject.clone(), 1));
    assert!(shown.pages[0].diff.contains("+day two"), "{:?}", shown.pages);
}

#[test]
fn an_object_goes_back_to_how_a_commit_left_it() {
    let (machine, vault) = with_git();
    let (services, v) = (&machine.services, vault.id.as_str());
    let page = machine.page(v, "Berlin trip", "day one\n");
    let first = services.git_commit(v, None, None).unwrap().commit.unwrap();
    machine.write_page(v, &page, "day two\n");
    services.git_commit(v, None, None).unwrap();

    machine.write_page(v, &page, "a slip\n");
    let versions = services.git_object_versions(v, &page, None).unwrap();
    assert!(versions.diffable);
    let text = versions.files.iter().find(|f| f.path == "page.md").unwrap();
    assert!(text.before.contains("day two") && text.after.contains("a slip"), "{text:?}");
    assert_eq!(services.git_discard(v, &page).unwrap(), "reverted");
    assert_eq!(machine.read_page(v, &page), "day two\n");
    assert_eq!(services.git_discard(v, &page).unwrap(), "unchanged");

    assert!(services.git_restore(v, &page, &first).unwrap().committed);
    assert_eq!(machine.read_page(v, &page), "day one\n");
    assert!(services.git_status(v).unwrap().unwrap().clean);

    cerbo_core::page::page_delete(&services.vault_ctx(v).unwrap(), page).unwrap();
    assert_eq!(services.trash_empty(v).unwrap(), 1);
    assert_eq!(services.trash_empty(v).unwrap(), 0);
}

#[test]
fn the_commit_at_quit_says_so() {
    let (machine, vault) = with_git();
    machine.page(&vault.id, "Berlin trip", "day one\n");
    assert!(machine.services.git_exit_commit(&vault.id).unwrap().committed);
    let log = machine.services.git_log(&vault.id, None, Some(1)).unwrap();
    assert_eq!(log[0].trailers.trigger.as_deref(), Some("exit"));
    assert!(!machine.services.git_exit_commit(&vault.id).unwrap().committed);
}

/// Two copies of one vault, each on a machine of its own.
#[test]
fn two_machines_sync_and_settle_their_conflicts() {
    let (ann, vault) = with_git();
    let v = vault.id.as_str();
    let bare = ann.bare("srv.cerbo.git");
    let page = ann.page(v, "Berlin trip", "day one\n");
    let change = ann.services.git_set_remote(v, &format!(" {} ", bare.display())).unwrap();
    assert!(change.changed);
    let error = sync(&ann, v).unwrap_err();
    assert!(error.message.contains("uncommitted"), "{error}");
    ann.services.git_commit(v, None, None).unwrap();
    let SyncReport::Merged { pushed: Some(_), .. } = sync(&ann, v).unwrap() else { panic!("no push") };

    // Bo clones it; every stage of the clone is told. His daemon looks for
    // remote commits all the time.
    let bo = Setup::new().start_with(&[("CERBO_TEST_FETCH_INTERVAL_MS", "200")]);
    bo.sign_commits();
    assert_eq!(clone_from(&bo, &bare).id, v);
    bo.wait_for("news of the clone", |event| matches!(event, AppEvent::Clone(_)).then_some(()));
    // The daemon has to see the new vault first.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while let Err(e) = bo.services.git_status(v) {
        assert!(std::time::Instant::now() < deadline, "{e}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    // Both change the page; Ann is first.
    ann.write_page(v, &page, "day one, by train\n");
    ann.services.git_commit(v, None, None).unwrap();
    sync(&ann, v).unwrap();
    bo.services.watch_remote_changes().unwrap();
    let (count, subjects) = bo.daemon_says("remote commits", |event| match event {
        Event::RemoteAhead { count, subjects, .. } => Some((*count, subjects.clone())),
        _ => None,
    });
    assert_eq!((count, subjects.len()), (1, 1));
    bo.write_page(v, &page, "day one, by plane\n");
    bo.services.git_commit(v, None, None).unwrap();
    let ours = bo.services.git_status(v).unwrap().unwrap();
    assert_eq!((ours.ahead, ours.behind), (Some(1), Some(1)), "{ours:?}");

    let stopped = |answer| match answer {
        SyncReport::Conflicts { conflicts, remote_commits: 1, .. } => conflicts,
        other => panic!("{other:?}"),
    };
    let conflicts = stopped(sync(&bo, v).unwrap());
    assert_eq!((conflicts[0].object.as_str(), conflicts[0].kind), (page.as_str(), ConflictKind::Text));
    bo.daemon_says("the conflict", |event| matches!(event, Event::SyncConflict { .. }).then_some(()));
    let list = bo.services.git_conflicts(v).unwrap().unwrap();
    assert!(!list.interrupted && list.branch == "main");
    let open = &list.conflicts[0];
    assert_eq!(open.base.as_deref(), Some("day one\n"));
    assert_eq!(open.local.as_deref(), Some("day one, by plane\n"));
    assert_eq!(open.remote.as_deref(), Some("day one, by train\n"));
    assert!(open.merged.as_deref().unwrap().contains("<<<<<<<"), "{open:?}");

    // Giving up brings the page back; the next sync stops again.
    bo.services.git_abort(v).unwrap();
    assert_eq!(bo.services.git_conflicts(v).unwrap(), None);
    assert_eq!(bo.read_page(v, &page), "day one, by plane\n");
    stopped(sync(&bo, v).unwrap());
    let text = Resolution::Text("day one, by bike\n".into());
    let settled = bo.services.git_resolve(v, &page, text, Some(ConflictKind::Text)).unwrap();
    assert_eq!((settled.resolved.len(), settled.remaining.len()), (1, 0));
    let SyncReport::Merged { outcome: MergeOutcome::Merged, pushed: Some(_), .. } = sync(&bo, v).unwrap() else {
        panic!("not merged")
    };
    let SyncReport::Merged { outcome: MergeOutcome::FastForward, .. } = sync(&ann, v).unwrap() else {
        panic!("not taken over")
    };
    assert_eq!(ann.read_page(v, &page), "day one, by bike\n");

    // The two short answers: this side, and the other.
    for (resolution, wanted) in [(Resolution::Local, "bo\n"), (Resolution::Remote, "ann\n")] {
        for (machine, text) in [(&ann, "ann\n"), (&bo, "bo\n")] {
            machine.write_page(v, &page, text);
            machine.services.git_commit(v, None, None).unwrap();
        }
        sync(&ann, v).unwrap();
        stopped(sync(&bo, v).unwrap()).len();
        bo.services.git_resolve(v, &page, resolution, None).unwrap();
        sync(&bo, v).unwrap();
        assert_eq!(bo.read_page(v, &page), wanted);
        sync(&ann, v).unwrap();
        for machine in [&ann, &bo] {
            machine.write_page(v, &page, "level again\n");
        }
        ann.services.git_commit(v, None, None).unwrap();
        sync(&ann, v).unwrap();
        bo.services.git_discard(v, &page).unwrap();
        sync(&bo, v).unwrap();
    }
}
