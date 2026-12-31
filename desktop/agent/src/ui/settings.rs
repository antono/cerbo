//! The settings of the agent: which one, what it may do in this vault and
//! outside it, its MCP servers, and what its new sessions start with.

use super::agilo_form::AgiloForm;
use super::options::{ModelButton, Select};
use super::{line, say, text};
use crate::logic::agents::{self, View};
use crate::logic::{choices, permission, sentence};
use crate::store::{Data, Store};
use adw::prelude::*;
use cerbo_core::agent::AgentPermission;
use cerbo_core::agent_mcp::McpServerInfo;
use cerbo_core::host_access::{HostPath, HostSettings};
use cerbo_core::rpc::{AgentChoiceKind, AgentInfo, AgentKind, AgentOptionsInfo};
use cerbo_services::{ServiceResult, Services};
use cerbo_ui::pick::{Pick, What};
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AreaCx, Question, icons};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

/// What the lists below were read for: read them again when it differs.
#[derive(Clone, PartialEq)]
struct Asked {
    agent: AgentKind,
    vault: Option<String>,
    agilo_saves: u64,
}

struct Inner {
    page: adw::PreferencesPage,
    cx: AreaCx,
    store: Store,

    agents_group: adw::PreferencesGroup,
    agent_rows: RefCell<Vec<(AgentKind, adw::ActionRow, gtk::CheckButton)>>,
    agents_drawn: RefCell<Vec<AgentInfo>>,

    agilo: RefCell<Option<AgiloForm>>,

    permission_group: adw::PreferencesGroup,
    levels: Vec<(AgentPermission, gtk::CheckButton)>,

    host_group: adw::PreferencesGroup,
    host_switch: adw::SwitchRow,
    host_list: gtk::ListBox,
    host_drawn: RefCell<HostSettings>,
    host_add: gtk::ListBox,
    host_path: adw::EntryRow,
    host_write: adw::SwitchRow,
    host_warning: gtk::Label,

    mcp_group: adw::PreferencesGroup,
    mcp_summary: gtk::Label,
    mcp_list: gtk::ListBox,
    mcp_error: gtk::Label,

    defaults_group: adw::PreferencesGroup,
    model: ModelButton,
    effort: Select,
    defaults_error: gtk::Label,
    defaults: RefCell<Option<AgentOptionsInfo>>,

    asked: RefCell<Option<Asked>>,
    /// Widgets are being set, not pressed.
    setting: Cell<bool>,
}

#[derive(Clone)]
pub struct Settings(Rc<Inner>);

fn boxed(name: &str) -> gtk::ListBox {
    let list = gtk::ListBox::builder().name(name).selection_mode(gtk::SelectionMode::None).build();
    list.add_css_class("boxed-list");
    list
}

fn error_label(name: &str) -> gtk::Label {
    let label = text(name, "", &["error"]);
    label.set_accessible_role(gtk::AccessibleRole::Alert);
    label.set_margin_top(6);
    label.set_visible(false);
    label
}

fn choice_row(name: &str, title: &str, group: Option<&gtk::CheckButton>) -> (adw::ActionRow, gtk::CheckButton) {
    let check = gtk::CheckButton::builder().name(name).valign(gtk::Align::Center).build();
    check.set_group(group);
    let row = adw::ActionRow::builder()
        .name(format!("{name}-row"))
        .title(title)
        .use_markup(false)
        .activatable_widget(&check)
        .build();
    row.add_prefix(&check);
    (row, check)
}

const MCP_NOTE: &str = "Kept in the vault’s mcp.toml. New sessions get the ones that are on.";
const MCP_SAVED: &str = "Saved in the vault. New sessions get these.";

impl Settings {
    pub fn new(cx: &AreaCx, store: &Store) -> Self {
        let page = adw::PreferencesPage::new();
        // Its own property `name` hides the one of the widget.
        page.set_widget_name("agent-settings");
        let group = |name: &str, title: &str| {
            let group = adw::PreferencesGroup::builder().name(name).title(title).build();
            page.add(&group);
            group
        };
        let agents_group = group("agent-picker", "Agent");

        let permission_group = group("agent-permission", "The Agent May");
        let mut levels: Vec<(AgentPermission, gtk::CheckButton)> = Vec::new();
        for level in permission::ALL {
            let name = format!("agent-permission-{}", level.as_str());
            let (row, check) = choice_row(&name, permission::label(level), levels.first().map(|(_, c)| c));
            row.set_subtitle(permission::hint(level));
            permission_group.add(&row);
            levels.push((level, check));
        }

        let host_group = group("agent-host", "Files Outside the Vault");
        let host_switch = adw::SwitchRow::builder()
            .name("agent-host-switch")
            .title("Let the Agent Use Them")
            .use_markup(false)
            .build();
        let first = boxed("agent-host-main");
        first.append(&host_switch);
        host_group.add(&first);
        let host_list = boxed("agent-host-paths");
        host_list.set_margin_top(12);
        let nothing = text("agent-host-empty", "No path is open: the agent asks you for every file.", &["dimmed"]);
        for set in [gtk::Label::set_margin_top, gtk::Label::set_margin_bottom] {
            set(&nothing, 12);
        }
        nothing.set_margin_start(12);
        nothing.set_margin_end(12);
        host_list.set_placeholder(Some(&nothing));
        host_group.add(&host_list);
        let host_add = boxed("agent-host-form");
        host_add.set_margin_top(12);
        let host_path = adw::EntryRow::builder().name("agent-host-input").title("Folder to Allow").build();
        let browse = icon_button("agent-host-browse", icons::FOLDER_OPEN, "Browse…");
        browse.set_valign(gtk::Align::Center);
        host_path.add_suffix(&browse);
        let host_write = adw::SwitchRow::builder().name("agent-host-write").title("Allow Writing").build();
        let allow = adw::ButtonRow::builder().name("agent-host-add").title("Allow").sensitive(false).build();
        host_add.append(&host_path);
        host_add.append(&host_write);
        host_add.append(&allow);
        host_group.add(&host_add);
        let host_warning = text("agent-host-warning", "", &["warning"]);
        host_warning.set_accessible_role(gtk::AccessibleRole::Alert);
        host_warning.set_margin_top(6);
        host_group.add(&host_warning);

        let mcp_group = group("agent-mcp", "MCP Servers");
        let mcp_summary = line("agent-mcp-summary", "", &["dimmed"]);
        mcp_group.set_header_suffix(Some(&mcp_summary));
        let mcp_list = boxed("agent-mcp-list");
        let mcp_error = error_label("agent-mcp-error");
        mcp_group.add(&mcp_list);
        mcp_group.add(&mcp_error);

        let defaults_group = group("agent-defaults", "Model and Effort of New Sessions");
        let me = Self(Rc::new_cyclic(|weak: &std::rc::Weak<Inner>| {
            let keep = |kind| {
                let weak = weak.clone();
                move |id: &str| {
                    if let Some(me) = weak.upgrade() {
                        me.keep_default(kind, choices::to_store(id));
                    }
                }
            };
            let model = ModelButton::new("default-model", keep(AgentChoiceKind::Model));
            let effort = Select::new("default-effort", "Effort", keep(AgentChoiceKind::Effort));
            Inner {
                page,
                cx: cx.clone(),
                store: store.clone(),
                agents_group,
                agent_rows: RefCell::default(),
                agents_drawn: RefCell::default(),
                agilo: RefCell::default(),
                permission_group,
                levels,
                host_group,
                host_switch,
                host_list,
                host_drawn: RefCell::new(HostSettings { enabled: true, paths: vec![] }),
                host_add,
                host_path,
                host_write,
                host_warning,
                mcp_group,
                mcp_summary,
                mcp_list,
                mcp_error,
                defaults_group,
                model,
                effort,
                defaults_error: error_label("agent-defaults-error"),
                defaults: RefCell::default(),
                asked: RefCell::default(),
                setting: Cell::new(false),
            }
        }));
        let inner = &me.0;
        let model_row = adw::ActionRow::builder().title("Model").build();
        inner.model.widget.set_valign(gtk::Align::Center);
        model_row.add_suffix(&inner.model.widget);
        let effort_row = adw::ActionRow::builder().title("Effort").build();
        inner.effort.widget.set_valign(gtk::Align::Center);
        effort_row.add_suffix(&inner.effort.widget);
        inner.defaults_group.add(&model_row);
        inner.defaults_group.add(&effort_row);
        inner.defaults_group.add(&inner.defaults_error);
        inner.connect(&browse, &allow);
        me
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.page.upcast_ref()
    }

    /// `shown`: the lists are read only for someone who looks at them.
    pub fn refresh(&self, d: &Data, shown: bool) {
        let me = &self.0;
        me.setting.set(true);
        me.draw_agents(d);
        let ready = d.panel() == View::Ready;
        for (level, check) in &me.levels {
            if *level == d.permission {
                check.set_active(true);
            }
        }
        me.permission_group.set_visible(ready);
        me.host_group.set_visible(ready);
        me.draw_host(d);
        me.setting.set(false);

        let agent = d.agent().filter(|_| ready);
        me.mcp_group.set_visible(agent.is_some_and(|a| a != AgentKind::Agilo));
        me.defaults_group.set_visible(agent.is_some());
        me.draw_agilo(agent == Some(AgentKind::Agilo) && shown);
        if let Some(agent) = agent.filter(|_| shown) {
            let ask = Asked { agent, vault: d.vault().map(Into::into), agilo_saves: d.agilo_saves };
            if me.asked.borrow().as_ref() != Some(&ask) {
                me.asked.replace(Some(ask.clone()));
                me.read(ask);
            }
        } else if !shown {
            // Read anew the next time: a session may have told more models.
            me.asked.replace(None);
        }
    }
}

impl Inner {
    fn connect(self: &Rc<Self>, browse: &gtk::Button, allow: &adw::ButtonRow) {
        for (level, check) in &self.levels {
            let (me, level) = (Rc::downgrade(self), *level);
            check.connect_toggled(move |check| {
                if let Some(me) = me.upgrade().filter(|me| check.is_active() && !me.setting.get()) {
                    me.set_level(level);
                }
            });
        }
        let me = Rc::downgrade(self);
        self.host_switch.connect_active_notify(move |switch| {
            let Some(me) = me.upgrade().filter(|me| !me.setting.get()) else { return };
            if !switch.is_active() {
                return me.store.set_host_enabled(false);
            }
            relm4::spawn_local(async move {
                let title = "Let the Agent Use Files Outside the Vault?";
                let question = Question::new("agent-host-confirm", title, "_Allow").body(permission::HOST_ON);
                if me.cx.dialogs.ask(question).await {
                    me.store.set_host_enabled(true);
                } else {
                    me.setting.set(true);
                    me.host_switch.set_active(false);
                    me.setting.set(false);
                }
            });
        });
        let button = allow.clone();
        self.host_path.connect_changed(move |e| button.set_sensitive(!e.text().trim().is_empty()));
        let me = Rc::downgrade(self);
        browse.connect_clicked(move |_| {
            let Some(me) = me.upgrade() else { return };
            relm4::spawn_local(async move {
                let pick = Pick::new(What::Folder, "Folder to Allow").start(glib::home_dir());
                if let Some(path) = me.cx.pick(pick).await.first() {
                    me.host_path.set_text(&path.to_string_lossy());
                }
            });
        });
        let me = Rc::downgrade(self);
        let add = move || {
            if let Some(me) = me.upgrade() {
                me.allow();
            }
        };
        let press = add.clone();
        allow.connect_activated(move |_| press());
        self.host_path.connect_entry_activated(move |_| add());
    }

    // ── Agent ──────────────────────────────────────────────────────────────

    fn draw_agents(self: &Rc<Self>, d: &Data) {
        let all = d.agents.as_deref().unwrap_or(&[]);
        if *self.agents_drawn.borrow() != all {
            for (_, row, _) in self.agent_rows.take() {
                self.agents_group.remove(&row);
            }
            let mut rows: Vec<(AgentKind, adw::ActionRow, gtk::CheckButton)> = Vec::new();
            for agent in agents::ALL {
                let Some(info) = all.iter().find(|a| a.agent == agent) else { continue };
                let name = format!("agent-picker-option-{}", agents::id(agent));
                let (row, check) = choice_row(&name, agents::label(agent), rows.first().map(|(_, _, c)| c));
                let hint = match info {
                    AgentInfo { available: false, .. } => "Not found",
                    AgentInfo { logged_in: Some(false), .. } if agent == AgentKind::Agilo => "Not set up",
                    AgentInfo { logged_in: Some(false), .. } => "Not signed in",
                    _ => "",
                };
                row.set_subtitle(hint);
                row.set_sensitive(info.available);
                let me = Rc::downgrade(self);
                check.connect_toggled(move |check| {
                    if let Some(me) = me.upgrade().filter(|me| check.is_active() && !me.setting.get()) {
                        me.store.choose(agent);
                    }
                });
                self.agents_group.add(&row);
                rows.push((agent, row, check));
            }
            self.agent_rows.replace(rows);
            self.agents_drawn.replace(all.to_vec());
        }
        for (agent, _, check) in &*self.agent_rows.borrow() {
            if Some(*agent) == d.agent() {
                check.set_active(true);
            }
        }
        let nobody = d.agent().is_none().then_some("No agent");
        self.agents_group.set_description(nobody);
    }

    fn draw_agilo(&self, show: bool) {
        if show == self.agilo.borrow().is_some() {
            return;
        }
        match self.agilo.take() {
            Some(old) => old.groups().iter().for_each(|g| self.page.remove(g)),
            None => {
                let form = AgiloForm::new(&self.cx, &self.store, true);
                // Below the agent it belongs to.
                for (at, group) in form.groups().iter().enumerate() {
                    self.page.insert(group, at as i32 + 1);
                }
                self.agilo.replace(Some(form));
            }
        }
    }

    // ── Permission ─────────────────────────────────────────────────────────

    fn set_level(self: &Rc<Self>, to: AgentPermission) {
        let from = self.store.read().permission;
        let Some(warning) = permission::widening(from, to) else {
            if from != to {
                self.store.set_permission(to);
            }
            return;
        };
        let me = self.clone();
        relm4::spawn_local(async move {
            let change = format!("{} to {}. {warning}", permission::label(from), permission::label(to));
            let question = Question::new("agent-permission-confirm", "Let the Agent Do More?", "_Allow").body(change);
            if me.cx.dialogs.ask(question).await {
                return me.store.set_permission(to);
            }
            me.setting.set(true);
            for (level, check) in &me.levels {
                if *level == from {
                    check.set_active(true);
                }
            }
            me.setting.set(false);
        });
    }

    // ── Files outside the vault ────────────────────────────────────────────

    fn draw_host(self: &Rc<Self>, d: &Data) {
        say(&self.host_warning, d.host_warning.as_deref());
        // Also after a refusal: the switch shows what is stored.
        self.host_switch.set_active(d.host.enabled);
        if *self.host_drawn.borrow() == d.host {
            return;
        }
        let summary = permission::host_summary(&d.host);
        self.host_switch.set_subtitle(summary.as_deref().unwrap_or(permission::HOST_OFF));
        self.host_list.set_visible(d.host.enabled);
        self.host_add.set_visible(d.host.enabled);
        super::clear_rows(&self.host_list);
        for path in &d.host.paths {
            self.host_list.append(&self.path_row(path));
        }
        self.host_drawn.replace(d.host.clone());
    }

    fn path_row(self: &Rc<Self>, path: &HostPath) -> adw::ActionRow {
        let shown = path.path.to_string_lossy().into_owned();
        let row = adw::ActionRow::builder()
            .name("agent-host-path")
            .title(&shown)
            .title_lines(1)
            .subtitle(permission::mode(path))
            .tooltip_text(&shown)
            .use_markup(false)
            .build();
        let switch = gtk::Switch::builder()
            .name("agent-host-path-write")
            .active(path.write)
            .valign(gtk::Align::Center)
            .tooltip_text(format!("Allow Writing to {shown}"))
            .build();
        switch.update_property(&[gtk::accessible::Property::Label(&format!("Allow writing to {shown}"))]);
        let (me, of) = (Rc::downgrade(self), path.clone());
        switch.connect_active_notify(move |switch| {
            let Some(me) = me.upgrade() else { return };
            let (switch, path) = (switch.clone(), of.path.clone());
            if switch.is_active() == of.write {
                return;
            }
            if !switch.is_active() {
                return me.store.allow_path(path, false);
            }
            relm4::spawn_local(async move {
                if me.may_write(&path).await {
                    me.store.allow_path(path, true);
                } else {
                    switch.set_active(false);
                }
            });
        });
        let remove = icon_button("agent-host-remove", icons::DELETE, &format!("Stop Allowing {shown}"));
        remove.set_valign(gtk::Align::Center);
        let (store, of) = (self.store.clone(), path.path.clone());
        remove.connect_clicked(move |_| store.forbid_path(of.clone()));
        row.add_suffix(&switch);
        row.add_suffix(&remove);
        row
    }

    async fn may_write(&self, path: &std::path::Path) -> bool {
        let question = Question::new("agent-host-confirm", "Let the Agent Write Files?", "_Allow")
            .body(permission::write_warning(&path.to_string_lossy()));
        self.cx.dialogs.ask(question).await
    }

    fn allow(self: &Rc<Self>) {
        let typed = self.host_path.text().trim().to_owned();
        if typed.is_empty() {
            return;
        }
        let (me, path, write) = (self.clone(), PathBuf::from(typed), self.host_write.is_active());
        relm4::spawn_local(async move {
            if write && !me.may_write(&path).await {
                return;
            }
            me.host_path.set_text("");
            me.host_write.set_active(false);
            me.store.allow_path(path, write);
        });
    }

    // ── MCP servers, model and effort ──────────────────────────────────────

    fn read(self: &Rc<Self>, ask: Asked) {
        self.mcp_group.set_description(Some("Loading…"));
        self.mcp_summary.set_label("");
        self.mcp_list.remove_all();
        self.defaults_group.set_description(Some("Loading…"));
        say(&self.mcp_error, None);
        say(&self.defaults_error, None);
        let agent = ask.agent;
        let me = self.clone();
        self.when_current(&ask, move |s| s.agent_options(agent), move |answer| me.show_defaults(answer, false));
        let Some(vault) = ask.vault.clone().filter(|_| agent != AgentKind::Agilo) else { return };
        let me = self.clone();
        self.when_current(&ask, move |s| s.mcp_servers(&vault, agent), move |r| me.show_mcp(agent, r, false));
    }

    /// Ask in the background; an answer for something shown before is dropped.
    fn when_current<T: Send + 'static>(
        self: &Rc<Self>,
        ask: &Asked,
        work: impl FnOnce(&Services) -> T + Send + 'static,
        done: impl FnOnce(T) + 'static,
    ) {
        let (me, ask) = (self.clone(), ask.clone());
        self.cx.ask(work, move |answer| {
            if me.asked.borrow().as_ref() == Some(&ask) {
                done(answer);
            }
        });
    }

    fn show_mcp(self: &Rc<Self>, agent: AgentKind, answer: ServiceResult<Vec<McpServerInfo>>, saved: bool) {
        let servers = match answer {
            Ok(servers) => servers,
            Err(e) => {
                self.mcp_group.set_description(None);
                return say(&self.mcp_error, Some(&sentence(&e.message)));
            }
        };
        say(&self.mcp_error, None);
        self.mcp_summary.set_label(&permission::mcp_summary(&servers));
        self.mcp_group.set_description(Some(&match servers.is_empty() {
            true => {
                let program = if agent == AgentKind::Claude { "Claude Code" } else { agents::label(agent) };
                format!("This computer’s {program} setup has no MCP servers. Cerbo’s own is always there.")
            }
            false => (if saved { MCP_SAVED } else { MCP_NOTE }).to_owned(),
        }));
        self.mcp_list.set_visible(!servers.is_empty());
        self.mcp_list.remove_all();
        for server in servers {
            let row = adw::SwitchRow::builder()
                .name(format!("agent-mcp-server-{}", server.name))
                .title(&server.name)
                .subtitle(permission::mcp_source(&server))
                .use_markup(false)
                .active(server.enabled)
                .build();
            let me = Rc::downgrade(self);
            row.connect_active_notify(move |row| {
                if let Some(me) = me.upgrade() {
                    me.set_mcp(agent, server.name.clone(), row.is_active());
                }
            });
            self.mcp_list.append(&row);
        }
    }

    fn set_mcp(self: &Rc<Self>, agent: AgentKind, name: String, on: bool) {
        let Some(vault) = self.asked.borrow().as_ref().and_then(|a| a.vault.clone()) else { return };
        let (me, asked) = (self.clone(), self.asked.borrow().clone());
        self.cx.write(move |s| s.mcp_server_set(&vault, agent, &name, on), move |answer| {
            if *me.asked.borrow() == asked {
                me.show_mcp(agent, answer, true);
            }
        });
    }

    fn show_defaults(&self, answer: ServiceResult<AgentOptionsInfo>, saved: bool) {
        let info = match answer {
            Ok(info) => info,
            Err(e) => {
                self.defaults_group.set_description(None);
                return say(&self.defaults_error, Some(&sentence(&e.message)));
            }
        };
        say(&self.defaults_error, None);
        let current = |kind| choices::stored(&info, kind).map_or(choices::AGENT_DEFAULT, String::as_str);
        self.model.set(choices::of_settings(&info, AgentChoiceKind::Model), Some(current(AgentChoiceKind::Model)));
        self.effort.set(choices::of_settings(&info, AgentChoiceKind::Effort), Some(current(AgentChoiceKind::Effort)));
        self.defaults_group.set_description(match (saved, info.known) {
            (true, _) => Some("Saved. New sessions start with these."),
            (_, false) => Some("The agent’s models and effort levels are listed after its first session."),
            _ => None,
        });
        self.defaults.replace(Some(info));
    }

    fn keep_default(self: &Rc<Self>, kind: AgentChoiceKind, value: Option<String>) {
        let (Some(asked), Some(info)) = (self.asked.borrow().clone(), self.defaults.borrow().clone()) else { return };
        let mut new = info.defaults;
        match kind {
            AgentChoiceKind::Model => new.model = value,
            AgentChoiceKind::Effort => new.effort = value,
        }
        let me = self.clone();
        let agent = asked.agent;
        self.cx.write(
            move |s| s.agent_defaults_set(agent, new.model.as_deref(), new.effort.as_deref()),
            move |answer| {
                if me.asked.borrow().as_ref() == Some(&asked) {
                    me.show_defaults(answer, true);
                }
            },
        );
    }
}
