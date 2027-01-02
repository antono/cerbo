//! The app with only the Agent tab, in a home of its own.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::note::NOTE;
use cerbo_core::agent::{AgentPermission, set_permission};
use cerbo_core::rpc::{Call, SessionEvent, SessionEventBody, SessionInfo, SessionState};
use cerbo_core::ui_settings::{UiSettings, save_ui_settings};
use cerbruno_shell::Lane;
use cerbruno_testkit::{TestHome, TestVault, Ui};
use rune::Ime;
use serde_json::{Value, json};

pub const FIELD: &str = "agent-field";

pub struct App {
    // Dropped before the home whose files it uses.
    pub ui: Ui,
    pub vault: TestVault,
    pub home: TestHome,
}

/// A home whose window opens with the Agent tab.
pub fn home() -> TestHome {
    let home = TestHome::new();
    let settings = UiSettings {
        right_sidebar_visible: Some(true),
        right_panel_tab: Some("agent".into()),
        ..UiSettings::default()
    };
    save_ui_settings(home.dirs(), &settings).expect("saved");
    home
}

/// The tab with an agent that does what `script` says.
pub fn app(script: Value) -> App {
    let home = home();
    home.agent(script);
    open(home)
}

/// An agent that answers every message with these steps, one list a turn.
pub fn turns(turns: Value) -> App {
    app(json!({ "turns": turns }))
}

/// The app in a home whose agents are set up.
pub fn open(home: TestHome) -> App {
    let vault = home.vault("notes");
    open_vault(home, vault)
}

pub fn open_vault(home: TestHome, vault: TestVault) -> App {
    home.daemon();
    let mut app = App {
        ui: Ui::open(&home, &vault, &[&cerbruno_agent::PLUGIN]),
        vault,
        home,
    };
    app.ui.until_shown("textbox", "Message to the agent");
    app
}

/// The agents of this vault ask before they change something.
pub fn ask_first(home: &TestHome, vault: &TestVault) {
    set_permission(home.dirs(), &vault.entry().id, AgentPermission::Approve).expect("saved");
}

/// The app with `page` open, in a viewer of the tests.
pub fn open_note(home: TestHome, vault: TestVault, page: &str) -> App {
    home.daemon();
    let plugins = [&cerbruno_agent::PLUGIN, &NOTE];
    let ui = Ui::open_page(&home, &vault, page, &plugins);
    let mut app = App { ui, vault, home };
    app.ui.until_shown("textbox", "Message to the agent");
    app
}

/// Their changes apply at once.
pub fn change_freely(home: &TestHome, vault: &TestVault) {
    set_permission(home.dirs(), &vault.entry().id, AgentPermission::Auto).expect("saved");
}

impl App {
    /// Close the window and open another one.
    pub fn reopen(self) -> App {
        let App { ui, vault, home } = self;
        drop(ui);
        let ui = Ui::open(&home, &vault, &[&cerbruno_agent::PLUGIN]);
        App { ui, vault, home }
    }

    pub fn type_text(&mut self, text: &str) {
        self.ui.type_text(FIELD, text);
    }

    /// Right click a place where text can be selected.
    pub fn right_click_at(&mut self, x: f32, y: f32) {
        self.ui.rt.pointer_move(x, y);
        self.ui.rt.secondary_down(x, y);
        self.ui.rt.secondary_up(x, y);
        // Rune asks the system for a menu of its own too. A window on Linux has
        // none and says so at once. Without a window nobody would, and the
        // pointer would do nothing more while Rune waits.
        self.ui.rt.resolve_popup(None).ok();
        self.ui.frame(0.0);
    }

    /// Right click the middle of an element with text in it.
    pub fn right_click(&mut self, role: &str, name: &str) {
        let [x, y, w, h] = self.ui.rt.find_all_by_role(role, name)[0].visible;
        self.right_click_at(x + w / 2.0, y + h / 2.0);
    }

    /// Type on where the caret is.
    pub fn more(&mut self, text: &str) {
        self.ui.rt.ime(Ime::Commit(text.into()));
        self.ui.frame(0.0);
    }

    /// Wait until the daemon stored `count` messages of the person.
    pub fn until_sent(&mut self, count: usize) {
        let begin = Instant::now();
        while self.sessions().is_empty() || self.sent().len() < count {
            assert!(
                begin.elapsed() < Duration::from_secs(20),
                "{count} messages"
            );
            self.ui.frame(0.0);
        }
        self.idle();
    }

    /// Write `text` and send it with Enter.
    pub fn say(&mut self, text: &str) {
        self.type_text(text);
        self.ui.keys("enter");
        self.ui.frame(0.0);
    }

    /// Say `text` and wait until the agent answered with `answer`.
    pub fn ask(&mut self, text: &str, answer: &str) {
        self.say(text);
        self.ui.until_said(answer);
        self.idle();
    }

    /// Wait for the end of the turn.
    pub fn idle(&mut self) {
        self.ui
            .until("the end of the turn", |s| s.facts().agent.working == 0);
    }

    /// Wait until the tooltip of the element with this key is `help`.
    pub fn until_help(&mut self, key: &str, help: &str) {
        let begin = Instant::now();
        while self.ui.look(key).help.as_deref() != Some(help) {
            assert!(begin.elapsed() < Duration::from_secs(20), "{key}: {help}");
            self.ui.frame(0.0);
        }
    }

    /// Keep the threads that ask the daemon busy for a moment, so that what the
    /// tab shows while it waits can be seen.
    pub fn hold_daemon(&mut self) {
        self.ui.rt.update(|s, _| {
            for _ in 0..4 {
                let nap = Duration::from_millis(700);
                s.spawn(
                    Lane::Daemon,
                    move |_| std::thread::sleep(nap),
                    |_, (), _| {},
                );
            }
        });
    }

    pub fn call(&self, call: Call) -> Value {
        self.home.daemon().call(call).expect("an answer")
    }

    /// The sessions the daemon has, the newest first.
    pub fn sessions(&self) -> Vec<SessionInfo> {
        let vault = Some(self.vault.entry().id.clone());
        let sessions = self.call(Call::SessionList { vault });
        serde_json::from_value(sessions).expect("sessions")
    }

    /// Wait until the daemon has `count` sessions.
    pub fn until_sessions(&mut self, count: usize) {
        let begin = Instant::now();
        while self.sessions().len() != count {
            assert!(
                begin.elapsed() < Duration::from_secs(20),
                "{count} sessions"
            );
            self.ui.frame(0.0);
        }
    }

    /// Wait until the session called `title` ended.
    pub fn until_ended(&mut self, title: &str) {
        let begin = Instant::now();
        let ended = |s: &SessionInfo| s.title == title && s.state == SessionState::Ended;
        while !self.sessions().iter().any(ended) {
            assert!(begin.elapsed() < Duration::from_secs(20), "{title} ended");
            self.ui.frame(0.0);
        }
    }

    /// Wait until the list has the sessions called `new` and `old` in the
    /// order of the daemon. The window hears of a change a moment later.
    pub fn until_sorted(&mut self, new: &str, old: &str) {
        let begin = Instant::now();
        loop {
            let place = |name| self.ui.rt.find_all_by_role("menuitem", name)[0].rect[1];
            let new_first = self.sessions()[0].title == "New session";
            if (place(new) < place(old)) == new_first {
                return;
            }
            assert!(begin.elapsed() < Duration::from_secs(20), "never sorted");
            self.ui.frame(0.0);
        }
    }

    pub fn until_gone(&mut self, role: &str, name: &str) {
        let begin = Instant::now();
        while self.ui.has(role, name) {
            assert!(begin.elapsed() < Duration::from_secs(20), "{role} {name}");
            self.ui.frame(0.1);
        }
    }

    /// What the daemon stored of the newest session.
    pub fn stored(&self) -> Vec<SessionEvent> {
        self.stored_of(&self.sessions()[0])
    }

    fn stored_of(&self, session: &SessionInfo) -> Vec<SessionEvent> {
        let session = session.id.clone();
        let events = self.call(Call::SessionEvents {
            session,
            after_seq: None,
            limit: 1000,
        });
        serde_json::from_value(events).expect("events")
    }

    /// The messages the agent got, as the daemon stored them.
    pub fn sent(&self) -> Vec<String> {
        messages(self.stored())
    }

    /// Wait until the session called `title` has these messages. It need not be
    /// the newest: one that is left ends a moment later.
    pub fn until_sent_in(&mut self, title: &str, wanted: &[&str]) {
        let begin = Instant::now();
        loop {
            let sessions = self.sessions();
            let session = sessions.iter().find(|s| s.title == title);
            let sent = messages(self.stored_of(session.expect(title)));
            if sent == wanted {
                return;
            }
            if begin.elapsed() > Duration::from_secs(20) {
                let texts = self.ui.rt.elements().into_iter().filter_map(|e| e.text);
                panic!("{sent:?}: {:?}", texts.collect::<Vec<_>>());
            }
            // The tab looks again at an agent that starts, by the window's clock.
            self.ui.frame(0.1);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Everything the agent wrote, as the daemon stored it.
    pub fn answers(&self) -> String {
        let events = self.stored().into_iter();
        let texts = events.filter_map(|e| match e.body {
            SessionEventBody::AgentText { text } => Some(text),
            _ => None,
        });
        texts.collect()
    }

    /// What is in the field.
    pub fn field(&self) -> String {
        self.ui.look(FIELD).text.unwrap_or_default()
    }

    pub fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.home.path().join(name);
        std::fs::write(&path, bytes).expect("written");
        path
    }
}

fn messages(events: Vec<SessionEvent>) -> Vec<String> {
    let events = events.into_iter();
    let texts = events.filter_map(|e| match e.body {
        SessionEventBody::UserMessage { text, .. } => Some(text),
        _ => None,
    });
    texts.collect()
}
