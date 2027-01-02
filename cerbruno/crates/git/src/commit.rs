//! The Commit & sync dialog.

use std::collections::HashSet;
use std::time::Duration;

use cerbo_core::rpc::{CODE_CONFLICT, Call, RpcError};
use cerbruno_shell::{Event, Lane, Shell, selectable, widgets};
use rune::{Cx, El, Key, ScrollSpec, TextEdit, Tx, col, icon, row, text};
use rune_kit::{Button, Kit, KitCx, TextArea};
use serde_json::Value;

use crate::changed::Changes;
use crate::saved::{self, save_then};
use crate::{agents, exit, identity, json, status, sync, ui, words};

const BODY: &str = "git-commit-body";
/// How long the agent has to draft a description, in seconds.
const DRAFT: f64 = 30.0;
/// A commit of a large vault takes its time.
const LIMIT: Duration = Duration::from_secs(600);

#[derive(Default)]
pub struct Commit {
    open: Option<Open>,
    /// Counts the times it was opened: an answer for an earlier one is late.
    opened: u64,
}

struct Open {
    /// Quit after the commit.
    exit: bool,
    loading: bool,
    /// `None` when there is nothing to commit.
    request: Option<Request>,
    body: TextEdit,
    /// The person wrote in the description.
    edited: bool,
    draft: Draft,
    /// A draft that came after the person started to write.
    late: Option<String>,
    working: bool,
    error: String,
    /// What happened to the vault meanwhile.
    changed: String,
}

/// What will be committed, as the daemon describes it.
#[derive(Clone, Default)]
struct Request {
    subject: String,
    trailers: Vec<String>,
    /// Sent back with the commit, so that nothing else is committed.
    fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Draft {
    Writing,
    Written,
    NoAgent,
    TooLate,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    CommitAndSync,
    Commit,
    Sync,
    Nothing,
}

fn state(s: &mut Shell) -> Option<&mut Open> {
    s.get_mut::<Commit>().open.as_mut()
}

pub fn is_open(s: &Shell) -> bool {
    s.get::<Commit>().open.is_some()
}

pub fn toggle(s: &mut Shell, tx: &mut Tx) {
    if is_open(s) {
        close(s, tx);
    } else {
        open(s, false, tx);
    }
}

pub fn open(s: &mut Shell, exit: bool, tx: &mut Tx) {
    s.close_dialogs(tx);
    s.facts_mut().commit_draft = None;
    let commit = s.get_mut::<Commit>();
    commit.opened += 1;
    let opened = commit.opened;
    commit.open = Some(Open {
        exit,
        loading: true,
        request: None,
        body: TextEdit::default(),
        edited: false,
        draft: Draft::Writing,
        late: None,
        working: false,
        error: String::new(),
        changed: String::new(),
    });
    s.modal(true);
    // What the person typed last belongs to the commit.
    save_then(
        s,
        move |s, saved, _| {
            if s.get::<Commit>().opened != opened {
                return;
            }
            status::refresh(s);
            if saved {
                load(s, opened);
            } else if let Some(open) = state(s) {
                open.loading = false;
                saved::FAILED.clone_into(&mut open.error);
            }
        },
        tx,
    );
}

pub fn close(s: &mut Shell, _: &mut Tx) {
    if s.get_mut::<Commit>().open.take().is_some() {
        s.modal(false);
    }
}

fn load(s: &mut Shell, opened: u64) {
    s.spawn_vault(
        Lane::Free,
        |b, vault| {
            let vault = vault.id.clone();
            b.daemon()
                .call(Call::GitDraftRequest { vault })
                .map(|v| Request::read(&v))
        },
        move |s, request, tx| {
            if s.get::<Commit>().opened != opened {
                return;
            }
            let Some(open) = state(s) else { return };
            open.loading = false;
            match request {
                Ok(Some(request)) => {
                    open.request = Some(request);
                    ask_for_draft(s, opened, tx);
                    tx.focus_when_shown(BODY, true);
                }
                Ok(None) => {}
                Err(e) => open.error = e.message,
            }
        },
    );
}

fn ask_for_draft(s: &mut Shell, opened: u64, tx: &mut Tx) {
    s.spawn(
        Lane::Daemon,
        |b| agents::available(b).is_some(),
        move |s, there, tx| {
            if s.get::<Commit>().opened != opened {
                return;
            }
            if there {
                s.emit(Event::DraftCommit, tx);
            } else if let Some(open) = state(s) {
                open.draft = Draft::NoAgent;
            }
        },
    );
    let until = tx.clock() + DRAFT;
    s.get_mut::<Until>().0 = until;
    tx.wake_at(until);
}

/// When the agent has had enough time, on the window's clock.
#[derive(Default)]
pub struct Until(f64);

pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let waits = |o: &Open| o.request.is_some() && o.draft == Draft::Writing;
    if !s.get::<Commit>().open.as_ref().is_some_and(waits) {
        return false;
    }
    let drafted = s.facts_mut().commit_draft.take();
    let until = s.get::<Until>().0;
    let Some(open) = state(s) else { return false };
    match drafted {
        Some(Ok(text)) => {
            let text = clean(&text);
            if open.edited && !open.body.text.trim().is_empty() {
                open.late = Some(text);
            } else {
                // A new `TextEdit` would lose the focus of the field.
                open.body.replace_text(text);
            }
            open.draft = Draft::Written;
        }
        Some(Err(why)) => open.draft = Draft::Failed(why),
        None if clock >= until => open.draft = Draft::TooLate,
        None => {
            tx.wake_at(until);
            return false;
        }
    }
    true
}

fn use_late_draft(s: &mut Shell, tx: &mut Tx) {
    if let Some(open) = state(s)
        && let Some(late) = open.late.take()
    {
        // Undo brings back what the person wrote.
        open.body.replace_text_recorded(late);
        open.edited = false;
        // The button is gone.
        tx.focus(BODY, true);
    }
}

/// Commit, and sync after that.
fn commit(s: &mut Shell, then_sync: bool, tx: &mut Tx) {
    let Some(open) = state(s) else { return };
    let Some(request) = open.request.clone().filter(|_| !open.working) else {
        return;
    };
    // The commit goes on with these words when the dialog is closed meanwhile.
    let body = clean(&open.body.text);
    open.working = true;
    open.error.clear();
    open.changed.clear();
    let ready = move |s: &mut Shell, named: bool, tx: &mut Tx| {
        if !named {
            failed(s, "");
            return;
        }
        let saved = move |s: &mut Shell, saved: bool, _: &mut Tx| {
            if saved {
                send(s, request, body, then_sync);
            } else {
                failed(s, saved::FAILED);
            }
        };
        save_then(s, saved, tx);
    };
    identity::ensure(s, "commit", ready, tx);
}

fn failed(s: &mut Shell, why: &str) {
    if let Some(open) = state(s) {
        open.working = false;
        why.clone_into(&mut open.error);
    } else if !why.is_empty() {
        s.fail("Could not commit", why);
    }
}

fn send(s: &mut Shell, request: Request, body: String, then_sync: bool) {
    let hold = s.hold_saves("commit");
    let expected = request.fingerprint.clone();
    s.spawn_vault(
        Lane::Free,
        move |b, vault| {
            let _hold = hold;
            let call = Call::GitCommit {
                vault: vault.id.clone(),
                body: Some(body).filter(|b| !b.is_empty()),
                exit: false,
                expected: Some(expected),
                deadline_ms: None,
            };
            b.daemon().call_slow(call, LIMIT)
        },
        move |s, sent, _| match sent {
            Ok(_) => status::refresh_then(s, move |s, tx| committed(s, then_sync, tx)),
            Err(e) => refused(s, &request, &e),
        },
    );
}

fn committed(s: &mut Shell, then_sync: bool, tx: &mut Tx) {
    let exit = state(s).is_some_and(|open| open.exit);
    close(s, tx);
    if exit {
        exit::quit(s, tx);
    } else if then_sync {
        sync::run_open(s, tx);
    }
}

/// When the vault changed meanwhile, show how instead of committing changes
/// under words for others.
fn refused(s: &mut Shell, before: &Request, e: &RpcError) {
    if e.code != CODE_CONFLICT {
        failed(s, &e.message);
        return;
    }
    status::refresh(s);
    if !is_open(s) {
        s.fail("Could not commit", &e.message);
        return;
    }
    let opened = s.get::<Commit>().opened;
    let before = before.trailers.clone();
    s.spawn_vault(
        Lane::Free,
        |b, vault| {
            let vault = vault.id.clone();
            b.daemon()
                .call(Call::GitDraftRequest { vault })
                .map(|v| Request::read(&v))
        },
        move |s, request, _| {
            if s.get::<Commit>().opened != opened {
                return;
            }
            let Some(open) = state(s) else { return };
            open.working = false;
            match request {
                Ok(now) => {
                    let trailers = now.as_ref().map(|r| &r.trailers[..]);
                    open.changed = changed_note(&before, trailers);
                    open.request = now;
                }
                Err(e) => open.error = e.message,
            }
        },
    );
}

/// What Ctrl+Enter does.
fn primary(s: &mut Shell, tx: &mut Tx) {
    match mode(s) {
        Mode::CommitAndSync => commit(s, true, tx),
        Mode::Commit => commit(s, false, tx),
        Mode::Sync => sync_only(s, tx),
        Mode::Nothing => {}
    }
}

fn sync_only(s: &mut Shell, tx: &mut Tx) {
    if sync::running(s).is_none() {
        close(s, tx);
        sync::run_open(s, tx);
    }
}

fn mode(s: &Shell) -> Mode {
    let Some(open) = &s.get::<Commit>().open else {
        return Mode::Nothing;
    };
    let remote = status::known(s).is_some_and(|known| known.has_remote);
    match (open.request.is_some(), remote) {
        _ if open.loading => Mode::Nothing,
        (true, true) => Mode::CommitAndSync,
        (true, false) => Mode::Commit,
        (false, true) => Mode::Sync,
        (false, false) => Mode::Nothing,
    }
}

impl Request {
    fn read(v: &Value) -> Option<Request> {
        (!v.is_null()).then(|| Request {
            subject: json::text(v, "subject"),
            trailers: json::texts(v, "trailers"),
            fingerprint: json::text(v, "fingerprint"),
        })
    }
}

/// A description without what only Cerbo writes, and without the fence some
/// agents put around it.
fn clean(body: &str) -> String {
    let mut body = body.trim();
    if let Some(fenced) = body
        .strip_prefix("```")
        .and_then(|b| b.strip_suffix("\n```"))
        && let Some((_, inside)) = fenced.split_once('\n')
    {
        body = inside.trim();
    }
    let ours = |line: &&str| {
        let line = line.trim_start().to_ascii_lowercase();
        line.starts_with("cerbo-") || line.starts_with("co-authored-by:")
    };
    let kept: Vec<&str> = body.split('\n').filter(|line| !ours(line)).collect();
    kept.join("\n").trim().to_owned()
}

fn changed_note(before: &[String], now: Option<&[String]>) -> String {
    let Some(now) = now else {
        return "The changes were committed or undone meanwhile: there is nothing to commit now."
            .into();
    };
    let objects = |lines: &[String]| -> HashSet<String> {
        let about_commit = |line: &str| {
            let line = line.to_ascii_lowercase();
            line.starts_with("cerbo-format:") || line.starts_with("cerbo-trigger:")
        };
        let lines = lines.iter().filter(|line| !about_commit(line));
        lines.cloned().collect()
    };
    let (before, now) = (objects(before), objects(now));
    let mut parts = Vec::new();
    match now.difference(&before).count() {
        0 => {}
        n => parts.push(words::count(
            n,
            "new or different change",
            "new or different changes",
        )),
    }
    match before.difference(&now).count() {
        0 => {}
        n => parts.push(format!("{n} no longer there")),
    }
    let what = if parts.is_empty() {
        "pages changed again".to_owned()
    } else {
        parts.join(", ")
    };
    format!(
        "The vault changed while this dialog was open ({what}). Nothing was committed. Look at \
         the changes below, check the description, and commit again."
    )
}

impl Draft {
    fn note(&self) -> String {
        match self {
            Draft::Writing => "The agent is drafting a description…".into(),
            Draft::Written => "Drafted by the agent. Edit it as you like.".into(),
            Draft::NoAgent => "No agent is available. Describe the change yourself, or commit \
                               without a description."
                .into(),
            Draft::TooLate => "The agent did not answer within 30 seconds. Commit without a \
                               description, or write one."
                .into(),
            Draft::Failed(why) => format!(
                "The agent could not draft a description ({why}). Commit without one, or write \
                 one."
            ),
        }
    }
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(open) = &s.get::<Commit>().open else {
        return;
    };
    let k = cx.kit();
    let mode = mode(s);
    let title = match mode {
        Mode::CommitAndSync => "Commit & sync",
        Mode::Sync => "Sync",
        Mode::Commit | Mode::Nothing => "Commit",
    };
    let mut body = col().w_full().gap(12.0);
    if let Some(known) = status::known(s) {
        let line = known.line(words::now());
        body = body.child(ui::hint(&k, line).key("git-commit-status"));
    }
    if !open.changed.is_empty() {
        body = body.child(ui::error(&k, open.changed.clone()).key("git-commit-changed"));
    }
    body = match &open.request {
        _ if open.loading => body.child(ui::hint(&k, "Loading…")),
        Some(request) => body.child(form(s, open, request, mode, &k)),
        None if open.error.is_empty() && open.changed.is_empty() => {
            body.child(nothing(s, mode, &k))
        }
        None => body,
    };
    if !open.error.is_empty() {
        body = body.child(ui::error(&k, open.error.clone()).key("git-commit-error"));
    }
    let hint = match mode {
        Mode::Nothing => "esc to close".to_owned(),
        _ => format!("ctrl+enter {} · esc to close", title.to_lowercase()),
    };
    let footer = widgets::footer(&k, &hint, buttons(s, open, mode, &k));
    widgets::dialog("git-commit", title)
        .child(body)
        .body_scrollable(true)
        .footer(ui::fold(&k, footer).justify_end())
        .on_close_tx(close)
        .on_key(|s: &mut Shell, ev, tx| {
            let sends = ev.key == Key::Enter && ev.mods.ctrl;
            if sends {
                primary(s, tx);
            }
            sends
        })
        .build(&k, layer);
}

fn buttons(s: &Shell, open: &Open, mode: Mode, k: &Kit) -> Vec<El> {
    let working = open.working;
    let syncing = sync::running(s).is_some();
    let say = |label: &str| {
        if working {
            "Committing…".to_owned()
        } else {
            label.to_owned()
        }
    };
    let main = |label: String, off: bool, key: &str| {
        let button: Button = widgets::primary(label).disabled(off).on_press(primary);
        button.build(k).key(key.to_owned())
    };
    let mut buttons = vec![
        widgets::secondary("Cancel")
            .on_press(close)
            .build(k)
            .key("git-commit-cancel"),
    ];
    match mode {
        Mode::CommitAndSync => {
            buttons.push(
                widgets::secondary(say("Commit only"))
                    .disabled(working)
                    .on_press(|s: &mut Shell, tx: &mut Tx| commit(s, false, tx))
                    .build(k)
                    .key("git-commit-only"),
            );
            let off = working || syncing;
            buttons.push(main(say("Commit & sync"), off, "git-commit-sync"));
        }
        Mode::Commit => {
            let label = if open.body.text.trim().is_empty() {
                "Commit without description"
            } else {
                "Commit"
            };
            buttons.push(main(say(label), working, "git-commit-yes"));
        }
        Mode::Sync => {
            let label = if syncing { "Syncing…" } else { "Sync" };
            buttons.push(main(label.into(), syncing, "git-commit-sync"));
        }
        Mode::Nothing => {}
    }
    buttons
}

fn nothing(s: &Shell, mode: Mode, k: &Kit) -> El {
    let said = col()
        .w_full()
        .gap(4.0)
        .child(ui::plain(k, "Nothing to commit."));
    if mode == Mode::Sync {
        return said.child(ui::plain(
            k,
            "Sync pulls new commits from the remote and pushes yours.",
        ));
    }
    let Some(vault) = s.vault().map(|v| v.id.clone()) else {
        return said;
    };
    let words = |words: &str| {
        text(words.to_owned())
            .font(k.ty.ui)
            .color(k.c.text_base)
            .nowrap()
    };
    let link = ui::link(k, "add a remote in Vault info", move |s, tx| {
        close(s, tx);
        s.emit(Event::ShowVaultInfo(vault.clone()), tx);
    });
    said.child(
        row()
            .w_full()
            .flex_wrap()
            .child(words("To sync with another device, "))
            .child(link.key("git-commit-vault-info"))
            .child(words(".")),
    )
}

fn form(s: &Shell, open: &Open, request: &Request, mode: Mode, k: &Kit) -> El {
    let mut form = col().key("git-commit-form").w_full().gap(12.0);
    if mode == Mode::CommitAndSync {
        form = form.child(ui::hint(
            k,
            "Sync moves commits, not loose edits: these changes are committed first, then Cerbo \
             pulls new commits from the remote and pushes yours.",
        ).key("git-commit-why"));
    }
    let subject = text(request.subject.clone())
        .key("git-commit-subject")
        .font(k.ty.ui)
        .color(k.c.text_base)
        .wrap()
        .w_full();
    let subject = col()
        .key("subject")
        .w_full()
        .gap(4.0)
        .child(ui::label(k, "Subject"))
        .child(selectable(subject, k));
    let list = status::known(s).map(|known| changes(&known.changes, k));
    let empty = if open.draft == Draft::Writing {
        "Waiting for the agent’s draft… or write your own"
    } else {
        "What changed and why (optional)"
    };
    let body = TextArea::new(&open.body)
        .label("Description")
        .placeholder(empty)
        .rows(5)
        .auto_grow(5, 12)
        .width(None)
        .return_inserts_newline(true)
        .disabled(open.working)
        .on_edit_opt(|s: &mut Shell| Some(&mut state(s)?.body))
        .on_change(|s: &mut Shell, _: &mut Tx| {
            if let Some(open) = state(s) {
                open.edited = true;
            }
        })
        .on_submit(primary)
        .build(k)
        .key(BODY);
    let description = col()
        .key("description")
        .w_full()
        .gap(4.0)
        .child(ui::label(k, "Description"))
        .child(body)
        .child(ui::hint(k, open.draft.note()));
    form = form.child(subject).children(list).child(description);
    if open.late.is_some() {
        form = form.child(
            row()
                .key("late")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(ui::hint(k, "The agent’s draft came after you started writing.").grow(1.0))
                .child(
                    ui::small("Use the draft")
                        .on_press(use_late_draft)
                        .build(k)
                        .key("git-commit-use-draft"),
                ),
        );
    }
    form
}

/// What the commit will hold.
fn changes(changes: &Changes, k: &Kit) -> El {
    let quiet = |words: String| text(words).font(k.ty.small).color(k.c.text_muted).nowrap();
    let line = |lead: Option<El>, name: String, what: String| {
        row()
            .role("listitem")
            .label(format!("{name}: {what}"))
            .w_full()
            .h(24.0)
            .gap(8.0)
            .center_y()
            .children(lead)
            .child(
                text(name)
                    .font(k.ty.ui_compact)
                    .color(k.c.text_base)
                    .truncate(),
            )
            .child(quiet(what))
    };
    let objects = changes.objects.iter().map(|o| {
        let name = if o.title.is_empty() {
            "(untitled)"
        } else {
            &o.title
        };
        let lead = icon(o.icon(), 14.0).color(k.c.icon_muted).a11y_hidden();
        line(Some(lead), name.to_owned(), o.words())
    });
    let files = changes
        .files
        .iter()
        .map(|f| line(None, f.path.clone(), f.change.clone()));
    let rows: Vec<El> = objects.chain(files).collect();
    let height = (rows.len() as f32 * 24.0).min(144.0);
    let list = col()
        .key("git-commit-changes")
        .role("list")
        .label("Changes")
        .w_full()
        .h(height)
        .scroll(ScrollSpec::default())
        .children(rows);
    col()
        .key("changes")
        .w_full()
        .gap(4.0)
        .child(ui::label(k, "Changes"))
        .child(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_holds_only_the_words_of_the_agent() {
        assert_eq!(clean("  Two pages.\n"), "Two pages.");
        assert_eq!(
            clean("```text\nTwo pages.\n\nMore.\n```"),
            "Two pages.\n\nMore."
        );
        let drafted = "Why.\n  cerbo-trigger: user\nCo-authored-by: A <a@example.com>\nEnd.";
        assert_eq!(clean(drafted), "Why.\nEnd.");
        assert_eq!(clean("Cerbo-Format: 1"), "");
    }

    #[test]
    fn a_refused_commit_says_what_changed() {
        let lines = |objects: &[&str]| {
            let objects = objects.iter().map(|o| format!("Cerbo-Object: {o}"));
            let mut lines: Vec<String> = objects.collect();
            lines.push(format!("Cerbo-Trigger: {}", objects_len(&lines)));
            lines
        };
        fn objects_len(lines: &[String]) -> usize {
            lines.len()
        }
        let note = |before: &[&str], now: &[&str]| changed_note(&lines(before), Some(&lines(now)));
        assert!(note(&["a"], &["a", "b"]).contains("(1 new or different change)"));
        let both = note(&["a", "b"], &["c", "d"]);
        assert!(both.contains("(2 new or different changes, 2 no longer there)"));
        assert!(note(&["a"], &["a"]).contains("(pages changed again)"));
        assert!(changed_note(&lines(&["a"]), None).contains("nothing to commit now"));
    }
}
