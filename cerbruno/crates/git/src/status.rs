//! What git says about the open vault, read again whenever it may have
//! changed, and the button that shows it.

use cerbo_core::git;
use cerbo_core::rpc::Call;
use cerbruno_shell::{Colors, Event, GitFacts, Lane, Shell, Width, icons, widgets};
use rune::{Cx, El, Tx, icon, row, text};
use rune_kit::KitCx;
use serde_json::Value;

use crate::changed::Changes;
use crate::{commit, json, sync, ui, words};

/// Between two looks when nothing else asks for one, in seconds.
const EVERY: f64 = 15.0;
/// After a change, so that several close together need one look.
const SETTLE: f64 = 0.4;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitStatus {
    /// `None` when no branch is checked out.
    pub branch: Option<String>,
    pub changes: Changes,
    pub has_remote: bool,
    /// `None` when the branch is not on the remote yet.
    pub ahead: Option<usize>,
    pub behind: Option<usize>,
    pub last_fetch: Option<String>,
    pub head: Option<String>,
}

type Then = Box<dyn FnOnce(&mut Shell, &mut Tx)>;

#[derive(Default)]
pub struct Status {
    /// Whether the open vault is in git; `None` until somebody looked.
    backed: Option<bool>,
    known: Option<GitStatus>,
    /// Something changed after `known` was read.
    old: bool,
    /// It was old when the look that runs now began, so it still is.
    unsure: bool,
    /// The last look got no answer, so `known` is from an earlier one.
    failed: bool,
    reading: bool,
    /// Read once more when the look that runs is done.
    again: bool,
    /// Waits for a look that starts after it was added.
    then: Vec<Then>,
    /// When to look next, on the window's clock.
    due: f64,
}

/// `None` until it is read, and for a vault that is not in git.
pub fn known(s: &Shell) -> Option<&GitStatus> {
    s.get::<Status>().known.as_ref()
}

pub fn is_backed(s: &Shell) -> bool {
    s.get::<Status>().backed == Some(true)
}

pub fn is_not_in_git(s: &Shell) -> bool {
    s.get::<Status>().backed == Some(false)
}

/// Whether the last look was answered: only then can [`known`] say that
/// something has no changes.
pub fn is_sure(s: &Shell) -> bool {
    let status = s.get::<Status>();
    status.known.is_some() && !status.failed
}

/// Whether quitting has something to commit, or may have.
pub fn is_dirty(s: &Shell) -> bool {
    let status = s.get::<Status>();
    let may_have = status.old || status.unsure || status.failed || s.is_saving();
    let changed = |known: &GitStatus| !known.changes.is_empty() || may_have;
    status.known.as_ref().is_some_and(changed)
}

enum Look {
    NotInGit,
    Known(Box<GitStatus>),
    /// The last answer stays, with its older time of the last fetch.
    Failed,
}

pub fn refresh(s: &mut Shell) {
    let status = s.get_mut::<Status>();
    if status.reading {
        status.again = true;
        return;
    }
    status.reading = true;
    status.unsure = std::mem::take(&mut status.old);
    s.spawn_vault(
        Lane::Daemon,
        |b, vault| {
            if !git::is_git_backed(&vault.root) {
                return Look::NotInGit;
            }
            let vault = vault.id.clone();
            match b.daemon().call(Call::GitStatus { vault }) {
                Ok(Value::Null) => Look::NotInGit,
                Ok(v) => Look::Known(Box::new(GitStatus::read(&v))),
                Err(_) => Look::Failed,
            }
        },
        looked,
    );
}

/// Run `then` after a look at how things are now.
pub fn refresh_then(s: &mut Shell, then: impl FnOnce(&mut Shell, &mut Tx) + 'static) {
    s.get_mut::<Status>().then.push(Box::new(then));
    refresh(s);
}

fn looked(s: &mut Shell, look: Look, tx: &mut Tx) {
    let status = s.get_mut::<Status>();
    status.reading = false;
    let unsure = std::mem::take(&mut status.unsure);
    if !status.old {
        status.due = tx.clock() + EVERY;
    }
    status.failed = matches!(look, Look::Failed);
    match look {
        Look::NotInGit => (status.backed, status.known) = (Some(false), None),
        Look::Known(known) => (status.backed, status.known) = (Some(true), Some(*known)),
        Look::Failed => {
            status.backed = Some(true);
            status.old |= unsure;
        }
    }
    let again = std::mem::take(&mut status.again);
    tell(s);
    if again {
        refresh(s);
        return;
    }
    for then in std::mem::take(&mut s.get_mut::<Status>().then) {
        then(s, tx);
    }
}

/// Let the other features know.
pub fn tell(s: &mut Shell) {
    let open = s.vault().map(|v| v.id.clone());
    let syncing = open.is_some() && sync::running(s) == open.as_deref();
    let conflict = open.is_some_and(|id| sync::has_conflicts(s, &id));
    s.facts_mut().git = known(s).map(|known| GitFacts {
        branch: known.branch.clone(),
        changes: known.changes.len(),
        has_remote: known.has_remote,
        ahead: known.ahead,
        behind: known.behind,
        syncing,
        conflict,
    });
}

pub fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::VaultOpened => {
            s.insert(Status::default());
            tell(s);
            refresh(s);
        }
        Event::VaultClosing => {
            s.insert(Status::default());
            tell(s);
        }
        Event::Focused(true) => refresh(s),
        Event::ObjectsChanged
        | Event::DocSaved(_)
        | Event::FilesChanged(_)
        | Event::VaultWritten => {
            let status = s.get_mut::<Status>();
            status.old = true;
            status.due = tx.clock() + SETTLE;
            tx.wake_at(status.due);
        }
        _ => {}
    }
}

pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    if s.vault().is_none() {
        return false;
    }
    let status = s.get_mut::<Status>();
    if status.reading {
        return false;
    }
    if clock >= status.due {
        status.due = clock + EVERY;
        refresh(s);
        // The ages in the dialog and the title are older now.
        return true;
    }
    tx.wake_at(status.due);
    false
}

impl GitStatus {
    fn read(v: &Value) -> GitStatus {
        GitStatus {
            branch: json::maybe(v, "branch"),
            changes: Changes::read(v),
            has_remote: v["has_remote"] == true,
            ahead: json::number(v, "ahead"),
            behind: json::number(v, "behind"),
            last_fetch: json::maybe(v, "last_fetch"),
            head: json::maybe(v, "head"),
        }
    }

    fn is_unpublished(&self) -> bool {
        self.ahead.is_none() && self.behind.is_none()
    }

    /// There are commits to push or pull.
    pub fn is_pending(&self) -> bool {
        self.has_remote && (self.is_unpublished() || self.arrows().next().is_some())
    }

    /// `↑2` and `↓3`, each only when there are any.
    pub fn arrows(&self) -> impl Iterator<Item = String> {
        let ahead = self.ahead.filter(|n| *n > 0).map(|n| format!("↑{n}"));
        let behind = self.behind.filter(|n| *n > 0).map(|n| format!("↓{n}"));
        ahead.into_iter().chain(behind)
    }

    /// Everything in words, for the button.
    pub fn title(&self, now: i64) -> String {
        let changes = match self.changes.len() {
            0 => "no changes".to_owned(),
            n => words::count(n, "change", "changes"),
        };
        let mut parts = vec![format!("Git: {changes} to commit")];
        parts.extend(self.branch.as_ref().map(|b| format!("on {b}")));
        if !self.has_remote {
            parts.push("no remote".into());
            return parts.join(", ");
        }
        if self.is_unpublished() {
            parts.push("not on the remote yet".into());
        } else if !self.is_pending() {
            parts.push("up to date with the remote".into());
        } else {
            let some = |n: Option<usize>, what| n.filter(|n| *n > 0).map(|n| format!("{n} {what}"));
            parts.extend(some(self.ahead, "to push"));
            parts.extend(some(self.behind, "to pull"));
        }
        let fetched = words::fetched(self.last_fetch.as_deref(), now);
        parts.push(format!("last fetch {fetched}"));
        parts.join(", ")
    }

    /// `main · ↑2 ↓3 · fetched 5 min ago`
    pub fn line(&self, now: i64) -> String {
        let branch = self.branch.as_deref().unwrap_or("detached HEAD");
        if !self.has_remote {
            return format!("{branch} · no remote");
        }
        let state = if self.is_unpublished() {
            "not on the remote yet".to_owned()
        } else if !self.is_pending() {
            "up to date".to_owned()
        } else {
            self.arrows().collect::<Vec<_>>().join(" ")
        };
        let fetched = words::fetched(self.last_fetch.as_deref(), now);
        format!("{branch} · {state} · fetched {fetched}")
    }
}

/// The button in the toolbar.
pub fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let Some(known) = known(s) else {
        return row();
    };
    let title = known.title(words::now());
    let colors = k.ext::<Colors>();
    let pending = known.is_pending();
    let ink = if pending {
        k.c.icon_accent
    } else {
        k.c.icon_muted
    };
    let count = known.changes.len();
    // A phone has no room for the arrows; the colour still tells of them.
    let tight = k.touch_controls() && s.width() == Width::Narrow;
    let (least, pad, gap) = if tight {
        (ui::TIGHT, 2.0, 2.0)
    } else {
        (widgets::target(&k, 0.0), 6.0, 4.0)
    };
    let mut button = row()
        .key("git-status")
        .role("button")
        .label(title.clone())
        .help(title)
        .expanded(commit::is_open(s))
        .h(widgets::target(&k, 28.0))
        .min_w(least)
        .px(pad)
        .gap(gap)
        .center()
        .radius(k.radius.md)
        .hover_fill(colors.accent)
        .press_fill(k.c.pressed)
        .focusable(true)
        .on_press(commit::toggle)
        .child(icon(&icons::GIT_BRANCH, 16.0).color(ink).a11y_hidden());
    if count > 0 {
        button = button.child(
            row()
                .key("git-status-count")
                .h(16.0)
                .min_w(16.0)
                .px(5.0)
                .center()
                .radius(8.0)
                .fill(k.c.bg_accent)
                .child(
                    text(count.to_string())
                        .font(k.ty.text_xsmall)
                        .color(k.c.text_contrast),
                ),
        );
    }
    button.children(
        known
            .arrows()
            .filter(|_| !tight)
            .map(|a| text(a).font(k.ty.small_medium).color(k.c.text_accent)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(ahead: Option<usize>, behind: Option<usize>) -> GitStatus {
        GitStatus {
            branch: Some("main".into()),
            has_remote: true,
            ahead,
            behind,
            ..GitStatus::default()
        }
    }

    #[test]
    fn the_title_says_everything() {
        let title = |s: GitStatus| s.title(137);
        assert_eq!(
            title(status(Some(2), Some(3))),
            "Git: no changes to commit, on main, 2 to push, 3 to pull, last fetch never"
        );
        assert_eq!(
            title(status(None, None)),
            "Git: no changes to commit, on main, not on the remote yet, last fetch never"
        );
        assert_eq!(
            title(status(Some(0), Some(0))),
            "Git: no changes to commit, on main, up to date with the remote, last fetch never"
        );
        assert_eq!(
            title(GitStatus::default()),
            "Git: no changes to commit, no remote"
        );
    }

    #[test]
    fn the_line_of_the_dialog_is_short() {
        let line = |s: GitStatus| s.line(137);
        assert_eq!(
            line(status(Some(2), Some(3))),
            "main · ↑2 ↓3 · fetched never"
        );
        assert_eq!(
            line(status(Some(0), Some(0))),
            "main · up to date · fetched never"
        );
        assert_eq!(
            line(status(None, None)),
            "main · not on the remote yet · fetched never"
        );
        assert_eq!(line(GitStatus::default()), "detached HEAD · no remote");
    }
}
