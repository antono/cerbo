//! The Agent tab: a chat with an agent that runs in `cerboid`.

mod attachments;
mod chat;
mod choices;
mod code;
mod comment;
mod composer;
mod context;
mod draft;
mod feed;
mod feed_view;
mod field;
mod links;
mod message;
mod models;
mod queue;
mod remember;
mod sessions;
mod settings;
mod status;
mod tab;
mod tools;
mod ui;
mod usage;

use cerbo_core::rpc;
use cerbruno_shell::{Event, LinkStatus, Part, Place, Plugin, Shell, Tab, icons};
use rune::Tx;

use chat::Chat;
use ui::Panel;

pub static PLUGIN: Plugin = Plugin {
    name: "agent",
    init: |s| {
        s.insert(Chat::new());
        s.insert(Panel::default());
        remember::load(s);
    },
    tabs: &[Tab {
        id: "agent",
        title: "Agent",
        icon: &icons::BOT,
        order: 4,
        badge: |s| {
            let chat = s.get::<Chat>();
            let state = match chat.starting() {
                Some(_) => Some(rpc::SessionState::Starting),
                None => chat.state(),
            };
            Some(status::badge(s.link(), chat.approvals.len(), state))
        },
        view: tab::view,
    }],
    parts: &[Part {
        place: Place::OverMain,
        order: 0,
        when: |s| s.doc_for(s.target()).is_some(),
        view: comment::page_menu,
    }],
    overlay: Some(comment::overlay),
    on_event: Some(on_event),
    tick: Some(|s, clock, tx| {
        let news = chat::tick(s, clock, tx);
        ui::tick(s, clock, tx) || news
    }),
    ..Plugin::EMPTY
};

fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::VaultOpened => {
            chat::vault_opened(s);
            settings::read_access(s);
        }
        Event::Link(LinkStatus::Connected { .. }) => {
            chat::load_agents(s);
            chat::catch_up(s);
        }
        Event::Daemon(rpc::Event::Resync) => chat::catch_up(s),
        Event::Daemon(event) => {
            if let Some(vault) = s.vault().map(|v| v.id.clone()) {
                s.get_mut::<Chat>().hear(&vault, event);
            }
        }
        Event::AddToChat(item) => comment::add(s, item, tx),
        Event::CommentOn(item) => comment::ask(s, item.clone(), tx),
        Event::CloseDialogs => comment::close(s),
        Event::DraftCommit => draft::write(s),
        _ => {}
    }
}
