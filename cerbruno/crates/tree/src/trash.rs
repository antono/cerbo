//! The trash: its button with the number of objects, and the view that brings
//! them back or removes them for good.

use std::collections::HashSet;

use cerbo_core::rpc::Call;
use cerbo_core::trash;
use cerbruno_shell::{
    Colors, Confirm, How, Lane, Part, Place, Shell, Target, Viewer, Width, icons, widgets,
};
use chrono::{NaiveDateTime, Utc};
use rune::{Cx, El, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::{Kit, KitCx};
use serde_json::Value;

use crate::{state, writes};

/// How long a change of the list waits for the next one, in seconds.
const PAUSE: f64 = 0.3;

pub const BUTTON: Part = Part {
    place: Place::ToolbarEnd,
    order: 40,
    when: |s| s.vault().is_some(),
    view: button,
};

pub const VIEWER: Viewer = Viewer {
    id: "trash",
    fits: |_, target| (*target == Target::Trash).then_some(50),
    view,
    header: None,
    tabs: &[],
};

#[derive(Default)]
pub struct Trash {
    entries: Vec<Entry>,
    /// Why the list could not be read.
    unread: Option<String>,
    /// Why the last Restore or Empty failed.
    error: Option<String>,
    busy: Option<Busy>,
    /// When to read the list again, on the window's clock.
    due: Option<Due>,
}

enum Due {
    /// The clock is only known at the next tick.
    Asked,
    At(f64),
}

#[derive(PartialEq)]
enum Busy {
    /// The name of the entry.
    Restoring(String),
    Emptying,
}

struct Entry {
    uuid: String,
    kind: &'static str,
    title: String,
    deleted: String,
    /// The name of its folder in the trash.
    name: String,
}

impl Entry {
    fn read(value: &Value) -> Entry {
        let field = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
        Entry {
            uuid: field("uuid"),
            kind: kind(&field("kind")),
            title: Some(field("title"))
                .filter(|t| !t.is_empty())
                .unwrap_or("Untitled".into()),
            deleted: field("deleted"),
            name: field("entry"),
        }
    }
}

fn kind(name: &str) -> &'static str {
    match name {
        "attachment" => "Attachment",
        "view" => "View",
        "ontology" => "Ontology",
        "database" => "Database",
        "memory" => "Agent memory",
        "canvas" => "Canvas",
        _ => "Note",
    }
}

/// "deleted 5 min ago", from the time stamp in the name of an entry.
fn when(stamp: &str, now: NaiveDateTime) -> String {
    let stamp = stamp.split(['.', 'Z']).next().unwrap_or_default();
    let Ok(time) = NaiveDateTime::parse_from_str(stamp, "%Y%m%dT%H%M%S") else {
        return String::new();
    };
    let past = now - time;
    let ago = match (past.num_minutes(), past.num_hours(), past.num_days()) {
        (..1, _, _) => "just now".to_owned(),
        (minutes @ ..60, _, _) => format!("{minutes} min ago"),
        (_, hours @ ..24, _) => format!("{hours} h ago"),
        (_, _, 1) => "yesterday".to_owned(),
        (_, _, days @ ..7) => format!("{days} days ago"),
        _ => time.format("%Y-%m-%d").to_string(),
    };
    format!("deleted {ago}")
}

fn count_text(count: usize) -> String {
    match count {
        0 => "Trash is empty".to_owned(),
        1 => "Trash: 1 object".to_owned(),
        n => format!("Trash: {n} objects"),
    }
}

/// Read the trash in a moment: changes come in groups.
pub fn count_soon(s: &mut Shell, tx: &mut Tx) {
    s.get_mut::<Trash>().due.get_or_insert(Due::Asked);
    tx.wake_at(0.0);
}

pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let state = s.get_mut::<Trash>();
    let at = match state.due {
        None => return false,
        Some(Due::Asked) => clock + PAUSE,
        Some(Due::At(at)) => at,
    };
    if clock >= at {
        load(s);
        return true;
    }
    state.due = Some(Due::At(at));
    tx.wake_at(at);
    false
}

pub fn load(s: &mut Shell) {
    s.get_mut::<Trash>().due = None;
    s.spawn_vault(
        Lane::Files,
        |_, vault| trash::list(&vault.ctx()),
        |s, read, _| {
            let state = s.get_mut::<Trash>();
            match read {
                Ok(list) => {
                    let list = list.as_array().map(Vec::as_slice).unwrap_or_default();
                    state.entries = list.iter().map(Entry::read).collect();
                    state.unread = None;
                    s.facts_mut().trash = s.get::<Trash>().entries.len();
                }
                Err(e) => state.unread = Some(e),
            }
        },
    );
}

fn button(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let accent = k.ext::<Colors>().accent;
    let count = s.facts().trash;
    let open = *s.target() == Target::Trash;
    let mut button = row()
        .key("tree-trash")
        .role("button")
        .label(count_text(count))
        .help(count_text(count))
        .checked(open)
        .h(widgets::target(&k, 28.0))
        // As wide as its neighbours in the toolbar of a phone.
        .min_w(widgets::target(&k, 28.0).min(40.0))
        .px(if k.touch_controls() { 2.0 } else { 6.0 })
        .gap(4.0)
        .center()
        .radius(k.radius.md)
        .hover_fill(accent)
        .press_fill(k.c.pressed)
        .focusable(true)
        .on_press(|s: &mut Shell, tx: &mut Tx| {
            if *s.target() == Target::Trash {
                close(s, tx);
            } else {
                s.open(Target::Trash, How::Push, tx);
            }
        })
        .child(
            icon(&icons::TRASH2, 16.0)
                .color(k.c.text_base)
                .a11y_hidden(),
        );
    if open {
        button = button.fill(accent);
    }
    if count > 0 {
        let count = text(count.to_string())
            .font(k.ty.small)
            .color(k.c.text_muted);
        button = button.child(count.a11y_hidden());
    }
    button
}

/// Back to the object before the trash.
fn close(s: &mut Shell, tx: &mut Tx) {
    if s.can_go_back() {
        s.go_back(tx);
    } else {
        let first = state::first(s, "");
        s.open(first, How::Replace, tx);
    }
}

fn restore(s: &mut Shell, name: &str) {
    let state = s.get_mut::<Trash>();
    let Some(entry) = state.entries.iter().find(|e| e.name == name) else {
        return;
    };
    if state.busy.is_some() {
        return;
    }
    let uuid = entry.uuid.clone();
    state.busy = Some(Busy::Restoring(name.to_owned()));
    state.error = None;
    writes::write(
        s,
        move |vault| trash::restore(&vault.ctx(), &uuid),
        |s, done, _| {
            let state = s.get_mut::<Trash>();
            state.busy = None;
            state.error = done.err();
            load(s);
        },
    );
}

fn ask_empty(s: &mut Shell, tx: &mut Tx) {
    let count = s.get::<Trash>().entries.len();
    let objects = if count == 1 {
        "1 object".to_owned()
    } else {
        format!("{count} objects")
    };
    let mut text = format!(
        "{objects} will be removed from the trash for good. This cannot be undone from Cerbo."
    );
    if s.facts().git.is_some() {
        text.push_str(" Versions already committed stay in the vault's history.");
    }
    let ask = Confirm {
        title: "Empty the trash?".to_owned(),
        text,
        yes: "Empty trash".to_owned(),
        danger: true,
    };
    s.close_dialogs(tx);
    s.confirm(ask, |s, _| empty(s));
}

/// The daemon does it: it also refuses while a sync waits for the person.
fn empty(s: &mut Shell) {
    let state = s.get_mut::<Trash>();
    if state.busy.is_some() {
        return;
    }
    state.busy = Some(Busy::Emptying);
    state.error = None;
    writes::start(s, |s| {
        s.spawn_vault(
            Lane::Daemon,
            |backend, vault| {
                let vault = vault.id.clone();
                backend.daemon().call(Call::TrashEmpty { vault })
            },
            |s, done, tx| {
                let state = s.get_mut::<Trash>();
                state.busy = None;
                state.error = done.err().map(|e| e.message);
                load(s);
                s.written(tx);
            },
        );
    });
}

fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = &cx.kit();
    let state = s.get::<Trash>();
    let mut bar = row()
        .role("toolbar")
        .label("Trash")
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .child(
            icon(&icons::TRASH2, 14.0)
                .color(k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(text("Trash").font(k.ty.ui_medium).color(k.c.text_base))
        .child(el().grow(1.0));
    if !state.entries.is_empty() {
        let label = if state.busy == Some(Busy::Emptying) {
            "Emptying…"
        } else {
            "Empty trash"
        };
        let button = widgets::secondary(label)
            .icon(&icons::TRASH2)
            .disabled(state.busy.is_some())
            .on_press(ask_empty)
            .build(k);
        bar = bar.child(button.key("tree-trash-empty"));
    }
    let shut = widgets::secondary("Close").icon(&icons::X).on_press(close);
    bar = bar.child(shut.build(k).key("tree-trash-close"));

    let alert = |e: &String| {
        text(e.clone())
            .font(k.ty.ui)
            .color(k.c.danger.fg)
            .wrap()
            .role("alert")
    };
    let mut list = col()
        .w_full()
        .max_w(800.0)
        .gap(8.0)
        .children(state.error.as_ref().map(alert));
    if state.entries.is_empty() {
        list = list.child(match &state.unread {
            Some(e) => alert(e),
            None => text("The trash is empty.")
                .font(k.ty.ui)
                .color(k.c.text_muted),
        });
    }
    let now = Utc::now().naive_utc();
    let mut seen = HashSet::new();
    let small = k.touch_controls() && s.width() == Width::Narrow;
    for entry in &state.entries {
        let newest = seen.insert(&entry.uuid);
        list = list.child(line(entry, newest, &state.busy, now, small, k));
    }
    let list = col()
        .key("tree-trash-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .items_center()
        .scroll(ScrollSpec::default())
        .child(list);
    col()
        .key("tree-trash-view")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(bar)
        .child(k.scroll_bar(list))
}

/// `small` is for a phone: there the kind and the time stand below the title.
fn line(
    entry: &Entry,
    newest: bool,
    busy: &Option<Busy>,
    now: NaiveDateTime,
    small: bool,
    k: &Kit,
) -> El {
    let quiet = |words: String| text(words).font(k.ty.small).color(k.c.text_muted).nowrap();
    let line = row()
        .key(format!("tree-trash-{}", entry.name))
        .role("listitem")
        .label(format!("{}, {}", entry.title, entry.kind))
        .w_full()
        .min_h(44.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(k.radius.md)
        .border(1.0, k.c.border_base);
    let title = text(entry.title.clone())
        .font(k.ty.ui)
        .color(k.c.text_base)
        .truncate();
    let when = when(&entry.deleted, now);
    let line = if small {
        let about = [entry.kind, when.as_str()].into_iter();
        let about: Vec<&str> = about.filter(|w| !w.is_empty()).collect();
        let about = text(about.join(" · "))
            .font(k.ty.small)
            .color(k.c.text_muted)
            .truncate();
        let words = col().grow(1.0).min_w(0.0).child(title).child(about);
        line.py(6.0).child(words)
    } else {
        line.child(quiet(entry.kind.to_owned()).w(88.0))
            .child(title.grow(1.0).shrink().min_w(0.0))
            .child(quiet(when))
    };
    if !newest {
        // Restoring takes the newest copy, so an older one has no button.
        let help = "Restore brings back the newest copy of an object";
        return line.child(quiet("older copy".to_owned()).help(help));
    }
    let restoring = *busy == Some(Busy::Restoring(entry.name.clone()));
    let label = if restoring { "Restoring…" } else { "Restore" };
    let name = entry.name.clone();
    line.child(
        widgets::secondary(label)
            .icon(&icons::ROTATE_CCW)
            .disabled(busy.is_some())
            .on_press(move |s: &mut Shell, _: &mut Tx| restore(s, &name))
            .build(k),
    )
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeDelta};

    use super::*;

    #[test]
    fn says_when_an_object_was_deleted() {
        let day = NaiveDate::from_ymd_opt(2026, 3, 9).unwrap();
        let deleted = day.and_hms_opt(12, 0, 0).unwrap();
        let after = |past: TimeDelta| when("20260309T120000.000137Z", deleted + past);
        assert_eq!(after(TimeDelta::seconds(59)), "deleted just now");
        assert_eq!(after(TimeDelta::minutes(59)), "deleted 59 min ago");
        assert_eq!(after(TimeDelta::hours(23)), "deleted 23 h ago");
        assert_eq!(after(TimeDelta::hours(47)), "deleted yesterday");
        assert_eq!(after(TimeDelta::days(6)), "deleted 6 days ago");
        assert_eq!(after(TimeDelta::days(137)), "deleted 2026-03-09");
        assert_eq!(when("no time", deleted), "");
    }

    #[test]
    fn counts_in_words() {
        assert_eq!(count_text(0), "Trash is empty");
        assert_eq!(count_text(1), "Trash: 1 object");
        assert_eq!(count_text(137), "Trash: 137 objects");
    }
}
