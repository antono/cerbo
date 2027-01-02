//! Who the person is for git: the name on commits, and the ways to sign in.

mod common;

use cerbo_core::git;
use cerbruno_shell::Event;
use cerbruno_testkit::{GitRemote, TestHome, covers};
use common::{
    Synced, has_caret, in_reach, open, open_page, retype, run, settle, synced, synced_with,
    tap_and_type, type_on, type_secret, typed, until,
};

/// A commit of the notes that the remote does not have.
fn commit_here(synced: &Synced) {
    synced.vault.write(&synced.berlin, "day one\nday two\n");
    synced.vault.commit("Edit Berlin");
}

#[test]
fn a_commit_wants_a_name_first() {
    covers!("git-05");
    let home = TestHome::new();
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    let before = notes.vault.head();
    let mut ui = open(&home, &notes.vault);
    ui.click_key("git-status");
    ui.until_shown("button", "Commit only");
    ui.click("button", "Commit only");
    ui.until_shown("dialog", "Git name and email");
    ui.until_said("Before the commit, give the name and email Cerbo puts on commits.");

    // Without an answer nothing is committed.
    ui.keys("escape");
    settle(&mut ui);
    assert!(!ui.has("dialog", "Git name and email"));
    assert_eq!(notes.vault.head(), before);

    ui.click("button", "Commit only");
    ui.until_shown("dialog", "Git name and email");
    ui.type_text("git-identity-name", "Ann");
    ui.type_text("git-identity-email", "ann at home");
    assert!(ui.look("git-identity-save").disabled);
    retype(&mut ui, "git-identity-email", "ann@example.com");
    assert!(ui.has("button", "Save and commit"));
    ui.click_key("git-identity-save");
    let vault = notes.vault.path().to_owned();
    ui.until("the commit", |s| {
        s.facts().git.as_ref().is_some_and(|g| g.changes == 0) && vault.exists()
    });
    let author = notes.vault.git(&["log", "-1", "--format=%an <%ae>"]);
    assert_eq!(author.trim(), "Ann <ann@example.com>");
    ui.until("the dialog closes", |s| !s.dialog_open());

    // The command changes it later.
    run(&mut ui, "git.identity");
    ui.until_shown("dialog", "Git name and email");
    ui.until_said("Git's own settings, where you have them, come first.");
    ui.until_shown("button", "Save");
    until(&mut ui, "the name", |ui| {
        typed(ui, "git-identity-name") == "Ann"
    });
    retype(&mut ui, "git-identity-name", "Ann B");
    ui.keys("enter");
    ui.until("it is stored", |s| !s.dialog_open());
    let stored = git::current_identity(&home.dirs().config_dir);
    let stored = stored.expect("a name");
    assert_eq!(stored, ("Ann B".into(), "ann@example.com".into()));
}

#[test]
fn the_known_name_leaves_the_caret_in_its_field() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.identity");
    ui.until_shown("dialog", "Git name and email");
    until(&mut ui, "the name", |ui| {
        !typed(ui, "git-identity-name").is_empty()
    });
    settle(&mut ui);
    assert!(has_caret(&ui, "git-identity-name"));
}

#[test]
fn a_page_is_saved_while_the_sync_waits_for_an_answer() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced_with(&home, |remote| remote.with_password("ann", "tok-137"));
    commit_here(&notes);
    let mut ui = open_page(&home, &notes.vault, &notes.berlin);
    run(&mut ui, "git.sync");
    ui.until("the question", |s| s.dialog_open());
    assert!(!ui.shell().saves_held());
    type_on(&mut ui, "day three\n");
    until(&mut ui, "the save", |_| {
        notes.vault.read(&notes.berlin).contains("day three")
    });
    assert!(ui.shell().dialog_open(), "nobody has answered yet");
}

#[test]
fn a_server_wants_a_token() {
    covers!("git-29");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced_with(&home, |remote| remote.with_password("ann", "tok-137"));
    commit_here(&notes);
    let mut ui = open(&home, &notes.vault);
    ui.rt.update(|s, tx| s.emit(Event::SyncNow, tx));
    let url = notes.remote.url().to_owned();
    let host = url.split('/').nth(2).unwrap().to_owned();
    let title = format!("Sign in to {host}");
    ui.until_shown("dialog", &title);
    assert!(ui.says(&url));
    assert!(ui.says("Stored in the system credential store once the sync works."));
    assert!(!ui.says("The server refused"));
    assert!(ui.look("git-sign-in-submit").disabled);

    ui.type_text("git-sign-in-user", "ann");
    ui.keys("enter");
    type_secret(&mut ui, "git-sign-in-secret", "wrong-137");
    assert!(!ui.says("wrong-137"), "the token is hidden");
    assert!(ui.has("button", "Sign in and sync"));
    ui.click_key("git-sign-in-submit");
    ui.until_said("The server refused that user name and token.");
    assert_ne!(notes.remote.head(), notes.vault.head());

    // The name is still known, the token is not.
    assert_eq!(typed(&ui, "git-sign-in-user"), "ann");
    assert!(ui.look("git-sign-in-submit").disabled);
    type_secret(&mut ui, "git-sign-in-secret", "tok-137");
    ui.keys("enter");
    ui.until_said("Synced: local commits pushed.");
    assert_eq!(notes.remote.head(), notes.vault.head());
    let kept = std::fs::read_to_string(home.path().join("credentials.json")).unwrap();
    assert!(kept.contains(&host), "the token is in the credential store");
}

#[test]
fn who_does_not_sign_in_does_not_sync() {
    covers!("git-29");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced_with(&home, |remote| remote.with_password("ann", "tok-137"));
    commit_here(&notes);
    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.sync");
    ui.until("the question", |s| s.dialog_open());
    ui.keys("escape");
    ui.until_shown("button", "Try again");
    assert!(!ui.shell().dialog_open());
    assert_ne!(notes.remote.head(), notes.vault.head());
}

#[test]
fn a_locked_key_wants_its_passphrase() {
    covers!("git-30");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced_with(&home, GitRemote::over_ssh);
    notes.remote.ssh().trust();
    notes.remote.ssh().use_new_key("opens sesame 137");
    commit_here(&notes);
    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.sync");
    ui.until_said("Key file");
    assert!(ui.says("Unlock SSH key "));
    assert!(ui.says("never written to disk"));
    assert!(ui.look("git-sign-in-submit").disabled);
    type_secret(&mut ui, "git-sign-in-secret", "137");
    assert!(ui.has("button", "Unlock and sync"));
    ui.keys("enter");
    ui.until_said("That passphrase was wrong.");
    assert_ne!(notes.remote.head(), notes.vault.head());
    type_secret(&mut ui, "git-sign-in-secret", "opens sesame 137");
    ui.click_key("git-sign-in-submit");
    ui.until_said("Synced: local commits pushed.");
    assert_eq!(notes.remote.head(), notes.vault.head());
}

#[test]
fn a_new_server_is_shown_before_it_is_trusted() {
    covers!("git-31");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced_with(&home, GitRemote::over_ssh);
    commit_here(&notes);
    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.sync");
    ui.until_said("Cerbo has not connected to this server before.");
    assert!(ui.says("New SSH host 127.0.0.1:"));
    let print = notes.remote.ssh().fingerprint();
    assert!(ui.says(&print));
    assert!(ui.says("key fingerprint"));
    assert!(ui.look("git-sign-in-trust").focused);
    ui.click_key("git-sign-in-cancel");
    ui.until_shown("button", "Try again");
    assert_eq!(notes.remote.ssh().known_hosts(), "");
    settle(&mut ui);

    ui.click("button", "Try again");
    ui.until_shown("button", "Trust and sync");
    ui.click_key("git-sign-in-trust");
    ui.until_said("Synced: local commits pushed.");
    assert_eq!(notes.remote.head(), notes.vault.head());
    assert_ne!(notes.remote.ssh().known_hosts(), "");
}

#[test]
fn stored_tokens_can_be_forgotten() {
    covers!("git-32");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced_with(&home, |remote| remote.with_password("ann", "tok-137"));
    let host = notes.remote.url().split('/').nth(2).unwrap().to_owned();
    let mut ui = open(&home, &notes.vault);
    let list = |ui: &mut cerbruno_testkit::Ui| {
        ui.click("button", "More actions");
        ui.until_shown("menuitem", "Git credentials");
        ui.click("menuitem", "Git credentials");
        ui.until_shown("listitem", &host);
    };
    list(&mut ui);
    assert!(ui.says("Tokens for git remotes live in the system credential store"));
    assert!(ui.says("No token stored"));
    assert!(ui.look(&format!("git-forget-{host}")).disabled);
    ui.keys("escape");
    ui.until("it closes", |s| !s.dialog_open());

    commit_here(&notes);
    run(&mut ui, "git.sync");
    ui.until("the question", |s| s.dialog_open());
    until(&mut ui, "the fields", |ui| ui.shows("git-sign-in-user"));
    ui.type_text("git-sign-in-user", "ann");
    type_secret(&mut ui, "git-sign-in-secret", "tok-137");
    ui.keys("enter");
    ui.until_said("Synced: local commits pushed.");

    list(&mut ui);
    ui.until_said("Token stored");
    assert!(ui.says("notes"), "the vaults of the host");
    ui.click("button", &format!("Forget {host}"));
    ui.until_said(&format!("Forgot the credentials for {host}."));
    assert!(ui.says("The next push or fetch asks again."));
    assert!(ui.says("No token stored"));
    let kept = std::fs::read_to_string(home.path().join("credentials.json")).unwrap();
    assert!(!kept.contains("tok-137"));

    ui.type_text("git-credentials-host", "forge.example");
    ui.click("button", "Forget the other host");
    ui.until_said("No credentials were stored for forge.example.");
    ui.click("button", "Done");
    ui.until("it closes", |s| !s.dialog_open());
}

#[test]
fn without_a_remote_there_is_nothing_to_forget() {
    covers!("git-32");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Berlin", "137\n");
    let mut ui = cerbruno_testkit::Ui::open(&home, &vault, &[&cerbruno_git::PLUGIN]);
    run(&mut ui, "git.credentials");
    ui.until_said("No vault has a remote yet.");
}

#[test]
fn a_remote_without_a_host_needs_no_token() {
    let home = TestHome::new();
    // Its remote is a folder.
    let notes = synced(&home);
    let mut ui = cerbruno_testkit::Ui::open(&home, &notes.vault, &[&cerbruno_git::PLUGIN]);
    run(&mut ui, "git.credentials");
    ui.until_said("No vault has a remote that signs in with a token.");
    assert!(!ui.says("No vault has a remote yet."));
}

#[test]
fn a_finger_signs_in_and_forgets_the_token() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced_with(&home, |remote| remote.with_password("ann", "tok-137"));
    let host = notes.remote.url().split('/').nth(2).unwrap().to_owned();
    commit_here(&notes);
    let mut ui = open(&home, &notes.vault);
    ui.phone();
    run(&mut ui, "git.sync");
    ui.until("the question", |s| s.dialog_open());
    settle(&mut ui);
    ui.fits_fingers("the sign-in");
    tap_and_type(&mut ui, "git-sign-in-user", "ann");
    // The keyboard of the phone leaves the buttons in reach.
    ui.rt.set_keyboard_inset(300.0);
    settle(&mut ui);
    in_reach(&ui, "git-sign-in-cancel", 340.0);
    in_reach(&ui, "git-sign-in-submit", 340.0);
    ui.rt.set_keyboard_inset(0.0);
    settle(&mut ui);
    ui.tap_key("git-sign-in-secret");
    for key in "tok-137".chars() {
        ui.keys(&key.to_string());
    }
    ui.tap_key("git-sign-in-submit");
    ui.until_said("Synced: local commits pushed.");

    run(&mut ui, "git.credentials");
    ui.until_said("Token stored");
    settle(&mut ui);
    ui.fits_fingers("the credentials");
    ui.tap("button", &format!("Forget {host}"));
    ui.until_said(&format!("Forgot the credentials for {host}."));
    settle(&mut ui);
    in_reach(&ui, "git-credentials-done", 640.0);
    ui.tap_key("git-credentials-done");
    ui.until("it closes", |s| !s.dialog_open());
}

#[test]
fn the_name_and_a_new_server_fit_a_phone() {
    let home = TestHome::new();
    let notes = synced_with(&home, GitRemote::over_ssh);
    commit_here(&notes);
    let mut ui = open(&home, &notes.vault);
    ui.phone();
    run(&mut ui, "git.sync");
    ui.until_shown("dialog", "Git name and email");
    settle(&mut ui);
    ui.fits_fingers("the name");
    tap_and_type(&mut ui, "git-identity-name", "Ann");
    tap_and_type(&mut ui, "git-identity-email", "ann@example.com");
    ui.tap_key("git-identity-save");
    ui.until_said("Cerbo has not connected to this server before.");
    settle(&mut ui);
    ui.fits_fingers("the new server");
    in_reach(&ui, "git-sign-in-trust", 640.0);
    ui.tap_key("git-sign-in-cancel");
    ui.until_shown("button", "Try again");
}
