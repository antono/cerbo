//! The list at the caret that completes links, emoji and types. Typing goes on
//! in the text; the list only follows it.

use std::sync::LazyLock;

use cerbo_core::uri;
use cerbruno_shell::{Shell, widgets};
use rune::text::Affinity;
use rune::{Align, Color, Cx, El, Key, KeyEvent, Side, TextStyle, Tx, el, row, text};
use rune_kit::{Kit, KitCx, PopupItem, PopupList};

use crate::format::Change;
use crate::trigger::{self, Kind, Trigger};
use crate::{FIELD, Write, change, links};

const OBJECTS: usize = 50;
const EMOJI: usize = 40;
const WIDTH: f32 = 420.0;

#[derive(Default)]
pub struct Picker {
    open: Option<Open>,
    /// The start of what was closed with Escape. It stays closed.
    dismissed: Option<usize>,
    /// The objects of the vault by title; `None` when they changed.
    index: Option<Vec<Entry>>,
    /// The change was no typing: something was undone.
    pub undoing: bool,
    /// The word that the keyboard had not finished at the last look.
    unfinished: Option<String>,
}

struct Open {
    trigger: Trigger,
    rows: Vec<Row>,
    selected: usize,
    /// Where the trigger is in the window, once that is known.
    place: Option<[f32; 4]>,
}

/// An object to link to, with what is looked for in lowercase.
struct Entry {
    uuid: String,
    title: String,
    path: String,
    kind: &'static str,
    low_title: String,
    /// The title, the type and the path, apart so that no match crosses them.
    low_all: String,
}

#[derive(Clone)]
struct Row {
    id: String,
    lead: String,
    label: String,
    trail: String,
    help: Option<String>,
    /// What is written in the place of the trigger.
    with: String,
}

/// The objects changed.
pub fn forget(s: &mut Shell) {
    s.get_mut::<Write>().picker.index = None;
}

/// Sort the objects before somebody asks for them.
pub fn prepare(s: &mut Shell) {
    if s.get::<Write>().picker.index.is_some() {
        return;
    }
    let objects = s.objects();
    let entries = objects.iter().filter(|e| !objects.is_temporary(&e.uuid));
    let mut index: Vec<Entry> = entries
        .map(|e| {
            let kind = e.object_type.label();
            let path = e.virtual_path.clone().unwrap_or_default();
            let low_title = e.title.to_lowercase();
            let low_all = format!(
                "{low_title}\0{}\0{}",
                kind.to_lowercase(),
                path.to_lowercase()
            );
            Entry {
                uuid: e.uuid.clone(),
                title: e.title.clone(),
                path,
                kind,
                low_title,
                low_all,
            }
        })
        .collect();
    index.sort_by(|a, b| (&a.low_title, &a.title).cmp(&(&b.low_title, &b.title)));
    s.get_mut::<Write>().picker.index = Some(index);
}

fn objects(index: &[Entry], query: &str, kind: Kind) -> Vec<Row> {
    let query = query.to_lowercase();
    let (first, rest): (Vec<&Entry>, Vec<&Entry>) = index
        .iter()
        .filter(|e| e.low_all.contains(&query))
        .partition(|e| e.low_title.starts_with(&query));
    let found = first.into_iter().chain(rest).take(OBJECTS);
    found.map(|e| object_row(e, kind)).collect()
}

fn object_row(e: &Entry, kind: Kind) -> Row {
    let address = uri::local(&e.uuid);
    let (with, help) = match kind {
        Kind::Address => (format!("{address})"), address),
        _ if e.path.is_empty() => (link(&e.title, &address), e.uuid.clone()),
        _ => (link(&e.title, &address), format!("{}/{}", e.path, e.title)),
    };
    Row {
        id: e.uuid.clone(),
        lead: format!("[{}]", e.kind),
        label: e.title.clone(),
        trail: e.path.clone(),
        help: Some(help),
        with,
    }
}

/// A Markdown link. Brackets in the title would end its text early.
pub fn link(title: &str, address: &str) -> String {
    let mut text = String::new();
    for c in title.chars() {
        if matches!(c, '[' | ']' | '\\') {
            text.push('\\');
        }
        text.push(c);
    }
    format!("[{text}]({address})")
}

/// `emoji.txt` lists the names GitHub knows, one name and its emoji per line
/// (from the crate `emojis`, MIT).
static NAMES: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
    let lines = include_str!("emoji.txt").lines();
    lines.filter_map(|line| line.split_once(' ')).collect()
});

fn emoji(query: &str) -> Vec<Row> {
    let query = query.to_lowercase();
    let found = starting_first(NAMES.iter(), &query, |(name, _)| (*name).to_owned());
    let rows = found.into_iter().take(EMOJI).map(|(name, emoji)| Row {
        id: (*name).to_owned(),
        lead: (*emoji).to_owned(),
        label: format!(":{name}:"),
        trail: String::new(),
        help: None,
        with: format!(":{name}:"),
    });
    rows.collect()
}

fn types(prefixes: &links::Prefixes, query: &str) -> Vec<Row> {
    let query = query.to_lowercase();
    let found = starting_first(prefixes.iter(), &query, |(prefix, _)| prefix.to_lowercase());
    let rows = found.into_iter().map(|(prefix, namespace)| Row {
        id: prefix.clone(),
        lead: String::new(),
        label: format!("{prefix}:"),
        trail: namespace.clone(),
        help: Some(namespace.clone()),
        with: format!("{prefix}:"),
    });
    rows.collect()
}

/// Those whose name has `query`, first the ones that start with it.
fn starting_first<T>(
    all: impl Iterator<Item = T>,
    query: &str,
    name: impl Fn(&T) -> String,
) -> Vec<T> {
    let found = all.filter(|one| name(one).contains(query));
    let (mut first, rest): (Vec<T>, Vec<T>) = found.partition(|one| name(one).starts_with(query));
    first.extend(rest);
    first
}

/// Rune does not tell about a word that the keyboard has not finished.
pub fn follow_unfinished(s: &mut Shell, tx: &mut Tx) -> bool {
    let word = s.doc().and_then(|d| d.edit().preedit()).map(|(w, _)| w);
    if word == s.get::<Write>().picker.unfinished.as_deref() {
        return false;
    }
    let word = word.map(str::to_owned);
    let typed = word.is_some();
    s.get_mut::<Write>().picker.unfinished = word;
    follow(s, typed, tx);
    true
}

/// The text or the caret changed. Only typing opens a list.
pub fn follow(s: &mut Shell, typed: bool, tx: &mut Tx) {
    let trigger = wanted(s);
    let picker = &mut s.get_mut::<Write>().picker;
    let Some(trigger) = trigger else {
        picker.dismissed = None;
        picker.open = None;
        return;
    };
    let start = trigger.range.start;
    if picker.dismissed == Some(start) {
        return;
    }
    picker.dismissed = None;
    let same = |open: &Open| open.trigger.kind == trigger.kind && open.trigger.range.start == start;
    let going_on = picker.open.as_ref().is_some_and(same);
    if !typed && !going_on {
        picker.open = None;
        return;
    }
    if going_on
        && picker
            .open
            .as_ref()
            .is_some_and(|open| open.trigger == trigger)
    {
        return;
    }
    let place = picker
        .open
        .take()
        .filter(|_| going_on)
        .and_then(|open| open.place);
    if matches!(trigger.kind, Kind::Link | Kind::Address) {
        prepare(s);
    }
    let write = s.get::<Write>();
    let query = &trigger.query;
    let rows = match trigger.kind {
        Kind::Link | Kind::Address => objects(
            write.picker.index.as_deref().unwrap_or_default(),
            query,
            trigger.kind,
        ),
        Kind::Emoji => emoji(query),
        Kind::Mention => types(&write.prefixes, query),
    };
    s.get_mut::<Write>().picker.open = Some(Open {
        trigger,
        rows,
        selected: 0,
        place,
    });
    tx.text_caret_geometry(
        FIELD,
        start,
        Affinity::Downstream,
        move |s: &mut Shell, at, _| {
            if let (Some(at), Some(open)) = (at, &mut s.get_mut::<Write>().picker.open) {
                open.place = Some(at.rect);
            }
        },
    );
}

/// What the text at the caret asks for.
fn wanted(s: &Shell) -> Option<Trigger> {
    let doc = s.doc()?;
    let edit = doc.edit();
    let (from, to) = edit.range();
    // An unfinished word stands in the place of what is selected.
    let word = edit.preedit().map(|(word, _)| word);
    if (from != to && word.is_none()) || edit.has_extra_carets() {
        return None;
    }
    let caret = from + word.map_or(0, str::len);
    let trigger = trigger::at(&edit.text_with_preedit(), caret)?;
    let mut sheet = s.get::<Write>().sheet.borrow_mut();
    sheet.show(doc.text());
    (!sheet.preview().in_code(from)).then_some(trigger)
}

pub fn close(s: &mut Shell) {
    let picker = &mut s.get_mut::<Write>().picker;
    picker.open = None;
    picker.dismissed = None;
}

/// Close the list when the text lost the focus; whether it did.
pub fn left(s: &mut Shell) -> bool {
    let focused = s.doc().is_some_and(|d| d.edit().focused);
    let open = s.get::<Write>().picker.open.is_some();
    if open && !focused {
        close(s);
    }
    open && !focused
}

impl Open {
    /// Only the list of links says that it found nothing.
    fn shown(&self) -> bool {
        !self.rows.is_empty() || matches!(self.trigger.kind, Kind::Link | Kind::Address)
    }
}

/// The keys of the list that is open.
pub fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods.cmd || ev.mods.alt || ev.mods.shift {
        return false;
    }
    let picker = &mut s.get_mut::<Write>().picker;
    let Some(open) = picker.open.as_mut().filter(|open| open.shown()) else {
        return false;
    };
    let count = open.rows.len();
    match ev.key {
        Key::Down if count > 0 => open.selected = (open.selected + 1) % count,
        Key::Up if count > 0 => open.selected = (open.selected + count - 1) % count,
        Key::Down | Key::Up => {}
        Key::Enter | Key::Tab if count > 0 => {
            let row = open.selected;
            choose(s, row, tx);
        }
        Key::Escape => {
            picker.dismissed = Some(open.trigger.range.start);
            picker.open = None;
        }
        _ => return false,
    }
    true
}

fn choose(s: &mut Shell, row: usize, tx: &mut Tx) {
    // The choice replaces the word too, so it has to be in the text.
    if let Some(edit) = s.doc_edit() {
        edit.finish_composition();
    }
    let Some(open) = s.get_mut::<Write>().picker.open.take() else {
        return;
    };
    let Some(row) = open.rows.into_iter().nth(row) else {
        return;
    };
    let range = open.trigger.range;
    let end = range.start + row.with.len();
    let made = Change {
        range,
        with: row.with,
        select: (end, end),
    };
    change(s, made, tx);
    tx.focus(FIELD, false);
}

/// The list, over everything else.
pub fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(open) = &s.get::<Write>().picker.open else {
        return;
    };
    let Some(place) = open.place.filter(|_| open.shown()) else {
        return;
    };
    let k = cx.kit();
    let links = matches!(open.trigger.kind, Kind::Link | Kind::Address);
    // The kit fills the row under the pointer like the chosen one. Here only the
    // chosen one is filled, and a pointer that moves chooses.
    let mut plain = Kit::clone(&k);
    plain.c.hover = Color::TRANSPARENT;
    // For a finger five rows, none of them cut.
    let height = match k.touch_controls() {
        true => 5.0 * widgets::target(&k, 0.0),
        false => 240.0,
    };
    let rows = open.rows.iter().enumerate();
    let rows = rows.map(|(at, row)| item(row, at == open.selected, &k));
    let mut list = PopupList::new("write-picker", "")
        .anchored_rect(place, Side::Bottom, Align::Start, 4.0)
        .open(true)
        .label("Suggestions")
        .width(WIDTH)
        .max_height(height)
        .empty_message("No objects found")
        .active((!open.rows.is_empty()).then_some(open.selected))
        .items(rows)
        .on_active(|s: &mut Shell, at| {
            if let Some(open) = &mut s.get_mut::<Write>().picker.open {
                open.selected = at;
            }
        })
        .on_choose(|s: &mut Shell, id, tx| {
            let open = s.get::<Write>().picker.open.as_ref();
            let row = open.and_then(|open| open.rows.iter().position(|row| row.id == id));
            if let Some(row) = row {
                choose(s, row, tx);
            }
        });
    if links {
        list = list.header(query(&open.trigger.query, &k));
    }
    list.build(&plain, layer);
}

/// Shows what is looked for. It is typed in the page.
fn query(query: &str, k: &Kit) -> El {
    let (words, color) = match query {
        "" => ("Search objects", k.c.text_faint),
        query => (query, k.c.text_base),
    };
    row()
        .key("write-picker-query")
        .role("searchbox")
        .label("Link search")
        .description(query.to_owned())
        .w_full()
        .px(12.0)
        .py(8.0)
        .child(text(words.to_owned()).font(k.ty.ui_compact).color(color))
}

fn item(choice: &Row, chosen: bool, k: &Kit) -> PopupItem {
    let small = |words: &str, color| {
        let font = TextStyle::new(12.0, 400.0).lh(16.0);
        text(words.to_owned()).font(font).color(color).truncate()
    };
    let mut item = PopupItem::new(choice.id.clone(), choice.label.clone());
    if chosen {
        // The first child of the row, so it is under the words.
        let fill = el()
            .key("write-picker-chosen")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radius(k.metrics.popup_row.map_or(k.radius.sm, |m| m.radius))
            .fill(k.c.hover)
            .a11y_hidden();
        item = item.leading(fill);
    }
    if !choice.trail.is_empty() {
        item = item.trailing(small(&choice.trail, k.c.text_faint).max_w(WIDTH / 2.0));
    }
    let label = text(choice.label.clone()).truncate();
    let label = match &choice.help {
        Some(help) => label.help(help.clone()),
        None => label.font(k.ty.ui_compact).color(k.c.text_base),
    };
    let lead = (!choice.lead.is_empty()).then(|| small(&choice.lead, k.c.text_muted));
    item.label_with(
        row()
            .min_w(0.0)
            .gap(8.0)
            .center_y()
            .children(lead)
            .child(label.grow(1.0).shrink()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_of_an_emoji_can_be_found() {
        let rows = emoji("smi");
        assert_eq!(rows[0].label, ":smile:");
        assert!(rows.len() <= EMOJI);
        let starting = rows
            .iter()
            .take_while(|r| r.label.starts_with(":smi"))
            .count();
        assert!(
            rows[starting..]
                .iter()
                .all(|r| !r.label.starts_with(":smi"))
        );
        assert!(rows[starting..].iter().all(|r| r.label.contains("smi")));
    }

    #[test]
    fn a_title_with_brackets_stays_the_text_of_the_link() {
        assert_eq!(link(r"a [b] \c", "x"), r"[a \[b\] \\c](x)");
    }
}
