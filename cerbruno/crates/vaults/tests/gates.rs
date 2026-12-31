//! What must be decided before a vault opens.

mod common;

use std::path::Path;

use cerbo_core::layout::{self, Layout};
use cerbo_core::rpc::GitAuth;
use cerbruno_shell::{SignInAnswer, SignInAsk, SignInPurpose, SignInQuestion};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};

use common::*;

const MAIN: &str = "vaults-gate-main";
const OTHER: &str = "vaults-gate-other";

/// The app with another vault open, asked to open this one.
fn ask_for(home: &TestHome, open_one: &TestVault, vault: &TestVault) -> Ui {
    let mut ui = open(home, open_one);
    ui.keys("ctrl+o");
    ui.click("option", &vault.entry().name);
    until_gate(&mut ui);
    ui.frame(0.3);
    ui
}

fn log(folder: &Path) -> Vec<String> {
    let args = ["log", "--format=%s", "--reverse"];
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines().map(str::to_owned).collect()
}

#[test]
fn a_folder_without_the_suffix_is_renamed_first() {
    covers!("vault-21");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let old = home.unsuffixed_vault("Diary");
    let mut ui = ask_for(&home, &notes, &old);
    assert!(ui.has("dialog", "Rename the vault folder"));
    assert!(ui.says("The folder of Diary does not, so it is renamed before the vault opens."));
    let to = old.path().with_file_name("diary.cerbo");
    assert!(ui.says(old.path().to_str().unwrap()) && ui.says(to.to_str().unwrap()));

    // Cancel, with a click beside it doing nothing.
    ui.click_at(5.0, 5.0);
    assert!(ui.shell().gate().is_some());
    ui.keys("escape");
    until_closed(&mut ui);
    assert!(old.path().is_dir() && !to.exists());
    assert_eq!(opened(&ui).as_ref(), Some(&notes.entry().id));

    ui.keys("ctrl+o");
    ui.click("option", "Diary");
    until_gate(&mut ui);
    ui.frame(0.3);
    let moves = hold_moves(&home);
    ui.keys("enter");
    assert!(ui.has("button", "Renaming…"));
    ui.keys("escape");
    assert!(ui.shell().gate().is_some(), "not while it works");
    drop(moves);
    until_vault(&mut ui, &old.entry().id);
    assert!(!ui.shell().dialog_open());
    assert!(!old.path().exists() && to.join("cerbo.toml").is_file());
    assert_eq!(named(&home, "Diary").path, to);
}

#[test]
fn a_folder_that_cannot_be_renamed_says_why() {
    covers!("vault-21");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let old = home.unsuffixed_vault("Diary");
    let to = old.path().with_file_name("diary.cerbo");
    std::fs::create_dir(&to).unwrap();
    std::fs::write(to.join("taken"), "").unwrap();
    let mut ui = ask_for(&home, &notes, &old);
    ui.click_key(MAIN);
    let why = until_error(&mut ui);
    assert!(why.contains("diary"), "{why}");
    assert!(old.path().is_dir());

    std::fs::remove_dir_all(&to).unwrap();
    ui.click_key(MAIN);
    until_vault(&mut ui, &old.entry().id);
}

#[test]
fn without_another_vault_cancel_leaves_the_window_empty() {
    covers!("vault-21", "vault-22");
    let home = TestHome::new();
    let old = home.unsuffixed_vault("Diary");
    let mut ui = start(&home);
    until_gate(&mut ui);
    ui.click("button", "Cancel");
    until_closed(&mut ui);
    ui.until_said("Welcome to Cerbo. Choose a vault to open.");
    assert!(opened(&ui).is_none());
    assert!(old.path().is_dir());
}

#[test]
fn an_old_vault_is_migrated_after_a_question() {
    covers!("vault-22");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let old = home.old_layout_vault("archive");
    let mut ui = ask_for(&home, &notes, &old);
    assert!(ui.has("dialog", "Update the vault layout"));
    assert!(ui.says(
        "archive uses the old layout, where Cerbo kept everything in a hidden .cerbo/ folder."
    ));
    assert!(ui.says("Migration puts these at the vault root:"));
    assert!(ui.says(old.path().to_str().unwrap()));
    ui.click("button", "Cancel");
    until_closed(&mut ui);
    assert_eq!(layout::detect(old.path()), Layout::Old);
    assert_eq!(opened(&ui).as_ref(), Some(&notes.entry().id));

    ui.keys("ctrl+o");
    ui.click("option", "archive");
    until_gate(&mut ui);
    assert!(ui.look(OTHER).label.as_deref() == Some("Migrate"));
    let list = hold_list(&home, &mut ui);
    ui.click_key(OTHER);
    assert!(ui.has("button", "Migrating…"));
    list.let_go();
    until_vault(&mut ui, &old.entry().id);
    assert_eq!(layout::detect(old.path()), Layout::Flat);
    assert!(!old.path().join(".git").exists(), "that was not asked for");
    assert!(!old.path().join(".cerbo").exists());
    assert!(!ui.shell().objects().by_title("Index").is_empty());
    let readme = std::fs::read_to_string(old.path().join("README.md")).unwrap();
    assert!(readme.contains("archive"), "{readme}");
}

/// Migrate an old vault in the question that `ui` starts with.
fn migrate_at_start(mut ui: Ui, old: &TestVault) {
    until_gate(&mut ui);
    assert!(ui.has("dialog", "Update the vault layout"));
    ui.frame(0.3);
    assert_eq!(ui.look(OTHER).label.as_deref(), Some("Migrate"));
    ui.click_key(OTHER);
    let path = old.path().to_owned();
    ui.until("the vault opens", |s| {
        s.vault().is_some_and(|v| v.root == path)
    });
    assert_eq!(layout::detect(old.path()), Layout::Flat);
    assert!(!ui.shell().objects().by_title("Index").is_empty());
    until_closed(&mut ui);
}

#[test]
fn the_last_vault_is_migrated_at_the_start() {
    covers!("vault-22");
    let home = TestHome::new();
    let old = home.old_layout_vault("archive");
    migrate_at_start(start(&home), &old);
}

#[test]
fn a_vault_given_as_a_folder_is_migrated_at_the_start() {
    let home = TestHome::new();
    let old = home.old_layout_vault("archive");
    migrate_at_start(start_in(&home, old.path()), &old);
}

#[test]
fn a_folder_in_no_list_is_migrated_at_the_start() {
    let home = TestHome::new();
    let old = home.old_layout_vault("archive");
    home.unregister(&old);
    migrate_at_start(start_in(&home, old.path()), &old);
}

#[test]
fn a_migration_that_was_cut_short_is_finished() {
    covers!("vault-22");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let old = home.old_layout_vault("archive");
    std::fs::write(old.path().join(".cerbo/migrate.toml"), "").unwrap();
    let ui = ask_for(&home, &notes, &old);
    assert!(ui.says("An earlier migration of this vault was interrupted; Migrate finishes it."));
}

#[test]
fn a_repository_keeps_the_old_layout_one_step_back() {
    covers!("vault-23");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let old = home.old_layout_vault("archive");
    let mut ui = ask_for(&home, &notes, &old);
    assert!(ui.says("Cerbo can first create a git repository in the vault folder"));
    assert_eq!(
        ui.look(MAIN).label.as_deref(),
        Some("Create repository and migrate")
    );
    // Nobody can be the author yet.
    ui.keys("enter");
    ui.until_shown("dialog", "Git name and email");
    assert!(ui.says("Before the migration, give the name and email Cerbo puts on commits."));
    ui.frame(0.3);
    ui.keys("escape");
    ui.frame(0.3);
    assert!(ui.has("dialog", "Update the vault layout"), "back to it");
    assert_eq!(layout::detect(old.path()), Layout::Old);
    assert!(!old.path().join(".git").exists());

    ui.click_key(MAIN);
    ui.until_shown("dialog", "Git name and email");
    ui.frame(0.3);
    ui.type_text("vaults-identity-name", "Test Person");
    assert!(!enabled(&ui, "vaults-identity-save"));
    ui.type_text("vaults-identity-email", "person@example.com");
    assert!(ui.has("button", "Save and migrate"));
    ui.click_key("vaults-identity-save");
    until_vault(&mut ui, &old.entry().id);
    assert_eq!(log(old.path()).len(), 2, "before and after");
    let config = std::fs::read_to_string(home.dirs().config_dir.join("git.toml")).unwrap();
    assert!(config.contains("person@example.com"));
    let before = old.git(&["show", "--stat", "--name-only", "--format=", "HEAD~1"]);
    assert!(before.contains(".cerbo/objects"), "{before}");
}

#[test]
fn a_vault_in_its_own_repository_is_committed_first() {
    covers!("vault-23");
    let home = TestHome::new();
    home.git_identity();
    let notes = home.vault("notes");
    let old = home.old_layout_vault("archive");
    old.git(&["init", "--quiet", "--initial-branch=main"]);
    let mut ui = ask_for(&home, &notes, &old);
    assert!(ui.says(
        "This vault is a git repository: Commit and migrate commits its current state first"
    ));
    assert_eq!(ui.look(MAIN).label.as_deref(), Some("Commit and migrate"));
    ui.keys("enter");
    until_vault(&mut ui, &old.entry().id);
    assert_eq!(log(old.path()).len(), 2);
    assert_eq!(old.git(&["status", "--porcelain"]), "");
}

#[test]
fn a_vault_on_no_branch_is_not_committed_and_nothing_moves() {
    covers!("vault-23");
    let home = TestHome::new();
    home.git_identity();
    let notes = home.vault("notes");
    let old = home.old_layout_vault("archive");
    old.git_init_detached();
    let config = old.path().join(".cerbo/vault.toml");
    let text = std::fs::read_to_string(&config).unwrap() + "\n# 137\n";
    std::fs::write(&config, &text).unwrap();
    let state = || {
        let changes = old.git(&["status", "--porcelain"]);
        (old.head(), changes, old.git(&["branch", "--list"]))
    };
    let before = state();
    let mut ui = ask_for(&home, &notes, &old);
    assert_eq!(ui.look(MAIN).label.as_deref(), Some("Commit and migrate"));
    ui.click_key(MAIN);
    let why = until_error(&mut ui);
    assert!(why.contains("the vault is not on a branch"), "{why}");
    assert_eq!(state(), before, "no commit, and no branch moved");
    assert_eq!(layout::detect(old.path()), Layout::Old);
    assert_eq!(std::fs::read_to_string(&config).unwrap(), text);
    assert_eq!(opened(&ui).as_ref(), Some(&notes.entry().id));

    // On a branch again, the same button works.
    old.git(&["checkout", "--quiet", "notes"]);
    ui.click_key(MAIN);
    until_vault(&mut ui, &old.entry().id);
    assert_eq!(layout::detect(old.path()), Layout::Flat);
    assert_eq!(old.git(&["status", "--porcelain"]), "");
}

#[test]
fn a_vault_among_other_files_needs_the_person_to_read_first() {
    covers!("vault-24");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let old = home.old_layout_vault("archive");
    for i in 1..=7 {
        std::fs::write(old.path().join(format!("extra-{i}.rs")), "").unwrap();
    }
    let mut ui = ask_for(&home, &notes, &old);
    assert!(!ui.shows(OTHER), "Cerbo commits nothing here");
    assert!(!ui.has("button", "Create repository and migrate"));
    assert!(ui.says(
        "The vault folder also holds files that are not part of the vault: extra-1.rs, extra-2.rs, extra-3.rs, extra-4.rs, extra-5.rs and 2 more."
    ));
    assert!(!ui.says("Commit your work in that repository first"));
    assert!(ui.says("We recommend moving the vault into a folder of its own"));
    assert!(!enabled(&ui, MAIN));
    ui.keys("enter");
    ui.frame(0.3);
    assert_eq!(layout::detect(old.path()), Layout::Old, "not yet");

    ui.click_key("vaults-gate-read");
    assert!(enabled(&ui, MAIN));
    ui.click_key(MAIN);
    until_vault(&mut ui, &old.entry().id);
    assert_eq!(layout::detect(old.path()), Layout::Flat);
    assert!(old.path().join("extra-1.rs").is_file());
}

#[test]
fn a_vault_in_a_foreign_repository_names_it() {
    covers!("vault-24");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let old = home.old_layout_vault("archive");
    let project = old.path().parent().unwrap().to_owned();
    cerbo_core::git::git2::Repository::init(&project).unwrap();
    let mut ui = ask_for(&home, &notes, &old);
    let warning = format!(
        "This vault is inside the git repository at {}, which Cerbo does not manage.",
        project.canonicalize().unwrap().display()
    );
    assert!(ui.says(&warning));
    assert!(ui.says("Commit your work in that repository first: migration moves files and adds new ones at the vault root."));
    ui.click_key("vaults-gate-read");
    ui.click_key(MAIN);
    until_vault(&mut ui, &old.entry().id);
    assert!(log(&project).is_empty(), "nothing is committed there");
}

#[test]
fn a_vault_that_is_too_old_is_refused() {
    covers!("vault-25");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let old = home.old_layout_vault("archive");
    old.too_old();
    let mut ui = ask_for(&home, &notes, &old);
    ui.until_said("This vault cannot be migrated: ");
    assert!(!ui.shows(MAIN) && !ui.shows(OTHER), "only Cancel");
    ui.keys("enter");
    ui.frame(0.3);
    assert!(ui.shell().gate().is_some(), "Enter does nothing");
    assert_eq!(layout::detect(old.path()), Layout::Old);
    ui.click("button", "Cancel");
    until_closed(&mut ui);
    assert_eq!(opened(&ui).as_ref(), Some(&notes.entry().id));
    assert_eq!(layout::detect(old.path()), Layout::Old);
}

#[test]
fn ontologies_of_the_old_shape_are_moved_when_a_vault_opens() {
    covers!("viewers-65");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let pets = home.vault("pets");
    let ontologies = pets.ontologies();
    let old = pets.object(ontologies.pets).join("page.md");
    let new = pets.object(ontologies.pets).join("ontology.ttl");
    assert!(old.is_file() && !new.exists(), "stored as a page");
    let mut ui = open(&home, &notes);
    ui.keys("ctrl+o");
    ui.click("option", "pets");
    until_vault(&mut ui, &pets.entry().id);
    assert!(new.is_file() && !old.exists());
    let entry = ui.shell().objects().entry(ontologies.pets).unwrap();
    assert_eq!(entry.object_type.as_str(), "Ontology");
}

#[test]
fn a_submodule_without_its_files_is_fetched() {
    covers!("vault-101", "git-28");
    let home = TestHome::new();
    home.install_daemon();
    let notes = home.vault("notes");
    let empty = home.unfetched_vault("archive");
    let mut ui = ask_for(&home, &notes, &empty);
    assert!(ui.has("dialog", "Vault data not fetched"));
    assert!(ui.says("archive is a submodule of a code project that was cloned without its submodules, so its folder is empty."));
    let project = empty.path().parent().unwrap();
    assert!(ui.says(&format!("Project: {}", project.display())));
    ui.keys("escape");
    until_closed(&mut ui);
    assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);

    ui.keys("ctrl+o");
    ui.click("option", "archive");
    until_gate(&mut ui);
    ui.frame(0.3);
    ui.keys("enter");
    until_vault(&mut ui, &empty.entry().id);
    assert!(empty.path().join("cerbo.toml").is_file());
    assert!(!ui.shell().objects().by_title("Index").is_empty());
}

#[test]
fn attachments_that_did_not_come_with_a_submodule_are_told() {
    covers!("git-28");
    let home = TestHome::new();
    home.install_daemon();
    let notes = home.vault("notes");
    let vault = home.vault("archive");
    vault.attachments();
    vault.git_init();
    let remote = home.git_remote(&vault);
    // The files of the attachments never got to the remote.
    let files = Path::new(remote.url()).join("lfs");
    if files.exists() {
        std::fs::remove_dir_all(files).unwrap();
    }

    // A project with the vault in it, cloned without its submodules.
    let project = home.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let git = |args: &[&str]| {
        let there = ["-C", project.to_str().unwrap()];
        vault.git(&[&there[..], args].concat())
    };
    git(&["init", "--quiet", "--initial-branch=main"]);
    let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
    git(&[&add[..], &["add", remote.url(), "notes"]].concat());
    git(&["commit", "--quiet", "--message=Start the project"]);
    git(&["clone", "--quiet", ".", "../checkout"]);
    std::fs::remove_dir_all(vault.path()).unwrap();
    let mut list = cerbo_core::vault::load_vaults(home.dirs()).unwrap();
    let mut known = list.vaults.iter_mut();
    known.find(|v| v.id == vault.entry().id).unwrap().path = home.path().join("checkout/notes");
    cerbo_core::vault::save_vaults(home.dirs(), &list).unwrap();

    let mut ui = ask_for(&home, &notes, &vault);
    ui.click_key(MAIN);
    until_vault(&mut ui, &vault.entry().id);
    ui.until_said("The vault was fetched, but 2 attachments were not downloaded; the next sync downloads them.");
}

#[test]
fn a_private_submodule_asks_to_sign_in() {
    covers!("vault-101", "git-28");
    let home = TestHome::new();
    home.install_daemon();
    let notes = home.vault("notes");
    let empty = home.unfetched_vault("archive");
    // The same repository, now behind a server that wants a password.
    let remote = home
        .empty_remote("archive")
        .with_password("person", "right-137");
    let modules = empty.path().parent().unwrap().join(".gitmodules");
    let text = std::fs::read_to_string(&modules).unwrap();
    let (before, _) = text.split_once("url = ").unwrap();
    std::fs::write(&modules, format!("{before}url = {}\n", remote.url())).unwrap();

    // Cancelled, so the reason stays and it can be tried again.
    let mut ui = ask_for(&home, &notes, &empty);
    ui.click_key(MAIN);
    ui.until("the server asks", |_| asked().len() == 1);
    ui.until_shown("button", "Fetch");
    assert!(ui.shell().gate().is_some());
    assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);

    let answer = |token: &str| {
        SignInAnswer::Https(GitAuth {
            username: "person".into(),
            token: token.into(),
        })
    };
    will_think();
    ui.click_key(MAIN);
    ui.until("the server asks", |_| common::asked().len() == 2);
    assert!(ui.has("button", "Fetching…"));
    will_answer([answer("right-137")]);
    common::answer(&mut ui, answer("wrong"));
    until_vault(&mut ui, &empty.entry().id);
    assert!(empty.path().join("cerbo.toml").is_file());
    let asked = asked();
    assert_eq!(asked.len(), 3);
    assert!(asked.iter().all(|a| a.purpose == SignInPurpose::Fetch));
    let refused = |ask: &SignInAsk| match &ask.question {
        SignInQuestion::Https { url, refused, .. } => {
            assert_eq!(url, remote.url());
            refused.is_some()
        }
        other => panic!("{other:?}"),
    };
    let refused: Vec<_> = asked.iter().map(refused).collect();
    assert_eq!(
        refused,
        [false, false, true],
        "it says the answer was wrong"
    );
}
