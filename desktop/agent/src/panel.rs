//! The Agent tab: a chat with an agent that works in the open vault. The state
//! is in the [`Store`]; this arranges the parts and passes on requests.

use crate::logic::agents::{self, View};
use crate::logic::permission;
use crate::logic::queue::Draft;
use crate::store::Store;
use crate::ui::comment::{self, Bubble};
use crate::ui::composer::Composer;
use crate::ui::empty::Empty;
use crate::ui::feed::FeedView;
use crate::ui::options::Options;
use crate::ui::sessions::SessionList;
use crate::ui::settings::Settings;
use crate::ui::text_menu::TextMenu;
use crate::ui::{column, line, only_class, row, say, text};
use adw::prelude::*;
use cerbo_services::daemon::ConnectionState;
use cerbo_services::{AppEvent, ServiceResult};
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AppMsg, AreaCx, Change, News, Panel as Tab, Subscription, icons};
use cerbo_ui_markdown::Context;
use gtk::{gdk, glib};
use relm4::{Component, ComponentParts, ComponentSender};

pub struct Panel {
    cx: AreaCx,
    store: Store,
    /// The parts of the toolbar.
    agent: gtk::Label,
    connection: gtk::Label,
    new_session: gtk::Button,
    sessions_toggle: gtk::ToggleButton,
    settings_toggle: gtk::ToggleButton,
    notice: gtk::Label,
    /// That the agent is not kept in a sandbox.
    exposed: adw::Banner,
    error: gtk::Label,
    /// `chat`, `empty`, `sessions` or `settings`.
    stack: gtk::Stack,
    options: Options,
    feed: FeedView,
    composer: Composer,
    empty: Empty,
    sessions: SessionList,
    settings: Settings,
    bubble: Bubble,
    text_menu: TextMenu,
    banner: adw::Banner,
    /// The person sees the tab.
    seen: bool,
    root: gtk::Box,
    _news: Subscription,
}

pub struct Init {
    pub cx: AreaCx,
    pub banner: adw::Banner,
}

#[derive(Debug)]
pub enum Msg {
    /// The store changed: draw.
    Refresh,
    Service(AppEvent),
    VaultChanged,
    ListsChanged,
    /// What replies may link to was read.
    Objects(Box<ServiceResult<Context>>),
    LayoutChanged,
    SelectionChanged,
    /// A session or an agent was chosen: back to the chat.
    ShowChat,
    /// One of the two toggles was pressed.
    Toggled,
    App(AppMsg),
}

const VIEWS: [&str; 5] = ["connecting", "daemon-unavailable", "no-agent", "not-logged-in", "ready"];

fn view_class(view: View) -> &'static str {
    match view {
        View::Connecting => "connecting",
        View::NoDaemon => "daemon-unavailable",
        View::NoAgent => "no-agent",
        View::SignedOut(_) => "not-logged-in",
        View::Ready => "ready",
    }
}

impl Component for Panel {
    type Init = Init;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = gtk::Box;
    type Widgets = ();

    fn init_root() -> Self::Root {
        column("area-agent-agent", 0)
    }

    fn init(Init { cx, banner }: Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        root.add_css_class("agent-panel");
        let input = sender.input_sender().clone();
        let emit = |msg: fn() -> Msg| {
            let input = input.clone();
            move || input.emit(msg())
        };
        let store = Store::new(&cx, emit(|| Msg::Refresh));

        let bar = row("agent-header", 6);
        bar.add_css_class("toolbar");
        bar.add_css_class("agent-header");
        let words = column("agent-header-words", 0);
        words.set_hexpand(true);
        words.set_valign(gtk::Align::Center);
        let agent = line("agent-current", "", &["heading"]);
        let connection = line("agent-connection", "", &["caption", "dimmed"]);
        connection.set_accessible_role(gtk::AccessibleRole::Status);
        words.append(&agent);
        words.append(&connection);
        let new_session = icon_button("agent-new-session", icons::NEW_CHAT, "New Session");
        let (go, back) = (store.clone(), emit(|| Msg::ShowChat));
        new_session.connect_clicked(move |_| {
            go.new_session();
            back();
        });
        let toggle = |name: &str, icon: &str, tooltip: &str| {
            let toggle = gtk::ToggleButton::builder().name(name).icon_name(icon).tooltip_text(tooltip).build();
            toggle.add_css_class("flat");
            toggle.update_property(&[gtk::accessible::Property::Label(tooltip)]);
            toggle
        };
        let sessions_toggle = toggle("agent-sessions-toggle", icons::SESSIONS, "Sessions");
        let settings_toggle = toggle("agent-settings-toggle", icons::PREFERENCES, "Agent Settings");
        for (this, that) in [(&sessions_toggle, &settings_toggle), (&settings_toggle, &sessions_toggle)] {
            let (that, tell) = (that.clone(), emit(|| Msg::Toggled));
            this.connect_toggled(move |this| {
                if this.is_active() {
                    that.set_active(false);
                }
                tell();
            });
        }
        bar.append(&words);
        bar.append(&new_session);
        bar.append(&sessions_toggle);
        bar.append(&settings_toggle);

        let notice = text("agent-connection-notice", "", &["caption", "dimmed", "agent-line"]);
        notice.set_accessible_role(gtk::AccessibleRole::Status);
        let exposed = adw::Banner::builder()
            .name("agent-sandbox-warning")
            .use_markup(false)
            .button_label("Details")
            .revealed(true)
            .visible(false)
            .accessible_role(gtk::AccessibleRole::Alert)
            .build();
        let error = text("agent-error", "", &["error", "agent-line"]);
        error.set_accessible_role(gtk::AccessibleRole::Alert);
        error.set_selectable(true);

        let feed = FeedView::new(&cx, &store);
        let options = Options::new(&store);
        let composer = Composer::new(&feed.links());
        let chat = column("agent-chat", 0);
        chat.append(&exposed);
        chat.append(options.widget());
        chat.append(feed.widget());
        let empty = Empty::new(&cx, &store);
        let sessions = SessionList::new(&store, emit(|| Msg::ShowChat));
        let settings = Settings::new(&cx, &store);
        let (page, toggle) = (settings.clone(), settings_toggle.clone());
        exposed.connect_button_clicked(move |_| {
            toggle.set_active(true);
            page.to_top();
        });
        let stack = gtk::Stack::builder().name("agent-stack").vexpand(true).vhomogeneous(false).build();
        stack.add_named(&chat, Some("chat"));
        stack.add_named(empty.widget(), Some("empty"));
        stack.add_named(sessions.widget(), Some("sessions"));
        stack.add_named(settings.widget(), Some("settings"));
        root.append(&bar);
        root.append(&notice);
        root.append(&stack);
        root.append(&error);
        root.append(composer.widget());

        drop_target(&root, &composer);
        let on = cx.clone();
        banner.connect_button_clicked(move |_| on.send(AppMsg::RetryDaemon));

        let news = cx.events.subscribe(move |news| {
            input.emit(match news {
                News::Service(event @ (AppEvent::Daemon(_) | AppEvent::FromDaemon(_))) => Msg::Service(event.clone()),
                News::State(Change::Vault) => Msg::VaultChanged,
                News::State(Change::Lists) => Msg::ListsChanged,
                News::State(Change::Layout | Change::Main | Change::Mode) => Msg::LayoutChanged,
                News::Selection => Msg::SelectionChanged,
                _ => return,
            });
        });
        store.start();
        let bubble = Bubble::new(&cx);
        let text_menu = TextMenu::new(&cx);
        let model = Panel {
            cx,
            store,
            agent,
            connection,
            new_session,
            sessions_toggle,
            settings_toggle,
            notice,
            exposed,
            error,
            stack,
            options,
            feed,
            composer,
            empty,
            sessions,
            settings,
            bubble,
            text_menu,
            banner,
            seen: false,
            root,
            _news: news,
        };
        // The vault may be open already.
        sender.input(Msg::VaultChanged);
        model.draw();
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, _: &Self::Root) {
        match msg {
            Msg::Refresh => {
                self.store.drawn();
                self.draw();
            }
            Msg::Service(AppEvent::Daemon(status)) => self.store.set_connection(&status),
            Msg::Service(AppEvent::FromDaemon(event)) => self.store.hear(&event),
            Msg::Service(_) => {}
            Msg::VaultChanged => {
                let vault = self.cx.state.read().vault.clone();
                if self.store.read().vault() != vault.as_deref() {
                    self.composer.leave_vault();
                    self.store.enter(vault);
                    self.show_chat();
                }
                self.read_objects(&sender);
            }
            Msg::ListsChanged => self.read_objects(&sender),
            Msg::Objects(context) => match *context {
                Ok(context) => self.feed.set_context(context),
                // Links still open; only their pictures and titles are missing.
                Err(e) => eprintln!("Error: could not read the objects for the agent chat: {e}"),
            },
            Msg::LayoutChanged => {
                self.layout_changed();
                self.text_menu.refresh();
            }
            Msg::SelectionChanged => {
                self.bubble.update();
                self.text_menu.refresh();
            }
            Msg::ShowChat => self.show_chat(),
            Msg::Toggled => self.draw(),
            Msg::App(msg) => self.request(msg),
        }
    }
}

impl Panel {
    fn layout_changed(&mut self) {
        let seen = {
            let s = self.cx.state.read();
            s.right_shown && s.panel() == Some(Tab::Agent)
        };
        // An agent may have been installed or signed in meanwhile.
        let look = seen && !self.seen && self.store.read().connection.state == ConnectionState::Connected;
        if seen != self.seen {
            self.seen = seen;
            self.draw();
        }
        if look {
            self.store.reload_agents();
        }
    }

    fn read_objects(&self, sender: &ComponentSender<Self>) {
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        let input = sender.input_sender().clone();
        self.cx.ask(
            move |s| s.vault_objects(&vault).map(|all| Context::new(&vault, &all)),
            move |answer| input.emit(Msg::Objects(Box::new(answer))),
        );
    }

    fn show_chat(&self) {
        self.sessions_toggle.set_active(false);
        self.settings_toggle.set_active(false);
        self.draw();
    }

    fn draw(&self) {
        let d = self.store.read();
        let view = d.panel();
        only_class(&self.root, &VIEWS, view_class(view));
        self.agent.set_label(d.agent().map_or("No Agent", agents::label));
        let (state, words) = match d.connection.state {
            ConnectionState::Connected => ("connected", "Connected"),
            ConnectionState::Connecting => ("connecting", "Connecting…"),
            ConnectionState::Unavailable => ("unavailable", "Not connected"),
        };
        self.connection.set_label(words);
        only_class(&self.connection, &["connected", "connecting", "unavailable"], state);
        // Why there is no daemon, or that an older one was replaced.
        let more = d.connection.message.as_deref().or(d.connection.notice.as_deref());
        self.connection.set_tooltip_text(more);
        // Without a daemon the page below tells why.
        say(&self.notice, more.filter(|_| view != View::NoDaemon));
        self.settings_toggle.set_tooltip_text(Some(&permission::settings_hint(d.permission, &d.host)));
        let ready = view == View::Ready;
        self.new_session.set_sensitive(ready);
        // Not beside the page that says the same.
        self.banner.set_revealed(view == View::NoDaemon && d.vault().is_some() && !self.seen);

        let settings = self.settings_toggle.is_active();
        let page = match (self.sessions_toggle.is_active(), settings, ready) {
            (true, ..) => "sessions",
            (_, true, _) => "settings",
            (.., true) => "chat",
            _ => "empty",
        };
        self.stack.set_visible_child_name(page);
        self.composer.widget().set_visible(page == "chat");
        let exposed = d.session().and_then(permission::exposed);
        self.exposed.set_visible(exposed.is_some());
        self.exposed.set_title(exposed.unwrap_or(""));
        say(&self.error, d.error.as_deref().filter(|_| view != View::NoDaemon));

        self.feed.refresh(&d);
        self.options.refresh(&d);
        self.composer.refresh(&d);
        self.sessions.refresh(&d);
        self.settings.refresh(&d, settings);
        if !ready {
            self.empty.refresh(&d);
        }
    }

    /// Bring the chat to the front and the caret into its field.
    fn focus(&self) {
        self.cx.send(AppMsg::ShowPanel(Tab::Agent));
        self.show_chat();
        let composer = self.composer.clone();
        // The tab is shown by then.
        glib::idle_add_local_once(move || composer.focus());
    }

    fn add(&self, r: cerbo_core::rpc::PageRef) {
        self.composer.add(r);
        self.focus();
    }

    fn request(&self, msg: AppMsg) {
        match msg {
            AppMsg::AddToChat(r) => self.add(r),
            AppMsg::QuoteSelection => {
                let quote = self.cx.selections.current().as_ref().and_then(comment::quote_of);
                self.bubble.hide();
                if let Some(quote) = quote {
                    self.cx.selections.clear();
                    self.add(quote);
                }
            }
            AppMsg::CommentSelection => {
                let quote = self.cx.selections.current().as_ref().and_then(comment::quote_of);
                self.bubble.hide();
                let Some(quote) = quote else { return };
                let cx = self.cx.clone();
                comment::ask(&self.cx, quote, move |quote| {
                    cx.selections.clear();
                    cx.send(AppMsg::AddToChat(quote));
                });
            }
            AppMsg::SendToAgent { text, context } => {
                self.focus();
                let (store, composer) = (self.store.clone(), self.composer.clone());
                relm4::spawn_local(async move {
                    let draft = Draft { text, context, files: vec![] };
                    if !store.submit(draft.clone()).await {
                        // It must not be lost: the person can send it later.
                        composer.insert(&draft.text);
                        draft.context.into_iter().for_each(|r| composer.add(r));
                    }
                });
            }
            AppMsg::FocusChat => self.focus(),
            AppMsg::RetryDaemon => self.store.retry(),
            AppMsg::ReloadAgents => self.store.reload_agents(),
            other => eprintln!("Error: the agent area got a message of another area: {other:?}"),
        }
    }
}

/// Files dropped anywhere on the panel are attached, text goes into the field.
fn drop_target(root: &gtk::Box, composer: &Composer) {
    let files = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    // Before the text field, which would write their paths.
    files.set_propagation_phase(gtk::PropagationPhase::Capture);
    let to = composer.clone();
    files.connect_drop(move |_, value, _, _| {
        let Ok(list) = value.get::<gdk::FileList>() else { return false };
        to.attach(list.files().iter().filter_map(|f| f.path()).collect());
        true
    });
    root.add_controller(files);
    let words = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::COPY);
    let to = composer.clone();
    words.connect_drop(move |_, value, _, _| {
        let Ok(text) = value.get::<String>() else { return false };
        to.insert(&text);
        true
    });
    root.add_controller(words);
}
