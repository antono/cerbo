//! The list of what a sync could not merge, and the ways to resolve it. After
//! the last conflict the sync goes on by itself.

use std::collections::HashMap;
use std::time::Duration;

use cerbo_core::git::ConflictKind;
use cerbo_core::rpc::{Call, PageRef, RpcError};
use cerbruno_shell::{Colors, Lane, LinkStatus, Shell, icons, widgets};
use rune::{Cx, El, Key, KeyEvent, ScrollSpec, Span, TextEdit, Tx, col, row, text};
use rune_kit::{Kit, KitCx, TextArea};
use serde_json::Value;
use similar::{ChangeTag, TextDiff};

use crate::hunks::{self, Choice, Segment};
use crate::{agents, json, status, sync, ui, words};

/// How often the list is read again: an agent may resolve something, too.
const EVERY: f64 = 3.0;
const LIMIT: Duration = Duration::from_secs(600);
const COMMENT: &str = "git-conflicts-comment-text";

#[derive(Default)]
pub struct Conflicts {
    open: Option<Open>,
}

struct Open {
    vault: String,
    /// `None` when no sync is stopped, or until it is known.
    list: Option<List>,
    loaded: bool,
    reading: bool,
    /// When to read again, on the window's clock.
    due: f64,
    /// A resolve or the abort runs.
    busy: bool,
    error: String,
    /// An agent could merge.
    agent: bool,
    commenting: bool,
    comment: TextEdit,
    /// The agent was asked.
    asked: bool,
    /// "Abort sync…" was pressed once.
    aborting: bool,
    /// What is decided so far in the text of an object, one entry for each
    /// place.
    choices: HashMap<String, Vec<Option<Choice>>>,
}

type ConflictId = (String, ConflictKind);

struct List {
    branch: String,
    remote_commits: usize,
    /// A step stopped half-way, so the sync can only be aborted.
    interrupted: bool,
    conflicts: Vec<Conflict>,
}

struct Conflict {
    /// A uuid, or the path of a file outside the objects.
    object: String,
    title: String,
    kind: ConflictKind,
    /// `local` or `remote`
    deleted_on: Option<String>,
    properties: Vec<String>,
    /// The page cut at the places to decide; empty when it is no text or a
    /// side of it is not known.
    segments: Vec<Segment>,
}

impl List {
    fn read(v: &Value) -> Option<List> {
        (!v.is_null()).then(|| List {
            branch: json::text(v, "branch"),
            remote_commits: json::number(v, "remote_commits").unwrap_or(0),
            interrupted: v["interrupted"] == true,
            conflicts: json::list(v, "conflicts").map(Conflict::read).collect(),
        })
    }
}

impl Conflict {
    fn read(v: &Value) -> Conflict {
        let kind = match v["kind"].as_str() {
            Some("title") => ConflictKind::Title,
            Some("property") => ConflictKind::Property,
            Some("deleted") => ConflictKind::Deleted,
            _ => ConflictKind::Text,
        };
        let segments = match (v["local"].as_str(), v["remote"].as_str()) {
            (Some(local), Some(remote)) if kind == ConflictKind::Text => {
                hunks::segments(v["merged"].as_str(), local, remote)
            }
            _ => Vec::new(),
        };
        Conflict {
            object: json::text(v, "object"),
            title: json::text(v, "title"),
            kind,
            deleted_on: json::maybe(v, "deleted_on"),
            properties: json::texts(v, "properties"),
            segments,
        }
    }

    fn id(&self) -> ConflictId {
        (self.object.clone(), self.kind)
    }

    /// What it is about, for a person.
    fn words(&self) -> String {
        let kind = match (self.kind, self.deleted_on.as_deref()) {
            (ConflictKind::Text, _) => "Text conflict",
            (ConflictKind::Title, _) => "Title conflict",
            (ConflictKind::Property, _) => "Other property conflict",
            (ConflictKind::Deleted, Some("local")) => "Deleted here, edited on the remote",
            (ConflictKind::Deleted, Some("remote")) => "Deleted on the remote, edited here",
            (ConflictKind::Deleted, _) => "Deleted on one side",
        };
        if self.properties.is_empty() {
            kind.to_owned()
        } else {
            format!("{kind}: {}", self.properties.join(", "))
        }
    }

    /// The buttons that take the local side and the one of the remote.
    fn sides(&self) -> (&'static str, &'static str) {
        match (self.kind, self.deleted_on.as_deref()) {
            (ConflictKind::Deleted, Some("remote")) => ("Keep the edited page", "Trash it"),
            (ConflictKind::Deleted, Some("local")) => ("Trash it", "Keep the edited page"),
            _ => ("Take mine", "Take theirs"),
        }
    }
}

fn state<'a>(s: &'a mut Shell, vault: &str) -> Option<&'a mut Open> {
    let open = s.get_mut::<Conflicts>().open.as_mut();
    open.filter(|o| o.vault == vault)
}

fn current(s: &mut Shell) -> Option<&mut Open> {
    s.get_mut::<Conflicts>().open.as_mut()
}

pub fn open(s: &mut Shell, vault: String, tx: &mut Tx) {
    s.close_dialogs(tx);
    s.get_mut::<Conflicts>().open = Some(Open {
        vault: vault.clone(),
        list: None,
        loaded: false,
        reading: false,
        due: 0.0,
        busy: false,
        error: String::new(),
        agent: false,
        commenting: false,
        comment: TextEdit::default(),
        asked: false,
        aborting: false,
        choices: HashMap::new(),
    });
    s.modal(true);
    look_again(s, &vault);
    s.spawn(
        Lane::Daemon,
        |b| agents::available(b).is_some(),
        move |s, there, _| {
            if let Some(open) = state(s, &vault) {
                open.agent = there;
            }
        },
    );
}

pub fn close(s: &mut Shell, _: &mut Tx) {
    if s.get_mut::<Conflicts>().open.take().is_some() {
        s.modal(false);
    }
}

/// Read the list of this vault again if it is open.
pub fn look_again(s: &mut Shell, vault: &str) {
    let Some(open) = state(s, vault).filter(|o| !o.reading) else {
        return;
    };
    open.reading = true;
    let (vault, id) = (vault.to_owned(), vault.to_owned());
    s.spawn(
        Lane::Daemon,
        move |b| b.daemon().call(Call::GitConflicts { vault: id }),
        move |s, list, tx| {
            let Some(open) = state(s, &vault) else { return };
            open.reading = false;
            open.loaded = true;
            open.due = tx.clock() + EVERY;
            match list {
                Ok(list) => {
                    open.list = List::read(&list);
                    if open.list.is_none() {
                        sync::none_stopped(s, &vault);
                    }
                }
                Err(e) => open.error = e.message,
            }
        },
    );
}

pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let running = sync::running(s).is_some();
    let Some(open) = current(s).filter(|o| !o.busy && !o.reading && !running) else {
        return false;
    };
    if clock < open.due {
        tx.wake_at(open.due);
        return false;
    }
    let vault = open.vault.clone();
    look_again(s, &vault);
    false
}

/// The sync that went on failed. False when nobody sees it here.
pub fn sync_failed(s: &mut Shell, vault: &str, why: &str) -> bool {
    let Some(open) = state(s, vault) else {
        return false;
    };
    why.clone_into(&mut open.error);
    look_again(s, vault);
    true
}

/// Resolve `id` by a side (`ours`, `theirs`) or with a text.
fn resolve(s: &mut Shell, id: ConflictId, side: Option<&'static str>, content: Option<String>) {
    let running = sync::running(s).is_some();
    let Some(open) = current(s).filter(|o| !o.busy && !running) else {
        return;
    };
    open.busy = true;
    open.error.clear();
    let vault = open.vault.clone();
    let hold = s.hold_saves("resolve");
    let call = Call::GitResolve {
        vault: vault.clone(),
        object: id.0,
        resolution: side.map(str::to_owned),
        content,
        kind: Some(id.1),
    };
    s.spawn(
        Lane::Free,
        move |b| {
            let _hold = hold;
            b.daemon().call_slow(call, LIMIT)
        },
        move |s, resolved, _| resolved_one(s, &vault, resolved),
    );
}

fn resolved_one(s: &mut Shell, vault: &str, resolved: Result<Value, RpcError>) {
    if let Some(open) = state(s, vault) {
        open.busy = false;
    }
    if s.vault().is_some_and(|v| v.id == vault) {
        s.reload_objects();
        status::refresh(s);
    }
    match resolved {
        Ok(report) if json::list(&report, "remaining").next().is_none() => {
            if let Some(list) = state(s, vault).and_then(|o| o.list.as_mut()) {
                list.conflicts.clear();
            }
            sync::resume(s, vault.to_owned());
        }
        Ok(_) => look_again(s, vault),
        Err(e) => match state(s, vault) {
            Some(open) => {
                open.error = e.message;
                look_again(s, vault);
            }
            None => s.fail("Could not resolve the conflict", e.message),
        },
    }
}

fn abort(s: &mut Shell, _: &mut Tx) {
    let Some(open) = current(s).filter(|o| !o.busy) else {
        return;
    };
    open.busy = true;
    open.aborting = false;
    open.error.clear();
    let vault = open.vault.clone();
    let hold = s.hold_saves("abort");
    let call = Call::GitAbort {
        vault: vault.clone(),
    };
    s.spawn(
        Lane::Free,
        move |b| {
            let _hold = hold;
            b.daemon().call_slow(call, LIMIT)
        },
        move |s, aborted, tx| {
            if s.vault().is_some_and(|v| v.id == vault) {
                s.reload_objects();
                status::refresh(s);
            }
            match (aborted, state(s, &vault)) {
                (Ok(_), open) => {
                    if open.is_some() {
                        close(s, tx);
                    }
                    sync::aborted(s, &vault);
                }
                (Err(e), Some(open)) => {
                    open.busy = false;
                    open.error = e.message;
                }
                (Err(e), None) => s.fail("Could not abort the sync", e.message),
            }
        },
    );
}

fn finish(s: &mut Shell, _: &mut Tx) {
    if let Some(open) = current(s) {
        open.error.clear();
        let vault = open.vault.clone();
        sync::resume(s, vault);
    }
}

/// Hand every conflict to an agent, with what the person says about them.
fn ask_agent(s: &mut Shell, _: &mut Tx) {
    let Some(open) = current(s).filter(|o| !o.busy) else {
        return;
    };
    let Some(list) = open.list.as_ref().filter(|l| !l.conflicts.is_empty()) else {
        return;
    };
    let prompt = agent_prompt(&list.conflicts, &open.comment.text);
    let objects = list.conflicts.iter().filter(|c| is_uuid(&c.object));
    let context = objects.map(|c| PageRef {
        path: c.object.clone(),
        title: c.title.clone(),
        ..PageRef::default()
    });
    let context: Vec<PageRef> = context.collect();
    let vault = open.vault.clone();
    open.busy = true;
    open.error.clear();
    s.show_tab(Some("agent"));
    let id = vault.clone();
    s.spawn(
        Lane::Free,
        move |b| agents::send(b, &id, prompt, context),
        move |s, sent, _| {
            let Some(open) = state(s, &vault) else { return };
            open.busy = false;
            match sent {
                Ok(()) => {
                    open.asked = true;
                    open.commenting = false;
                    open.comment = TextEdit::default();
                }
                Err(why) => open.error = format!("The agent could not be asked. {why}"),
            }
        },
    );
}

fn is_uuid(object: &str) -> bool {
    object.len() == 36 && object.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Names and titles may come from the remote: they are quoted, as they are no
/// words of the person.
fn agent_prompt(conflicts: &[Conflict], comment: &str) -> String {
    let quoted = |text: &str| Value::from(text).to_string();
    let count = words::count(conflicts.len(), "conflict", "conflicts");
    let mut lines = vec![
        format!(
            "A sync of this vault stopped on {count}. Please merge: resolve every open conflict \
             listed here."
        ),
        String::new(),
    ];
    lines.extend(conflicts.iter().map(|c| {
        let kind = match c.kind {
            ConflictKind::Deleted => "deleted-on-one-side",
            kind => kind.as_str(),
        };
        let (object, title) = (quoted(&c.object), quoted(&c.title));
        format!("- {kind} conflict of the object {object} (titled {title})")
    }));
    lines.push(String::new());
    lines.push(
        "Call git_sync to read the open conflicts with their base, local and remote texts, then \
         resolve each one with\ngit_resolve: `ours`, `theirs`, or for a text conflict the merged \
         page text. Keep the changes of both sides\nwherever they do not contradict each other, \
         and never leave conflict markers in a text. Do not abort the sync.\nWhen you are done, \
         say in a few words how you resolved each conflict."
            .into(),
    );
    let comment = comment.trim();
    if !comment.is_empty() {
        lines.push(String::new());
        lines.push("My instructions for this merge:".into());
        lines.push(comment.to_owned());
    }
    lines.join("\n")
}

fn choose(s: &mut Shell, object: &str, place: usize, choice: Option<Choice>) {
    let Some(open) = current(s) else { return };
    let choices = open.choices.entry(object.to_owned()).or_default();
    if choices.len() <= place {
        choices.resize(place + 1, None);
    }
    choices[place] = choice;
}

/// Escape closes the innermost first.
fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(open) = current(s) else { return false };
    match ev.key {
        Key::Escape if open.commenting => open.commenting = false,
        Key::Escape if open.aborting => open.aborting = false,
        Key::Enter if open.commenting && ev.mods.ctrl => ask_agent(s, tx),
        _ => return false,
    }
    true
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(open) = &s.get::<Conflicts>().open else {
        return;
    };
    let k = cx.kit();
    let running = sync::running(s).is_some();
    let working = open.busy || running;
    let mut body = col().w_full().gap(12.0);
    match &open.list {
        None if open.loaded => {
            body = body.child(ui::hint(&k, "No sync is stopped on conflicts.").key("none"));
        }
        None => body = body.child(ui::hint(&k, "Loading…").key("loading")),
        Some(list) if list.interrupted => {
            body = body.child(ui::error(
                &k,
                "A step of this sync stopped half-way. Abort the sync to put the vault back as it \
                 was before it.",
            ).key("half"));
        }
        Some(list) if list.conflicts.is_empty() => {
            body = body.child(
                ui::hint(
                    &k,
                    if running {
                        "Making the merge commit and pushing…"
                    } else {
                        "Every conflict is resolved."
                    },
                )
                .key("resolved"),
            );
        }
        Some(list) => {
            let (commits, alone) = match list.remote_commits {
                1 => ("commit".to_owned(), "itself"),
                n => (format!("{n} commits"), "themselves"),
            };
            body = body.child(
                ui::hint(
                    &k,
                    format!(
                        "The remote’s {commits} could not be merged into {} by {alone}. Nothing \
                     was committed or pushed. Resolve each conflict; the sync then goes on.",
                        list.branch
                    ),
                )
                .key("intro"),
            );
            if open.asked {
                body = body.child(
                    ui::plain(
                        &k,
                        "Asked the agent to merge. Each conflict it resolves leaves this list.",
                    )
                    .key("asked"),
                );
            }
            let conflicts = list.conflicts.iter();
            body = body.children(conflicts.map(|c| conflict_view(open, c, working, &k)));
        }
    }
    if !open.error.is_empty() {
        body = body.child(ui::error(&k, open.error.clone()).key("error"));
    }
    if open.commenting {
        body = body.child(comment_view(open, working, &k));
    }
    let (_, height) = widgets::room(cx);
    let mut body = col()
        .key("git-conflicts-list")
        .w_full()
        .max_h((height - 180.0).max(200.0))
        .scroll(ScrollSpec::default())
        .child(body);
    if k.touch_controls() {
        // The buttons below may need several lines.
        body = body.shrink().min_h(0.0);
    }
    let mut dialog = widgets::dialog("git-conflicts", "Sync conflicts")
        .width(860.0)
        .child(body)
        .footer(footer(s, open, working, &k))
        .on_close_tx(close)
        .on_key(on_key);
    if open.commenting {
        // A click beside it would throw the comment away.
        dialog = dialog.click_outside(false);
    }
    dialog.build(&k, layer);
}

fn footer(s: &Shell, open: &Open, working: bool, k: &Kit) -> El {
    let mut left = row().gap(8.0).center_y();
    let mut right = row().gap(8.0).center_y();
    // With fingers both parts may need lines of their own. They stay the same
    // elements: the first touch must not lose the button it is on.
    let touch = k.touch_controls();
    if touch {
        left = left.flex_wrap();
        right = right.flex_wrap().justify_end().grow(1.0);
    } else {
        left = left.grow(1.0);
    }
    if let Some(list) = &open.list {
        if open.aborting {
            let mut question = text("Put the vault back as it was before this sync?")
                .font(k.ty.ui_compact)
                .color(k.c.text_muted);
            if touch {
                question = question.wrap().w_full();
                left = left.w_full();
            }
            left = left
                .child(question)
                .child(
                    widgets::danger(k, "Abort sync")
                        .disabled(working)
                        .on_press(abort)
                        .build(k)
                        .key("git-conflicts-abort-yes"),
                )
                .child(
                    widgets::secondary("Keep")
                        .on_press(|s: &mut Shell, _: &mut Tx| {
                            if let Some(open) = current(s) {
                                open.aborting = false;
                            }
                        })
                        .build(k)
                        .key("git-conflicts-keep"),
                );
        } else {
            left = left.child(
                widgets::secondary("Abort sync…")
                    .disabled(working)
                    .on_press(|s: &mut Shell, _: &mut Tx| {
                        if let Some(open) = current(s) {
                            open.aborting = true;
                        }
                    })
                    .build(k)
                    .key("git-conflicts-abort"),
            );
        }
        let linked = matches!(s.link(), LinkStatus::Connected { .. });
        let in_window = s.vault().is_some_and(|v| v.id == open.vault);
        let can_ask = open.agent && linked && in_window && !open.commenting;
        if !list.interrupted && !list.conflicts.is_empty() && can_ask {
            right = right.child(
                widgets::secondary("Merge with agent…")
                    .icon(&icons::BOT)
                    .disabled(working)
                    .on_press(|s: &mut Shell, tx: &mut Tx| {
                        if let Some(open) = current(s) {
                            open.commenting = true;
                            tx.focus_when_shown(COMMENT, true);
                        }
                    })
                    .build(k)
                    .key("git-conflicts-agent"),
            );
        }
        if !list.interrupted && list.conflicts.is_empty() && !working {
            right = right.child(
                widgets::primary("Finish sync")
                    .on_press(finish)
                    .build(k)
                    .key("git-conflicts-finish"),
            );
        }
    }
    let right = right.child(
        widgets::secondary("Close")
            .on_press(close)
            .build(k)
            .key("git-conflicts-close"),
    );
    let both = row().w_full().gap(8.0).center_y();
    ui::fold(k, both).child(left).child(right)
}

fn comment_view(open: &Open, working: bool, k: &Kit) -> El {
    let count = open.list.as_ref().map_or(0, |l| l.conflicts.len());
    let which = match count {
        1 => "this conflict".to_owned(),
        n => format!("these {n} conflicts"),
    };
    let name = format!("Comment for the agent (optional): how should it merge {which}?");
    let field = TextArea::new(&open.comment)
        .label(name.clone())
        .placeholder("For example: keep my wording, but take the remote’s new sections.")
        .rows(3)
        .width(None)
        .return_inserts_newline(true)
        .disabled(working)
        .on_edit_opt(|s: &mut Shell| Some(&mut current(s)?.comment))
        .on_submit(ask_agent)
        .on_key_preview(on_key)
        .build(k)
        .key(COMMENT);
    let buttons = [
        widgets::secondary("Cancel")
            .on_press(|s: &mut Shell, _: &mut Tx| {
                if let Some(open) = current(s) {
                    open.commenting = false;
                }
            })
            .build(k)
            .key("git-conflicts-agent-cancel"),
        widgets::primary("Send to agent")
            .disabled(working)
            .on_press(ask_agent)
            .build(k)
            .key("git-conflicts-agent-send"),
    ];
    col()
        .key("git-conflicts-comment")
        .w_full()
        .gap(8.0)
        .child(ui::label(k, name).wrap().w_full())
        .child(field)
        .child(row().w_full().gap(8.0).justify_end().children(buttons))
}

fn conflict_view(open: &Open, c: &Conflict, working: bool, k: &Kit) -> El {
    let (ours, theirs) = c.sides();
    let side = |label: &'static str, side: &'static str| {
        let id = c.id();
        ui::small(label)
            .disabled(working)
            .on_press(move |s: &mut Shell, _: &mut Tx| resolve(s, id.clone(), Some(side), None))
            .build(k)
            .key(format!("git-{side}-{}-{}", c.kind.as_str(), c.object))
    };
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            ui::beside(k, col())
                .child(
                    text(c.title.clone())
                        .font(k.ty.ui_medium)
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(
                    text(c.words())
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .truncate(),
                ),
        )
        .child(side(ours, "ours"))
        .child(side(theirs, "theirs"));
    let mut body = col()
        .key(format!("git-conflict-{}-{}", c.kind.as_str(), c.object))
        .role("group")
        .label(format!("{}: {}", c.title, c.words()))
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(k.radius.md)
        .border(1.0, k.c.border_base)
        .child(ui::fold(k, head));
    if !c.segments.is_empty() {
        body = body.children(review(open, c, working, k));
    }
    body
}

/// The page around the places to decide, and the button that uses the result.
fn review(open: &Open, c: &Conflict, working: bool, k: &Kit) -> [El; 3] {
    let id = c.id();
    let none = Vec::new();
    let choices = open.choices.get(&c.object).unwrap_or(&none);
    let total = hunks::places(&c.segments);
    let decided = choices.iter().take(total).flatten().count();
    let quiet = |words: String| text(words).font(k.ty.small).color(k.c.text_muted);
    let ink = |words: &'static str, color| text(words).font(k.ty.small).color(color);
    let mine = ink("this machine’s", k.c.danger.fg);
    let legend = row()
        .w_full()
        .gap(8.0)
        .child(mine.strikes(vec![(0, "this machine’s".len(), None)]))
        .child(ink("the remote’s", k.c.success.fg))
        .child(row().grow(1.0))
        .child(quiet(format!("{decided} of {total} decided")));

    let mut place = 0;
    let last = c.segments.len() - 1;
    let mut parts = Vec::new();
    for (i, segment) in c.segments.iter().enumerate() {
        match segment {
            Segment::Same(words) => {
                let cut = hunks::cut(words, i > 0, i < last);
                let text = |words: &str| {
                    text(words.strip_suffix('\n').unwrap_or(words).to_owned())
                        .font(k.ty.mono)
                        .color(k.c.text_muted)
                        .wrap_anywhere()
                        .w_full()
                };
                if !cut.head.is_empty() {
                    parts.push(text(&cut.head));
                }
                if cut.hidden > 0 {
                    let lines = words::count(cut.hidden, "unchanged line", "unchanged lines");
                    parts.push(quiet(format!("⋯ {lines}")));
                }
                if !cut.tail.is_empty() {
                    parts.push(text(&cut.tail));
                }
            }
            Segment::Place { local, remote } => {
                let spot = Spot {
                    object: &c.object,
                    place,
                    total,
                    choice: choices.get(place).copied().flatten(),
                    working,
                };
                parts.push(spot.view(local, remote, k));
                place += 1;
            }
        }
    }
    let page = col()
        .role("document")
        .label(format!("Conflicting text of {}", c.title))
        .w_full()
        .gap(6.0)
        .children(parts);

    let result = hunks::resolved(&c.segments, choices);
    let mut last_line = row().w_full().gap(8.0).center_y().justify_end();
    if result.is_none() {
        last_line = last_line.child(quiet("Decide every conflict to use the text.".into()));
    }
    let button = widgets::primary("Use this text")
        .disabled(working || result.is_none())
        .on_press(move |s: &mut Shell, _: &mut Tx| {
            if let Some(text) = &result {
                resolve(s, id.clone(), None, Some(text.clone()));
            }
        })
        .build(k)
        .key(format!("git-use-{}", c.object));
    [legend, page, ui::fold(k, last_line.child(button))]
}

/// One place of a page to decide.
struct Spot<'a> {
    object: &'a str,
    place: usize,
    total: usize,
    choice: Option<Choice>,
    working: bool,
}

impl Spot<'_> {
    fn view(&self, local: &str, remote: &str, k: &Kit) -> El {
        let mut name = format!("Conflict {} of {}", self.place + 1, self.total);
        let label = name.clone();
        if let Some(choice) = self.choice {
            name += match choice {
                Choice::Remote => " · Accepted: the remote’s text",
                Choice::Local => " · Rejected: this machine’s text kept",
                Choice::Both => " · Both kept",
            };
        }
        let name = text(name)
            .font(k.ty.small_medium)
            .color(k.c.text_base)
            .grow(1.0);
        let name = if k.touch_controls() {
            ui::beside(k, name.wrap())
        } else {
            name
        };
        let mut bar = row().w_full().gap(8.0).center_y().child(name);
        bar = if self.choice.is_some() {
            bar.child(self.button("Undo", "Decide again", Some(&icons::UNDO2), None, k))
        } else {
            let accept = "Take the remote’s text here";
            let reject = "Keep this machine’s text here";
            let both = "Keep this machine’s text, then the remote’s";
            bar.child(self.button(
                "Accept",
                accept,
                Some(&icons::CHECK),
                Some(Choice::Remote),
                k,
            ))
            .child(self.button("Reject", reject, Some(&icons::X), Some(Choice::Local), k))
            .child(self.button("Keep both", both, None, Some(Choice::Both), k))
        };
        let words = match self.choice {
            Some(choice) => {
                let chosen = hunks::chosen(local, remote, choice);
                text(chosen.strip_suffix('\n').unwrap_or(&chosen).to_owned())
            }
            None => word_diff(local, remote, k),
        };
        let edge = if self.choice.is_some() {
            k.c.border_base
        } else {
            k.ext::<Colors>().context.amber
        };
        col()
            .key(format!("git-place-{}-{}", self.place, self.object))
            .role("group")
            .label(label)
            .w_full()
            .padding(8.0)
            .gap(6.0)
            .radius(k.radius.sm)
            .border(1.0, edge)
            .child(ui::fold(k, bar))
            .child(
                words
                    .font(k.ty.mono)
                    .color(k.c.text_base)
                    .wrap_anywhere()
                    .w_full(),
            )
    }

    fn button(
        &self,
        label: &str,
        help: &str,
        icon: Option<&'static rune::Icon>,
        choice: Option<Choice>,
        k: &Kit,
    ) -> El {
        let (object, place) = (self.object.to_owned(), self.place);
        let mut button = ui::small(label)
            .disabled(self.working)
            .on_press(move |s: &mut Shell, _: &mut Tx| choose(s, &object, place, choice));
        if let Some(icon) = icon {
            button = button.icon(icon);
        }
        let name = label.to_lowercase().replace(' ', "-");
        button
            .build(k)
            .help(help.to_owned())
            .key(format!("git-{name}-{place}-{}", self.object))
    }
}

/// Both texts in one: what only this machine has is struck, what only the
/// remote has is green.
fn word_diff(local: &str, remote: &str, k: &Kit) -> El {
    let diff = TextDiff::from_words(local, remote);
    let mut all = String::new();
    let mut spans: Vec<Span> = Vec::new();
    let mut strikes = Vec::new();
    for change in diff.iter_all_changes() {
        let start = all.len();
        all.push_str(change.value());
        let span = Span::new(start, all.len());
        match change.tag() {
            ChangeTag::Equal => {}
            ChangeTag::Delete => {
                strikes.push((start, all.len(), None));
                spans.push(span.color(k.c.danger.fg).bg(k.c.danger.bg, 2.0));
            }
            ChangeTag::Insert => {
                spans.push(span.color(k.c.success.fg).bg(k.c.success.bg, 2.0));
            }
        }
    }
    if all.ends_with('\n') {
        all.pop();
        let end = all.len();
        strikes.iter_mut().for_each(|s| s.1 = s.1.min(end));
        spans.iter_mut().for_each(|s| s.end = s.end.min(end as u32));
    }
    text(all).spans(spans).strikes(strikes)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_conflict_says_what_it_is() {
        let of = |v: Value| Conflict::read(&v);
        let deleted = |on: &str| of(json!({"kind": "deleted", "deleted_on": on}));
        assert_eq!(
            deleted("local").words(),
            "Deleted here, edited on the remote"
        );
        assert_eq!(deleted("local").sides().0, "Trash it");
        assert_eq!(
            deleted("remote").words(),
            "Deleted on the remote, edited here"
        );
        assert_eq!(deleted("remote").sides().0, "Keep the edited page");
        assert_eq!(
            of(json!({"kind": "deleted"})).words(),
            "Deleted on one side"
        );
        let property = of(json!({"kind": "property", "properties": ["a", "b"]}));
        assert_eq!(property.words(), "Other property conflict: a, b");
        assert_eq!(property.sides(), ("Take mine", "Take theirs"));
        assert!(property.segments.is_empty());
    }

    #[test]
    fn the_agent_gets_every_conflict_quoted() {
        let list = [
            Conflict::read(&json!({"kind": "text", "object": "137", "title": "a \"b\""})),
            Conflict::read(&json!({"kind": "deleted", "object": "vault/x", "title": "x"})),
        ];
        let prompt = agent_prompt(&list, "  mine first \n");
        assert!(prompt.starts_with("A sync of this vault stopped on 2 conflicts. Please merge"));
        assert!(prompt.contains(r#"- text conflict of the object "137" (titled "a \"b\"")"#));
        assert!(prompt.contains(r#"- deleted-on-one-side conflict of the object "vault/x""#));
        assert!(prompt.ends_with("My instructions for this merge:\nmine first"));
        assert!(!agent_prompt(&list[..1], " ").contains("My instructions"));
    }
}
