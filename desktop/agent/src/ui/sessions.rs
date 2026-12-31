//! The sessions of the open vault, newest first.

use super::{column, line, text};
use crate::logic::{agents, sessions};
use crate::store::{Data, Store};
use cerbo_core::rpc::{SessionInfo, SessionState};
use cerbo_ui::icons;
use cerbo_ui::widgets::icon_button;
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;

pub struct SessionList {
    root: gtk::ScrolledWindow,
    list: gtk::ListBox,
    store: Store,
    /// The rows as they are drawn: title and state, and which one is open.
    drawn: RefCell<(Vec<Drawn>, Option<String>)>,
}

#[derive(PartialEq)]
struct Drawn {
    id: String,
    title: String,
    about: String,
    state: SessionState,
}

impl SessionList {
    /// `opened` is called after the person chose one.
    pub fn new(store: &Store, opened: impl Fn() + 'static) -> Self {
        let list = gtk::ListBox::builder()
            .name("agent-sessions")
            .selection_mode(gtk::SelectionMode::Single)
            .activate_on_single_click(true)
            .build();
        list.add_css_class("navigation-sidebar");
        list.update_property(&[gtk::accessible::Property::Label("Sessions")]);
        let nothing = text("agent-sessions-empty", "No sessions yet.", &["dimmed"]);
        nothing.set_xalign(0.5);
        nothing.set_margin_top(24);
        list.set_placeholder(Some(&nothing));
        let on = store.clone();
        list.connect_row_activated(move |_, row| {
            if let Some(id) = row.widget_name().strip_prefix("agent-session-item-") {
                on.open(id);
                opened();
            }
        });
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        Self { root, list, store: store.clone(), drawn: RefCell::default() }
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.root.upcast_ref()
    }

    pub fn refresh(&self, d: &Data) {
        let now = glib::DateTime::now_utc().map_or(0, |t| t.to_unix());
        let row = |s: &SessionInfo| Drawn {
            id: s.id.clone(),
            title: Some(s.title.trim()).filter(|t| !t.is_empty()).unwrap_or("New session").into(),
            about: [agents::label(s.agent), sessions::state_label(s.state), &sessions::age(&s.updated_at, now)]
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            state: s.state,
        };
        let new = (d.sessions.iter().map(row).collect::<Vec<_>>(), d.active.clone());
        if *self.drawn.borrow() == new {
            return;
        }
        self.list.remove_all();
        for one in &new.0 {
            let row = self.row(one);
            self.list.append(&row);
            if new.1.as_ref() == Some(&one.id) {
                self.list.select_row(Some(&row));
            }
        }
        self.drawn.replace(new);
    }

    fn row(&self, one: &Drawn) -> gtk::ListBoxRow {
        let words = column("agent-session-words", 0);
        words.set_hexpand(true);
        let title = line("agent-session-title", &one.title, &[]);
        title.set_tooltip_text(Some(&one.title));
        words.append(&title);
        words.append(&line("agent-session-about", &one.about, &["caption", "dimmed"]));
        let content = super::row("agent-session-content", 6);
        content.append(&words);
        if !sessions::is_live(one.state) {
            let tooltip = format!("Delete Session {}", one.title);
            let delete = icon_button("agent-session-delete", icons::DELETE, &tooltip);
            delete.set_valign(gtk::Align::Center);
            let (store, id) = (self.store.clone(), one.id.clone());
            delete.connect_clicked(move |_| store.delete(&id));
            content.append(&delete);
        }
        content.set_margin_top(6);
        content.set_margin_bottom(6);
        let row = gtk::ListBoxRow::builder().name(format!("agent-session-item-{}", one.id)).child(&content).build();
        row.add_css_class(sessions::state_label(one.state));
        row
    }
}
