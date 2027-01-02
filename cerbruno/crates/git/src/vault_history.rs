//! The history of the whole vault, in place of the open object: what is not
//! committed yet, and every commit.

use std::collections::HashMap;
use std::time::Duration;

use cerbo_core::rpc::Call;
use cerbruno_shell::{Confirm, How, Lane, Shell, Target, Viewer, Width, icons, widgets};
use rune::{Cx, El, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, KitCx};

use crate::changed::{Changed, ChangedFile, Changes};
use crate::log::{self, LogEntry};
use crate::saved::{self, save_then};
use crate::{status, ui, words};

/// How many commits are read at first and with every "Show more", and at most.
const PAGE: usize = 50;
const MOST: usize = 1000;
const LIMIT: Duration = Duration::from_secs(600);

pub const VIEWER: Viewer = Viewer {
    id: "git-vault-history",
    fits: |_, target| (*target == Target::History).then_some(10),
    view,
    header: None,
    tabs: &[],
};

pub struct VaultHistory {
    /// What the list was read for.
    read: Option<Moment>,
    limit: usize,
    loading: bool,
    /// `None` until it is read.
    entries: Option<Vec<LogEntry>>,
    error: String,
    /// The commit that is open.
    open: Option<String>,
    /// What the commits that were opened changed; `None` while it is read.
    shows: HashMap<String, Option<Changes>>,
    /// The row whose button works.
    busy: Option<String>,
    /// Why something failed, by row.
    failures: HashMap<String, String>,
}

/// The list may differ when any of this does.
#[derive(Clone, PartialEq)]
struct Moment {
    head: Option<String>,
    branch: Option<String>,
    limit: usize,
}

impl Default for VaultHistory {
    fn default() -> VaultHistory {
        VaultHistory {
            read: None,
            limit: PAGE,
            loading: false,
            entries: None,
            error: String::new(),
            open: None,
            shows: HashMap::new(),
            busy: None,
            failures: HashMap::new(),
        }
    }
}

fn state(s: &mut Shell) -> &mut VaultHistory {
    s.get_mut::<VaultHistory>()
}

pub fn is_open(s: &Shell) -> bool {
    *s.target() == Target::History
}

pub fn toggle(s: &mut Shell, tx: &mut Tx) {
    if is_open(s) {
        close(s, tx);
    } else {
        s.open(Target::History, How::Push, tx);
    }
}

/// Back to what was open, or to the first page when that is gone.
fn close(s: &mut Shell, tx: &mut Tx) {
    if s.can_go_back() {
        s.go_back(tx);
        return;
    }
    let pages = s.objects().iter().filter(|e| e.has_page);
    let first = pages.min_by_key(|e| e.title.to_lowercase());
    let target = first.map_or(Target::Nothing, |e| Target::Object {
        uuid: e.uuid.clone(),
        at: None,
    });
    s.open(target, How::Replace, tx);
}

pub fn tick(s: &mut Shell) -> bool {
    if !is_open(s) {
        return false;
    }
    let Some(known) = status::known(s) else {
        return false;
    };
    let history = s.get::<VaultHistory>();
    let limit = history.limit;
    let now = Moment {
        head: known.head.clone(),
        branch: known.branch.clone(),
        limit,
    };
    if history.read.as_ref() == Some(&now) {
        return false;
    }
    let history = state(s);
    history.read = Some(now.clone());
    history.loading = true;
    s.spawn_vault(
        Lane::Free,
        move |b, vault| {
            let call = Call::GitLog {
                vault: vault.id.clone(),
                object: None,
                limit: Some(limit),
            };
            b.daemon().call(call)
        },
        move |s, log, _| {
            let history = state(s);
            if history.read != Some(now) {
                return;
            }
            history.loading = false;
            history.error.clear();
            match log {
                Ok(log) => history.entries = Some(LogEntry::read_all(&log)),
                Err(e) => history.error = e.message,
            }
        },
    );
    true
}

fn toggle_commit(s: &mut Shell, commit: &str) {
    let history = state(s);
    history.failures.remove(commit);
    if history.open.as_deref() == Some(commit) {
        history.open = None;
        return;
    }
    history.open = Some(commit.to_owned());
    if history.shows.contains_key(commit) {
        return;
    }
    history.shows.insert(commit.to_owned(), None);
    let (of, commit) = (Some(commit.to_owned()), commit.to_owned());
    s.spawn_vault(
        Lane::Free,
        move |b, vault| {
            let call = Call::GitShow {
                vault: vault.id.clone(),
                commit: of,
            };
            b.daemon().call(call)
        },
        move |s, shown, _| {
            let history = state(s);
            match shown {
                Ok(shown) => {
                    history.shows.insert(commit, Some(Changes::read(&shown)));
                }
                Err(e) => {
                    history.shows.remove(&commit);
                    history.failures.insert(commit, e.message);
                }
            }
        },
    );
}

/// Say which row works, unless one does already.
fn begin(s: &mut Shell, work: &str) -> bool {
    let history = state(s);
    if history.busy.is_some() {
        return false;
    }
    history.busy = Some(work.to_owned());
    true
}

fn end(s: &mut Shell, row: String, failed: Option<String>) {
    let history = state(s);
    history.busy = None;
    history.failures.remove(&row);
    history.failures.extend(failed.map(|why| (row, why)));
}

/// What to call an object that may have no title.
fn name(object: &Changed) -> &str {
    if object.title.is_empty() {
        object.kind.label()
    } else {
        &object.title
    }
}

fn view_diff(s: &mut Shell, object: &Changed, tx: &mut Tx) {
    let uuid = object.uuid.clone();
    if !begin(s, &format!("diff-{uuid}")) {
        return;
    }
    let title = ui::dots(["Uncommitted changes", name(object)]);
    let saved = move |s: &mut Shell, saved: bool, _: &mut Tx| {
        let row = uuid.clone();
        if saved {
            log::show_versions(s, uuid, None, title, |s, failed| end(s, row, failed));
        } else {
            end(s, row, Some(saved::FAILED.into()));
        }
    };
    save_then(s, saved, tx);
}

fn preview(s: &mut Shell, object: String, commit: String, title: String) {
    let row = format!("{commit}-{object}");
    if begin(s, &format!("preview-{row}")) {
        log::show_versions(s, object, Some(commit), title, |s, failed| {
            end(s, row, failed);
        });
    }
}

fn ask_discard(s: &mut Shell, object: &Changed) {
    let title = match object.title.as_str() {
        "" => "this object",
        title => title,
    };
    let plan = object.plan();
    let ask = Confirm {
        title: format!("Discard changes to “{title}”?"),
        text: plan.text,
        yes: plan.yes.into(),
        danger: true,
    };
    let uuid = object.uuid.clone();
    s.confirm(ask, move |s, tx| discard(s, uuid, tx));
}

fn discard(s: &mut Shell, uuid: String, tx: &mut Tx) {
    if !begin(s, &format!("discard-{uuid}")) {
        return;
    }
    // A save that waits would come after the discard and bring the change back.
    let saved = move |s: &mut Shell, saved: bool, _: &mut Tx| {
        if !saved {
            end(s, uuid, Some(saved::FAILED.into()));
            return;
        }
        let hold = s.hold_saves("discard");
        let object = uuid.clone();
        s.spawn_vault(
            Lane::Free,
            move |b, vault| {
                let _hold = hold;
                let call = Call::GitDiscard {
                    vault: vault.id.clone(),
                    object,
                };
                b.daemon().call_slow(call, LIMIT).map(drop)
            },
            move |s, discarded, _| {
                s.reload_objects();
                status::refresh(s);
                end(s, uuid, discarded.err().map(|e| e.message));
            },
        );
    };
    save_then(s, saved, tx);
}

fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let title = text("Vault history")
        .font(k.ty.ui_medium)
        .color(k.c.text_base)
        .role("heading")
        .grow(1.0);
    let close = widgets::secondary("Close")
        .icon(&icons::X)
        .on_press(close)
        .build(&k)
        .key("git-vault-history-close");
    let bar = row()
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .child(
            icon(&icons::HISTORY, 16.0)
                .color(k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(title)
        .child(close);
    let line = row().w_full().h(1.0).fill(k.c.border_base);
    let page = col()
        .w_full()
        .max_w(832.0)
        .gap(20.0)
        .child(uncommitted(s, &k))
        .child(commits(s, &k));
    let scrolled = col()
        .key("git-vault-history")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .items_center()
        .scroll(ScrollSpec::default())
        .child(page);
    // Something may be above it, such as a notice.
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(bar)
        .child(line)
        .child(scrolled)
}

fn section(k: &Kit, name: &str, inside: El) -> El {
    col()
        .key(name.to_owned())
        .role("group")
        .label(name.to_owned())
        .w_full()
        .gap(8.0)
        .child(ui::section(k, name))
        .child(inside)
}

fn uncommitted(s: &Shell, k: &Kit) -> El {
    let title = "Uncommitted changes";
    let Some(known) = status::known(s) else {
        let words = if status::is_not_in_git(s) {
            "This vault is not in git, so it keeps no history."
        } else {
            "Loading…"
        };
        return section(k, title, ui::hint(k, words));
    };
    if known.changes.is_empty() {
        return section(k, title, ui::hint(k, "No uncommitted changes."));
    }
    let history = s.get::<VaultHistory>();
    let objects = known.changes.objects.iter().map(|object| {
        let uuid = &object.uuid;
        let button = |work: &str, label: &str, during: &str| {
            let key = format!("{work}-{uuid}");
            let runs = history.busy.as_ref() == Some(&key);
            let button = ui::small(if runs { during } else { label });
            (
                button.disabled(history.busy.is_some()),
                format!("git-{key}"),
            )
        };
        let mut buttons = Vec::new();
        if object.has_text_change() && !object.has("deleted") {
            let (button, key) = button("diff", "View diff", "Opening…");
            let object = object.clone();
            let press = move |s: &mut Shell, tx: &mut Tx| view_diff(s, &object, tx);
            let button = button.icon(&icons::EYE).on_press(press);
            buttons.push(button.build(k).key(key));
        }
        if object.can_be_discarded() {
            let (button, key) = button("discard", "Discard changes", "Discarding…");
            let object = object.clone();
            let press = move |s: &mut Shell, _: &mut Tx| ask_discard(s, &object);
            let button = button.icon(&icons::UNDO2).on_press(press);
            buttons.push(button.build(k).key(key));
        }
        let failure = history.failures.get(uuid);
        object_row(object, title_text(&object.title, k), buttons, failure, k)
    });
    let files = known.changes.files.iter().map(|file| file_row(file, k));
    let rows = col()
        .role("list")
        .label(title)
        .w_full()
        .gap(4.0)
        .children(objects)
        .children(files);
    section(k, title, rows)
}

fn commits(s: &Shell, k: &Kit) -> El {
    let title = "Commits";
    let history = s.get::<VaultHistory>();
    if !history.error.is_empty() {
        return section(k, title, ui::error(k, history.error.clone()));
    }
    let Some(entries) = &history.entries else {
        return section(k, title, ui::hint(k, "Loading…"));
    };
    if entries.is_empty() {
        return section(k, title, ui::hint(k, "No commits yet."));
    }
    let now = words::now();
    let rows = entries.iter().map(|entry| {
        let meta = ui::dots([entry.who(None), entry.when(now)]);
        let open = history.open.as_ref() == Some(&entry.commit);
        let inside = open.then(|| opened(s, history, entry, k));
        let commit = entry.commit.clone();
        let toggle = move |s: &mut Shell, _: &mut Tx| toggle_commit(s, &commit);
        log::entry_view(entry, vec![meta], inside, toggle, k)
    });
    let rows = col().role("list").label(title).w_full().children(rows);
    let mut inside = col().w_full().gap(8.0).child(rows);
    if entries.len() >= history.limit && history.limit < MOST || history.loading {
        let label = if history.loading {
            "Loading…"
        } else {
            "Show more"
        };
        let more =
            ui::small(label)
                .disabled(history.loading)
                .on_press(|s: &mut Shell, _: &mut Tx| {
                    let history = state(s);
                    history.limit = (history.limit + PAGE).min(MOST);
                });
        let more = more.build(k).key("git-vault-history-more");
        inside = inside.child(row().w_full().justify_center().child(more));
    }
    section(k, title, inside)
}

/// What an open commit changed.
fn opened(s: &Shell, history: &VaultHistory, entry: &LogEntry, k: &Kit) -> El {
    let commit = &entry.commit;
    if let Some(why) = history.failures.get(commit) {
        return ui::error(k, why.clone());
    }
    let Some(Some(changes)) = history.shows.get(commit) else {
        return ui::hint(k, "Loading…");
    };
    if changes.is_empty() {
        return ui::hint(k, "This commit changed no vault objects.");
    }
    let objects = changes.objects.iter().map(|object| {
        let row = format!("{commit}-{}", object.uuid);
        let there = s.objects().entry(&object.uuid).is_some();
        let title = if there && !object.title.is_empty() {
            let uuid = object.uuid.clone();
            let open = move |s: &mut Shell, tx: &mut Tx| {
                let uuid = uuid.clone();
                s.open(Target::Object { uuid, at: None }, How::Push, tx);
            };
            ui::link(k, object.title.clone(), open)
                .shrink()
                .key(format!("git-open-{row}"))
        } else {
            title_text(&object.title, k)
        };
        let button = object.has_text_change().then(|| {
            let runs = history.busy.as_ref() == Some(&format!("preview-{row}"));
            let (uuid, of) = (object.uuid.clone(), commit.clone());
            let title = entry.named(&format!("{} in", name(object)));
            ui::small(if runs { "Opening…" } else { "Preview" })
                .icon(&icons::EYE)
                .disabled(history.busy.is_some())
                .on_press(move |s: &mut Shell, _: &mut Tx| {
                    preview(s, uuid.clone(), of.clone(), title.clone());
                })
                .build(k)
                .key(format!("git-preview-{row}"))
        });
        let failure = history.failures.get(&row);
        object_row(object, title, button.into_iter().collect(), failure, k)
    });
    let files = changes.files.iter().map(|file| file_row(file, k));
    col()
        .role("list")
        .label("Changed objects")
        .w_full()
        .gap(4.0)
        .children(objects)
        .children(files)
}

fn title_text(title: &str, k: &Kit) -> El {
    let title = if title.is_empty() {
        "(untitled)"
    } else {
        title
    };
    text(title.to_owned())
        .font(k.ty.ui)
        .color(k.c.text_base)
        .truncate()
}

fn object_row(
    object: &Changed,
    title: El,
    buttons: Vec<El>,
    failure: Option<&String>,
    k: &Kit,
) -> El {
    let label = object.kind.label();
    let line = line(label, title, object.words(), k).children(buttons);
    col()
        .key(format!("object-{}", object.uuid))
        .role("listitem")
        .label(format!("{label} {}: {}", object.title, object.words()))
        .w_full()
        .gap(4.0)
        .child(line)
        .children(failure.map(|why| ui::error(k, why.clone())))
}

fn file_row(file: &ChangedFile, k: &Kit) -> El {
    let path = text(file.path.clone())
        .font(k.ty.mono)
        .color(k.c.text_base)
        .truncate();
    line("File", path, file.change.clone(), k)
        .key(format!("file-{}", file.path))
        .role("listitem")
        .label(format!("File {}: {}", file.path, file.change))
}

/// Type, name, and what happened to it.
fn line(kind: &str, title: El, what: String, k: &Kit) -> El {
    let quiet = |words: String| text(words).font(k.ty.small).color(k.c.text_muted).nowrap();
    row().w_full().flex_wrap().gap(8.0).center_y().child(
        row()
            .grow(1.0)
            .min_w(220.0)
            .h(widgets::target(k, 28.0))
            .gap(8.0)
            .center_y()
            .child(quiet(kind.to_owned()).w(80.0))
            .child(title)
            .child(quiet(what)),
    )
}

/// The button in the toolbar.
pub fn button(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let on = is_open(s);
    let mut button = IconButton::new(&icons::HISTORY)
        .variant(IconButtonVariant::Ghost)
        .label("Vault history")
        .help("Vault history")
        .pressed(on)
        .on_press(toggle);
    if k.touch_controls() && s.width() == Width::Narrow {
        button = button.size_px(ui::TIGHT, widgets::target(&k, 0.0));
    }
    button.build(&k).key("git-vault-history-button")
}
