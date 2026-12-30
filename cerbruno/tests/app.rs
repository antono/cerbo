//! The app driven without a display (spec `native-desktop-ui`).

mod common;

use std::time::{Duration, Instant};

use cerbruno::app::{State, app};
use common::TestVault;
use rune::{CloseResponse, Env, Ime, Runtime};

struct Ui {
    rt: Runtime<State>,
}

impl Ui {
    fn open(vault: &TestVault, page: Option<&str>) -> Ui {
        let state = State::new(Some(vault.path()), page.map(str::to_owned)).loaded();
        let mut ui = Ui {
            rt: app(state).headless_runtime((1100.0, 760.0), Env::new(true, 1.0)),
        };
        ui.rt.frame(0.0);
        ui
    }

    /// Run frames until `done`; the clock of the window moves `dt` a frame.
    fn until(&mut self, dt: f64, what: &str, done: impl Fn(&State) -> bool) {
        let start = Instant::now();
        while !done(&self.rt.state) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "never happened: {what}"
            );
            self.rt.frame(dt);
            std::thread::sleep(Duration::from_millis(2));
        }
        self.rt.frame(0.0);
    }

    fn click_row(&mut self, title: &str) {
        let rows = self.rt.find_all_by_role("treeitem", title);
        let [x, y, w, h] = rows
            .first()
            .unwrap_or_else(|| panic!("no row {title}"))
            .rect;
        self.rt.pointer_move(x + w / 2.0, y + h / 2.0);
        self.rt.pointer_down(x + w / 2.0, y + h / 2.0);
        self.rt.pointer_up(x + w / 2.0, y + h / 2.0);
        self.rt.frame(0.0);
    }

    fn type_text(&mut self, text: &str) {
        self.rt.click("editor");
        self.rt.ime(Ime::Commit(text.into()));
        self.rt.frame(0.0);
    }

    fn shows(&self, uuid: &str) -> bool {
        self.rt.find(&format!("page-{uuid}")).is_some()
    }
}

#[test]
fn clicking_a_page_opens_it() {
    let vault = TestVault::new();
    vault.page("First", "one");
    let second = vault.page("Second", "two");
    let mut ui = Ui::open(&vault, None);
    ui.click_row("Second");
    ui.until(0.0, "the page opens", |s| {
        s.page().is_some_and(|p| p.edit().text == "two")
    });
    assert!(ui.shows(&second));
}

#[test]
fn typing_is_saved_after_a_pause() {
    let vault = TestVault::new();
    let id = vault.page("Page", "one");
    let mut ui = Ui::open(&vault, Some(&id));
    ui.type_text("X");
    assert!(ui.rt.state.page().unwrap().is_edited());
    assert_eq!(vault.read(&id), "one", "not before the pause");
    ui.until(0.1, "the page is saved", |s| {
        s.page().is_some_and(|p| !p.is_edited())
    });
    let saved = vault.read(&id);
    assert_eq!(saved.replace('X', ""), "one");
    assert_eq!(saved.len(), 4);
}

#[test]
fn leaving_a_page_saves_it() {
    let vault = TestVault::new();
    let id = vault.page("First", "one");
    vault.page("Second", "two");
    let mut ui = Ui::open(&vault, Some(&id));
    ui.type_text("X");
    ui.click_row("Second");
    // The clock stands still, so only leaving can have saved it.
    ui.until(0.0, "the other page opens", |s| {
        s.page().is_some_and(|p| p.edit().text == "two")
    });
    assert!(vault.read(&id).contains('X'));
}

#[test]
fn a_page_changed_elsewhere_stays_open_until_the_person_decides() {
    let vault = TestVault::new();
    let id = vault.page("First", "one");
    vault.page("Second", "two");
    let mut ui = Ui::open(&vault, Some(&id));
    vault.write(&id, "theirs");
    ui.type_text("X");
    ui.click_row("Second");
    ui.until(0.0, "the conflict shows", |s| {
        s.page().is_some_and(|p| p.is_changed_elsewhere())
    });
    assert_eq!(vault.read(&id), "theirs");
    assert!(ui.shows(&id), "the person's text stays on screen");
    assert!(ui.rt.state.page().unwrap().edit().text.contains('X'));
    ui.rt.click("load-theirs");
    ui.until(0.0, "the other version opens", |s| {
        s.page().is_some_and(|p| p.edit().text == "theirs")
    });

    vault.write(&id, "theirs again");
    ui.type_text("Y");
    ui.until(0.1, "the conflict shows again", |s| {
        s.page().is_some_and(|p| p.is_changed_elsewhere())
    });
    ui.rt.click("keep-mine");
    ui.until(0.0, "mine is saved", |s| {
        s.page().is_some_and(|p| !p.is_edited())
    });
    assert!(vault.read(&id).contains('Y') && !vault.read(&id).contains("again"));
}

#[test]
fn closing_saves_first() {
    let vault = TestVault::new();
    let id = vault.page("Page", "one");
    let mut ui = Ui::open(&vault, Some(&id));
    ui.type_text("X");
    assert_eq!(ui.rt.request_close(), CloseResponse::Defer);
    assert!(!ui.rt.window_closed(), "not before the page is saved");
    ui.until(0.0, "the page is saved", |s| {
        s.page().is_some_and(|p| !p.is_edited())
    });
    assert!(vault.read(&id).contains('X'));
    // The headless runtime does not show that the window then closed by itself.
    assert_eq!(ui.rt.request_close(), CloseResponse::Close);
}

#[test]
fn an_unedited_page_closes_at_once() {
    let vault = TestVault::new();
    let id = vault.page("Page", "one");
    let mut ui = Ui::open(&vault, Some(&id));
    assert_eq!(ui.rt.request_close(), CloseResponse::Close);
}

#[test]
fn a_folder_that_is_not_a_vault_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let state = State::new(Some(dir.path().into()), None).loaded();
    let mut rt = app(state).headless_runtime((1100.0, 760.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.find("message").is_some());
    assert!(rt.find_all_by_role("treeitem", "").is_empty());
}
