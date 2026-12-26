//! Commit on request and history in vault terms (change `add-vault-git`,
//! tasks 4.1–4.2; spec `vault-git` "Commit on request", "Commit author",
//! spec `vault-git-commit-message` object trailers and agent co-authors).
//!
//! Vaults are made git-backed with `git::init` in temporary folders; the
//! identity is set in each repository's own config, so the user's global git
//! config never matters. No `git` program, no network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::{self, journal, CommitOutcome, CommitRequest, GitError, Trigger};
use cerbo_core::{layout, page, CerboContext};
use git2::{Repository, Signature};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

struct Vault {
    tmp: TempDir,
    ctx: CerboContext,
}

impl Vault {
    /// A git-backed vault with its first commit and an identity in the
    /// repository's own config.
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("notes");
        std::fs::create_dir_all(layout::objects_dir(&root)).unwrap();
        std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
        let ctx = CerboContext { config_dir: root.clone(), cache_dir: tmp.path().join("cache") };
        git::init(&root, None, &author()).unwrap();
        let vault = Vault { tmp, ctx };
        vault.set_identity("Repo User", "repo@example.com");
        vault
    }

    fn root(&self) -> &Path {
        &self.ctx.config_dir
    }

    fn repo(&self) -> Repository {
        Repository::open(self.root()).unwrap()
    }

    /// Set `user.name` and `user.email` in the repository's config; empty
    /// values hide any global identity (an empty value counts as unset).
    fn set_identity(&self, name: &str, email: &str) {
        let mut config = self.repo().config().unwrap().open_level(git2::ConfigLevel::Local).unwrap();
        config.set_str("user.name", name).unwrap();
        config.set_str("user.email", email).unwrap();
    }

    fn journal(&self) -> PathBuf {
        journal::journal_path(&self.tmp.path().join("cache"), VAULT_ID)
    }

    fn head(&self) -> git2::Oid {
        self.repo().head().unwrap().peel_to_commit().unwrap().id()
    }

    fn commit(&self, body: Option<&str>) -> Result<CommitOutcome, GitError> {
        let journal = self.journal();
        git::commit(
            self.root(),
            &CommitRequest { trigger: Trigger::User, body, journal: Some(&journal), fallback_identity: None, deadline: None },
        )
    }

    fn page(&self, title: &str, text: &str) -> String {
        let id = page::page_create(&self.ctx, title.to_string()).unwrap();
        page::page_write(&self.ctx, id.clone(), text.to_string()).unwrap();
        id
    }
}

fn committed(outcome: CommitOutcome) -> git::CommitReport {
    match outcome {
        CommitOutcome::Committed(report) => report,
        CommitOutcome::NothingToCommit { .. } => panic!("expected a commit"),
    }
}

fn message_of(repo: &Repository, oid: &str) -> String {
    repo.find_commit(git2::Oid::from_str(oid).unwrap()).unwrap().message().unwrap().to_string()
}

#[test]
fn commit_holds_every_change_and_leaves_status_clean() {
    let v = Vault::new();
    let shopping = v.page("Shopping", "milk\n");
    v.commit(None).unwrap();
    let before = v.head();

    let packing = v.page("Packing list", "socks\n");
    page::page_update_title(&v.ctx, shopping.clone(), "Groceries".to_string()).unwrap();
    std::fs::write(v.root().join("notes.txt"), "scratch\n").unwrap();

    let report = committed(v.commit(Some("Added a packing list and renamed the\nshopping list.")).unwrap());
    let repo = v.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.id().to_string(), report.commit);
    assert_eq!(head.parent_id(0).unwrap(), before, "exactly one new commit");
    assert_eq!(head.author().name().ok(), Some("Repo User"));
    assert_eq!(head.committer().email().ok(), Some("repo@example.com"));
    assert_eq!(report.branch, "main");
    // A rename among other changes is in the edit group (a lone rename
    // reads `Rename <old> to <new>`).
    assert_eq!(report.subject, "Create Packing list; edit Groceries");

    let message = head.message().unwrap();
    assert!(message.starts_with(&format!("{}\n\nAdded a packing list", report.subject)), "{message}");
    assert!(message.contains("\nCerbo-Format: 1\nCerbo-Trigger: user\n"), "{message}");
    assert!(message.contains(&format!("Cerbo-Object: page {packing} created \"Packing list\"")), "{message}");
    assert!(message.contains(&format!("Cerbo-Object: page {shopping} renamed \"Groceries\" was \"Shopping\"")), "{message}");
    assert!(!message.contains("Co-authored-by"), "only human edits: {message}");
    assert!(!message.contains(" by "), "only human edits: {message}");

    // Stray files stay out and are reported; status is clean.
    assert!(head.tree().unwrap().get_path(Path::new("notes.txt")).is_err());
    assert_eq!(report.other_files.iter().map(|o| o.path.as_str()).collect::<Vec<_>>(), ["notes.txt"]);
    assert!(git::open(v.root()).unwrap().status().unwrap().is_clean());
}

#[test]
fn nothing_to_commit_makes_no_commit() {
    let v = Vault::new();
    let before = v.head();
    std::fs::write(v.root().join("notes.txt"), "not vault data\n").unwrap();
    match v.commit(Some("body")).unwrap() {
        CommitOutcome::NothingToCommit { other_files } => {
            assert_eq!(other_files.len(), 1, "{other_files:?}");
        }
        CommitOutcome::Committed(report) => panic!("committed {report:?}"),
    }
    assert_eq!(v.head(), before);
}

/// The commit at exit (design D10): a commit whose deadline passed before it
/// began writing commits nothing, so a caller that stopped waiting at that
/// deadline can truthfully say the changes are not committed.
#[test]
fn a_commit_past_its_deadline_writes_nothing() {
    let v = Vault::new();
    let before = v.head();
    v.page("Berlin trip", "day one\n");
    let journal = v.journal();
    let late = std::time::SystemTime::now() - std::time::Duration::from_millis(137);
    let request =
        CommitRequest { trigger: Trigger::Exit, body: None, journal: Some(&journal), fallback_identity: None, deadline: Some(late) };
    assert_eq!(git::commit(v.root(), &request).unwrap_err(), GitError::DeadlinePassed);
    assert_eq!(v.head(), before, "no commit");
    assert!(!git::open(v.root()).unwrap().status().unwrap().is_clean(), "the change stays uncommitted");

    let soon = std::time::SystemTime::now() + std::time::Duration::from_secs(137);
    let request = CommitRequest { deadline: Some(soon), ..request };
    committed(git::commit(v.root(), &request).unwrap());
    assert_ne!(v.head(), before);
}

#[test]
fn author_comes_from_git_config_else_cerbo_settings_else_error() {
    let v = Vault::new();
    v.set_identity("", "");
    v.page("Berlin trip", "day one\n");
    let before = v.head();

    // No identity anywhere: refused, nothing committed, and it says how.
    let err = v.commit(None).unwrap_err();
    assert_eq!(err, GitError::NoIdentity);
    assert!(err.to_string().contains("git config --global user.name"), "{err}");
    assert!(err.to_string().contains("git.toml"), "{err}");
    assert_eq!(v.head(), before);
    assert!(!git::open(v.root()).unwrap().status().unwrap().is_clean());

    // Cerbo's settings give the identity when git config has none.
    let config_dir = v.tmp.path().join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    assert_eq!(git::cerbo_identity(&config_dir), None);
    std::fs::write(git::settings_path(&config_dir), "[user]\nname = \"Cerbo User\"\nemail = \"cerbo@example.com\"\n")
        .unwrap();
    let fallback = git::cerbo_identity(&config_dir).unwrap();
    let journal = v.journal();
    let report = committed(
        git::commit(
            v.root(),
            &CommitRequest {
                trigger: Trigger::User,
                body: None,
                journal: Some(&journal),
                fallback_identity: Some((&fallback.0, &fallback.1)),
                deadline: None,
            },
        )
        .unwrap(),
    );
    let repo = v.repo();
    let head = repo.find_commit(git2::Oid::from_str(&report.commit).unwrap()).unwrap();
    assert_eq!(head.author().name().ok(), Some("Cerbo User"));
    assert_eq!(head.author().email().ok(), Some("cerbo@example.com"));

    // Git config wins over Cerbo's settings.
    v.set_identity("Repo User", "repo@example.com");
    v.page("Visa", "apply\n");
    let report = committed(
        git::commit(
            v.root(),
            &CommitRequest {
                trigger: Trigger::User,
                body: None,
                journal: None,
                fallback_identity: Some((&fallback.0, &fallback.1)),
                deadline: None,
            },
        )
        .unwrap(),
    );
    let repo = v.repo();
    let head = repo.find_commit(git2::Oid::from_str(&report.commit).unwrap()).unwrap();
    assert_eq!(head.author().name().ok(), Some("Repo User"));
}

#[test]
fn agent_journal_names_agents_and_is_cleared_by_a_commit() {
    let v = Vault::new();
    let berlin = v.page("Berlin trip", "day one\n");
    let untouched = v.page("Untouched", "same\n");
    v.commit(None).unwrap();

    page::page_write(&v.ctx, berlin.clone(), "day one\nday two\n".to_string()).unwrap();
    journal::record_agent_write(&v.journal(), &berlin, "claude").unwrap();
    // An agent wrote to an object whose text ended unchanged (it wrote the
    // same text back): the commit holds every change, so that object is
    // committed state too and its entry goes.
    journal::record_agent_write(&v.journal(), &untouched, "codex").unwrap();

    let report = committed(v.commit(None).unwrap());
    let message = message_of(&v.repo(), &report.commit);
    assert!(message.contains(&format!("Cerbo-Object: page {berlin} edited \"Berlin trip\" by claude\n")), "{message}");
    assert!(message.contains("Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>"), "{message}");
    assert!(!message.contains("codex"), "{message}");

    let left = journal::read_journal(&v.journal()).unwrap();
    assert!(left.is_empty(), "a commit clears the whole journal: {left:?}");
    assert!(!v.journal().exists());

    // The next human-only edits carry no agent, also on the object the agent
    // wrote to without a net change.
    page::page_write(&v.ctx, berlin.clone(), "day one\nday two\nday three\n".to_string()).unwrap();
    page::page_write(&v.ctx, untouched.clone(), "changed by a person\n".to_string()).unwrap();
    let report = committed(v.commit(None).unwrap());
    let message = message_of(&v.repo(), &report.commit);
    assert!(message.contains(&format!("Cerbo-Object: page {untouched} edited \"Untouched\"\n")), "{message}");
    assert!(!message.contains("claude"), "{message}");
    assert!(!message.contains("codex"), "{message}");
    assert!(!message.contains("Co-authored-by"), "{message}");
}

#[test]
fn commit_on_a_detached_head_is_refused() {
    let v = Vault::new();
    v.page("Berlin trip", "day one\n");
    v.commit(None).unwrap();
    let repo = v.repo();
    let head = v.head();
    v.page("Other", "x\n");
    // Detach on a commit that is not on the branch.
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let foreign = repo.commit(None, &author(), &author(), "foreign\n", &tree, &[]).unwrap();
    repo.set_head_detached(foreign).unwrap();
    let err = v.commit(None).unwrap_err();
    assert!(matches!(err, GitError::NotOnBranch { .. }), "{err:?}");
    assert_eq!(repo.refname_to_id("refs/heads/main").unwrap(), head);
}

#[test]
fn log_lists_commits_with_parsed_trailers_and_filters_by_object() {
    let v = Vault::new();
    let berlin = v.page("Berlin trip", "day one\n");
    let visa = v.page("Visa", "apply\n");
    v.commit(Some("First pages.")).unwrap();
    page::page_update_title(&v.ctx, berlin.clone(), "Berlin \"trip\"".to_string()).unwrap();
    journal::record_agent_write(&v.journal(), &berlin, "claude").unwrap();
    v.commit(None).unwrap();

    // A commit made outside Cerbo (no trailers) that touches the visa page.
    let repo = v.repo();
    let visa_page = layout::object_dir(v.root(), &visa).join(layout::PAGE_FILE);
    std::fs::write(&visa_page, "apply\nby mail\n").unwrap();
    let mut index = repo.index().unwrap();
    let rel = format!("{}/{visa}/{}", layout::OBJECTS_DIR, layout::PAGE_FILE);
    index.add_path(Path::new(&rel)).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().unwrap().peel_to_commit().unwrap();
    repo.commit(Some("HEAD"), &author(), &author(), "Fix visa by hand\n", &tree, &[&parent]).unwrap();

    let vault = git::open(v.root()).unwrap();
    let all = vault.log(None, 50).unwrap();
    let subjects: Vec<&str> = all.iter().map(|e| e.subject.as_str()).collect();
    assert_eq!(
        subjects,
        ["Fix visa by hand", "Rename Berlin trip to Berlin \"trip\"", "Create Berlin trip, Visa", git::INIT_SUBJECT]
    );
    assert!(all[0].trailers.format.is_none() && all[0].trailers.objects.is_empty());
    let rename = &all[1];
    assert_eq!(rename.trailers.format, Some(1));
    assert_eq!(rename.trailers.trigger.as_deref(), Some("user"));
    assert_eq!(rename.trailers.objects.len(), 1);
    let object = &rename.trailers.objects[0];
    assert_eq!((object.kind.as_str(), object.uuid.as_str()), ("page", berlin.as_str()));
    assert_eq!(object.changes, ["renamed"]);
    assert_eq!(object.title, "Berlin \"trip\"");
    assert_eq!(object.previous_title.as_deref(), Some("Berlin trip"));
    assert_eq!(object.agents, ["claude"]);
    assert_eq!(rename.trailers.co_authors, ["Cerbo agent claude <claude@agents.cerbo.invalid>"]);
    assert_eq!(all[2].body.as_deref(), Some("First pages."));
    assert_eq!(all[3].trailers.trigger.as_deref(), Some("init"));
    assert_eq!(all[1].author, "Repo User");
    assert!(all[1].date.starts_with("20"), "{}", all[1].date);

    let berlin_log: Vec<String> = vault.log(Some(&berlin), 50).unwrap().into_iter().map(|e| e.subject).collect();
    assert_eq!(berlin_log, ["Rename Berlin trip to Berlin \"trip\"", "Create Berlin trip, Visa"]);
    let visa_log: Vec<String> = vault.log(Some(&visa), 50).unwrap().into_iter().map(|e| e.subject).collect();
    assert_eq!(visa_log, ["Fix visa by hand", "Create Berlin trip, Visa"]);
    assert_eq!(vault.log(None, 2).unwrap().len(), 2, "the limit applies");
}

#[test]
fn log_of_a_repository_without_commits_is_empty() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    Repository::init(&root).unwrap();
    assert!(git::open(&root).unwrap().log(None, 10).unwrap().is_empty());
}

/// Spec `vault-tree-view`, "Layout is committed": the sidebar layout is the
/// "All notes" view object, so the first folder in a git-backed vault is
/// committed as that view being created, and a later layout change as it
/// being edited (change `tree-layout-as-view`, task 4.3).
#[test]
fn first_folder_commits_the_default_view_object() {
    let v = Vault::new();
    v.page("Shopping", "milk\n");
    v.commit(None).unwrap();
    let view = cerbo_core::tree::default_view_uuid_for(VAULT_ID);
    assert!(!layout::object_dir(v.root(), &view).exists(), "nothing written before the first layout change");

    cerbo_core::tree::folder_create(&v.ctx, "projects/2026").unwrap();
    let report = committed(v.commit(None).unwrap());
    let message = message_of(&v.repo(), &report.commit);
    assert!(message.contains(&format!("\nCerbo-Object: view {view} created \"All notes\"\n")), "{message}");
    assert_eq!(message.matches("Cerbo-Object:").count(), 1, "only the view changed: {message}");
    // The object's files are in the commit, under `vault/<uuid>/`.
    let repo = v.repo();
    let tree = repo.find_commit(git2::Oid::from_str(&report.commit).unwrap()).unwrap().tree().unwrap();
    for file in ["meta.ttl", "view.toml"] {
        let rel = format!("{}/{view}/{file}", layout::OBJECTS_DIR);
        assert!(tree.get_path(Path::new(&rel)).is_ok(), "{rel} not committed");
    }

    cerbo_core::tree::folder_create(&v.ctx, "inbox").unwrap();
    let report = committed(v.commit(None).unwrap());
    let message = message_of(&v.repo(), &report.commit);
    assert!(message.contains(&format!("\nCerbo-Object: view {view} edited \"All notes\"\n")), "{message}");
}

#[test]
fn saving_cerbo_identity_keeps_other_settings_and_refuses_bad_input() {
    let tmp = TempDir::new().unwrap();
    let config_dir = tmp.path().join("config");
    assert!(git::set_cerbo_identity(&config_dir, "  ", "a@example.com").is_err());
    assert!(git::set_cerbo_identity(&config_dir, "Ada", "no-at-sign").is_err());
    assert!(git::set_cerbo_identity(&config_dir, "Ada\nEvil", "a@example.com").is_err());
    assert_eq!(git::cerbo_identity(&config_dir), None);

    git::set_cerbo_identity(&config_dir, " Ada Lovelace ", "ada@example.com").unwrap();
    assert_eq!(git::cerbo_identity(&config_dir), Some(("Ada Lovelace".into(), "ada@example.com".into())));

    std::fs::write(
        git::settings_path(&config_dir),
        "[user]\nname = \"Ada\"\nemail = \"ada@example.com\"\nsigningkey = \"137\"\n\n[other]\nkeep = true\n",
    )
    .unwrap();
    git::set_cerbo_identity(&config_dir, "Grace Hopper", "grace@example.com").unwrap();
    let raw = std::fs::read_to_string(git::settings_path(&config_dir)).unwrap();
    let table: toml::Table = toml::from_str(&raw).unwrap();
    assert_eq!(table["user"]["name"].as_str(), Some("Grace Hopper"));
    assert_eq!(table["user"]["signingkey"].as_str(), Some("137"));
    assert_eq!(table["other"]["keep"].as_bool(), Some(true));
}

// ── One memory per commit (change `add-agent-memory-object`, task 1.5) ──────

#[test]
fn memory_commit_holds_only_the_memory_and_leaves_other_edits_uncommitted() {
    use cerbo_core::memory::{self, MemoryInput};
    let vault = Vault::new();
    let page = vault.page("Hardware", "first");
    vault.commit(None).unwrap();
    page::page_write(&vault.ctx, page.clone(), "edited, not committed".to_string()).unwrap();

    let input = MemoryInput {
        uuid: None,
        title: "Hardware tree".into(),
        description: "tech pages go to Hardware".into(),
        kind: "feedback".into(),
        body: format!("See [Hardware](cerbo:///{page})."),
    };
    let id = memory::memory_write(&vault.ctx, &input).unwrap();
    let repo = git::open(vault.root()).unwrap();
    let mut agents = git::AgentJournal::new();
    agents.entry(id.clone()).or_default().insert("claude".to_string());
    let outcome = repo.commit_objects(std::slice::from_ref(&id), Trigger::Memory, &agents, None).unwrap();
    let CommitOutcome::Committed(report) = outcome else { panic!("no commit") };
    assert!(report.message.contains("Cerbo-Trigger: memory"), "{}", report.message);
    assert!(report.message.contains(&format!("Cerbo-Object: memory {id} created")), "{}", report.message);

    let git_repo = vault.repo();
    let head = git_repo.head().unwrap().peel_to_commit().unwrap();
    let parent = head.parent(0).unwrap();
    let diff = git_repo.diff_tree_to_tree(Some(&parent.tree().unwrap()), Some(&head.tree().unwrap()), None).unwrap();
    let paths: Vec<String> = diff.deltas().map(|d| d.new_file().path().unwrap().to_string_lossy().into_owned()).collect();
    assert!(!paths.is_empty() && paths.iter().all(|p| p.starts_with(&format!("vault/{id}/"))), "{paths:?}");

    // The page edit is still uncommitted.
    let status = repo.status().unwrap();
    assert!(status.objects.iter().any(|o| o.uuid == page), "{:?}", status.objects);
    assert!(!status.objects.iter().any(|o| o.uuid == id), "{:?}", status.objects);

    // Deleting commits the move to the trash, again on its own.
    memory::memory_delete(&vault.ctx, &id).unwrap();
    let CommitOutcome::Committed(report) = repo.commit_objects(std::slice::from_ref(&id), Trigger::Memory, &agents, None).unwrap() else {
        panic!("no commit")
    };
    assert!(report.message.contains("trashed"), "{}", report.message);
    let status = repo.status().unwrap();
    assert!(!status.objects.iter().any(|o| o.uuid == id), "{:?}", status.objects);
    assert!(status.objects.iter().any(|o| o.uuid == page));
}

// ── Versions of an object around a commit (change `object-types-and-diffs`) ──

#[test]
fn object_versions_read_each_changed_text_file_before_and_after_a_commit() {
    let vault = Vault::new();
    let page = vault.page("Plan", "a b c");
    let CommitOutcome::Committed(first) = vault.commit(None).unwrap() else { panic!("no commit") };
    page::page_write(&vault.ctx, page.clone(), "a x c".to_string()).unwrap();
    let CommitOutcome::Committed(second) = vault.commit(None).unwrap() else { panic!("no commit") };

    let repo = git::open(vault.root()).unwrap();
    let edit = repo.object_versions(&second.commit, &page).unwrap();
    assert!(edit.diffable);
    let files: Vec<(&str, &str, &str)> =
        edit.files.iter().map(|f| (f.path.as_str(), f.before.as_str(), f.after.as_str())).collect();
    assert_eq!(files, [("page.md", "a b c", "a x c")]);
    // The commit that made the page has nothing before it.
    let made = repo.object_versions(&first.commit[..7], &page).unwrap();
    assert_eq!((made.files[0].before.as_str(), made.files[0].after.as_str()), ("", "a b c"));
    assert!(repo.object_versions("main", &page).is_err(), "a branch name is not a commit id");

    let at = repo.object_at(&first.commit, &page).unwrap().expect("the commit holds the page");
    assert_eq!(at.files.get("page.md").map(Vec::as_slice), Some(&b"a b c"[..]));
    assert!(at.meta.contains("Plan"), "{}", at.meta);
    assert!(repo.object_at(&first.commit, "00000000-0000-4000-8000-000000000137").unwrap().is_none());
}

// Change `add-vault-history`, spec `vault-git` "An object's uncommitted versions".
#[test]
fn object_changes_compare_head_with_the_working_tree() {
    let vault = Vault::new();
    let repo = git::open(vault.root()).unwrap();
    // Before the first commit HEAD holds nothing.
    let page = vault.page("Plan", "a");
    assert!(repo.head_object(&page).unwrap().is_none());
    let new = repo.object_changes(&page).unwrap();
    assert_eq!((new.files[0].path.as_str(), new.files[0].before.as_str(), new.files[0].after.as_str()), ("page.md", "", "a"));

    vault.commit(None).unwrap();
    assert!(repo.object_changes(&page).unwrap().files.is_empty(), "nothing changed");
    let head = repo.head_object(&page).unwrap().expect("HEAD holds the page");
    assert!(head.trashed.is_none());
    assert_eq!(head.files.get("page.md").map(Vec::as_slice), Some(&b"a"[..]));

    page::page_write(&vault.ctx, page.clone(), "b".to_string()).unwrap();
    let edit = repo.object_changes(&page).unwrap();
    assert!(edit.diffable);
    let files: Vec<(&str, &str, &str)> =
        edit.files.iter().map(|f| (f.path.as_str(), f.before.as_str(), f.after.as_str())).collect();
    assert_eq!(files, [("page.md", "a", "b")]);

    // A trashed object is read where it lies in the trash.
    page::page_delete(&vault.ctx, page.clone()).unwrap();
    let trashed = repo.object_changes(&page).unwrap();
    assert_eq!((trashed.files[0].before.as_str(), trashed.files[0].after.as_str()), ("a", "b"));

    // Once the trashing is committed, HEAD holds it in the trash.
    vault.commit(None).unwrap();
    let head = repo.head_object(&page).unwrap().expect("HEAD holds the trashed page");
    assert!(head.trashed.is_some_and(|entry| entry.ends_with(&page)));
    assert!(repo.head_object("00000000-0000-4000-8000-000000000137").unwrap().is_none());
}

#[test]
fn object_versions_of_a_database_name_the_table_that_changed() {
    use cerbo_core::database_edit::{database_create, database_edit, DatabaseEdit, FIRST_COLUMN, FIRST_TABLE};
    let vault = Vault::new();
    let db = database_create(&vault.ctx, "Tasks", None).unwrap();
    let CommitOutcome::Committed(_) = vault.commit(None).unwrap() else { panic!("no commit") };
    let cells = [(FIRST_COLUMN.to_string(), "ship".to_string())].into_iter().collect();
    database_edit(&vault.ctx, &db, DatabaseEdit::AddRow { table: FIRST_TABLE.into(), cells }).unwrap();
    let CommitOutcome::Committed(row) = vault.commit(None).unwrap() else { panic!("no commit") };

    let repo = git::open(vault.root()).unwrap();
    let versions = repo.object_versions(&row.commit, &db).unwrap();
    assert!(versions.diffable);
    let paths: Vec<&str> = versions.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, [format!("tables/{FIRST_TABLE}.csv")]);
    assert!(!versions.files[0].before.contains("ship"));
    assert!(versions.files[0].after.contains("ship"), "{}", versions.files[0].after);
}

#[test]
fn an_attachment_has_no_versions_to_diff() {
    let vault = Vault::new();
    let file = cerbo_core::object::attachment_add_bytes(&vault.ctx, "photo.bin", &[0, 137, 255]).unwrap();
    let CommitOutcome::Committed(made) = vault.commit(None).unwrap() else { panic!("no commit") };

    let repo = git::open(vault.root()).unwrap();
    let versions = repo.object_versions(&made.commit, &file).unwrap();
    assert!(!versions.diffable);
    assert!(versions.files.is_empty());
    let at = repo.object_at(&made.commit, &file).unwrap().expect("the commit holds the attachment");
    assert_eq!(at.files.get("photo.bin").map(Vec::as_slice), Some(&[0u8, 137, 255][..]));
}
