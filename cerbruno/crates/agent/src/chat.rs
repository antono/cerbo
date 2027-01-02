//! The sessions of the open vault and everything the daemon is asked for them.
//!
//! What the daemon tells comes in [`Chat::hear`] and takes effect once per
//! poll, so a stream of text does not read the feed again for every word.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use cerbo_core::rpc::{
    AgentChoice, AgentChoiceKind, AgentInfo, AgentKind, AgentOptionsInfo, ApprovalInfo, Call,
    Event as DaemonEvent, OpenRef, OpenState, RpcError, SessionEvent, SessionEventBody,
    SessionInfo, SessionState,
};
use cerbruno_backend::{Backend, Lane, VaultSession};
use cerbruno_shell::{AgentFacts, LinkStatus, Shell};
use rune::Tx;
use serde::de::DeserializeOwned;

use crate::choices;
use crate::composer::Composer;
use crate::feed::{self, Feed};
use crate::feed_view;
use crate::queue::{self, Message, Queues};
use crate::status;
use crate::ui;

/// The daemon answers so many events at once.
const PAGE: usize = 500;

/// How long an agent has to start, in seconds, and how often the list is read
/// meanwhile, should the news of its start be lost.
const START_LIMIT: f64 = 60.0;
const START_LOOK: f64 = 2.0;

/// The daemon answers at once, but it may have to be started before.
const CREATE_LIMIT: Duration = Duration::from_secs(120);

/// What is known of one session that was open.
#[derive(Default)]
pub struct Log {
    events: Vec<SessionEvent>,
    pub feed: Feed,
    /// Its stored events are being read.
    pub loading: bool,
    /// They were read, so only newer ones can be missing.
    loaded: bool,
}

/// A session the daemon is still making.
struct Creating {
    agent: AgentKind,
    /// The session that was shown before. It comes back if this fails.
    previous: Option<String>,
}

/// A message on its way to the agent.
struct Outgoing {
    message: Message,
    /// It waited in the queue; else it is still in the composer.
    queued: bool,
    step: Step,
}

enum Step {
    /// To the session that is being made.
    Create,
    /// The agent of this session has to start first, until this time.
    Start {
        session: String,
        until: f64,
        look: f64,
        /// It seems to have ended, and the daemon was asked whether that is so.
        doubted: bool,
    },
    Send(String),
}

impl Step {
    fn session(&self) -> Option<&str> {
        match self {
            Step::Create => None,
            Step::Start { session, .. } | Step::Send(session) => Some(session),
        }
    }
}

#[derive(Default)]
pub struct Chat {
    /// `None` until the daemon told them.
    pub agents: Option<Vec<AgentInfo>>,
    /// The agent the person picked last.
    pub chosen: Option<AgentKind>,
    /// The newest first.
    pub sessions: Vec<SessionInfo>,
    /// The session that is shown.
    pub open: Option<String>,
    logs: HashMap<String, Log>,
    /// The list of sessions is being read.
    listing: bool,
    creating: Option<Creating>,
    pub composer: Composer,
    pub queues: Queues,
    outgoing: Vec<Outgoing>,
    /// Sessions that got a message and did not say yet that they work on it.
    awaiting: HashSet<String>,
    /// Sessions whose next message could not be sent. It waits for a sign of
    /// life, instead of being tried again on every poll.
    stuck: HashSet<String>,
    /// Tool calls of this vault that wait for an answer.
    pub approvals: Vec<ApprovalInfo>,
    /// Those the person just answered.
    pub answering: HashSet<u64>,
    /// The last thing that went wrong, until the next action.
    pub error: Option<String>,
    /// The models and efforts of an agent, for the settings.
    pub options: Option<(AgentKind, AgentOptionsInfo)>,
    pub options_saved: bool,
    news: Vec<(String, SessionEvent)>,
    /// The feed was at its end when the person answered a question.
    at_end: bool,
    /// Go back to that end. Rune may let go of it when the question goes in the
    /// same frame in which the next words come.
    to_end: bool,
    /// The window's clock at the last poll.
    clock: f64,
}

impl Chat {
    pub fn new() -> Chat {
        Chat {
            composer: Composer::new(),
            ..Chat::default()
        }
    }

    /// The agent a new session starts with.
    pub fn agent(&self) -> Option<AgentKind> {
        let agents = self.agents.as_deref()?;
        Some(status::pick(agents, self.chosen)?.agent)
    }

    pub fn info(&self) -> Option<&SessionInfo> {
        self.info_of(self.open.as_deref()?)
    }

    fn info_of(&self, session: &str) -> Option<&SessionInfo> {
        self.sessions.iter().find(|s| s.id == session)
    }

    pub fn log(&self) -> Option<&Log> {
        self.logs.get(self.open.as_deref()?)
    }

    pub fn feed(&self) -> Option<&Feed> {
        Some(&self.log()?.feed)
    }

    /// The state of the session that is shown.
    pub fn state(&self) -> Option<SessionState> {
        self.state_of(self.open.as_deref()?)
    }

    fn state_of(&self, session: &str) -> Option<SessionState> {
        let listed = self.info_of(session).map(|s| s.state);
        // The end of a session may be missing in what it told itself.
        if listed.is_some_and(|state| !status::is_live(state)) {
            return listed;
        }
        let told = self.logs.get(session).and_then(|log| log.feed.state);
        told.or(listed)
    }

    pub fn is_working(&self) -> bool {
        self.state() == Some(SessionState::Working)
    }

    /// The agent that starts now.
    pub fn starting(&self) -> Option<AgentKind> {
        match &self.creating {
            Some(creating) => Some(creating.agent),
            None if self.state() == Some(SessionState::Starting) => Some(self.info()?.agent),
            None => None,
        }
    }

    pub fn is_creating(&self) -> bool {
        self.creating.is_some()
    }

    /// What was typed is being sent, and still in the field.
    pub fn is_sending(&self) -> bool {
        self.outgoing.iter().any(|o| !o.queued)
    }

    pub fn is_loading(&self) -> bool {
        self.listing || self.log().is_some_and(|log| log.loading)
    }

    /// The models and efforts the shown session offers now.
    pub fn choices(&self) -> &[AgentChoice] {
        let state = self.state();
        if !matches!(state, Some(SessionState::Idle | SessionState::Working)) {
            return &[];
        }
        match (self.feed().map(|f| &f.choices), self.info()) {
            (Some(Some(choices)), _) => choices,
            (_, Some(info)) => &info.choices,
            _ => &[],
        }
    }

    /// The messages that wait in the shown session.
    pub fn waiting(&self) -> &[Message] {
        self.open.as_deref().map_or(&[], |id| self.queues.of(id))
    }

    pub fn is_signed_out(&self, agent: AgentKind) -> bool {
        let mut agents = self.agents.iter().flatten();
        agents.any(|a| a.agent == agent && a.logged_in == Some(false))
    }

    /// The state for another vault. What was typed stays, but objects belong to
    /// their vault.
    fn forget_vault(&mut self) {
        let mut composer = std::mem::replace(&mut self.composer, Composer::new());
        composer.context.clear();
        *self = Chat {
            agents: self.agents.take(),
            chosen: self.chosen,
            composer,
            options: self.options.take(),
            clock: self.clock,
            ..Chat::default()
        };
    }

    fn is_busy(&self, session: &str) -> bool {
        let sending = self.outgoing.iter().any(|o| {
            o.step.session() == Some(session)
                || matches!(o.step, Step::Create) && self.open.is_none()
        });
        sending || self.awaiting.contains(session)
    }

    /// Something the daemon told. True when it is about the agent.
    pub fn hear(&mut self, vault: &str, event: &DaemonEvent) {
        match event {
            DaemonEvent::Session {
                vault: of,
                session,
                event,
            } if of == vault => {
                match &event.body {
                    SessionEventBody::ApprovalRequested { approval } => self.ask(approval),
                    SessionEventBody::ApprovalResolved { approval_id, .. } => {
                        self.answered(*approval_id);
                    }
                    _ => {}
                }
                self.news.push((session.clone(), event.clone()));
            }
            DaemonEvent::ApprovalRequested { approval } if approval.vault == vault => {
                self.ask(approval);
            }
            DaemonEvent::ApprovalResolved { approval, .. } => self.answered(*approval),
            _ => {}
        }
    }

    fn ask(&mut self, approval: &ApprovalInfo) {
        if !self.approvals.iter().any(|a| a.id == approval.id) {
            self.approvals.push(approval.clone());
        }
    }

    fn answered(&mut self, approval: u64) {
        self.approvals.retain(|a| a.id != approval);
        self.to_end |= self.answering.remove(&approval) && self.at_end;
    }

    fn facts(&self) -> AgentFacts {
        let working = self.sessions.iter();
        AgentFacts {
            working: working.filter(|s| s.state == SessionState::Working).count(),
            approvals: self.approvals.len(),
        }
    }
}

fn chat(s: &mut Shell) -> &mut Chat {
    s.get_mut::<Chat>()
}

/// Tell in the tab what went wrong.
fn failed(s: &mut Shell, error: impl std::fmt::Display) {
    chat(s).error = Some(error.to_string());
}

fn ask<T: DeserializeOwned>(b: &Backend, call: Call) -> Result<T, String> {
    b.daemon().call(call).map_err(words).and_then(read)
}

fn words(error: RpcError) -> String {
    error.message
}

fn read<T: DeserializeOwned>(answer: serde_json::Value) -> Result<T, String> {
    serde_json::from_value(answer).map_err(|e| format!("The daemon answered something else: {e}"))
}

// ── What is there ────────────────────────────────────────────────────────────

/// Look which agents there are and who is signed in.
pub fn load_agents(s: &mut Shell) {
    let work = |b: &Backend| ask::<Vec<AgentInfo>>(b, Call::AgentList {});
    s.spawn(Lane::Daemon, work, |s, agents, _| match agents {
        Ok(agents) => {
            let chat = chat(s);
            chat.agents = Some(agents);
            let out = chat.agent().is_some_and(|agent| chat.is_signed_out(agent));
            if !out {
                forget_sign_in_error(chat);
            }
        }
        Err(e) => failed(s, e),
    });
}

/// "OpenCode is not signed in" is over once it is.
fn forget_sign_in_error(chat: &mut Chat) {
    chat.error.take_if(|e| e.contains("is not signed in"));
}

/// Another vault is open: show its newest session that runs.
pub fn vault_opened(s: &mut Shell) {
    chat(s).forget_vault();
    catch_up(s);
}

/// Read everything that may have been missed while nobody told it.
pub fn catch_up(s: &mut Shell) {
    if !matches!(s.link(), LinkStatus::Connected { .. }) {
        return;
    }
    s.spawn_vault(
        Lane::Daemon,
        |b, vault| {
            let vault = Some(vault.id.clone());
            ask::<Vec<ApprovalInfo>>(b, Call::ApprovalList { vault })
        },
        |s, approvals, _| match approvals {
            Ok(approvals) => chat(s).approvals = approvals,
            Err(e) => failed(s, e),
        },
    );
    chat(s).listing = s.vault().is_some();
    load_sessions(s, |s| {
        let chat = chat(s);
        chat.listing = false;
        if chat.creating.is_some() {
            return;
        }
        let shown = chat.info().or(status::newest_live(&chat.sessions));
        match shown.map(|s| s.id.clone()) {
            Some(session) => show_session(s, session),
            None => chat.open = None,
        }
    });
}

fn load_sessions(s: &mut Shell, then: impl FnOnce(&mut Shell) + Send + 'static) {
    s.spawn_vault(
        Lane::Daemon,
        |b, vault| {
            let vault = Some(vault.id.clone());
            ask::<Vec<SessionInfo>>(b, Call::SessionList { vault })
        },
        |s, sessions, _| {
            match sessions {
                Ok(sessions) => chat(s).sessions = sessions,
                Err(e) => failed(s, e),
            }
            then(s);
        },
    );
}

/// Read the list of sessions again.
pub fn refresh_sessions(s: &mut Shell) {
    load_sessions(s, |_| {});
}

/// Show a session with everything it did.
pub fn show_session(s: &mut Shell, session: String) {
    chat(s).open = Some(session.clone());
    load_events(s, session);
}

/// Read the events of `session` after the last one without a gap before it.
fn load_events(s: &mut Shell, session: String) {
    let log = chat(s).logs.entry(session.clone()).or_default();
    if std::mem::replace(&mut log.loading, true) {
        return;
    }
    let from = if log.loaded {
        feed::last_contiguous(&log.events)
    } else {
        0
    };
    let of = session.clone();
    s.spawn_vault(
        Lane::Daemon,
        move |b, _| read_events(b, &of, from),
        move |s, events, _| {
            let Some(log) = chat(s).logs.get_mut(&session) else {
                return;
            };
            log.loading = false;
            match events {
                Ok(events) => {
                    log.loaded = true;
                    let news = !events.is_empty();
                    let gap = feed::merge_events(&mut log.events, events);
                    log.feed = Feed::of(&log.events);
                    if gap && news {
                        load_events(s, session);
                    }
                }
                Err(e) => failed(s, e),
            }
        },
    );
}

fn read_events(b: &Backend, session: &str, from: u64) -> Result<Vec<SessionEvent>, String> {
    let mut events: Vec<SessionEvent> = Vec::new();
    loop {
        let last = events.last().map_or(from, |e| e.seq);
        let call = Call::SessionEvents {
            session: session.to_owned(),
            after_seq: (last > 0).then_some(last),
            limit: PAGE,
        };
        let page: Vec<SessionEvent> = ask(b, call)?;
        let done = page.len() < PAGE;
        events.extend(page);
        if done {
            return Ok(events);
        }
    }
}

// ── Once per poll ────────────────────────────────────────────────────────────

/// Apply what the daemon told, and send what can go now. True when something
/// changed.
pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    chat(s).clock = clock;
    let news = std::mem::take(&mut chat(s).news);
    let mut changed = !news.is_empty();
    if changed {
        apply(s, news);
    }
    changed |= start_steps(s, tx);
    changed |= send_waiting(s);
    if std::mem::take(&mut chat(s).to_end) {
        tx.scroll_to_bottom(feed_view::scroller(chat(s)));
    }
    let facts = chat(s).facts();
    if s.facts().agent != facts {
        s.facts_mut().agent = facts;
        changed = true;
    }
    changed
}

fn apply(s: &mut Shell, news: Vec<(String, SessionEvent)>) {
    let mut by_session: HashMap<String, Vec<SessionEvent>> = HashMap::new();
    let mut list_is_old = false;
    let mut pages = Vec::new();
    let chat = chat(s);
    for (session, event) in news {
        let info = chat.sessions.iter_mut().find(|s| s.id == session);
        list_is_old |= info.is_none();
        match &event.body {
            SessionEventBody::State { state, .. } => {
                chat.awaiting.remove(&session);
                chat.stuck.remove(&session);
                // Whether it can be resumed is in the list.
                list_is_old |= !status::is_live(*state);
                if let Some(info) = info {
                    info.state = *state;
                    info.updated_at.clone_from(&event.at);
                }
            }
            body => {
                match body {
                    SessionEventBody::PageChanged { path, .. } => pages.push(path.clone()),
                    // The first one names the session.
                    SessionEventBody::UserMessage { .. } => list_is_old = true,
                    _ => {}
                }
                if let Some(info) = info {
                    info.updated_at.clone_from(&event.at);
                }
            }
        }
        by_session.entry(session).or_default().push(event);
    }
    let mut gaps = Vec::new();
    for (session, events) in by_session {
        // The others are read when somebody opens them.
        let Some(log) = chat.logs.get_mut(&session) else {
            continue;
        };
        if feed::merge_events(&mut log.events, events) || !log.loaded {
            gaps.push(session);
        }
        log.feed = Feed::of(&log.events);
    }
    for session in gaps {
        load_events(s, session);
    }
    if list_is_old {
        refresh_sessions(s);
    }
    if pages.iter().any(|page| s.objects().entry(page).is_none()) {
        s.reload_objects();
    }
}

// ── Sessions ─────────────────────────────────────────────────────────────────

/// Start a session with the picked agent, or with one that continues
/// `resume`. The live one shown before ends once the new one is there.
/// False when there is no agent to start.
pub fn new_session(s: &mut Shell, resume: Option<String>) -> bool {
    let chat = chat(s);
    chat.error = None;
    let Some(agent) = chat.agent().filter(|_| chat.creating.is_none()) else {
        return false;
    };
    chat.creating = Some(Creating {
        agent,
        previous: chat.open.take(),
    });
    s.spawn_vault(
        Lane::Free,
        move |b, vault| {
            let call = Call::SessionCreate {
                vault: vault.id.clone(),
                agent,
                resume_from: resume,
                ephemeral: false,
                text_only: false,
            };
            let answer = b.daemon().call_slow(call, CREATE_LIMIT);
            answer.map_err(words).and_then(read::<SessionInfo>)
        },
        created,
    );
    true
}

fn created(s: &mut Shell, info: Result<SessionInfo, String>, _: &mut Tx) {
    let chat = chat(s);
    let previous = chat.creating.take().and_then(|c| c.previous);
    match info {
        Ok(info) => {
            let session = info.id.clone();
            chat.sessions.retain(|s| s.id != session);
            chat.sessions.insert(0, info);
            let (until, look) = (chat.clock + START_LIMIT, chat.clock + START_LOOK);
            let mut goes_on = false;
            for outgoing in &mut chat.outgoing {
                if matches!(outgoing.step, Step::Create) {
                    goes_on = true;
                    outgoing.step = Step::Start {
                        session: session.clone(),
                        until,
                        look,
                        doubted: false,
                    };
                }
            }
            // A resumed session keeps its id: it must not end here.
            if let Some(previous) = previous.filter(|p| *p != session) {
                let live = chat.info_of(&previous).map(|s| s.state);
                if live.is_some_and(status::is_live) {
                    tell(s, Call::SessionEnd { session: previous });
                } else if goes_on {
                    chat.queues.hand_over(&previous, &session);
                }
            }
            show_session(s, session);
        }
        Err(e) => {
            if chat.open.is_none() {
                let previous = previous.filter(|id| chat.info_of(id).is_some());
                let live = || Some(status::newest_live(&chat.sessions)?.id.clone());
                chat.open = previous.or_else(live);
            }
            chat.error = Some(e);
            let unsent = chat
                .outgoing
                .extract_if(.., |o| matches!(o.step, Step::Create));
            for outgoing in unsent.collect::<Vec<_>>() {
                give_back(s, outgoing);
            }
        }
    }
}

/// Ask for something whose answer says only whether it worked.
fn tell(s: &mut Shell, call: Call) {
    s.spawn_vault(
        Lane::Daemon,
        |b, _| b.daemon().call(call).map_err(words),
        |s, answer, _| {
            if let Err(e) = answer {
                failed(s, e);
            }
        },
    );
}

/// The person picked an agent. Another one than the shown session has starts a
/// new session, unless nobody is signed in to it.
pub fn choose_agent(s: &mut Shell, agent: AgentKind) {
    let chat = chat(s);
    chat.chosen = Some(agent);
    let runs = chat
        .info()
        .is_some_and(|s| s.agent == agent && status::is_live(s.state));
    if chat.is_signed_out(agent) {
        forget_sign_in_error(chat);
    } else if !runs {
        new_session(s, None);
    }
}

pub fn delete_session(s: &mut Shell, session: String) {
    let of = session.clone();
    s.spawn_vault(
        Lane::Daemon,
        move |b, _| {
            let call = Call::SessionDelete { session: of };
            b.daemon().call(call).map_err(words)
        },
        move |s, answer, _| {
            if let Err(e) = answer {
                return failed(s, e);
            }
            let chat = chat(s);
            chat.sessions.retain(|s| s.id != session);
            chat.logs.remove(&session);
            chat.queues.take(&session);
            if chat.open.as_ref() == Some(&session) {
                chat.open = None;
                if let Some(next) = status::newest_live(&chat.sessions) {
                    let next = next.id.clone();
                    show_session(s, next);
                }
            }
        },
    );
}

// ── Messages ─────────────────────────────────────────────────────────────────

/// Send what is in the composer now, or let it wait for the end of the turn.
pub fn submit(s: &mut Shell) {
    let chat = chat(s);
    if chat.is_creating() || chat.is_sending() || chat.composer.is_blank() {
        return;
    }
    chat.error = None;
    let message = chat.composer.message();
    if let Some(session) = chat.open.clone() {
        chat.stuck.remove(&session);
        let waiting = chat.queues.of(&session).len();
        if chat.is_busy(&session) || queue::must_wait(chat.state(), waiting) {
            chat.composer.sent(&message);
            chat.queues.add(&session, message);
            return;
        }
    }
    send(s, message, false);
}

/// Send to the shown session. One that ended is continued by a new one.
fn send(s: &mut Shell, message: Message, queued: bool) {
    let chat = chat(s);
    let info = chat.info();
    if let Some(info) = info.filter(|s| status::is_live(s.state)) {
        let session = info.id.clone();
        return post(s, session, message, queued);
    }
    let resume = info.filter(|s| s.resumable).map(|s| s.id.clone());
    let back = Outgoing {
        message,
        queued,
        step: Step::Create,
    };
    if new_session(s, resume) {
        self::chat(s).outgoing.push(back);
    } else {
        give_back(s, back);
    }
}

fn post(s: &mut Shell, session: String, message: Message, queued: bool) {
    let object = open_object(s);
    let view = open_view_id(s);
    let chat = chat(s);
    chat.awaiting.insert(session.clone());
    let id = message.id;
    chat.outgoing.push(Outgoing {
        message: message.clone(),
        queued,
        step: Step::Send(session.clone()),
    });
    s.spawn_vault(
        Lane::Daemon,
        move |b, vault| {
            let call = Call::SessionSend {
                session,
                text: message.text,
                context: message.context,
                open: Some(OpenState {
                    object,
                    view: open_view(vault, view.as_deref()),
                }),
                attachments: message.files.iter().map(|f| f.to_message()).collect(),
            };
            b.daemon().call(call).map_err(words)
        },
        move |s, answer, _| {
            let chat = self::chat(s);
            let mut sent = chat.outgoing.extract_if(.., |o| o.message.id == id);
            let Some(outgoing) = sent.next() else {
                return;
            };
            drop(sent);
            match answer {
                Ok(_) if !outgoing.queued => chat.composer.sent(&outgoing.message),
                Ok(_) => {}
                Err(e) => {
                    chat.error = Some(e);
                    give_back(s, outgoing);
                }
            }
        },
    );
}

/// A message could not be sent. One from the composer is still there.
fn give_back(s: &mut Shell, outgoing: Outgoing) {
    let chat = chat(s);
    let session = outgoing.step.session().map(str::to_owned);
    if let Some(session) = &session {
        chat.awaiting.remove(session);
    }
    let Some(session) = session.or(chat.open.clone()).filter(|_| outgoing.queued) else {
        return;
    };
    chat.queues.put_back(&session, outgoing.message);
    chat.stuck.insert(session);
}

/// Send the messages whose agent is ready by now.
fn start_steps(s: &mut Shell, tx: &mut Tx) -> bool {
    let chat = chat(s);
    let now = chat.clock;
    let mut changed = false;
    let mut look_again = false;
    for mut outgoing in std::mem::take(&mut chat.outgoing) {
        let Step::Start {
            session,
            until,
            look,
            doubted,
        } = &mut outgoing.step
        else {
            self::chat(s).outgoing.push(outgoing);
            continue;
        };
        let chat = self::chat(s);
        let error = match chat.state_of(session) {
            Some(SessionState::Starting) if now < *until => {
                if now >= *look {
                    *look = now + START_LOOK;
                    look_again = true;
                }
                tx.wake_at(look.min(*until));
                chat.outgoing.push(outgoing);
                continue;
            }
            // Older news may come late: that a session ended, which is resumed
            // by now. So the daemon is asked before the message comes back.
            Some(SessionState::Ended) | None if !*doubted || now < *look => {
                if !std::mem::replace(doubted, true) {
                    *look = now + START_LOOK;
                    look_again = true;
                }
                tx.wake_at(*look);
                chat.outgoing.push(outgoing);
                continue;
            }
            Some(SessionState::Idle | SessionState::Working) => {
                let session = session.clone();
                post(s, session, outgoing.message, outgoing.queued);
                changed = true;
                continue;
            }
            Some(SessionState::Starting) => "the agent did not start in time",
            Some(SessionState::Failed) => "the agent failed to start",
            Some(SessionState::Ended) | None => "the session ended",
        };
        chat.error.get_or_insert_with(|| error.to_owned());
        give_back(s, outgoing);
        changed = true;
    }
    if look_again {
        refresh_sessions(s);
    }
    changed
}

/// Send the next message of every session whose agent has nothing to do.
fn send_waiting(s: &mut Shell) -> bool {
    let chat = chat(s);
    let sessions: Vec<_> = chat.queues.sessions().cloned().collect();
    let mut changed = false;
    for session in sessions {
        let chat = self::chat(s);
        if chat.is_busy(&session) || chat.stuck.contains(&session) || chat.is_creating() {
            continue;
        }
        let shown = chat.open.as_ref() == Some(&session);
        let over = !chat.state_of(&session).is_some_and(status::is_live);
        if chat.state_of(&session) == Some(SessionState::Idle) {
            if let Some(message) = chat.queues.next(&session) {
                post(s, session, message, true);
                changed = true;
            }
        } else if shown
            && over
            && let Some(message) = chat.queues.next(&session)
        {
            send(s, message, true);
            changed = true;
        }
    }
    changed
}

/// Stop the turn. What waited behind it comes back into the composer.
pub fn cancel(s: &mut Shell) {
    let chat = chat(s);
    let Some(session) = chat.open.clone() else {
        return;
    };
    let waited = chat.queues.take(&session);
    chat.composer.take_back(waited);
    tell(s, Call::SessionCancel { session });
}

/// The object in the main area, which every message names.
fn open_object(s: &Shell) -> Option<OpenRef> {
    let entry = s.objects().entry(s.target().uuid()?)?;
    Some(OpenRef {
        uuid: entry.uuid.clone(),
        title: entry.title.clone(),
        object_type: entry.object_type.as_str().to_owned(),
        temporary: s.objects().is_temporary(&entry.uuid),
    })
}

fn open_view_id(s: &Shell) -> Option<String> {
    let vault = s.vault()?;
    s.settings().active_views.get(&vault.id).cloned()
}

/// The view in the sidebar: the chosen one, else the default one.
fn open_view(vault: &VaultSession, chosen: Option<&str>) -> Option<OpenRef> {
    let views = cerbo_core::view::view_list(&vault.ctx()).ok()?;
    let view = views.into_iter().find(|v| match chosen {
        Some(chosen) => v.uuid == chosen,
        None => v.default,
    })?;
    Some(OpenRef {
        uuid: view.uuid,
        title: view.title,
        object_type: "View".to_owned(),
        temporary: false,
    })
}

// ── Approvals, models ────────────────────────────────────────────────────────

pub fn answer(s: &mut Shell, approval: u64, approve: bool) {
    let at_end = !ui::panel(s).away;
    let chat = chat(s);
    chat.at_end = at_end;
    chat.error = None;
    chat.answering.insert(approval);
    s.spawn_vault(
        Lane::Daemon,
        move |b, _| {
            let call = Call::ApprovalAnswer { approval, approve };
            b.daemon().call(call).map_err(words)
        },
        move |s, answer, _| {
            if let Err(e) = answer {
                self::chat(s).answering.remove(&approval);
                failed(s, e);
            }
        },
    );
}

/// Change the model or the effort of the shown session. New sessions of the
/// agent start with it too.
pub fn set_choice(s: &mut Shell, kind: AgentChoiceKind, value: String) {
    let chat = chat(s);
    chat.error = None;
    let option = choices::of_kind(chat.choices(), kind).map(|c| c.id.clone());
    let (Some(option), Some(info)) = (option, chat.info()) else {
        return;
    };
    let (session, agent) = (info.id.clone(), info.agent);
    s.spawn_vault(
        Lane::Daemon,
        move |b, _| {
            let call = Call::SessionOptionSet {
                session,
                option,
                value: value.clone(),
            };
            b.daemon().call(call).map_err(words)?;
            save_default(b, agent, kind, &value)
        },
        move |s, info, _| match info {
            Ok(info) => self::chat(s).options = Some((agent, info)),
            Err(e) => failed(s, e),
        },
    );
}

/// The daemon stores both defaults at once, so read the other one first.
fn save_default(
    b: &Backend,
    agent: AgentKind,
    kind: AgentChoiceKind,
    value: &str,
) -> Result<AgentOptionsInfo, String> {
    let info: AgentOptionsInfo = ask(b, Call::AgentOptions { agent })?;
    let defaults = choices::with(info.defaults, kind, value);
    let call = Call::AgentDefaultsSet {
        agent,
        model: defaults.model,
        effort: defaults.effort,
    };
    ask(b, call)
}

/// Read the models and efforts of the picked agent for the settings.
pub fn load_options(s: &mut Shell) {
    let chat = chat(s);
    chat.options_saved = false;
    let Some(agent) = chat.agent() else {
        return;
    };
    if chat.options.as_ref().is_some_and(|(of, _)| *of != agent) {
        chat.options = None;
    }
    s.spawn(
        Lane::Daemon,
        move |b| ask::<AgentOptionsInfo>(b, Call::AgentOptions { agent }),
        move |s, info, _| match info {
            Ok(info) => self::chat(s).options = Some((agent, info)),
            Err(e) => failed(s, e),
        },
    );
}

/// The person chose what new sessions start with.
pub fn set_default(s: &mut Shell, agent: AgentKind, kind: AgentChoiceKind, value: String) {
    chat(s).options_saved = false;
    s.spawn(
        Lane::Daemon,
        move |b| save_default(b, agent, kind, &value),
        move |s, info, _| match info {
            Ok(info) => {
                let chat = self::chat(s);
                chat.options = Some((agent, info));
                chat.options_saved = true;
            }
            Err(e) => failed(s, e),
        },
    );
}
