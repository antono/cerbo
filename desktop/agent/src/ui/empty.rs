//! What the panel shows when there is no chat to show: the daemon, the agent or
//! its set-up is missing.

use super::agilo_form::AgiloForm;
use super::text;
use crate::logic::agents::{self, View};
use crate::store::{Data, Store};
use adw::prelude::*;
use cerbo_core::rpc::{AgentInfo, AgentKind};
use cerbo_ui::{AreaCx, icons};
use std::cell::RefCell;

pub struct Empty {
    root: gtk::ScrolledWindow,
    cx: AreaCx,
    store: Store,
    drawn: RefCell<Option<(View, Option<String>, Vec<AgentInfo>)>>,
    /// Lives as long as it is shown.
    agilo: RefCell<Option<AgiloForm>>,
}

impl Empty {
    pub fn new(cx: &AreaCx, store: &Store) -> Self {
        let root = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
        Self { root, cx: cx.clone(), store: store.clone(), drawn: RefCell::default(), agilo: RefCell::default() }
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.root.upcast_ref()
    }

    pub fn refresh(&self, d: &Data) {
        let new = (d.panel(), d.connection.message.clone(), d.agents.clone().unwrap_or_default());
        let form = |now: &(View, _, _)| now.0 == View::SignedOut(AgentKind::Agilo);
        {
            let drawn = self.drawn.borrow();
            // The form must not be made anew while the person types in it.
            if drawn.as_ref().is_some_and(|old| *old == new || (form(old) && form(&new))) {
                return;
            }
        }
        self.agilo.take();
        let child: gtk::Widget = match new.0 {
            View::Connecting => connecting(),
            View::NoDaemon => self.no_daemon(new.1.as_deref()),
            View::NoAgent => self.no_agent(&new.2),
            View::SignedOut(AgentKind::Agilo) => {
                let form = AgiloForm::new(&self.cx, &self.store, false);
                let page = adw::PreferencesPage::new();
                // Its own property `name` hides the one of the widget.
                page.set_widget_name("agent-empty-agilo");
                form.groups().iter().for_each(|g| page.add(g));
                self.agilo.replace(Some(form));
                page.upcast()
            }
            View::SignedOut(agent) => self.signed_out(agent),
            View::Ready => gtk::Box::default().upcast(),
        };
        self.root.set_child(Some(&child));
        self.drawn.replace(Some(new));
    }

    fn button(&self, name: &str, label: &str, press: impl Fn(&Store) + 'static) -> gtk::Button {
        let button = gtk::Button::builder().name(name).label(label).halign(gtk::Align::Center).build();
        for class in ["pill", "suggested-action"] {
            button.add_css_class(class);
        }
        let store = self.store.clone();
        button.connect_clicked(move |_| press(&store));
        button
    }

    fn no_daemon(&self, reason: Option<&str>) -> gtk::Widget {
        let page = status("agent-empty-daemon", icons::OFFLINE, "The Cerbo Daemon Is Not Reachable");
        page.set_description(Some(
            "The agent runs in the background daemon, cerboid. Cerbo tried to start it and could not connect.",
        ));
        let content = super::column("agent-empty-content", 18);
        if let Some(reason) = reason {
            let label = text("agent-empty-reason", reason, &["dimmed", "caption"]);
            label.set_selectable(true);
            label.set_justify(gtk::Justification::Center);
            label.set_xalign(0.5);
            content.append(&label);
        }
        content.append(&self.button("agent-retry", "Retry", Store::retry));
        page.set_child(Some(&content));
        page.upcast()
    }

    fn no_agent(&self, all: &[AgentInfo]) -> gtk::Widget {
        let page = status("agent-empty-no-agent", icons::AGENT, "No Agent Installed");
        page.set_description(Some("Install one of these, then check again. Cerbo looks for the command on your PATH."));
        let content = super::column("agent-empty-content", 18);
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        list.add_css_class("boxed-list");
        for agent in agents::ALL {
            let info = all.iter().find(|a| a.agent == agent);
            if info.is_none() && !all.is_empty() {
                continue;
            }
            let command = agents::command(agent);
            let subtitle =
                info.and_then(|i| i.reason.as_ref()).map_or_else(|| command.into(), |r| format!("{command}\n{r}"));
            let row = adw::ActionRow::builder()
                .name(format!("agent-missing-{}", agents::id(agent)))
                .title(agents::label(agent))
                .subtitle(subtitle)
                .subtitle_selectable(true)
                .use_markup(false)
                .build();
            list.append(&row);
        }
        content.append(&list);
        content.append(&self.button("agent-recheck", "Check Again", Store::reload_agents));
        page.set_child(Some(&content));
        page.upcast()
    }

    fn signed_out(&self, agent: AgentKind) -> gtk::Widget {
        let title = format!("{} Is Not Signed In", agents::label(agent));
        let page = status("agent-empty-login", icons::KEY, &title);
        let how = agents::sign_in(agent);
        page.set_description(Some(&format!("Sign in from a terminal: <tt>{how}</tt>. Then check again.")));
        page.set_child(Some(&self.button("agent-recheck", "Check Again", Store::reload_agents)));
        page.upcast()
    }
}

fn status(name: &str, icon: &str, title: &str) -> adw::StatusPage {
    let page = adw::StatusPage::builder().name(name).icon_name(icon).title(title).build();
    page.add_css_class("compact");
    page
}

fn connecting() -> gtk::Widget {
    let page =
        adw::StatusPage::builder().name("agent-empty-connecting").title("Connecting to the Cerbo Daemon…").build();
    page.add_css_class("compact");
    page.set_paintable(Some(&adw::SpinnerPaintable::new(Some(&page))));
    page.upcast()
}
