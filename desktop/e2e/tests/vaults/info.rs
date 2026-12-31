use crate::kit::*;
use cerbo_gtk_e2e::*;
use std::fs;

fn show(app: &App) {
    command(app, "Vault Info");
    wait_dialog(app, "vault-info-dialog");
    app.get("vault-info-path");
    app.settle();
}

/// Bring a row of the dialog onto the screen.
fn scroll_to(app: &App, name: &str) {
    for _ in 0..20 {
        let [_, y, _, h] = app.get(name).bounds();
        let [_, top, _, height] = app.get("vault-info-scroll-area").bounds();
        if y >= top && y + h <= top + height {
            return;
        }
        app.wheel("vault-info-scroll-area", if y < top { -3 } else { 3 });
        app.settle();
    }
    panic!("{name} cannot be scrolled to");
}

#[test]
fn shows_sizes_and_objects_of_a_vault_without_git() {
    let app = start(Setup::new().vault());
    show(&app);
    wait_words(&app, "files");
    app.get("vault-info-size-bar");
    assert!(texts(&app, "vault-info-objects").len() == 1);
    shot(&app, "vaults-info.png");
    app.click("vault-info-copy");
    wait_words(&app, "Path copied");
    on_phone(&app, "vaults-info-phone.png", &["vault-info-name", "vault-info-path"]);
    app.click("vault-info-path");
    app.key("Escape");
    wait_no_dialog(&app);
}

#[test]
fn enables_git_and_sets_a_remote() {
    let setup = Setup::new().vault();
    with_identity(&setup);
    let bare = setup.root().join("remote.git");
    git(setup.root(), &["init", "--quiet", "--bare", "--initial-branch=main", bare.to_str().unwrap()]);
    let app = start(setup);
    let vault = app.vault();
    show(&app);
    scroll_to(&app, "vault-info-enable-git");
    app.click("vault-info-enable-git");
    wait_dialog(&app, "git-setup-dialog");
    shot(&app, "vaults-enable-git.png");
    on_phone(&app, "vaults-enable-git-phone.png", &["git-setup-url", "git-setup-submit"]);
    // Esc goes back one step at a time.
    app.key("Escape");
    wait_dialog(&app, "vault-info-dialog");
    assert!(!vault.join(".git").exists());
    app.click("vault-info-enable-git");
    wait_dialog(&app, "git-setup-dialog");
    fill(&app, "git-setup-url", "https://ann:secret137@example.com/n.git");
    app.get("git-setup-message");
    wait_enabled(&app, "git-setup-submit", false);
    fill(&app, "git-setup-url", "");
    app.key("Return");
    wait_dialog(&app, "vault-info-dialog");
    app.get("vault-info-branch");
    assert_eq!(git_says(&vault, &["rev-list", "--count", "HEAD"]), "1");
    app.get("git-status");
    scroll_to(&app, "vault-info-add-remote");
    shot(&app, "vaults-info-git.png");

    app.click("vault-info-add-remote");
    wait_dialog(&app, "git-setup-dialog");
    wait_enabled(&app, "git-setup-submit", false);
    fill(&app, "git-setup-url", bare.to_str().unwrap());
    app.key("Return");
    wait_dialog(&app, "vault-info-dialog");
    app.get("vault-info-origin");
    app.wait("the first push", || {
        let refs = git_says(&bare, &["for-each-ref"]);
        refs.contains("refs/heads/main").then_some(())
    });
    let head = git_says(&bare, &["rev-parse", "main"]);
    shot(&app, "vaults-info-remote.png");

    scroll_to(&app, "vault-info-change-remote");
    app.click("vault-info-change-remote");
    wait_dialog(&app, "git-setup-dialog");
    fill(&app, "git-setup-url", bare.to_str().unwrap());
    app.key("Return");
    wait_dialog(&app, "vault-info-dialog");
    assert_eq!(git_says(&bare, &["rev-parse", "main"]), head);
    shot(&app, "vaults-info-synced.png");
}

#[test]
fn the_first_commit_asks_who_makes_it() {
    let app = start(Setup::new().vault());
    let vault = app.vault();
    show(&app);
    scroll_to(&app, "vault-info-enable-git");
    app.click("vault-info-enable-git");
    wait_dialog(&app, "git-setup-dialog");
    app.key("Return");
    app.get("git-identity-name");
    app.key("Escape");
    app.get("git-setup-message");
    assert!(!vault.join(".git").exists());
    app.click("git-setup-submit");
    fill(&app, "git-identity-name", "E2E User");
    fill(&app, "git-identity-email", "e2e@example.com");
    app.key("Return");
    wait_dialog(&app, "vault-info-dialog");
    assert_eq!(git_says(&vault, &["log", "--format=%an"]), "E2E User");
}

#[test]
fn removes_the_vault_and_looks_right_in_the_dark() {
    let setup = Setup::new().vault();
    dark(&setup);
    let app = start(setup);
    commit_all(&app.vault());
    show(&app);
    app.get("vault-info-branch");
    shot(&app, "vaults-info-dark.png");
    scroll_to(&app, "vault-info-remove");
    app.click("vault-info-remove");
    wait_dialog(&app, "vault-remove-dialog");
    shot(&app, "vaults-remove-dark.png");
    app.click_text("Remove");
    app.get("empty-new-vault");
    assert!(fs::metadata(app.vault().join("cerbo.toml")).is_ok());
}
