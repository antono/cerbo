use crate::kit::*;
use cerbo_gtk_e2e::*;
use std::fs;

fn show(app: &App) {
    command(app, "vault.info", "Vault Info");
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
    assert_eq!(app.get("git-setup-url").text(), bare.to_str().unwrap());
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
    wait_words(&app, "Before the first commit");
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

#[test]
fn a_vault_in_git_tells_its_facts() {
    let setup = Setup::new().vault();
    let (root, vault) = (setup.root().to_owned(), setup.vault_path());
    let old = add_page(&root, &vault, "Old Plan", None, "137\n");
    cerbo_core::object::object_delete(&vault_ctx(&root, &vault), &old).unwrap();
    commit_all(&vault);
    git(&vault, &["commit", "--quiet", "--allow-empty", "--message=second"]);
    git(&vault, &["remote", "add", "backup", "https://example.com/ann/backup.git"]);
    add_page(&root, &vault, "Fresh", None, "137\n");
    let app = start(setup);
    show(&app);
    let legend = ["pages", "metadata", "trash", "git", "other"].map(|part| format!("vault-info-size-{part}"));
    let shown: Vec<String> = app.tree().iter().map(|n| n.name().to_owned()).filter(|n| legend.contains(n)).collect();
    assert_eq!(shown, legend, "the order is fixed");
    assert!(app.find("vault-info-size-lfs").is_none() && app.find("vault-info-size-attachments").is_none());
    wait_words(&app, "%");
    app.get_text("In trash");
    app.get("vault-info-uncommitted");
    for fact in ["branch", "commits", "last-commit", "first-commit", "backup", "add-remote"] {
        app.get(&format!("vault-info-{fact}"));
    }
    let hash = git_says(&app.vault(), &["rev-parse", "HEAD"]);
    wait_words(&app, &format!("{} second · E2E, ", &hash[..7]));
    wait_words(&app, "vault · E2E, ");
    wait_words(&app, "https://example.com/ann/backup.git");
    scroll_to(&app, "vault-info-add-remote");
    shot(&app, "vaults-info-facts.png");
}

#[test]
fn another_remote_gets_the_vault_and_a_failure_is_told() {
    let setup = Setup::new().vault();
    with_identity(&setup);
    let vault = setup.vault_path();
    commit_all(&vault);
    let [first, second] = ["first.git", "second.git"].map(|name| {
        let bare = setup.root().join(name);
        git(setup.root(), &["init", "--quiet", "--bare", "--initial-branch=main", bare.to_str().unwrap()]);
        bare
    });
    git(&vault, &["remote", "add", "origin", first.to_str().unwrap()]);
    git(&vault, &["push", "--quiet", "--set-upstream", "origin", "main"]);
    let app = start(setup);
    show(&app);
    scroll_to(&app, "vault-info-change-remote");
    app.click("vault-info-change-remote");
    wait_dialog(&app, "git-setup-dialog");
    assert_eq!(app.get("git-setup-url").text(), first.to_str().unwrap(), "the URL there is can be edited");
    fill(&app, "git-setup-url", second.to_str().unwrap());
    // Another git program is changing the settings.
    let lock = vault.join(".git/config.lock");
    fs::write(&lock, "").unwrap();
    app.key("Return");
    app.get("git-setup-message");
    shot(&app, "vaults-remote-failed.png");
    fs::remove_file(&lock).unwrap();
    assert_eq!(git_says(&vault, &["remote", "get-url", "origin"]), first.to_str().unwrap());
    app.click("git-setup-submit");
    wait_dialog(&app, "vault-info-dialog");
    app.wait("the push", || git_says(&second, &["for-each-ref"]).contains("refs/heads/main").then_some(()));
    assert_eq!(git_says(&vault, &["remote", "get-url", "origin"]), second.to_str().unwrap());
    app.get(&format!("notices-remote-{VAULT_ID}"));
}

#[test]
fn about_tells_where_vaults_are_kept() {
    let app = start(Setup::new().vault());
    app.click("primary-menu");
    app.click_text("About Cerbo");
    app.get("about-dialog");
    app.click_text("Troubleshooting");
    app.settle();
    app.click_text("Debugging Information");
    wait_words(&app, &format!("Vault storage: {}", app.root().join("data/cerbo/vaults").display()));
}
