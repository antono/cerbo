//! The History tab: the commits that changed the open object, or the one whose
//! comparison is shown. It is read only while it is on screen.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use cerbo_core::object::ObjectType;
use cerbo_core::rpc::Call;
use cerbruno_shell::{Colors, Confirm, How, Lane, Shell, Tab, Target, icons};
use rune::{Cx, El, Tx, col, el, row, text};
use rune_kit::{Kit, KitCx};

use crate::log::{self, LogEntry};
use crate::saved::{self, save_then};
use crate::status::{self, GitStatus};
use crate::{ui, words};

const ID: &str = "history";
const MOST: usize = 200;
const LIMIT: Duration = Duration::from_secs(600);

pub const TAB: Tab = Tab {
    id: ID,
    title: "History",
    icon: &icons::HISTORY,
    order: 50,
    badge: |_| None,
    view,
};

#[derive(Default)]
pub struct History {
    /// What the list was read for.
    read: Option<Moment>,
    /// `None` until it is read.
    entries: Option<Vec<LogEntry>>,
    error: String,
    /// The commits that are open.
    open: HashSet<String>,
    busy: Option<(String, Work)>,
    /// Why something failed, by commit.
    failures: HashMap<String, String>,
}

/// The list may differ when any of this does.
#[derive(Clone, PartialEq)]
struct Moment {
    uuid: String,
    status: Option<GitStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Work {
    Preview,
    Restore,
}

pub fn tick(s: &mut Shell) -> bool {
    if s.tab() != Some(ID) || !status::is_backed(s) {
        return false;
    }
    let Some(uuid) = s.target().about().map(str::to_owned) else {
        return false;
    };
    let status = status::known(s).map(|known| GitStatus {
        // A fetch that found nothing changes no list.
        last_fetch: None,
        ..known.clone()
    });
    let now = Moment { uuid, status };
    let history = s.get::<History>();
    if history.read.as_ref() == Some(&now) {
        return false;
    }
    if history.read.as_ref().is_none_or(|r| r.uuid != now.uuid) {
        s.insert(History::default());
    }
    s.get_mut::<History>().read = Some(now.clone());
    let object = Some(now.uuid.clone());
    s.spawn_vault(
        Lane::Free,
        move |b, vault| {
            let call = Call::GitLog {
                vault: vault.id.clone(),
                object,
                limit: Some(MOST),
            };
            b.daemon().call(call)
        },
        move |s, log, _| {
            let history = s.get_mut::<History>();
            if history.read != Some(now) {
                return;
            }
            history.error.clear();
            match log {
                Ok(log) => history.entries = Some(LogEntry::read_all(&log)),
                Err(e) => history.error = e.message,
            }
        },
    );
    true
}

/// Say what runs, unless something does already.
fn begin(s: &mut Shell, commit: &str, work: Work) -> bool {
    let history = s.get_mut::<History>();
    if history.busy.is_some() {
        return false;
    }
    history.busy = Some((commit.to_owned(), work));
    history.failures.remove(commit);
    true
}

fn end(s: &mut Shell, commit: String, failed: Option<String>) {
    let history = s.get_mut::<History>();
    history.busy = None;
    history.failures.extend(failed.map(|why| (commit, why)));
}

fn preview(s: &mut Shell, uuid: String, commit: String, title: String) {
    if begin(s, &commit, Work::Preview) {
        let of = Some(commit.clone());
        log::show_versions(s, uuid, of, title, |s, failed| end(s, commit, failed));
    }
}

/// Changes that are not committed would be lost: ask first, also when nobody
/// can tell whether there are any.
fn ask_restore(s: &mut Shell, uuid: String, commit: String, tx: &mut Tx) {
    if !begin(s, &commit, Work::Restore) {
        return;
    }
    let looked = {
        let commit = commit.clone();
        move |s: &mut Shell, _: &mut Tx| {
            let changed = status::known(s)
                .is_some_and(|known| known.changes.objects.iter().any(|o| o.uuid == uuid));
            if !changed && status::is_sure(s) {
                restore(s, uuid, commit);
                return;
            }
            end(s, commit.clone(), None);
            let what = what(s, &uuid);
            let short = words::short(&commit);
            let why = if changed {
                format!("The {what} has uncommitted changes.")
            } else {
                format!("Cerbo could not find out whether the {what} has uncommitted changes.")
            };
            let ask = Confirm {
                title: "Restore this version?".into(),
                text: format!(
                    "{why} Restoring {short} replaces them with the {what} as that commit left \
                     it, and commits it as a new commit. Committed history stays."
                ),
                yes: "Replace and restore".into(),
                danger: true,
            };
            s.confirm(ask, move |s, _| {
                if begin(s, &commit, Work::Restore) {
                    restore(s, uuid, commit);
                }
            });
        }
    };
    let saved = move |s: &mut Shell, saved: bool, _: &mut Tx| {
        if saved {
            status::refresh_then(s, looked);
        } else {
            end(s, commit, Some(saved::FAILED.into()));
        }
    };
    save_then(s, saved, tx);
}

fn restore(s: &mut Shell, uuid: String, commit: String) {
    let hold = s.hold_saves("restore");
    let (object, of) = (uuid.clone(), commit.clone());
    s.spawn_vault(
        Lane::Free,
        move |b, vault| {
            let _hold = hold;
            let call = Call::GitRestore {
                vault: vault.id.clone(),
                object,
                commit: of,
            };
            b.daemon().call_slow(call, LIMIT).map(drop)
        },
        move |s, restored, tx| {
            let failed = restored.err().map(|e| e.message);
            if failed.is_none() {
                s.reload_objects();
                s.open(Target::Object { uuid, at: None }, How::Push, tx);
            }
            status::refresh(s);
            end(s, commit, failed);
        },
    );
}

fn kind(s: &Shell, uuid: &str) -> Option<ObjectType> {
    s.objects().entry(uuid).map(|e| e.object_type)
}

/// The object in a sentence: "note", "database".
fn what(s: &Shell, uuid: &str) -> String {
    kind(s, uuid).map_or("object".into(), |t| t.label().to_lowercase())
}

fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let Some(uuid) = s.target().about() else {
        return el();
    };
    let list = col().key("git-history").w_full().padding(12.0).gap(8.0);
    if status::is_not_in_git(s) {
        let words = "This vault is not in git, so it keeps no history.";
        return list.child(ui::hint(&k, words).key("hint"));
    }
    let history = s.get::<History>();
    if !history.error.is_empty() {
        return list.child(ui::error(&k, history.error.clone()));
    }
    let shown = history.read.as_ref().is_some_and(|r| r.uuid == uuid);
    let Some(entries) = history.entries.as_ref().filter(|_| shown) else {
        return list.child(ui::hint(&k, "Loading…").key("hint"));
    };
    let changed = status::known(s)
        .and_then(|known| known.changes.objects.iter().find(|o| o.uuid == uuid))
        .map(|changed| uncommitted(&changed.words(), &k));
    let list = list.children(changed);
    if entries.is_empty() {
        let what = what(s, uuid);
        let words = format!("No commits have changed this {what} yet.");
        return list.child(ui::hint(&k, words).key("hint"));
    }
    let now = words::now();
    let diffable = kind(s, uuid).is_some_and(|t| t.diffable());
    let rows = entries.iter().map(|entry| {
        let changes = entry.changes.join(", ");
        let meta = ui::dots([entry.who(Some(uuid)), entry.when(now), changes]);
        let lines = vec![meta, entry.rename(uuid).unwrap_or_default()];
        let commit = entry.commit.clone();
        let inside = history.open.contains(&commit);
        let inside = inside.then(|| actions(history, entry, uuid, diffable, &k));
        let toggle = move |s: &mut Shell, _: &mut Tx| {
            let open = &mut s.get_mut::<History>().open;
            if !open.remove(&commit) {
                open.insert(commit.clone());
            }
        };
        log::entry_view(entry, lines, inside, toggle, &k)
    });
    let rows = col()
        .key("commits")
        .role("list")
        .label("Commits")
        .w_full()
        .children(rows);
    let list = list.child(rows);
    if entries.len() < MOST {
        return list;
    }
    list.child(ui::hint(&k, format!("Showing the latest {MOST} commits.")).key("most"))
}

fn uncommitted(words: &str, k: &Kit) -> El {
    row()
        .key("git-history-uncommitted")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            row()
                .size(8.0, 8.0)
                .radius(4.0)
                .fill(k.ext::<Colors>().context.amber),
        )
        .child(
            text(format!("Uncommitted: {words}"))
                .font(k.ty.ui_compact)
                .color(k.c.text_base)
                .wrap()
                .grow(1.0),
        )
}

fn actions(history: &History, entry: &LogEntry, uuid: &str, diffable: bool, k: &Kit) -> El {
    let commit = &entry.commit;
    let busy = history.busy.is_some();
    let runs = |work| history.busy.as_ref() == Some(&(commit.clone(), work));
    let preview_button = diffable.then(|| {
        let label = if runs(Work::Preview) {
            "Opening…"
        } else {
            "Preview"
        };
        let (uuid, of) = (uuid.to_owned(), commit.clone());
        let title = entry.named("Changes in");
        ui::small(label)
            .icon(&icons::EYE)
            .disabled(busy)
            .on_press(move |s: &mut Shell, _: &mut Tx| {
                preview(s, uuid.clone(), of.clone(), title.clone());
            })
            .build(k)
            .key(format!("git-preview-{commit}"))
    });
    let label = if runs(Work::Restore) {
        "Restoring…"
    } else {
        "Restore"
    };
    let (uuid, of) = (uuid.to_owned(), commit.clone());
    let restore_button = ui::small(label)
        .icon(&icons::HISTORY)
        .disabled(busy)
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            ask_restore(s, uuid.clone(), of.clone(), tx);
        })
        .build(k)
        .key(format!("git-restore-{commit}"));
    let buttons = row()
        .w_full()
        .flex_wrap()
        .gap(8.0)
        .children(preview_button)
        .child(restore_button);
    let failure = history.failures.get(commit);
    col()
        .w_full()
        .gap(8.0)
        .child(buttons)
        .children(failure.map(|why| ui::error(k, why.clone())))
}
