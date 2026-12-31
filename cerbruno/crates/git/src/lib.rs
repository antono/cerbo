//! Commit, sync, history, and the ontology viewer.

mod agents;
mod changed;
mod commit;
mod conflicts;
mod credentials;
mod exit;
mod history;
mod hunks;
mod identity;
mod json;
mod log;
mod notification;
mod ontology;
mod saved;
mod sign_in;
mod status;
mod sync;
mod ui;
mod vault_history;
mod words;

use cerbruno_shell::{Action, Event, Part, Place, Plugin, Shell, ToolbarSpot, icons};
use rune::Tx;

pub static PLUGIN: Plugin = Plugin {
    name: "git",
    init: |s| {
        s.insert(commit::Commit::default());
        s.insert(commit::Until::default());
        s.insert(conflicts::Conflicts::default());
        s.insert(credentials::Credentials::default());
        s.insert(exit::Exit::default());
        s.insert(history::History::default());
        s.insert(identity::Identity::default());
        s.insert(ontology::Adding::default());
        s.insert(ontology::Ontology::default());
        s.insert(sign_in::SignIn::default());
        s.insert(status::Status::default());
        s.insert(sync::Sync::default());
        s.insert(vault_history::VaultHistory::default());
        let services = s.services_mut();
        services.sign_in = sign_in::ask;
        services.quit = exit::quit;
        services.quit_checks.push(exit::CHECK);
    },
    actions: &[
        Action {
            id: "git.commit",
            label: |_| "Commit changes".into(),
            icon: &icons::GIT_COMMIT_HORIZONTAL,
            synonyms: &["git", "commit", "save version", "record changes"],
            when: status::is_backed,
            run: |s, tx| {
                if !commit::is_open(s) {
                    commit::open(s, false, tx);
                }
            },
            ..Action::EMPTY
        },
        Action {
            id: "git.sync",
            label: |_| "Sync with remote".into(),
            icon: &icons::REFRESH_CW,
            synonyms: &["git", "sync", "pull", "push", "fetch", "merge", "remote"],
            when: status::is_backed,
            run: sync::run_open,
            ..Action::EMPTY
        },
        Action {
            id: "git.history",
            label: |_| "Vault history".into(),
            icon: &icons::HISTORY,
            synonyms: &["git", "commits", "log", "uncommitted changes"],
            when: status::is_backed,
            run: vault_history::toggle,
            ..Action::EMPTY
        },
        Action {
            id: "git.identity",
            label: |_| "Git name and email".into(),
            icon: &icons::USER_ROUND,
            synonyms: &[
                "git",
                "author",
                "identity",
                "user name",
                "email",
                "commit author",
            ],
            run: identity::open,
            ..Action::EMPTY
        },
        Action {
            id: "git.credentials",
            label: |_| "Git credentials".into(),
            icon: &icons::KEY_ROUND,
            synonyms: &[
                "git", "token", "logout", "sign out", "forget", "password", "remote",
            ],
            place: Some(ToolbarSpot::MoreMenu(70)),
            run: credentials::open,
            ..Action::EMPTY
        },
    ],
    parts: &[
        Part {
            place: Place::ToolbarEnd,
            order: 20,
            when: |s| status::known(s).is_some(),
            view: status::view,
        },
        Part {
            place: Place::ToolbarEnd,
            order: 30,
            when: status::is_backed,
            view: vault_history::button,
        },
        Part {
            place: Place::OverMain,
            order: 50,
            when: sync::has_cards,
            view: sync::view,
        },
    ],
    viewers: &[vault_history::VIEWER, ontology::VIEWER],
    tabs: &[history::TAB],
    overlay: Some(|s, cx, layer| {
        commit::overlay(s, cx, layer);
        conflicts::overlay(s, cx, layer);
        credentials::overlay(s, cx, layer);
        identity::overlay(s, cx, layer);
        ontology::overlay(s, cx, layer);
        sign_in::overlay(s, cx, layer);
        exit::overlay(s, cx, layer);
        sync::overlay(s, cx, layer);
    }),
    on_event: Some(on_event),
    tick: Some(tick),
    flush: Some(ontology::flush),
    ..Plugin::EMPTY
};

fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::CloseDialogs => {
            commit::close(s, tx);
            conflicts::close(s, tx);
            credentials::close(s, tx);
            identity::close(s, tx);
            ontology::close(s, tx);
            sign_in::cancel(s, tx);
        }
        Event::ShowCommit { exit } => commit::open(s, *exit, tx),
        Event::VaultOpened | Event::VaultClosing => {
            // What these ask is about the vault that was open.
            commit::close(s, tx);
            identity::close(s, tx);
            ontology::close(s, tx);
            s.insert(history::History::default());
            s.insert(vault_history::VaultHistory::default());
        }
        _ => {}
    }
    ontology::on_event(s, event);
    status::on_event(s, event, tx);
    sync::on_event(s, event, tx);
}

fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    // All of them run, whatever the first ones answer.
    let changed = [
        status::tick(s, clock, tx),
        commit::tick(s, clock, tx),
        conflicts::tick(s, clock, tx),
        history::tick(s),
        ontology::tick(s, clock, tx),
        sync::tick(s, clock, tx),
        vault_history::tick(s),
    ];
    changed.contains(&true)
}
