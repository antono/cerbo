//! What Vault info shows of a vault, and what can be changed there.

mod common;

use cerbo_core::vault_folder;
use cerbruno_shell::{Event, GitFacts};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};

use common::*;

fn info(ui: &mut Ui) {
    run(ui, "vault.info");
    until_counted(ui);
}

fn until_counted(ui: &mut Ui) {
    ui.until_said("Size on disk");
    ui.frame(0.3);
}

fn commit_all(vault: &TestVault, page: &str) {
    vault.write(page, "# Plan\n\ntwo 137\n");
    vault.commit("Second thoughts");
}

#[test]
fn it_shows_the_objects_and_the_repository() {
    covers!("vault-12", "git-20", "vault-102");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mixed = vault.mixed();
    let files = vault.attachments();
    vault.git_init();
    commit_all(&vault, mixed.trip);
    // The bytes of one file did not come with the last sync.
    let pointer = format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 137\n",
        "137a".repeat(16)
    );
    std::fs::write(vault.object(files.pdf).join("paper.pdf"), pointer).unwrap();
    let mut ui = open(&home, &vault);
    let list = hold_list(&home, &mut ui);
    run(&mut ui, "vault.info");
    assert!(ui.says("Counting…"));
    list.let_go();
    until_counted(&mut ui);
    assert!(ui.has("dialog", "notes"));

    assert!(ui.says(vault.path().to_str().unwrap()));
    let id = format!("ID {}", vault.entry().id);
    assert_eq!(ui.look("vaults-info-path").help, Some(id));
    ui.click_key("vaults-info-copy");
    assert_eq!(ui.copied(), vault.path().to_str().unwrap());
    ui.click_key("vaults-info-show");
    let folder = vault.path().to_owned();
    ui.until_outside("the folder is shown", |o| o.revealed == [folder.clone()]);

    // One chip per type, in the order of the types: 2 Notes, 1 Ontology.
    let texts: Vec<String> = ui
        .rt
        .elements()
        .into_iter()
        .filter_map(|e| e.text)
        .collect();
    let place = |suffix: &str| {
        let found = texts.iter().position(|t| {
            let count = t.strip_suffix(suffix).map(str::trim);
            count.is_some_and(|n| n.parse::<usize>().is_ok())
        });
        found.unwrap_or_else(|| panic!("no count of {suffix} in {texts:?}"))
    };
    let order = [" Notes", " Agent memory", " Ontology", " Attachments"].map(place);
    assert!(order.is_sorted(), "{order:?}");
    assert!(texts.iter().any(|t| t == "1 not downloaded"), "{texts:?}");

    let head = vault.head();
    for words in ["Branch", "main", "Commits", "2", "First commit"] {
        assert!(texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
    let last = texts.iter().find(|t| t.contains("Second thoughts"));
    let last = last.expect("the last commit");
    assert!(
        last.starts_with(&format!("{} Second thoughts · ", &head[..7])),
        "{last}"
    );

    // What the git panel knows is said here too, but nothing before it knows.
    assert!(!ui.says("Uncommitted"));
    ui.rt.update(|s, _| {
        s.facts_mut().git = Some(GitFacts {
            changes: 137,
            has_remote: true,
            ahead: Some(2),
            behind: Some(3),
            ..GitFacts::default()
        });
    });
    ui.frame(0.0);
    assert!(ui.says("Uncommitted") && ui.says("137 changes"));
    assert!(ui.says("2 to push, 3 to pull"));
    ui.rt
        .update(|s, _| s.facts_mut().git = Some(GitFacts::default()));
    ui.frame(0.0);
    assert!(ui.says("No changes") && !ui.says("to push"));
    ui.keys("escape");
    until_closed(&mut ui);
}

#[test]
fn trash_and_a_detached_head_are_named() {
    covers!("vault-12", "git-20");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Gone", "bye");
    cerbo_core::page::page_delete(vault.ctx(), page).unwrap();
    vault.git_init_detached();
    let mut ui = open(&home, &vault);
    info(&mut ui);
    assert!(ui.says("1 in trash"));
    assert!(ui.says("detached HEAD"));
    assert!(!ui.says("First commit"), "there is only one");
}

#[test]
fn the_size_is_split_by_what_takes_it() {
    covers!("vault-13");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.attachments();
    vault.library();
    let mut ui = open(&home, &vault);
    info(&mut ui);
    let bar = ui.look("vaults-info-sizes");
    let name = bar.label.expect("a name");
    let parts = name.strip_prefix("Size on disk: ").expect("what it is");
    let parts: Vec<&str> = parts.split(", ").collect();
    let order = [
        "Page text",
        "Metadata",
        "Databases & views",
        "Attachments",
        "Trash",
        "Git history",
        "Git LFS",
        "Other",
    ];
    let place = |part: &&str| order.iter().position(|o| part.starts_with(o));
    let places: Vec<_> = parts.iter().map(place).collect();
    assert!(
        places.iter().all(Option::is_some) && places.is_sorted(),
        "{parts:?}"
    );
    assert!(places.contains(&Some(0)) && places.contains(&Some(3)));
    assert!(!places.contains(&Some(5)), "it is not in git: {parts:?}");
    assert!(ui.says(" files"), "the total has the number of files");
    // The legend has a line per part, with its share.
    let texts: Vec<String> = ui
        .rt
        .elements()
        .into_iter()
        .filter_map(|e| e.text)
        .collect();
    let shares = texts.iter().filter(|t| t.ends_with('%')).count();
    assert_eq!(shares, parts.len());
}

#[test]
fn a_submodule_says_where_its_history_is() {
    covers!("vault-12", "vault-13", "git-20");
    let home = TestHome::new();
    home.install_daemon();
    let vault = home.unfetched_vault("archive");
    let mut ui = start(&home);
    until_gate(&mut ui);
    ui.click_key("vaults-gate-main");
    until_vault(&mut ui, &vault.entry().id);
    info(&mut ui);
    assert!(ui.says("Git history lives outside the vault, in the code project's repository."));
    assert!(ui.says("submodule, "));

    // Its folder belongs to the project, so only the name changes.
    ui.click_key("vaults-info-rename");
    retype(&mut ui, "vaults-info-name", "Field Notes");
    ui.keys("enter");
    ui.until("the name is new", |s| {
        s.vault().is_some_and(|v| v.name == "Field Notes")
    });
    assert_eq!(named(&home, "Field Notes").path, vault.path());
}

#[test]
fn a_new_name_renames_the_folder_too() {
    covers!("vault-14");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plan", "one");
    let mut ui = open_page(&home, &vault, &page);
    ui.click_key("around-text");
    ui.keys("ctrl+end");
    typed(&mut ui, " and 137");
    info(&mut ui);
    ui.click_key("vaults-info-rename");
    ui.frame(0.3);
    assert!(has_caret(&ui, "vaults-info-name"));
    assert!(
        ui.says("Its folder becomes notes.cerbo (a vault inside a code project keeps its folder).")
    );

    // Esc leaves only the edit.
    ui.keys("escape");
    assert!(!ui.shows("vaults-info-name"));
    assert!(ui.shell().dialog_open());

    ui.click_key("vaults-info-rename");
    retype(&mut ui, "vaults-info-name", "...");
    assert!(ui.says("The name needs a letter or a digit."));
    ui.keys("enter");
    ui.frame(0.3);
    assert_eq!(vaults(&home)[0].name, "notes");

    // Another folder has that name already.
    let taken = home.path().join("field-notes.cerbo");
    std::fs::create_dir(&taken).unwrap();
    std::fs::write(taken.join("taken"), "").unwrap();
    retype(&mut ui, "vaults-info-name", "Field Notes");
    ui.keys("enter");
    let why = until_error(&mut ui);
    assert!(why.contains("field-notes.cerbo"), "{why}");
    until_vault(&mut ui, &vault.entry().id);
    assert_eq!(vaults(&home)[0].name, "notes");

    std::fs::remove_dir_all(&taken).unwrap();
    let moves = hold_moves(&home);
    ui.click_key("vaults-info-rename-save");
    ui.until("the vault is let go", |s| s.vault().is_none());
    assert!(ui.has("button", "Renaming…"));
    ui.keys("escape");
    assert!(ui.shell().dialog_open(), "not while it works");
    drop(moves);
    ui.until("the name is new", |s| {
        s.vault().is_some_and(|v| v.name == "Field Notes")
    });
    let listed = named(&home, "Field Notes");
    assert_eq!(listed.path.file_name().unwrap(), "field-notes.cerbo");
    assert_eq!(vault_folder::slug("Field Notes").unwrap(), "field-notes");
    assert!(!vault.path().exists());
    let text = std::fs::read_to_string(listed.path.join(format!("vault/{page}/page.md")));
    assert!(
        text.unwrap().contains("one and 137"),
        "the edit was saved first"
    );
    ui.until("the page is there again", |s| s.doc().is_some());
    assert_eq!(ui.shell().target().uuid(), Some(page.as_str()));
}

#[test]
fn a_vault_is_not_renamed_while_an_edit_cannot_be_saved() {
    covers!("vault-14");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plan", "one");
    let mut ui = open_page(&home, &vault, &page);
    write_on(&mut ui, "137");
    allow_saving(&vault, &page, false);
    info(&mut ui);
    ui.click_key("vaults-info-rename");
    retype(&mut ui, "vaults-info-name", "Field Notes");
    ui.click_key("vaults-info-rename-save");
    until_not_saved(&mut ui);
    assert_eq!(vaults(&home)[0].name, "notes");
    assert!(vault.path().exists(), "its folder has not moved");
    assert_eq!(opened(&ui).as_ref(), Some(&vault.entry().id));
    assert!(ui.says("The open page is not saved: "));

    // The form did not stay busy.
    allow_saving(&vault, &page, true);
    ui.click_key("vaults-info-rename-save");
    ui.until("the name is new", |s| {
        s.vault().is_some_and(|v| v.name == "Field Notes")
    });
    let folder = named(&home, "Field Notes").path;
    let text = std::fs::read_to_string(folder.join(format!("vault/{page}/page.md")));
    assert!(text.unwrap().contains("one137"));
}

#[test]
fn a_vault_can_be_removed_from_its_info() {
    covers!("vault-16", "vault-12");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    info(&mut ui);
    ui.click("button", "Remove from list");
    ui.until_said("Remove vault from list?");
    ui.frame(0.3);
    ui.keys("escape");
    until_closed(&mut ui);
    assert_eq!(vaults(&home).len(), 1);
    // The info of another vault, as the selector of a feature asks for it.
    let other = home.vault("other");
    emit(&mut ui, Event::ShowVaultInfo(other.entry().id.clone()));
    ui.until_shown("dialog", "other");
}

#[test]
fn git_is_set_up_from_the_info() {
    covers!("vault-102", "git-20", "git-22");
    let home = TestHome::new();
    home.install_daemon();
    let vault = home.vault("notes");
    vault.page("Plan", "one");
    let mut ui = open(&home, &vault);
    info(&mut ui);
    assert!(ui.says("This vault is not in git."));
    ui.click("button", "Enable git");
    ui.frame(0.3);
    assert!(ui.says("Remote URL (optional)"));
    assert!(ui.says("Makes a git repository in the vault folder and commits the vault. With a URL, the vault syncs with it right away."));
    ui.keys("escape");
    assert!(!ui.shows("vaults-setup-url") && ui.shell().dialog_open());

    ui.click("button", "Enable git");
    ui.frame(0.3);
    ui.keys("enter");
    ui.until_shown("dialog", "Git name and email");
    assert!(ui.says("Before the first commit, give the name and email Cerbo puts on commits."));
    ui.frame(0.3);
    ui.type_text("vaults-identity-name", "Test Person");
    ui.type_text("vaults-identity-email", "person@example.com");
    assert!(ui.has("button", "Save and commit"));
    ui.keys("enter");
    ui.until_said("Add remote");
    assert_eq!(
        vault.git(&["log", "--format=%an <%ae>"]).trim(),
        "Test Person <person@example.com>"
    );
    assert_eq!(vault.git(&["status", "--porcelain"]).trim(), "");
    let syncs = ui.heard().iter().filter(|e| matches!(e, Event::SyncNow));
    assert_eq!(syncs.count(), 0, "there is nothing to sync with");
    ui.until_said("none");
}

#[test]
fn the_form_for_the_remote_is_all_on_screen() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.mixed();
    vault.attachments();
    vault.git_init();
    let mut ui = open(&home, &vault);
    ui.resize(1100.0, 560.0);
    info(&mut ui);
    press(&mut ui, "vaults-info-setup");
    for _ in 0..5 {
        ui.frame(0.3);
    }
    for part in ["vaults-setup-url", "vaults-setup-confirm"] {
        let part = ui.look(part);
        assert_eq!(part.visible, part.rect);
    }
}

#[test]
fn the_first_commit_has_the_last_edit() {
    covers!("vault-102");
    let home = TestHome::new();
    home.install_daemon();
    home.git_identity();
    let vault = home.vault("notes");
    let page = vault.page("Plan", "one");
    let mut ui = open_page(&home, &vault, &page);
    write_on(&mut ui, "137");
    info(&mut ui);
    ui.click("button", "Enable git");
    ui.frame(0.1);
    assert!(!vault.read(&page).contains("137"), "it is not saved yet");
    ui.keys("enter");
    ui.until_said("Add remote");
    let committed = vault.git(&["show", &format!("HEAD:vault/{page}/page.md")]);
    assert!(committed.contains("one137"), "{committed}");
}

#[test]
fn a_remote_is_added_and_changed() {
    covers!("vault-102", "git-20", "git-21");
    let home = TestHome::new();
    home.install_daemon();
    let vault = home.vault("notes");
    vault.git_init();
    let one = home.empty_remote("one");
    let two = home.empty_remote("two");
    let mut ui = open(&home, &vault);
    let syncs = |ui: &Ui| {
        let heard = ui.heard().iter();
        heard.filter(|e| matches!(e, Event::SyncNow)).count()
    };
    info(&mut ui);
    ui.click("button", "Add remote");
    ui.frame(0.3);
    assert!(
        !enabled(&ui, "vaults-setup-confirm"),
        "an address is needed"
    );
    assert!(ui.says("An https URL without a user name or token (Cerbo asks for credentials when the remote needs them), or an SSH URL that signs in with your SSH key. The vault syncs right away."));

    // The switch rewrites the address.
    retype(
        &mut ui,
        "vaults-setup-url",
        "git@forge.example:you/notes.git",
    );
    assert!(is_on(&ui, "SSH"));
    ui.click_key("vaults-setup-url-https");
    assert_eq!(
        field(&ui, "vaults-setup-url"),
        "https://forge.example/you/notes.git"
    );

    // A refusal is told beside the field.
    retype(
        &mut ui,
        "vaults-setup-url",
        "https://person:secret@forge.example/x.git",
    );
    ui.keys("enter");
    until_error(&mut ui);
    assert_eq!(vault.git(&["remote"]).trim(), "");
    assert_eq!(syncs(&ui), 0);

    retype(&mut ui, "vaults-setup-url", one.url());
    ui.keys("enter");
    ui.until_shown("button", "Change");
    assert_eq!(
        vault.git(&["remote", "get-url", "origin"]).trim(),
        one.url()
    );
    assert!(ui.says(one.url()));
    assert_eq!(syncs(&ui), 1, "it syncs at once");

    // The same address again is no reason to sync.
    ui.click("button", "Change");
    ui.frame(0.3);
    assert_eq!(field(&ui, "vaults-setup-url"), one.url());
    ui.click("button", "Change remote");
    ui.until_shown("button", "Change");
    assert_eq!(syncs(&ui), 1);

    ui.click("button", "Change");
    ui.frame(0.3);
    typed(&mut ui, two.url());
    ui.keys("enter");
    ui.until_shown("button", "Change");
    assert_eq!(
        vault.git(&["remote", "get-url", "origin"]).trim(),
        two.url()
    );
    assert_eq!(syncs(&ui), 2);
}

#[test]
fn a_move_that_was_cut_short_is_finished() {
    covers!("vault-17");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Plan", "one");
    let id = vault.entry().id.clone();
    let to = home.path().join("moved").join("notes.cerbo");
    std::fs::create_dir(to.parent().unwrap()).unwrap();
    std::fs::rename(vault.path(), &to).unwrap();
    let record = format!(
        "id = {id:?}\nfrom = {:?}\nto = {:?}\nstate = \"placed\"\n",
        vault.path().display().to_string(),
        to.display().to_string()
    );
    let file = cerbo_core::vault_move::progress_path(&home.dirs().config_dir);
    std::fs::write(&file, record).unwrap();

    let mut ui = start(&home);
    ui.until_said("The move of “notes” was cut short");
    let words = format!(
        "It goes from {} to {}. Finish it here or with cerbo vault move {id}.",
        vault.path().display(),
        to.display()
    );
    assert!(ui.says(&words));
    let [_, top, _, _] = ui.look("vaults-move").rect;
    let [_, y, _, h] = ui.look("vault-button").rect;
    assert!(top >= y + h && top < 100.0, "under the toolbar");
    assert!(opened(&ui).is_none());

    // It cannot be finished: the way is blocked, and the bar says so.
    let away = home.path().join("hidden");
    std::fs::rename(&to, &away).unwrap();
    ui.click_key("vaults-move-finish");
    ui.until_shown("button", "Finish move");
    until_error(&mut ui);
    assert!(text_of(&ui, "vaults-move").contains("notes.cerbo"));
    std::fs::rename(&away, &to).unwrap();

    let moves = hold_moves(&home);
    ui.click_key("vaults-move-finish");
    ui.frame(0.0);
    assert!(ui.has("button", "Moving…"));
    drop(moves);
    until_vault(&mut ui, &id);
    assert!(!ui.shows("vaults-move"));
    assert_eq!(named(&home, "notes").path, to);
    assert!(!file.exists());
}
