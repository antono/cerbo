//! What the panel shows: the connection, the agents, and the sessions of the
//! open vault with their events. The feed is made from the events
//! ([`feed::build`]), so this is bookkeeping around it.
//!
//! It lives as long as the window: a request for approval that comes while the
//! panel is hidden must still mark its tab.

use crate::logic::agents::{self, View};
use crate::logic::feed::{self, SessionView};
use crate::logic::queue::{self, Draft, Queues, Waiting};
use crate::logic::sessions::Start;
use crate::logic::{choices, permission, sentence, sessions};
use cerbo_core::agent::AgentPermission;
use cerbo_core::host_access::HostSettings;
use cerbo_core::rpc::{
    AgentChoice, AgentChoiceKind, AgentInfo, AgentKind, ApprovalInfo, Event, SessionEvent, SessionEventBody,
    SessionInfo, SessionState,
};
use cerbo_services::daemon::{ConnectionState, ConnectionStatus, OutgoingMessage};
use cerbo_services::{ServiceError, ServiceResult, Services};
use cerbo_ui::{AppMsg, AreaCx, Change};
use gtk::glib;
use std::cell::{Cell, Ref, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Events asked for in one call.
const PAGE: usize = 500;
/// The title of a session before its first message.
const UNNAMED: &str = "New session";
/// A fast stream is drawn once per batch.
const BATCH: Duration = Duration::from_millis(40);
/// Where the chosen agent is kept in the settings of this computer.
const SETTINGS: (&str, &str) = ("agent", "selected");

#[derive(Default)]
pub struct Data {
    pub connection: ConnectionStatus,
    /// `None` until the first answer.
    pub agents: Option<Vec<AgentInfo>>,
    chosen: Option<AgentKind>,
    vault: Option<String>,
    /// Newest first.
    pub sessions: Vec<SessionInfo>,
    /// The id of the shown one.
    pub active: Option<String>,
    /// Of the shown session.
    pub view: Rc<SessionView>,
    /// By session; only of those that were shown.
    events: HashMap<String, Vec<SessionEvent>>,
    /// Of every vault.
    pending: Vec<ApprovalInfo>,
    pub permission: AgentPermission,
    pub host: HostSettings,
    /// About the path that was allowed last.
    pub host_warning: Option<String>,
    /// Grows when a setting of the vault could not be stored: its control has
    /// moved already and must go back.
    pub refused: u64,
    /// The last thing that failed, until the next action.
    pub error: Option<String>,
    /// The agent of a session the daemon is still making.
    pub creating: Option<AgentKind>,
    loading: usize,
    queues: Queues,
    /// Sessions whose waiting message is being sent.
    draining: HashSet<String>,
    /// Sessions that got a message and have not said since what they do: the
    /// feed may still say `idle`, which must not send the next one.
    awaiting: HashSet<String>,
    batch: Vec<(String, SessionEvent)>,
    /// Grows when Agilo was set up anew: it may offer other models.
    pub agilo_saves: u64,
    /// Grows whenever the vault is read anew, so that late answers are dropped.
    epoch: u64,
}

impl Data {
    pub fn panel(&self) -> View {
        agents::view(self.connection.state, self.agents.as_deref(), self.chosen)
    }

    /// The agent a new session starts with.
    pub fn agent(&self) -> Option<AgentKind> {
        agents::pick(self.agents.as_deref()?, self.chosen)
    }

    pub fn session(&self) -> Option<&SessionInfo> {
        self.listed(self.active.as_deref()?)
    }

    fn listed(&self, id: &str) -> Option<&SessionInfo> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn state(&self) -> Option<SessionState> {
        sessions::state(self.session().map(|s| s.state), self.view.state)
    }

    fn state_of(&self, id: &str) -> Option<SessionState> {
        if self.active.as_deref() == Some(id) { self.state() } else { self.listed(id).map(|s| s.state) }
    }

    pub fn working(&self) -> bool {
        self.state() == Some(SessionState::Working)
    }

    /// The agent that is still starting, if any.
    pub fn starting(&self) -> Option<AgentKind> {
        let session = || self.session().filter(|_| self.state() == Some(SessionState::Starting));
        self.creating.or_else(|| session().map(|s| s.agent))
    }

    pub fn is_loading(&self) -> bool {
        self.loading > 0
    }

    /// What the running agent lets the person choose.
    pub fn choices(&self) -> &[AgentChoice] {
        match self.state() {
            Some(SessionState::Idle | SessionState::Working) => {
                self.view.choices.as_deref().or(self.session().map(|s| &*s.choices)).unwrap_or(&[])
            }
            _ => &[],
        }
    }

    /// The messages that wait in the shown session.
    pub fn waiting(&self) -> &[Waiting] {
        self.active.as_deref().map_or(&[], |id| self.queues.of(id))
    }

    /// Whether the daemon still takes an answer; `true` while it cannot say.
    pub fn is_pending(&self, approval: u64) -> bool {
        self.connection.state != ConnectionState::Connected || self.pending.iter().any(|a| a.id == approval)
    }

    pub fn vault(&self) -> Option<&str> {
        self.vault.as_deref()
    }

    fn show(&mut self, session: Option<String>) {
        self.active = session;
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let events = self.active.as_ref().and_then(|id| self.events.get(id));
        self.view = Rc::new(events.map(|e| feed::build(e)).unwrap_or_default());
    }

    fn merge(&mut self, session: &str, events: Vec<SessionEvent>) -> bool {
        let held = self.events.entry(session.into()).or_default();
        let gap = feed::merge_events(held, events);
        if self.active.as_deref() == Some(session) {
            self.rebuild();
        }
        gap
    }

    /// Take in the events of the batch.
    fn take_batch(&mut self) -> Taken {
        let mut fresh: Vec<(String, Vec<SessionEvent>)> = Vec::new();
        let mut taken = Taken::default();
        for (id, event) in std::mem::take(&mut self.batch) {
            match self.sessions.iter_mut().find(|s| s.id == id) {
                None => taken.unknown = true,
                Some(session) => {
                    session.updated_at.clone_from(&event.at);
                    match &event.body {
                        SessionEventBody::State { state, .. } => session.state = *state,
                        // The daemon names a session after its first message.
                        SessionEventBody::UserMessage { .. } if session.title == UNNAMED => taken.unknown = true,
                        _ => {}
                    }
                }
            }
            match &event.body {
                SessionEventBody::State { .. } => drop(self.awaiting.remove(&id)),
                SessionEventBody::PageChanged { path, .. } if !taken.changed.contains(path) => {
                    taken.changed.push(path.clone());
                }
                _ => {}
            }
            if self.events.contains_key(&id) || self.active.as_ref() == Some(&id) {
                match fresh.iter_mut().find(|(session, _)| *session == id) {
                    Some((_, events)) => events.push(event),
                    None => fresh.push((id, vec![event])),
                }
            }
        }
        taken.gaps = fresh.into_iter().filter_map(|(id, events)| self.merge(&id, events).then_some(id)).collect();
        taken
    }

    /// Where to go on reading a session.
    fn held_to(&self, session: &str) -> u64 {
        self.events.get(session).map_or(0, |e| feed::last_contiguous(e))
    }
}

/// What a batch of events asks for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Taken {
    /// Sessions that miss events: read them.
    gaps: Vec<String>,
    /// The list lacks a session or its name.
    unknown: bool,
    /// The objects the agent wrote.
    changed: Vec<String>,
}

struct Inner {
    cx: AreaCx,
    data: RefCell<Data>,
    changed: Box<dyn Fn()>,
    /// Several changes in one go are told once.
    told: Cell<bool>,
    flushing: Cell<bool>,
}

#[derive(Clone)]
pub struct Store(Rc<Inner>);

type Work<T> = Box<dyn FnOnce(&Services) -> ServiceResult<T> + Send>;

impl Store {
    /// `changed` runs soon after something changed; the widgets then read all
    /// they draw and call [`Self::drawn`].
    pub fn new(cx: &AreaCx, changed: impl Fn() + 'static) -> Self {
        let data = RefCell::new(Data { connection: cx.services.daemon_status(), ..Default::default() });
        Self(Rc::new(Inner {
            cx: cx.clone(),
            data,
            changed: Box::new(changed),
            told: Cell::new(false),
            flushing: Cell::new(false),
        }))
    }

    /// Do not hold it over a call of the store.
    pub fn read(&self) -> Ref<'_, Data> {
        self.0.data.borrow()
    }

    fn edit<T>(&self, f: impl FnOnce(&mut Data) -> T) -> T {
        let answer = f(&mut self.0.data.borrow_mut());
        self.tell();
        answer
    }

    pub fn drawn(&self) {
        self.0.told.set(false);
    }

    fn tell(&self) {
        if !self.0.told.replace(true) {
            (self.0.changed)();
        }
        self.publish();
    }

    /// What the other areas see of the agent.
    fn publish(&self) {
        let (daemon, agents, chosen, badge) = {
            let d = self.read();
            let here = |a: &&ApprovalInfo| Some(a.vault.as_str()) == d.vault();
            let badge = agents::badge(d.connection.state, d.pending.iter().filter(here).count(), d.state());
            (d.connection.clone(), d.agents.clone().unwrap_or_default(), d.agent(), badge)
        };
        let state = &self.0.cx.state;
        let same = {
            let s = state.read();
            s.daemon == daemon && s.agents == agents && s.chosen_agent == chosen && s.agent_badge == badge
        };
        if !same {
            state.update(Change::Agent, |s| {
                (s.daemon, s.agents, s.chosen_agent, s.agent_badge) = (daemon, agents, chosen, badge);
            });
        }
    }

    fn fail(&self, error: &ServiceError) {
        self.fail_with(&error.message);
    }

    pub fn fail_with(&self, reason: &str) {
        self.edit(|d| d.error = Some(sentence(reason)));
    }

    fn spawn(&self, work: impl Future<Output = ()> + 'static) {
        relm4::spawn_local(work);
    }

    async fn call<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Services) -> ServiceResult<T> + Send + 'static,
    ) -> ServiceResult<T> {
        self.0.cx.wait(work).await
    }

    /// The open vault and its epoch.
    fn here(&self) -> Option<(String, u64)> {
        let d = self.read();
        d.vault.clone().map(|v| (v, d.epoch))
    }

    fn is_current(&self, epoch: u64) -> bool {
        self.read().epoch == epoch
    }

    // ── Connection ─────────────────────────────────────────────────────────

    /// Read the remembered agent, then what the daemon knows if it is there.
    pub fn start(&self) {
        let me = self.clone();
        self.spawn(async move {
            // Unreadable settings: the first agent that can be used.
            let saved = me.call(|s| s.gtk_settings()).await.ok().and_then(|s| {
                let kept = s.areas.get(SETTINGS.0)?.get(SETTINGS.1)?.as_str()?;
                agents::from_id(kept)
            });
            me.edit(|d| d.chosen = d.chosen.or(saved));
            if me.read().connection.state == ConnectionState::Connected {
                me.connected().await;
            }
        });
    }

    pub fn set_connection(&self, status: &ConnectionStatus) {
        let was = self.edit(|d| std::mem::replace(&mut d.connection, status.clone()).state);
        if status.state == ConnectionState::Connected && was != status.state {
            let me = self.clone();
            self.spawn(async move { me.connected().await });
        }
    }

    pub fn retry(&self) {
        let me = self.clone();
        self.edit(|d| d.error = None);
        self.spawn(async move {
            if let Err(e) = me.call(|s| s.daemon_retry()).await {
                me.fail(&e);
            }
        });
    }

    async fn connected(&self) {
        self.read_agents().await;
        self.catch_up().await;
    }

    pub fn reload_agents(&self) {
        let me = self.clone();
        self.spawn(async move { me.read_agents().await });
    }

    async fn read_agents(&self) {
        match self.call(|s| s.agent_list()).await {
            Err(e) => self.fail(&e),
            Ok(agents) => self.edit(|d| {
                let signed_in = |a: &AgentInfo| a.logged_in != Some(false);
                d.agents = Some(agents);
                let chosen = d.agent();
                let ready = d.agents.iter().flatten().any(|a| Some(a.agent) == chosen && signed_in(a));
                if ready {
                    d.error.take_if(|e| e.contains("is not signed in"));
                }
            }),
        }
    }

    /// After a reconnect, or when the daemon says that events were lost: the
    /// approvals, the sessions, and what the shown session said since. It stays
    /// shown while it is listed.
    async fn catch_up(&self) {
        match self.call(|s| s.approval_list(None)).await {
            Ok(pending) => self.edit(|d| d.pending = pending),
            Err(e) => self.fail(&e),
        }
        let Some((vault, epoch)) = self.here() else { return };
        let answer = self.call(move |s| s.session_list(Some(&vault))).await;
        if !self.is_current(epoch) {
            return;
        }
        match answer {
            Err(e) => self.fail(&e),
            Ok(list) => {
                let shown = self.edit(|d| {
                    d.sessions = list;
                    // A session being made is not in the list yet.
                    if d.session().is_none() && d.creating.is_none() {
                        d.show(sessions::pick(&d.sessions));
                    }
                    d.active.clone()
                });
                if let Some(id) = shown {
                    self.load(&id).await;
                }
            }
        }
        self.send_waiting();
    }

    // ── Vault and sessions ─────────────────────────────────────────────────

    /// The app opened another vault, or none.
    pub fn enter(&self, vault: Option<String>) {
        if self.read().vault == vault {
            return;
        }
        self.edit(|d| {
            *d = Data {
                connection: std::mem::take(&mut d.connection),
                agents: d.agents.take(),
                chosen: d.chosen,
                pending: std::mem::take(&mut d.pending),
                epoch: d.epoch + 1,
                vault,
                ..Default::default()
            }
        });
        let Some((vault, epoch)) = self.here() else { return };
        let me = self.clone();
        self.spawn(async move {
            // The strictest holds until these are read.
            let read = move |s: &Services| Ok((s.agent_permission(&vault), s.host_access(&vault)));
            let Ok((level, host)) = me.call(read).await else { return };
            if !me.is_current(epoch) {
                return;
            }
            match level {
                Ok(level) => me.edit(|d| d.permission = level),
                Err(e) => me.fail(&e),
            }
            match host {
                Ok(host) => me.edit(|d| d.host = host),
                Err(e) => me.fail(&e),
            }
            if me.read().connection.state == ConnectionState::Connected {
                me.catch_up().await;
            }
        });
    }

    async fn read_sessions(&self) {
        let Some((vault, epoch)) = self.here() else { return };
        match self.call(move |s| s.session_list(Some(&vault))).await {
            Ok(list) if self.is_current(epoch) => self.edit(|d| d.sessions = list),
            Ok(_) => {}
            Err(e) => self.fail(&e),
        }
    }

    pub fn open(&self, session: &str) {
        let (me, id) = (self.clone(), session.to_owned());
        self.edit(|d| {
            d.error = None;
            d.show(Some(id.clone()));
        });
        self.spawn(async move { me.load(&id).await });
    }

    /// Read what is not held of a session, page by page.
    async fn load(&self, id: &str) {
        let epoch = self.edit(|d| {
            d.loading += 1;
            d.epoch
        });
        let mut after = self.read().held_to(id);
        let answer = loop {
            let session = id.to_owned();
            let ask = move |s: &Services| s.session_events(&session, (after > 0).then_some(after), PAGE);
            let page = self.call(ask).await;
            if !self.is_current(epoch) {
                return;
            }
            match page {
                Err(e) => break Err(e),
                Ok(page) => {
                    let (last, more) = (page.last().map(|e| e.seq), page.len() == PAGE);
                    self.edit(|d| d.merge(id, page));
                    match last.filter(|last| more && *last > after) {
                        Some(last) => after = last,
                        None => break Ok(()),
                    }
                }
            }
        };
        self.edit(|d| d.loading -= 1);
        if let Err(e) = answer {
            self.fail(&e);
        }
    }

    pub fn new_session(&self) {
        let me = self.clone();
        self.spawn(async move {
            me.create(None).await;
        });
    }

    /// Start a session with the chosen agent and end the one before. The empty
    /// chat shows at once: the daemon takes its time.
    async fn create(&self, resume: Option<String>) -> Option<String> {
        let (vault, epoch) = self.here()?;
        let (agent, before) = {
            let d = self.read();
            (d.agent().filter(|_| d.creating.is_none())?, d.active.clone())
        };
        self.edit(|d| {
            d.error = None;
            d.creating = Some(agent);
            d.show(None);
        });
        let answer = self.call(move |s| s.session_create(&vault, agent, resume.as_deref())).await;
        if !self.is_current(epoch) {
            return None;
        }
        let info = match answer {
            Ok(info) => info,
            Err(e) => {
                self.edit(|d| {
                    d.creating = None;
                    if d.active.is_none() {
                        let back = before.filter(|id| d.listed(id).is_some());
                        d.show(back.or_else(|| sessions::pick(&d.sessions)));
                    }
                });
                self.fail(&e);
                return None;
            }
        };
        let id = info.id.clone();
        let over = self.edit(|d| {
            d.creating = None;
            d.sessions.retain(|s| s.id != info.id);
            d.sessions.insert(0, info);
            d.show(Some(id.clone()));
            before.filter(|old| *old != id && d.listed(old).is_some_and(|s| sessions::is_live(s.state)))
        });
        if let Some(old) = over {
            let me = self.clone();
            self.spawn(async move {
                if let Err(e) = me.call(move |s| s.session_end(&old)).await {
                    me.fail(&e);
                }
            });
        }
        self.load(&id).await;
        self.is_current(epoch).then_some(id)
    }

    /// Creating answers before the agent can take a message. The list is read
    /// again now and then, in case an event was missed.
    async fn until_started(&self, id: &str, epoch: u64) -> bool {
        let begun = Instant::now();
        let mut read = begun;
        loop {
            if !self.is_current(epoch) {
                return false;
            }
            let state = self.read().state_of(id);
            let problem = match sessions::start(state, begun.elapsed()) {
                Start::Ready => return true,
                Start::Waiting => {
                    if read.elapsed() > Duration::from_secs(2) {
                        read = Instant::now();
                        self.read_sessions().await;
                    }
                    glib::timeout_future(Duration::from_millis(50)).await;
                    continue;
                }
                Start::Problem(problem) => problem,
            };
            if self.read().error.is_none() {
                self.fail_with(problem);
            }
            return false;
        }
    }

    pub fn delete(&self, session: &str) {
        let (me, id) = (self.clone(), session.to_owned());
        self.spawn(async move {
            let gone = id.clone();
            if let Err(e) = me.call(move |s| s.session_delete(&gone)).await {
                return me.fail(&e);
            }
            let next = me.edit(|d| {
                d.sessions.retain(|s| s.id != id);
                d.events.remove(&id);
                d.queues.take(&id);
                (d.active.as_ref() == Some(&id)).then(|| {
                    d.show(sessions::pick(&d.sessions));
                    d.active.clone()
                })
            });
            if let Some(id) = next.flatten() {
                me.load(&id).await;
            }
        });
    }

    /// Use another agent from now on: a new session starts with it, unless it
    /// must be set up first.
    pub fn choose(&self, agent: AgentKind) {
        let start = self.edit(|d| {
            d.chosen = Some(agent);
            let runs = d.session().is_some_and(|s| s.agent == agent && sessions::is_live(s.state));
            let signed_out = d.panel() == View::SignedOut(agent);
            if signed_out {
                d.error.take_if(|e| e.contains("is not signed in"));
            }
            !runs && !signed_out
        });
        let save = move |s: &Services| {
            let mut all = s.gtk_settings()?;
            all.areas.entry(SETTINGS.0.into()).or_default().insert(SETTINGS.1.into(), agents::id(agent).into());
            s.gtk_settings_save(&all)
        };
        let cx = self.0.cx.clone();
        self.0.cx.write(save, move |r| {
            if let Err(e) = r {
                cx.failed("remember the agent", &e);
            }
        });
        if start {
            self.new_session();
        }
    }

    /// Change the model or effort of the shown session. New sessions start with
    /// it too.
    pub fn set_choice(&self, option: &str, value: &str) {
        let Some((session, agent, kind)) = ({
            let d = self.read();
            let kind = d.choices().iter().find(|c| c.id == option).map(|c| c.kind);
            d.session().map(|s| (s.id.clone(), s.agent, kind))
        }) else {
            return;
        };
        self.edit(|d| d.error = None);
        let (me, option, value) = (self.clone(), option.to_owned(), value.to_owned());
        self.spawn(async move {
            let work = move |s: &Services| {
                s.session_option_set(&session, &option, &value)?;
                let Some(kind @ (AgentChoiceKind::Model | AgentChoiceKind::Effort)) = kind else { return Ok(()) };
                let info = s.agent_options(agent)?;
                let kept = |k| if k == kind { Some(value.as_str()) } else { choices::stored(&info, k).map(|v| &**v) };
                s.agent_defaults_set(agent, kept(AgentChoiceKind::Model), kept(AgentChoiceKind::Effort)).map(drop)
            };
            if let Err(e) = me.call(work).await {
                // The control goes back to what the agent uses.
                me.fail(&e);
            }
        });
    }

    // ── Messages ───────────────────────────────────────────────────────────

    /// Send a message, or let it wait while the agent is busy. `false`: it did
    /// not go and stays with the caller.
    pub async fn submit(&self, draft: Draft) -> bool {
        let wait = {
            let d = self.read();
            if d.creating.is_some() || d.vault.is_none() {
                return false;
            }
            let busy = |id: &String| {
                let sending = d.draining.contains(id) || d.awaiting.contains(id);
                sending || queue::must_wait(d.state(), d.waiting().len())
            };
            d.active.clone().filter(busy)
        };
        let Some(id) = wait else { return self.send(draft, None).await };
        self.edit(|d| {
            d.error = None;
            d.queues.push(&id, draft);
        });
        self.send_waiting();
        true
    }

    pub fn drop_waiting(&self, id: u64) {
        self.edit(|d| {
            if let Some(session) = d.active.clone() {
                d.queues.remove(&session, id);
            }
        });
    }

    /// Send the next waiting message of every session whose agent is free.
    fn send_waiting(&self) {
        let ready: Vec<String> = {
            let d = self.read();
            let shown = |id: &str| d.active.as_deref() == Some(id);
            let free = |id: &String| {
                !d.draining.contains(id)
                    && !d.awaiting.contains(id)
                    && match d.state_of(id) {
                        Some(SessionState::Idle) => true,
                        // Its message starts it again, but only while it shows.
                        Some(SessionState::Ended | SessionState::Failed) => shown(id) && d.creating.is_none(),
                        _ => false,
                    }
            };
            d.queues.sessions().into_iter().filter(free).collect()
        };
        for id in ready {
            let Some(next) = self.edit(|d| {
                d.draining.insert(id.clone());
                d.queues.pop(&id)
            }) else {
                continue;
            };
            let me = self.clone();
            self.spawn(async move {
                let epoch = me.read().epoch;
                let idle = me.read().state_of(&id) == Some(SessionState::Idle);
                let mut target = id.clone();
                let sent = if idle {
                    me.edit(|d| d.awaiting.insert(id.clone()));
                    let sent = me.send_to(&id, &next.draft).await;
                    if !sent && me.is_current(epoch) {
                        me.edit(|d| d.awaiting.remove(&id));
                    }
                    sent
                } else {
                    let sent = me.send(next.draft.clone(), Some(&id)).await;
                    // A session that was started for it has the others now.
                    if let Some(now) = me.read().active.clone().filter(|_| !sent) {
                        target = now;
                    }
                    sent
                };
                if me.is_current(epoch) {
                    me.edit(|d| {
                        d.draining.remove(&id);
                        if !sent {
                            d.queues.push_front(&target, next);
                        }
                    });
                }
            });
        }
    }

    /// Send now. Without a live session one starts first and continues the
    /// shown one if it can; `queue_of`: the messages of this one move to it.
    async fn send(&self, draft: Draft, queue_of: Option<&str>) -> bool {
        let Some((_, epoch)) = self.here() else { return false };
        self.edit(|d| d.error = None);
        let (live, resume) = {
            let d = self.read();
            let session = d.session();
            let live = session.filter(|s| d.state_of(&s.id).is_some_and(sessions::is_live)).map(|s| s.id.clone());
            (live, session.filter(|s| s.resumable).map(|s| s.id.clone()))
        };
        let id = match live {
            Some(id) => id,
            None => {
                let Some(id) = self.create(resume).await else { return false };
                if !self.until_started(&id, epoch).await {
                    return false;
                }
                id
            }
        };
        self.edit(|d| {
            if let Some(from) = queue_of {
                d.queues.move_to(from, &id);
            }
            d.awaiting.insert(id.clone());
        });
        let sent = self.send_to(&id, &draft).await;
        if !sent && self.is_current(epoch) {
            self.edit(|d| d.awaiting.remove(&id));
        }
        sent
    }

    async fn send_to(&self, session: &str, draft: &Draft) -> bool {
        let session = session.to_owned();
        let message = OutgoingMessage {
            text: draft.text.trim().into(),
            context: draft.context.clone(),
            // As it is now, also for a message that waited.
            open: Some(sessions::open_state(&self.0.cx.state.read())),
            attachments: draft.files.iter().map(|f| f.file().clone()).collect(),
        };
        match self.call(move |s| s.session_send(&session, &message)).await {
            Ok(()) => true,
            Err(e) => {
                self.fail(&e);
                false
            }
        }
    }

    /// Stop the turn. The messages behind it come back to the composer.
    pub fn cancel(&self) -> Vec<Waiting> {
        let Some(id) = self.read().active.clone() else { return vec![] };
        let held = self.edit(|d| {
            d.awaiting.remove(&id);
            d.queues.take(&id)
        });
        let me = self.clone();
        self.spawn(async move {
            if let Err(e) = me.call(move |s| s.session_cancel(&id)).await {
                me.fail(&e);
            }
        });
        held
    }

    pub async fn answer(&self, approval: u64, approve: bool) {
        self.edit(|d| d.error = None);
        if let Err(e) = self.call(move |s| s.approval_answer(approval, approve)).await {
            self.fail(&e);
        }
    }

    // ── Settings of the vault ──────────────────────────────────────────────

    /// Change something of the open vault, then `keep` the answer.
    fn change<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Services, &str) -> ServiceResult<T> + Send + 'static,
        keep: impl FnOnce(&mut Data, T) + 'static,
    ) {
        let Some((vault, epoch)) = self.here() else { return };
        self.edit(|d| (d.error, d.host_warning) = (None, None));
        let me = self.clone();
        let work: Work<T> = Box::new(move |s| work(s, &vault));
        self.0.cx.write(work, move |answer| match answer {
            Err(e) => {
                if me.is_current(epoch) {
                    me.edit(|d| d.refused += 1);
                }
                me.fail(&e);
            }
            Ok(answer) if me.is_current(epoch) => me.edit(|d| keep(d, answer)),
            Ok(_) => {}
        });
    }

    pub fn set_permission(&self, level: AgentPermission) {
        debug_assert!(permission::ALL.contains(&level));
        self.change(move |s, vault| s.agent_permission_set(vault, level), move |d, ()| d.permission = level);
    }

    pub fn set_host_enabled(&self, on: bool) {
        self.change(move |s, vault| s.host_access_enable(vault, on), |d, host| d.host = host);
    }

    pub fn allow_path(&self, path: PathBuf, write: bool) {
        self.change(
            move |s, vault| s.host_path_allow(vault, &path, write),
            |d, added| (d.host, d.host_warning) = (added.host, added.warning),
        );
    }

    pub fn forbid_path(&self, path: PathBuf) {
        self.change(move |s, vault| s.host_path_remove(vault, &path), |d, host| d.host = host);
    }

    pub fn agilo_saved(&self) {
        self.edit(|d| d.agilo_saves += 1);
    }

    // ── Events ─────────────────────────────────────────────────────────────

    pub fn hear(&self, event: &Event) {
        match event {
            Event::Resync => {
                let me = self.clone();
                self.spawn(async move { me.catch_up().await });
            }
            Event::ApprovalRequested { .. } | Event::ApprovalResolved { .. } => {
                self.edit(|d| sessions::track(&mut d.pending, event));
            }
            Event::Session { vault, session, event: one } => {
                let asks = matches!(
                    one.body,
                    SessionEventBody::ApprovalRequested { .. } | SessionEventBody::ApprovalResolved { .. }
                );
                if asks {
                    // The mark of the tab must not wait for the batch.
                    self.edit(|d| sessions::track(&mut d.pending, event));
                }
                if self.read().vault() != Some(vault) {
                    return;
                }
                self.0.data.borrow_mut().batch.push((session.clone(), one.clone()));
                if !self.0.flushing.replace(true) {
                    let me = self.clone();
                    glib::timeout_add_local_once(BATCH, move || me.flush());
                }
            }
            _ => {}
        }
    }

    fn flush(&self) {
        self.0.flushing.set(false);
        let Taken { gaps, unknown, changed } = self.edit(Data::take_batch);
        let me = self.clone();
        self.spawn(async move {
            if unknown {
                me.read_sessions().await;
            }
            for id in gaps {
                me.load(&id).await;
            }
        });
        changed.iter().for_each(|uuid| self.object_changed(uuid));
        self.send_waiting();
    }

    /// The agent wrote an object: list a new one, and show the new text unless
    /// the person is changing the old one.
    fn object_changed(&self, uuid: &str) {
        let cx = &self.0.cx;
        let (known, reload) = {
            let s = cx.state.read();
            (s.object(uuid).is_some(), s.page() == Some(uuid) && !s.unsaved)
        };
        if !known {
            cx.send(AppMsg::ReloadLists);
        }
        if reload {
            cx.send(AppMsg::ReloadPage { uuid: uuid.into() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::feed::Body;
    use crate::logic::feed::tests::log;
    use serde_json::json;

    /// The events 1 to 5 of a session, each a message of one word.
    fn events() -> Vec<SessionEvent> {
        let words = ["one", "two", "three", "four", "five"];
        log(words.iter().map(|w| json!({"type": "error", "message": w})).collect())
    }

    fn shown(d: &Data) -> Vec<&str> {
        let items = d.view.items.iter();
        items
            .map(|i| match &i.body {
                Body::Notice { text, .. } => text.as_str(),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_gap_in_the_live_events_is_read_from_where_it_starts() {
        let all = events();
        let mut d = Data { active: Some("s137".into()), ..Default::default() };
        d.merge("s137", all[..2].to_vec());
        let live = |d: &mut Data, at: usize| {
            d.batch.push(("s137".into(), all[at].clone()));
            d.take_batch().gaps
        };
        // The third is missing: ask for all after the second.
        assert_eq!(live(&mut d, 3), ["s137"]);
        assert_eq!(d.held_to("s137"), 2);
        assert_eq!(shown(&d), ["one", "two", "four"]);
        // What is read then may have more than was missing.
        assert!(!d.merge("s137", all[2..4].to_vec()));
        assert_eq!(live(&mut d, 4), Vec::<String>::new(), "nothing is missing any more");
        assert_eq!(live(&mut d, 1), Vec::<String>::new(), "one that is known");
        assert_eq!(shown(&d), ["one", "two", "three", "four", "five"]);
    }
}
