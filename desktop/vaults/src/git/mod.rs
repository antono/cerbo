//! Git of the open vault: its status, commits, sync, conflicts and history.
//!
//! [`Git`] holds what the parts share; each part is a module that builds its
//! widgets and keeps them up to date. `status`, `message`, `words`, `places`
//! and `history` are plain functions over what the daemon answers.

pub(crate) mod ask;
mod commit;
mod conflict_diff;
mod conflicts;
mod credentials;
mod diff;
mod exit;
mod history;
mod history_tab;
pub(crate) mod identity;
mod indicator;
mod message;
mod places;
mod status;
mod sync;
mod vault_history;
mod versions;
mod words;

use cerbo_core::object::ObjectType;
use cerbo_core::rpc::Event;
use cerbo_services::{AppEvent, daemon::GitStatus};
use cerbo_ui::{AppMsg, Area, AreaCx, Change, GitState, HeaderItems, MainView, News, Panel, Slot, Subscription};
use gtk::prelude::*;
use gtk::{glib, glib::clone};
use relm4::tokio::sync::oneshot;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// How often the status is read again without a reason.
const TICK: Duration = Duration::from_secs(15);
/// How long after a save or a changed list it is read.
const SETTLE: Duration = Duration::from_millis(400);
/// Several downloaded attachments are one reading of the lists.
const DOWNLOADS: Duration = Duration::from_millis(150);

/// The git part of the vaults area. All clones are the same.
#[derive(Clone)]
pub(crate) struct Git(Rc<Inner>);

struct Inner {
    cx: AreaCx,
    refresh: Refresh,
    sync: sync::Sync,
    conflicts: conflicts::Conflicts,
    parts: RefCell<Vec<(Slot, gtk::Widget, HeaderItems)>>,
    settling: Cell<bool>,
    downloads: Cell<bool>,
    /// The vault of the notice about the last quit.
    exit_told: RefCell<Option<String>>,
    _news: RefCell<Option<Subscription>>,
}

/// One reading of the status runs; at most one more waits.
#[derive(Default)]
struct Refresh {
    running: Cell<bool>,
    again: Cell<bool>,
    waiting: RefCell<Vec<oneshot::Sender<()>>>,
}

pub(crate) fn launch(cx: &AreaCx) -> Git {
    let git = Git(Rc::new(Inner {
        cx: cx.clone(),
        refresh: Refresh::default(),
        sync: sync::Sync::default(),
        conflicts: conflicts::Conflicts::default(),
        parts: RefCell::default(),
        settling: Cell::new(false),
        downloads: Cell::new(false),
        exit_told: RefCell::default(),
        _news: RefCell::default(),
    }));
    let (history, close_history) = vault_history::build(&git);
    let (diff, close_diff) = diff::build(&git);
    git.0.parts.replace(vec![
        (Slot::SidebarFooter, indicator::build(&git), HeaderItems::new()),
        (Slot::Main(MainView::History), history, HeaderItems::new().start(&close_history)),
        (Slot::Main(MainView::Diff), diff, HeaderItems::new().start(&close_diff)),
        (Slot::Panel(Panel::History), history_tab::build(&git), HeaderItems::new()),
    ]);
    exit::hook(&git);
    let weak = git.downgrade();
    let news = cx.events.subscribe(move |news| {
        if let Some(git) = weak.upgrade() {
            git.hear(news);
        }
    });
    git.0._news.replace(Some(news));
    let me = git.clone();
    cx.window.connect_is_active_notify(move |window| {
        if window.is_active() {
            me.refresh();
            me.withdraw_notifications();
        }
    });
    let me = git.clone();
    glib::timeout_add_local(TICK, move || {
        me.refresh();
        glib::ControlFlow::Continue
    });
    // Only now is there somebody to show what the daemon announces.
    cx.ask_always(
        |s| s.watch_remote_changes(),
        |r| {
            if let Err(e) = r {
                eprintln!("Error: cannot watch for remote changes: {e}");
            }
        },
    );
    git
}

/// For what outlives neither the window nor [`Git`], without keeping it alive.
#[derive(Clone)]
struct WeakGit(std::rc::Weak<Inner>);

impl WeakGit {
    fn upgrade(&self) -> Option<Git> {
        self.0.upgrade().map(Git)
    }
}

impl Git {
    fn downgrade(&self) -> WeakGit {
        WeakGit(Rc::downgrade(&self.0))
    }

    /// Put the git parts of the window into the area; call it once.
    pub(crate) fn parts(&self, area: Area) -> Area {
        self.0
            .parts
            .take()
            .into_iter()
            .fold(area, |area, (slot, widget, header)| area.part_with(slot, &widget, header))
            .keep(self.clone())
    }

    /// Do what is asked for, or give it back when it is not about git.
    pub(crate) fn handle(&self, msg: AppMsg) -> Option<AppMsg> {
        match msg {
            AppMsg::ToggleCommit => commit::toggle(self),
            AppMsg::SyncVault => {
                if let Some(vault) = self.vault() {
                    self.sync(vault);
                }
            }
            AppMsg::ShowRemoteChanges { vault } => self.show_remote_changes(vault),
            AppMsg::ShowConflicts => {
                if let Some(vault) = self.vault() {
                    self.show_conflicts(vault);
                }
            }
            AppMsg::ToggleGitCredentials => credentials::toggle(self.cx()),
            AppMsg::ToggleGitIdentity => identity::toggle(self.cx()),
            AppMsg::RefreshGitStatus => self.refresh(),
            other => return Some(other),
        }
        None
    }

    fn cx(&self) -> &AreaCx {
        &self.0.cx
    }

    /// The open vault's id.
    fn vault(&self) -> Option<String> {
        self.cx().state.read().vault.clone()
    }

    fn is_open(&self, vault: &str) -> bool {
        self.cx().state.read().vault.as_deref() == Some(vault)
    }

    /// The last known status of the open vault.
    fn status(&self) -> Option<GitStatus> {
        match &self.cx().state.read().git {
            GitState::Known(status) => Some(status.clone()),
            _ => None,
        }
    }

    fn hear(&self, news: &News) {
        match news {
            News::State(Change::Vault) => {
                self.refresh();
                self.look_for_stopped_sync();
                self.show_all_notices();
                exit::follow(self);
                exit::tell_last(self);
            }
            News::State(Change::Git) => exit::follow(self),
            News::State(Change::Vaults) => self.show_all_notices(),
            News::State(Change::Lists) => self.refresh_soon(),
            News::State(Change::Unsaved) if !self.cx().state.read().unsaved => self.refresh_soon(),
            News::Service(AppEvent::FromDaemon(event)) => self.hear_daemon(event),
            _ => {}
        }
    }

    fn hear_daemon(&self, event: &Event) {
        match event {
            Event::RemoteAhead { vault, branch, head, count, subjects } => {
                let ahead = words::RemoteAhead {
                    branch: branch.clone(),
                    head: head.clone(),
                    count: *count,
                    subjects: subjects.clone(),
                };
                self.remote_ahead(vault, ahead);
            }
            Event::SyncConflict { vault, conflicts, .. } => self.stopped_elsewhere(vault, conflicts.len()),
            Event::PageChanged { vault, page, .. } if self.is_open(vault) => {
                self.refresh_soon();
                if self.cx().state.read().object(page).is_some_and(|o| o.object_type == ObjectType::Attachment) {
                    self.attachment_changed();
                }
            }
            _ => {}
        }
    }

    /// A sync of an agent or the CLI may have downloaded an attachment that is
    /// shown as missing.
    fn attachment_changed(&self) {
        if self.0.downloads.replace(true) {
            return;
        }
        let me = self.clone();
        glib::timeout_add_local_once(DOWNLOADS, move || {
            me.0.downloads.set(false);
            me.cx().send(AppMsg::ReloadLists);
            me.cx().send(AppMsg::RefreshAttachments);
        });
    }

    fn refresh_soon(&self) {
        if self.0.settling.replace(true) {
            return;
        }
        let me = self.clone();
        glib::timeout_add_local_once(SETTLE, move || {
            me.0.settling.set(false);
            me.refresh();
        });
    }

    /// Read the open vault's status again.
    pub(crate) fn refresh(&self) {
        let refresh = &self.0.refresh;
        if refresh.running.replace(true) {
            refresh.again.set(true);
            return;
        }
        relm4::spawn_local(clone!(
            #[strong(rename_to = me)]
            self,
            async move {
                loop {
                    me.0.refresh.again.set(false);
                    let waiting = me.0.refresh.waiting.take();
                    me.read_status().await;
                    for w in waiting {
                        let _ = w.send(());
                    }
                    if !me.0.refresh.again.get() {
                        break;
                    }
                }
                me.0.refresh.running.set(false);
            }
        ));
    }

    /// [`Self::refresh`], and wait until the answer is in the state.
    async fn refreshed(&self) {
        let (tx, rx) = oneshot::channel();
        self.0.refresh.waiting.borrow_mut().push(tx);
        self.refresh();
        let _ = rx.await;
    }

    async fn read_status(&self) {
        let Some(vault) = self.vault() else { return };
        let stamp = self.cx().epoch.stamp();
        let answer = self.cx().wait(move |s| s.git_status(&vault)).await;
        if !self.cx().epoch.is_current(stamp) {
            return;
        }
        let git = match answer {
            Ok(None) => GitState::None,
            Ok(Some(status)) => GitState::Known(status),
            // What was read before is closer to the truth than nothing.
            Err(_) if self.status().is_some() => return,
            Err(e) => GitState::Failed(e.message),
        };
        self.cx().state.update(Change::Git, |s| s.git = git);
    }

    /// Read the open vault's lists again after git changed files.
    fn files_changed(&self, vault: &str) {
        if self.is_open(vault) {
            self.cx().send(AppMsg::ReloadLists);
            self.cx().send(AppMsg::RefreshAttachments);
        }
    }
}
