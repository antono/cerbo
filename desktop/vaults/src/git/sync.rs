//! Sync, and the notice each vault gets about its remote.

use super::ask::{Purpose, with_answers};
use super::words::{RemoteAhead, failure, is_uncommitted, stopped, sync_done};
use super::{Git, identity};
use cerbo_services::ServiceResult;
use cerbo_services::daemon::SyncReport;
use cerbo_ui::widgets::{Notice, NoticeKind};
use cerbo_ui::{AppMsg, LeaveReason, Notification, Toast};
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// How many subjects a notice lists.
const SUBJECTS: usize = 5;

/// How long "Already up to date." stays. What has more to say stays until the
/// person closes it.
const SUCCESS: Duration = Duration::from_secs(20);

/// What the last step did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Outcome {
    Done(Vec<String>),
    /// Stopped on so many conflicts.
    Conflicts(usize),
    /// Refused: another vault has changes nobody committed.
    Uncommitted,
    Failed(String),
}

/// By vault id.
#[derive(Default)]
pub(super) struct Sync {
    remote: RefCell<BTreeMap<String, RemoteAhead>>,
    /// The remote heads that were announced: not again after Later.
    seen: RefCell<BTreeMap<String, String>>,
    outcome: RefCell<BTreeMap<String, Outcome>>,
    /// The vault a sync runs for; one at a time.
    running: RefCell<Option<String>>,
}

impl Sync {
    /// Take note of new remote commits; `false` when they are known already.
    fn learn(&self, vault: &str, ahead: RemoteAhead) -> bool {
        let known = self.seen.borrow_mut().insert(vault.into(), ahead.head.clone());
        if known.as_ref() == Some(&ahead.head) {
            return false;
        }
        self.remote.borrow_mut().insert(vault.into(), ahead);
        self.outcome.borrow_mut().remove(vault);
        true
    }
}

fn notice_id(vault: &str) -> String {
    format!("remote-{vault}")
}

impl Git {
    pub(super) fn is_syncing(&self) -> bool {
        self.0.sync.running.borrow().is_some()
    }

    fn vault_name(&self, vault: &str) -> String {
        let state = self.cx().state.read();
        state.vaults.iter().find(|v| v.id == vault).map_or_else(|| "Cerbo".into(), |v| v.name.clone())
    }

    /// The daemon found commits on the remote.
    pub(super) fn remote_ahead(&self, vault: &str, ahead: RemoteAhead) {
        if !self.0.sync.learn(vault, ahead) {
            return;
        }
        self.show_notice(vault);
        self.refresh();
        // Somebody who looks at the window has the notice.
        if self.cx().window.is_active() {
            return self.withdraw_notification(vault);
        }
        let news = self.0.sync.remote.borrow().get(vault).map(|a| a.notification(&self.vault_name(vault)));
        if let Some((title, body)) = news {
            let clicked = Box::new(AppMsg::ShowRemoteChanges { vault: vault.into() });
            self.cx().send(AppMsg::Notify(Notification { id: notice_id(vault), title, body, clicked }));
        }
    }

    pub(super) fn show_remote_changes(&self, vault: String) {
        self.cx().send(AppMsg::RaiseWindow);
        self.show_notice(&vault);
    }

    /// A sync of an agent or the CLI stopped.
    pub(super) fn stopped_elsewhere(&self, vault: &str, count: usize) {
        self.set_outcome(vault, Some(Outcome::Conflicts(count)));
        self.reload_conflicts(vault);
        self.refresh();
    }

    /// An agent or the CLI finished the stopped sync, or gave it up.
    pub(super) fn no_longer_stopped(&self, vault: &str) {
        let told = matches!(self.0.sync.outcome.borrow().get(vault), Some(Outcome::Conflicts(_)));
        if told {
            self.forget_remote(vault);
            self.set_outcome(vault, None);
            self.files_changed(vault);
            self.refresh();
        }
    }

    /// The list of conflicts was read again; the notice names how many are left.
    pub(super) fn conflicts_left(&self, vault: &str, count: usize) {
        let told = match self.0.sync.outcome.borrow().get(vault) {
            Some(Outcome::Conflicts(told)) => Some(*told),
            _ => None,
        };
        if told.is_some_and(|told| told != count) {
            self.set_outcome(vault, Some(Outcome::Conflicts(count)));
        }
    }

    /// Say that a sync worked; a plain success goes by itself.
    fn tell_done(&self, vault: &str, lines: Vec<String>) {
        let plain = matches!(&lines[..], [only] if only.chars().count() <= 60);
        let done = Outcome::Done(lines);
        self.set_outcome(vault, Some(done.clone()));
        if !plain {
            return;
        }
        let (weak, vault) = (self.downgrade(), vault.to_owned());
        glib::timeout_add_local_once(SUCCESS, move || {
            let Some(me) = weak.upgrade() else { return };
            let still = me.0.sync.outcome.borrow().get(&vault) == Some(&done);
            if still {
                me.set_outcome(&vault, None);
            }
        });
    }

    /// A sync may have stopped before the vault was opened, or before the app
    /// was started.
    pub(super) fn look_for_stopped_sync(&self) {
        let Some(vault) = self.vault() else { return };
        let (me, id) = (self.clone(), vault.clone());
        self.cx().ask(
            move |s| s.git_conflicts(&vault),
            move |answer| {
                // Without an answer there is nothing to show.
                if let Ok(Some(list)) = answer
                    && !me.is_syncing()
                {
                    me.set_outcome(&id, Some(Outcome::Conflicts(list.conflicts.len())));
                }
            },
        );
    }

    pub(super) fn set_outcome(&self, vault: &str, outcome: Option<Outcome>) {
        match outcome {
            Some(outcome) => self.0.sync.outcome.borrow_mut().insert(vault.into(), outcome),
            None => self.0.sync.outcome.borrow_mut().remove(vault),
        };
        self.show_notice(vault);
    }

    fn withdraw_notification(&self, vault: &str) {
        self.cx().send(AppMsg::WithdrawNotification { id: notice_id(vault) });
    }

    pub(super) fn withdraw_notifications(&self) {
        let vaults: Vec<String> = self.0.sync.remote.borrow().keys().cloned().collect();
        vaults.iter().for_each(|v| self.withdraw_notification(v));
    }

    fn forget_remote(&self, vault: &str) {
        if self.0.sync.remote.borrow_mut().remove(vault).is_some() {
            self.withdraw_notification(vault);
        }
    }

    /// Later: the same commits are not announced again.
    pub(super) fn dismiss_notice(&self, vault: &str) {
        self.forget_remote(vault);
        self.set_outcome(vault, None);
    }

    pub(super) fn show_all_notices(&self) {
        let sync = &self.0.sync;
        let vaults: BTreeSet<String> =
            sync.remote.borrow().keys().chain(sync.outcome.borrow().keys()).cloned().collect();
        vaults.iter().for_each(|v| self.show_notice(v));
    }

    fn show_notice(&self, vault: &str) {
        let notices = &self.cx().notices;
        match self.notice(vault) {
            Some(notice) => notices.show(notice),
            None => notices.remove(&notice_id(vault)),
        }
    }

    fn notice(&self, vault: &str) -> Option<Notice> {
        let sync = &self.0.sync;
        let open = self.is_open(vault);
        let titled = |text: String| {
            let text = if open { text } else { format!("{}: {text}", self.vault_name(vault)) };
            Notice::new(notice_id(vault), text)
        };
        if sync.running.borrow().as_deref() == Some(vault) {
            return Some(titled("Syncing…".into()).busy());
        }
        let run = |act: fn(&Git, String)| {
            let (me, vault) = (self.downgrade(), vault.to_owned());
            move || {
                if let Some(me) = me.upgrade() {
                    act(&me, vault.clone());
                }
            }
        };
        let (remote, outcome) = (sync.remote.borrow(), sync.outcome.borrow());
        let notice = match (outcome.get(vault), remote.get(vault)) {
            (None, None) => return None,
            (None, Some(ahead)) => {
                let notice = ahead.lines(SUBJECTS).into_iter().fold(titled(ahead.title()), Notice::line);
                notice.button("remote-sync", "Sync", run(Git::sync)).button(
                    "remote-later",
                    "Later",
                    run(|me, v| me.dismiss_notice(&v)),
                )
            }
            (Some(Outcome::Done(lines)), _) => {
                let mut lines = lines.iter().cloned();
                let title = lines.next().unwrap_or_default();
                lines.fold(titled(title).kind(NoticeKind::Success), Notice::line)
            }
            (Some(Outcome::Conflicts(count)), _) => titled(stopped(*count)).kind(NoticeKind::Warning).button(
                "sync-resolve",
                if *count == 0 { "Finish Sync" } else { "Resolve Conflicts" },
                run(Git::show_conflicts),
            ),
            (Some(Outcome::Uncommitted), _) => {
                let notice = titled("Sync needs a commit first".into())
                    .kind(NoticeKind::Warning)
                    .line("The vault has changes that are not committed. Nothing was fetched or merged.");
                // The dialog is about the open vault.
                if open {
                    notice.button("sync-commit-first", "Commit First…", run(|me, v| me.commit_and_sync(&v)))
                } else {
                    notice.line("Open the vault to commit them.")
                }
            }
            (Some(Outcome::Failed(why)), _) => titled("Sync failed".into())
                .kind(NoticeKind::Error)
                .line(failure(why))
                .button("sync-again", "Try Again", run(Git::sync)),
        };
        Some(notice.on_dismiss(run(|me, v| me.dismiss_notice(&v))))
    }

    /// Fetch, merge and push. Asks what has to be asked; the notice says how it
    /// went.
    pub(super) fn sync(&self, vault: String) {
        let me = self.clone();
        relm4::spawn_local(async move { me.run_sync(vault).await });
    }

    async fn run_sync(&self, vault: String) {
        if self.is_syncing() {
            return;
        }
        if self.is_open(&vault) {
            // What is typed but not saved yet would be merged over.
            if let Err(e) = self.cx().leave.run(LeaveReason::OpenOther).await {
                return self.set_outcome(&vault, Some(Outcome::Failed(e)));
            }
            self.refreshed().await;
        }
        if self.has_changes(&vault) {
            return self.commit_and_sync(&vault);
        }
        // A merge commit needs an author.
        if !identity::ensure(self.cx(), "sync", "Sync").await {
            return;
        }
        match self.call_sync(&vault).await {
            None => {}
            Some(Ok(report)) => self.synced(&vault, report),
            Some(Err(e)) if is_uncommitted(&e.message) => {
                if self.is_open(&vault) {
                    self.refreshed().await;
                    self.commit_and_sync(&vault);
                } else {
                    self.set_outcome(&vault, Some(Outcome::Uncommitted));
                }
            }
            Some(Err(e)) => self.set_outcome(&vault, Some(Outcome::Failed(e.message))),
        }
        self.refresh();
    }

    /// `None` when another sync runs.
    pub(super) async fn call_sync(&self, vault: &str) -> Option<ServiceResult<SyncReport>> {
        if self.is_syncing() {
            return None;
        }
        self.0.sync.running.replace(Some(vault.into()));
        self.set_outcome(vault, None);
        let cx = self.cx();
        let answer = with_answers(
            cx,
            Purpose::Sync,
            async || {
                let path = cx.state.read().vaults.iter().find(|v| v.id == vault).map(|v| v.path.clone())?;
                cx.wait(move |_| Ok(cerbo_core::git::remote_url(&path).ok().flatten())).await.ok().flatten()
            },
            async |answer| {
                let vault = vault.to_owned();
                cx.wait(move |s| s.git_sync(&vault, answer)).await
            },
        )
        .await;
        self.0.sync.running.replace(None);
        self.show_notice(vault);
        Some(answer)
    }

    pub(super) fn synced(&self, vault: &str, report: SyncReport) {
        self.files_changed(vault);
        self.forget_remote(vault);
        if let SyncReport::Conflicts { conflicts, notes, .. } = &report {
            notes.iter().for_each(|note| self.cx().toast(Toast::new(note).stays()));
            self.set_outcome(vault, Some(Outcome::Conflicts(conflicts.len())));
            return self.show_conflicts(vault.into());
        }
        let mut lines: Vec<String> = sync_done(&report).into_iter().collect();
        if let SyncReport::Merged { notes, .. } = report {
            lines.extend(notes);
        }
        self.tell_done(vault, lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_head_is_announced_once() {
        let sync = Sync::default();
        let ahead = |head: &str| RemoteAhead {
            branch: "main".into(),
            head: head.into(),
            count: 3,
            subjects: vec!["Edit Berlin trip".into()],
        };
        assert!(sync.learn("v", ahead("h1")));
        assert!(!sync.learn("v", ahead("h1")));
        // After Later the same head stays quiet, and a new one does not.
        sync.remote.borrow_mut().clear();
        assert!(!sync.learn("v", ahead("h1")));
        assert!(sync.remote.borrow().is_empty());
        sync.outcome.borrow_mut().insert("v".into(), Outcome::Conflicts(1));
        assert!(sync.learn("v", ahead("h2")));
        assert!(sync.outcome.borrow().is_empty(), "new commits take the place of an old result");
        assert!(sync.learn("w", ahead("h2")), "each vault has its own");
    }
}
