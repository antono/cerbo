use crate::kit::*;
use crate::sshd::{Sshd, new_key};
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fs;

fn ask(app: &App) {
    command(app, "vault.clone", "Add Vault From Git");
    wait_dialog(app, "clone-vault-dialog");
}

#[test]
fn clones_into_the_storage_and_opens() {
    let setup = Setup::new().vault().env("CERBO_TEST_CLONE_PROGRESS_DELAY_MS", "300");
    let bare = remote_vault(setup.root(), "Lab Notes.cerbo.git", OTHER_ID);
    let app = start(setup);
    ask(&app);
    wait_enabled(&app, "clone-vault-submit", false);
    shot(&app, "vaults-clone.png");
    fill(&app, "clone-url", bare.to_str().unwrap());
    wait_words(&app, "as lab-notes.cerbo");
    wait_words(&app, "Lab Notes");
    on_phone(&app, "vaults-clone-phone.png", &["clone-url", "clone-vault-submit", "clone-vault-cancel"]);
    app.key("Return");
    app.get("clone-vault-progress");
    // Nothing closes it now.
    app.key("Escape");
    app.settle();
    wait_enabled(&app, "clone-vault-cancel", false);
    shot(&app, "vaults-clone-progress.png");
    wait_open(&app, OTHER_ID);
    wait_no_dialog(&app);
    assert_eq!(app.get("toolbar-vault-name").text(), "Lab Notes");
    app.get_text("Index");
    assert!(app.root().join("data/cerbo/vaults/lab-notes.cerbo/cerbo.toml").exists());
}

#[test]
fn checks_the_address_and_the_folder() {
    let setup = Setup::new();
    let home = setup.root().join("home");
    let app = setup.picks(&[home.to_str().unwrap()]).start();
    app.click("empty-clone-vault");
    wait_dialog(&app, "clone-vault-dialog");
    app.type_text("ssh://git:secret137@example.com/ann/notes.cerbo.git");
    app.get("clone-vault-message");
    wait_enabled(&app, "clone-vault-submit", false);
    let said = app.get("clone-vault-message").text().to_owned();
    assert!(!said.contains("secret137"), "{said}");
    shot(&app, "vaults-clone-problem.png");
    fill(&app, "clone-url", "https://example.com/ann/notes.git");
    app.get("clone-url-warning");
    wait_enabled(&app, "clone-vault-submit", true);
    app.click_text("SSH");
    wait_words(&app, "git@example.com:ann/notes.git");
    app.click_text("HTTPS");
    wait_words(&app, "https://example.com/ann/notes.git");
    fill(&app, "clone-url", "git@example.com:ann/other.cerbo.git");
    app.gone("clone-url-warning");
    fill(&app, "clone-path", "/tmp/elsewhere");
    wait_words(&app, "must end in .cerbo");
    app.click("clone-path-choose");
    wait_words(&app, home.join("other.cerbo").to_str().unwrap());
    wait_enabled(&app, "clone-vault-submit", true);
    fill(&app, "clone-name", "My Own");
    fill(&app, "clone-url", "git@example.com:ann/third.cerbo.git");
    wait_words(&app, "My Own");
    shot(&app, "vaults-clone-filled.png");
}

#[test]
fn a_second_copy_and_a_plain_repository_are_refused() {
    let setup = Setup::new().vault();
    let same = remote_vault(setup.root(), "same.cerbo.git", VAULT_ID);
    let plain = setup.root().join("plain");
    fs::create_dir(&plain).unwrap();
    fs::write(plain.join("letter.txt"), "137").unwrap();
    commit_all(&plain);
    let app = start(setup);
    let before = registry(&app);
    ask(&app);
    fill(&app, "clone-url", same.to_str().unwrap());
    app.key("Return");
    let message = app.get("clone-vault-message").text().to_owned();
    assert!(message.contains(VAULT_DIR), "{message}");
    fill(&app, "clone-url", plain.to_str().unwrap());
    app.click("clone-vault-submit");
    app.wait("another message", || app.find("clone-vault-message").is_some_and(|n| n.text() != message).then_some(()));
    shot(&app, "vaults-clone-refused.png");
    assert_eq!(registry(&app), before);
    let storage = app.root().join("data/cerbo/vaults");
    assert_eq!(fs::read_dir(storage).map(Iterator::count).unwrap_or(0), 0);
}

#[test]
fn an_empty_repository_gets_a_new_vault() {
    let setup = Setup::new();
    let bare = setup.root().join("fresh.cerbo.git");
    git(setup.root(), &["init", "--quiet", "--bare", "--initial-branch=main", bare.to_str().unwrap()]);
    let app = setup.start();
    app.click("empty-clone-vault");
    wait_dialog(&app, "clone-vault-dialog");
    app.type_text(bare.to_str().unwrap());
    app.key("Return");
    wait_dialog(&app, "clone-empty-repository-dialog");
    shot(&app, "vaults-clone-empty.png");
    app.key("Escape");
    wait_dialog(&app, "clone-vault-dialog");
    let folder = app.root().join("data/cerbo/vaults/fresh.cerbo");
    assert!(!folder.exists());
    app.click("clone-vault-submit");
    wait_dialog(&app, "clone-empty-repository-dialog");
    app.click_text("Create Vault");
    app.wait("the new vault", || app.state("vault").as_str().map(|_| ()));
    app.wait("the name on the button", || (app.get("toolbar-vault-name").text() == "fresh").then_some(()));
    assert!(folder.join("cerbo.toml").exists());
    assert!(git_says(&folder, &["remote", "get-url", "origin"]).ends_with("fresh.cerbo.git"));
    assert_ne!(app.state("vault"), json!(null));
}

#[test]
fn a_private_repository_asks_for_a_token_until_it_is_right() {
    let setup = Setup::new().vault();
    remote_vault(setup.root(), "lab.cerbo.git", OTHER_ID);
    let server = private_server(setup.root());
    let app = start(setup);
    let folder = app.root().join("data/cerbo/vaults/lab.cerbo");
    ask(&app);
    fill(&app, "clone-url", &server.url("lab.cerbo.git"));
    app.key("Return");
    wait_sign_in(&app);
    wait_enabled(&app, "git-sign-in-submit", false);
    shot(&app, "vaults-clone-sign-in.png");
    app.key("Escape");
    wait_dialog(&app, "clone-vault-dialog");
    app.get("clone-vault-message");
    assert!(!folder.exists());

    app.click("clone-vault-submit");
    wait_sign_in(&app);
    wait_words(&app, "Sign In and Clone");
    fill(&app, "git-sign-in-username", "ann");
    fill(&app, "git-sign-in-token", "wrong-137");
    app.click("git-sign-in-submit");
    wait_words(&app, "The server refused that user name and token.");
    wait_sign_in(&app);
    assert_eq!(app.get("git-sign-in-username").text(), "ann");
    assert_eq!(app.get("git-sign-in-token").text(), "", "a token is never kept");
    on_phone(&app, "vaults-clone-sign-in-phone.png", &["git-sign-in-token", "git-sign-in-submit"]);
    fill(&app, "git-sign-in-token", "tok-137");
    app.key("Return");
    wait_open(&app, OTHER_ID);
    wait_no_dialog(&app);
    let config = fs::read_to_string(folder.join(".git/config")).unwrap();
    assert!(!config.contains("tok-137") && !app.log().contains("tok-137"));
}

#[test]
fn cloning_over_ssh_asks_about_the_host_and_the_key() {
    let setup = Setup::new().vault();
    let bare = remote_vault(setup.root(), "lab.cerbo.git", OTHER_ID);
    let key = new_key(&setup.root().join("ssh/id_ed25519"), "pass-137");
    let sshd = Sshd::start(&key);
    let app = start(setup);
    let known_hosts = app.root().join("ssh/known_hosts");
    ask(&app);
    fill(&app, "clone-url", &sshd.url(&bare));
    app.key("Return");
    wait_dialog(&app, "ssh-host-dialog");
    assert_eq!(app.get("ssh-host-fingerprint").text(), sshd.fingerprint());
    app.key("Escape");
    wait_dialog(&app, "clone-vault-dialog");
    app.get("clone-vault-message");
    assert!(!fs::read_to_string(&known_hosts).unwrap_or_default().contains("127.0.0.1"));

    app.click("clone-vault-submit");
    wait_dialog(&app, "ssh-host-dialog");
    on_phone(&app, "vaults-clone-ssh-host-phone.png", &["ssh-host-fingerprint"]);
    app.click_text("Trust and Clone");
    wait_dialog(&app, "ssh-passphrase-dialog");
    wait_words(&app, "Unlock and Clone");
    fill(&app, "ssh-passphrase-input", "pass-137");
    app.key("Return");
    wait_open(&app, OTHER_ID);
    wait_no_dialog(&app);
    assert!(fs::read_to_string(&known_hosts).unwrap().contains("127.0.0.1"));
    assert!(app.root().join("data/cerbo/vaults/lab.cerbo/cerbo.toml").exists());
}

#[test]
fn an_old_vault_is_kept_and_asks_for_its_migration() {
    let setup = Setup::new().vault();
    let work = setup.root().join("work");
    old_vault(&work, OTHER_ID);
    let bare = served(setup.root(), &work, "old.cerbo.git");
    let app = start(setup);
    ask(&app);
    fill(&app, "clone-url", bare.to_str().unwrap());
    app.key("Return");
    wait_dialog(&app, "migration-dialog");
    assert!(registry(&app).contains(OTHER_ID));
    assert_eq!(app.state("vault"), json!(VAULT_ID));
    turn(&app, "migration-git", false);
    app.click("migration-submit");
    wait_open(&app, OTHER_ID);
    assert!(app.root().join("data/cerbo/vaults/old.cerbo/cerbo.toml").exists());
}
