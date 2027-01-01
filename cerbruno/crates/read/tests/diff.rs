//! What a commit changed, in the main area.

mod common;

use cerbo_core::rpc::FileTexts;
use cerbruno_shell::DiffSource;
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::{DIFFS, draws, in_dark, open_diff, settle};

/// A vault under Git whose daemon runs.
fn git_vault(home: &TestHome) -> TestVault {
    home.git_identity();
    home.daemon();
    home.vault("notes")
}

fn open(home: &TestHome, vault: &TestVault, page: &str) -> Ui {
    Ui::open_page(
        home,
        vault,
        page,
        &[&DIFFS, &common::MODES, &cerbruno_read::PLUGIN],
    )
}

fn of(commit: &str, uuid: &str) -> DiffSource {
    DiffSource::Commit {
        commit: commit.trim().to_owned(),
        uuid: uuid.to_owned(),
    }
}

fn title(ui: &Ui) -> String {
    ui.look("read-diff-title").text.unwrap_or_default()
}

fn until_title(ui: &mut Ui, starts: &str) {
    let mut seen = title(ui);
    for _ in 0..500 {
        if seen.starts_with(starts) {
            return;
        }
        settle(ui);
        seen = title(ui);
    }
    panic!("{seen:?} and not {starts:?}");
}

#[test]
fn a_commit_shows_its_words() {
    covers!("git-11");
    let home = TestHome::new();
    let vault = git_vault(&home);
    let page = vault.page("Plans", "Buy 12 red tiles.\n");
    vault.git_init();
    vault.write(&page, "Buy 137 red tiles.\n");
    let commit = vault.commit("Count the tiles");
    let mut ui = open(&home, &vault, &page);
    ui.keys("alt+r");
    open_diff(&mut ui, of(&commit, &page));
    until_title(&mut ui, "Changes in ");
    assert_eq!(
        title(&ui),
        format!("Changes in {} · Count the tiles", &commit[..7])
    );
    assert!(ui.says("Buy 12137 red tiles."), "{:?}", common::texts(&ui));
    assert!(
        !ui.shows(&format!("read-page-{page}")),
        "instead of the page"
    );
    assert!(!ui.says("page.md"), "one file needs no heading");
    in_dark(&mut ui, false);
    assert!(draws(&mut ui, "read-diff", 0xdc_2626) && draws(&mut ui, "read-diff", 0x16_a34a));
    in_dark(&mut ui, true);
    assert!(draws(&mut ui, "read-diff", 0xf8_7171) && draws(&mut ui, "read-diff", 0x4a_de80));

    ui.click("button", "Close diff");
    common::until_open(&mut ui, &page);
    ui.frame(0.1);
    assert!(!ui.shows("read-diff") && ui.says("Buy 137 red tiles."));
}

#[test]
fn opening_an_object_closes_the_diff() {
    covers!("git-11");
    let home = TestHome::new();
    let vault = git_vault(&home);
    let page = vault.page("Plans", "One.\n");
    vault.git_init();
    vault.write(&page, "Two.\n");
    let commit = vault.commit("Second");
    let mut ui = open(&home, &vault, &page);
    open_diff(&mut ui, of(&commit, &page));
    until_title(&mut ui, "Changes in ");
    ui.keys("alt+left");
    common::until_open(&mut ui, &page);
    ui.frame(0.1);
    assert!(!ui.shows("read-diff"));
}

#[test]
fn several_files_have_headings() {
    covers!("git-11");
    let home = TestHome::new();
    let vault = git_vault(&home);
    let library = vault.library();
    vault.git_init();
    let folder = vault.object(library.database);
    for table in ["books", "authors"] {
        let file = folder.join("tables").join(format!("{table}.csv"));
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(file, format!("{text}new137\n")).unwrap();
    }
    let commit = vault.commit("More rows");
    let mut ui = open(&home, &vault, library.page);
    open_diff(&mut ui, of(&commit, library.database));
    until_title(&mut ui, "Changes in ");
    assert!(ui.has("heading", "books") && ui.has("heading", "authors"));
    assert!(!ui.says("tables/"));
}

#[test]
fn a_commit_without_a_change_of_the_text_says_so() {
    covers!("git-11");
    let home = TestHome::new();
    let vault = git_vault(&home);
    let page = vault.page("Plans", "One.\n");
    vault.git_init();
    let meta = vault.object(&page).join("meta.ttl");
    let text = std::fs::read_to_string(&meta).unwrap();
    std::fs::write(&meta, format!("{text}\n# 137\n")).unwrap();
    let commit = vault.commit("Only the meta");
    let mut ui = open(&home, &vault, &page);
    open_diff(&mut ui, of(&commit, &page));
    until_title(&mut ui, "Changes in ");
    assert!(title(&ui).ends_with(" · Only the meta · no changes in the text"));
}

#[test]
fn a_large_text_is_not_compared() {
    covers!("git-11");
    let home = TestHome::new();
    let vault = git_vault(&home);
    let page = vault.page("Plans", "One.\n");
    vault.git_init();
    vault.write(&page, &"A line of 137 words.\n".repeat(13_700));
    let commit = vault.commit("Much more");
    let mut ui = open(&home, &vault, &page);
    open_diff(&mut ui, of(&commit, &page));
    until_title(&mut ui, "Changes in ");
    assert!(ui.says("This file is too large to show its changes."));
    assert!(!title(&ui).contains("no changes"));
}

#[test]
fn what_is_not_committed_and_texts_of_others_are_shown_too() {
    covers!("git-11");
    let home = TestHome::new();
    let vault = git_vault(&home);
    let page = vault.page("Plans", "One.\n");
    vault.git_init();
    vault.write(&page, "One and 137.\n");
    let mut ui = open(&home, &vault, &page);
    open_diff(&mut ui, DiffSource::Uncommitted { uuid: page.clone() });
    until_title(&mut ui, "Uncommitted changes · Plans");
    assert!(ui.says("One and 137."));
    let file = FileTexts {
        path: "page.md".into(),
        before: "Old".into(),
        after: "New".into(),
    };
    let title = "An edit of the agent".to_owned();
    let files = vec![file];
    open_diff(
        &mut ui,
        DiffSource::Given {
            title,
            object: None,
            files,
        },
    );
    until_title(&mut ui, "An edit of the agent");
    assert!(ui.says("OldNew"));
    ui.click("button", "Close diff");
    common::until_open(&mut ui, &page);
}

#[test]
fn one_sees_what_is_selected_in_a_diff() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "One.\n");
    let mut ui = open(&home, &vault, &page);
    let file = FileTexts {
        path: "page.md".into(),
        before: "These words stay as they are.\nOld\n".into(),
        after: "These words stay as they are.\nNew 137\n".into(),
    };
    let source = DiffSource::Given {
        title: "An edit".to_owned(),
        object: None,
        files: vec![file],
    };
    open_diff(&mut ui, source);
    until_title(&mut ui, "An edit");
    // The light theme: what a text without a colour of its own has is white.
    in_dark(&mut ui, false);
    let colors = common::select_line(&mut ui, "These words stay");
    assert!(common::are_blue(&colors), "{colors:?}");
}

#[test]
fn the_agent_stays_beside_a_diff_and_a_picture() {
    covers!("viewers-03");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let image = "b7000137-0000-4000-8000-000000000001";
    common::attach(&vault, image, "house.png", &common::picture(137, 100));
    let page = vault.page("Plans", &format!("[House](cerbo:///{image})"));
    let plugins = &[
        &DIFFS,
        &common::MODES,
        &common::AGENT,
        &cerbruno_read::PLUGIN,
    ];
    let mut ui = Ui::open_page(&home, &vault, &page, plugins);
    ui.keys("alt+r");
    ui.frame(0.1);
    let title = "An edit of the agent".to_owned();
    let files = Vec::new();
    open_diff(
        &mut ui,
        DiffSource::Given {
            title,
            object: None,
            files,
        },
    );
    until_title(&mut ui, "An edit of the agent");
    assert!(ui.has("tab", "Agent") && !ui.has("tab", "Outline"));
    ui.click("button", "Close diff");
    common::until_open(&mut ui, &page);
    common::follow(&mut ui, &format!("cerbo:///{image}"));
    common::until_open(&mut ui, image);
    ui.frame(0.1);
    assert!(ui.has("tab", "Agent") && !ui.has("tab", "Outline"));
}

#[test]
fn a_commit_that_is_not_there_says_why() {
    covers!("git-11");
    let home = TestHome::new();
    let vault = git_vault(&home);
    let page = vault.page("Plans", "One.\n");
    vault.git_init();
    let mut ui = open(&home, &vault, &page);
    open_diff(
        &mut ui,
        of("1371371371371371371371371371371371371371", &page),
    );
    ui.until_said("Could not read the changes");
}
