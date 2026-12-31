//! Adding a vault by cloning its repository.

mod common;

use cerbo_core::layout::{self, Layout};
use cerbo_core::rpc::{GitAuth, SshAnswer};
use cerbo_core::storage::storage_dir;
use cerbruno_shell::{SignInAnswer, SignInPurpose, SignInQuestion};
use cerbruno_testkit::{GitRemote, TestHome, TestVault, Ui, covers};

use common::*;

const URL: &str = "vaults-clone-url";
const GO: &str = "vaults-clone-go";

/// A vault on a remote, which this computer does not have yet.
fn away(home: &TestHome, name: &str) -> (TestVault, GitRemote) {
    let vault = home.vault(name);
    vault.page("Plan", "one 137");
    vault.git_init();
    let remote = home.git_remote(&vault);
    home.unregister(&vault);
    (vault, remote)
}

fn dialog(ui: &mut Ui) {
    run(ui, "vault.clone");
    ui.frame(0.3);
    assert!(ui.has("dialog", "Add vault from git"));
}

#[test]
fn a_clone_goes_into_the_storage() {
    covers!("vault-09", "vault-98", "git-23", "vault-11");
    let home = TestHome::new();
    let (vault, remote) = away(&home, "notes");
    let storage = storage_dir(home.dirs()).unwrap();
    let mut ui = start(&home);
    ui.until_said("Welcome to Cerbo. Add a vault to begin.");
    ui.click_key("vaults-welcome-clone");
    ui.frame(0.3);
    assert!(has_caret(&ui, URL));
    assert!(!enabled(&ui, GO));
    let warning = "The repository is not named like a Cerbo vault; rename it to notes.cerbo.git so a plain git clone gives the folder notes.cerbo.";
    assert!(
        !ui.says("not named like a Cerbo vault"),
        "nothing to say yet"
    );
    typed(&mut ui, "https://");
    assert!(!ui.says("not named like a Cerbo vault"), "nor now");

    retype(&mut ui, URL, remote.url());
    // The name follows the address, and says where the vault will be.
    assert_eq!(field(&ui, "vaults-clone-name"), "notes");
    let place = format!(
        "Leave empty to keep the vault in {}, as notes.cerbo",
        storage.display()
    );
    assert!(ui.says(&place));
    // Only a warning.
    assert!(ui.says(warning));
    assert!(enabled(&ui, GO));
    retype(&mut ui, "vaults-clone-name", "My Notes");
    ui.keys("enter");
    until_vault(&mut ui, &vault.entry().id);
    assert!(!ui.shell().dialog_open());
    let listed = named(&home, "My Notes");
    assert_eq!(listed.path, storage.join("my-notes.cerbo"));
    assert_eq!(listed.id, vault.entry().id, "the id came with it");
    assert!(!ui.shell().objects().by_title("Plan").is_empty());
}

#[test]
fn a_clone_folder_needs_the_suffix() {
    covers!("vault-10", "git-23");
    let home = TestHome::new();
    let (vault, remote) = away(&home, "notes");
    let mut ui = start(&home);
    dialog(&mut ui);
    retype(&mut ui, URL, remote.url());
    let plain = home.path().join("work/recipes");
    retype(&mut ui, "vaults-clone-folder", plain.to_str().unwrap());
    assert!(ui.says("The folder name must end in .cerbo."));
    assert!(!enabled(&ui, GO));
    ui.keys("enter");
    ui.frame(0.3);
    assert!(!plain.exists() && vaults(&home).is_empty());

    // A chosen folder gets one inside it, and the name follows the folder.
    let parent = home.path().join("work");
    std::fs::create_dir(&parent).unwrap();
    ui.click_key("vaults-clone-choose");
    choose(&mut ui, Some(&parent));
    let folder = parent.join("notes.cerbo");
    assert_eq!(field(&ui, "vaults-clone-folder"), folder.to_str().unwrap());
    assert!(enabled(&ui, GO));
    ui.click_key(GO);
    until_vault(&mut ui, &vault.entry().id);
    assert_eq!(named(&home, "notes").path, folder);
}

#[test]
fn an_address_with_a_secret_is_not_used() {
    covers!("git-23", "git-20", "vault-98", "vault-102");
    let home = TestHome::new();
    home.vault("notes");
    let mut ui = start(&home);
    dialog(&mut ui);
    let shown = |ui: &Ui| example(ui, "Repository URL");
    assert_eq!(shown(&ui), "https://forge.example/you/notes.git");
    ui.click_key("vaults-clone-url-ssh");
    assert_eq!(shown(&ui), "git@forge.example:you/notes.git");

    retype(
        &mut ui,
        URL,
        "https://person:secret@forge.example/you/notes.cerbo.git",
    );
    assert!(ui.says("Remove the user name or token from the URL; Cerbo asks for credentials and keeps them in the system credential store."));
    assert!(!enabled(&ui, GO));
    assert!(is_on(&ui, "HTTPS"), "the switch follows the address");
    retype(
        &mut ui,
        URL,
        "ssh://git:secret@forge.example/you/notes.cerbo.git",
    );
    assert!(ui.says("Remove the password from the URL; Cerbo signs in with your SSH key."));
    assert!(!enabled(&ui, GO));

    // The switch rewrites the address, without the user and the port.
    retype(
        &mut ui,
        URL,
        "ssh://git@forge.example:137/you/notes.cerbo.git",
    );
    assert!(is_on(&ui, "SSH") && !is_on(&ui, "HTTPS"));
    ui.click_key("vaults-clone-url-https");
    assert_eq!(field(&ui, URL), "https://forge.example/you/notes.cerbo.git");
    ui.click_key("vaults-clone-url-ssh");
    assert_eq!(field(&ui, URL), "git@forge.example:you/notes.cerbo.git");
    assert!(enabled(&ui, GO));
}

#[test]
fn the_dialog_shows_how_far_the_clone_is() {
    covers!("vault-99", "git-24");
    let home = TestHome::with_env(&[("CERBO_TEST_CLONE_PROGRESS_DELAY_MS", "250")]);
    let (vault, remote) = away(&home, "notes");
    // A repository in a folder is copied, not received.
    let remote = remote.with_password("person", "right-137");
    will_answer([SignInAnswer::Https(GitAuth {
        username: "person".into(),
        token: "right-137".into(),
    })]);
    let mut ui = start(&home);
    dialog(&mut ui);
    retype(&mut ui, URL, remote.url());
    ui.click_key(GO);
    assert!(ui.says("Connecting…"));
    assert!(ui.shows("vaults-clone-spinner") && !ui.shows("vaults-clone-bar"));
    ui.keys("escape");
    ui.click_at(5.0, 5.0);
    assert!(ui.shell().dialog_open(), "not while it works");
    assert!(!enabled(&ui, "vaults-clone-cancel"));

    let stages = [
        "Connecting…",
        "Receiving…",
        "Resolving…",
        "Checking out…",
        "Downloading attachments…",
        "Registering the vault…",
    ];
    let mut seen: Vec<&str> = Vec::new();
    let mut counted = false;
    let start = std::time::Instant::now();
    while ui.shell().vault().is_none() {
        assert!(start.elapsed().as_secs() < 30, "{seen:?}");
        if ui.shows("vaults-clone-dialog") {
            let now = stages.iter().find(|stage| ui.says(stage));
            if let Some(now) = now.filter(|now| seen.last() != Some(now)) {
                seen.push(now);
            }
            if ui.shows("vaults-clone-bar") {
                assert!(!ui.shows("vaults-clone-spinner"), "one of the two");
                counted |= ui.says(" objects") || ui.says(" files");
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        ui.frame(0.0);
    }
    let order: Vec<_> = stages.into_iter().filter(|s| seen.contains(s)).collect();
    assert_eq!(seen, order, "each stage once and in its order");
    for stage in [
        "Connecting…",
        "Receiving…",
        "Checking out…",
        "Registering the vault…",
    ] {
        assert!(seen.contains(&stage), "{stage} of {seen:?}");
    }
    assert!(counted, "a bar with counts");
    assert_eq!(opened(&ui), Some(vault.entry().id.clone()));
}

#[test]
fn an_empty_repository_can_become_a_vault() {
    covers!("git-25", "vault-98");
    let home = TestHome::with_env(OFFLINE);
    home.git_identity();
    let remote = home.empty_remote("fresh");
    let mut ui = start(&home);
    dialog(&mut ui);
    retype(&mut ui, URL, remote.url());
    ui.click_key(GO);
    let folder = storage_dir(home.dirs()).unwrap().join("fresh.cerbo");
    ui.until_said(&format!(
        "The repository is empty. Cerbo can create a new vault in {} with this repository as its remote. Nothing is committed until you commit.",
        folder.display()
    ));
    assert!(vaults(&home).is_empty() && !folder.exists());
    ui.click("button", "Back");
    assert_eq!(field(&ui, URL), remote.url(), "the form is as it was");

    ui.click_key(GO);
    ui.until_shown("button", "Create vault");
    ui.click("button", "Create vault");
    ui.until("the vault opens", |s| s.vault().is_some());
    let vault = named(&home, "fresh");
    assert_eq!(vault.path, folder);
    let repo = cerbo_core::git::git2::Repository::open(&folder).unwrap();
    assert!(repo.head().is_err(), "nothing is committed");
    let origin = repo.find_remote("origin").unwrap();
    assert_eq!(origin.url().ok(), Some(remote.url()));
}

#[test]
fn what_is_no_vault_is_refused_in_the_dialog() {
    covers!("git-25", "git-27", "vault-98");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let remote = home.git_remote(&vault);
    // Some other project.
    let code = home.path().join("code");
    std::fs::create_dir(&code).unwrap();
    std::fs::write(code.join("main.rs"), "fn main() {}\n").unwrap();
    let project = home.empty_remote("project");
    for args in [
        &["init", "--quiet", "--initial-branch=main"][..],
        &["add", "--all"],
        &["commit", "--quiet", "--message=Code"],
        &["push", "--quiet", project.url(), "main"],
    ] {
        vault.git(&[&["-C", code.to_str().unwrap()][..], args].concat());
    }

    let mut ui = open(&home, &vault);
    dialog(&mut ui);
    retype(&mut ui, URL, project.url());
    ui.click_key(GO);
    let why = until_error(&mut ui);
    assert!(why.contains("Cerbo vault"), "{why}");
    assert_eq!(field(&ui, URL), project.url(), "the form stays filled");
    assert_eq!(vaults(&home).len(), 1);

    // The same vault a second time.
    retype(&mut ui, URL, remote.url());
    retype(&mut ui, "vaults-clone-name", "second");
    ui.click_key(GO);
    ui.until_said(vault.path().to_str().unwrap());
    until_error(&mut ui);
    assert_eq!(vaults(&home).len(), 1);
    assert_eq!(field(&ui, URL), remote.url());
    let storage = storage_dir(home.dirs()).unwrap();
    assert!(!storage.join("second.cerbo").exists(), "the clone is gone");
    ui.keys("escape");
    until_closed(&mut ui);
}

#[test]
fn a_clone_with_the_old_layout_asks_to_migrate() {
    covers!("git-26", "vault-09");
    let home = TestHome::new();
    home.git_identity();
    let old = home.old_layout_vault("archive");
    old.git(&["init", "--quiet", "--initial-branch=main"]);
    old.git(&["add", "--all"]);
    old.git(&["commit", "--quiet", "--message=Old"]);
    let remote = home.empty_remote("archive.cerbo");
    old.git(&["push", "--quiet", remote.url(), "main"]);
    home.unregister(&old);

    let mut ui = start(&home);
    dialog(&mut ui);
    retype(&mut ui, URL, remote.url());
    ui.click_key(GO);
    until_gate(&mut ui);
    assert!(ui.has("dialog", "Update the vault layout"));
    let cloned = &vaults(&home)[0];
    assert_eq!(
        cloned.path,
        storage_dir(home.dirs()).unwrap().join("archive.cerbo")
    );
    assert_eq!(layout::detect(&cloned.path), Layout::Old, "kept as it came");
    ui.click("button", "Commit and migrate");
    until_vault(&mut ui, &cloned.id);
    assert_eq!(layout::detect(&cloned.path), Layout::Flat);
}

#[test]
fn a_private_repository_asks_to_sign_in() {
    covers!("vault-100", "vault-98", "git-23");
    let home = TestHome::new();
    let (vault, remote) = away(&home, "notes");
    let remote = remote.with_password("person", "right-137");
    let mut ui = start(&home);
    dialog(&mut ui);
    retype(&mut ui, URL, remote.url());

    // Cancelled: the refusal is the error, and the form is there for another
    // try.
    ui.click_key(GO);
    ui.until("the server asks", |_| asked().len() == 1);
    ui.until_shown("button", "Clone");
    let why = until_error(&mut ui);
    assert!(why.contains("personal access token"), "{why}");
    assert!(enabled(&ui, GO));
    assert!(vaults(&home).is_empty());

    let answer = |token: &str| {
        SignInAnswer::Https(GitAuth {
            username: "person".into(),
            token: token.into(),
        })
    };
    will_answer([answer("wrong"), answer("right-137")]);
    ui.click_key(GO);
    until_vault(&mut ui, &vault.entry().id);
    let asked = asked();
    assert_eq!(asked.len(), 3);
    assert!(asked.iter().all(|a| a.purpose == SignInPurpose::Clone));
    let SignInQuestion::Https { refused, .. } = &asked[2].question else {
        panic!("{:?}", asked[2]);
    };
    assert!(refused.is_some(), "the first answer was wrong");
    let SignInQuestion::Https { host, .. } = &asked[0].question else {
        panic!("{:?}", asked[0]);
    };
    let server = remote.url().split('/').nth(2).unwrap();
    assert!(server.contains(':'), "{server} has a port");
    assert_eq!(host, server);
}

#[test]
fn an_address_without_a_repository_is_told_in_words() {
    covers!("vault-98");
    let home = TestHome::new();
    let (_vault, remote) = away(&home, "notes");
    let remote = remote.over_http();
    let mut ui = start(&home);
    dialog(&mut ui);
    let url = remote.url().replace("notes", "recipes");
    assert_ne!(url, remote.url());
    retype(&mut ui, URL, &url);
    ui.click_key(GO);
    let why = until_error(&mut ui);
    assert!(
        why.contains("There is no repository at this address, or you may not see it."),
        "{why}"
    );
    assert_eq!(field(&ui, URL), url, "it can be corrected");
}

#[test]
fn a_clone_over_ssh_asks_about_the_server() {
    covers!("vault-100", "vault-98", "git-23");
    let home = TestHome::new();
    let (vault, remote) = away(&home, "notes");
    let remote = remote.over_ssh();
    remote.ssh().use_new_key("phrase 137");
    let mut ui = start(&home);
    dialog(&mut ui);
    retype(&mut ui, URL, remote.url());
    assert!(is_on(&ui, "SSH"));
    let ssh = |passphrase: Option<&str>, trust_host: Option<String>| {
        SignInAnswer::Ssh(SshAnswer {
            passphrase: passphrase.map(str::to_owned),
            trust_host,
        })
    };
    will_answer([
        ssh(None, Some(remote.ssh().fingerprint())),
        ssh(Some("phrase 137"), None),
    ]);
    ui.click_key(GO);
    until_vault(&mut ui, &vault.entry().id);
    let asked = asked();
    let SignInQuestion::UnknownHost { fingerprint, .. } = &asked[0].question else {
        panic!("{:?}", asked[0]);
    };
    assert_eq!(*fingerprint, remote.ssh().fingerprint());
    let passphrase = matches!(
        asked[1].question,
        SignInQuestion::Passphrase { wrong: false, .. }
    );
    assert!(passphrase, "{:?}", asked[1]);
}

#[test]
fn attachments_that_did_not_come_are_told() {
    covers!("vault-98", "git-23");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.attachments();
    vault.git_init();
    let remote = home.git_remote(&vault);
    home.unregister(&vault);
    // The files of the attachments never got to the remote.
    let files = std::path::Path::new(remote.url()).join("lfs");
    if files.exists() {
        std::fs::remove_dir_all(files).unwrap();
    }
    let mut ui = start(&home);
    dialog(&mut ui);
    retype(&mut ui, URL, remote.url());
    ui.click_key(GO);
    until_vault(&mut ui, &vault.entry().id);
    ui.until_said("2 attachments were not downloaded; the next sync downloads them.");
}
