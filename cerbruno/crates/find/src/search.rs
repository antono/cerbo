//! The search window: objects by title, pages by text after `?`, commands
//! after `>`.

use std::borrow::Cow;

use cerbo_core::object::ObjectEntry;
use cerbo_core::search_history::{self, Ranked};
use cerbo_core::semantic::hybrid::HybridHit;
use cerbo_core::{page, tree};
use cerbruno_shell::widgets::{self, Row};
use cerbruno_shell::{
    Action, Colors, How, Lane, Mode as PageMode, Shell, Target, TypingHold, icons,
};
use rune::{Cx, El, Icon, Key, KeyEvent, ScrollSpec, Span, TextEdit, Tx, col, el, hairline, icon};
use rune::{rich, row, text};
use rune_kit::{Kit, Spinner, TextInput};

use crate::text::{self as texts, Text};
use crate::window::{self, Frame, Window};
use crate::{commands, terms, titles};

const FIELD: &str = "find-search-field";

#[derive(Default)]
pub struct Search {
    edit: TextEdit,
    /// The query the results are for.
    asked: String,
    selected: usize,
    /// What was opened from here on this device, the best first.
    history: Vec<Ranked>,
    /// The view of all notes, which is no object the person made.
    default_view: Option<String>,
    pub text: Text,
    /// The commands run from here since the start, the last one first.
    recent: Vec<&'static str>,
}

impl Search {
    /// For another vault: only the commands stay the same.
    pub fn keeping_commands(old: &Search) -> Search {
        Search {
            recent: old.recent.clone(),
            ..Search::default()
        }
    }

    fn query(&self) -> Cow<'_, str> {
        self.edit.text_with_preedit()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Objects,
    Text,
    Commands,
}

impl Mode {
    const ALL: [Mode; 3] = [Mode::Objects, Mode::Text, Mode::Commands];

    /// The mode of a query and what it asks for.
    fn of(query: &str) -> (Mode, &str) {
        if let Some(term) = query.strip_prefix('>') {
            (Mode::Commands, term)
        } else if let Some(term) = query.strip_prefix('?') {
            (Mode::Text, term)
        } else {
            (Mode::Objects, query)
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Mode::Objects => "",
            Mode::Text => "?",
            Mode::Commands => ">",
        }
    }

    fn name(self) -> (&'static str, &'static Icon) {
        match self {
            Mode::Objects => ("Objects", &icons::FILE_TEXT),
            Mode::Text => ("Text", &icons::TEXT_SEARCH),
            Mode::Commands => ("Commands", &icons::COMMAND),
        }
    }

    /// The name of the field and what stands in it while it is empty.
    fn field(self) -> (&'static str, &'static str) {
        match self {
            Mode::Objects => ("Search objects", "Search pages, databases, files..."),
            Mode::Text => ("Search text", "Search the text of pages..."),
            Mode::Commands => ("Search commands", "Run a command..."),
        }
    }

    fn hints(self) -> &'static [(&'static str, &'static str)] {
        const MOVE: (&str, &str) = ("↑↓", "to navigate");
        const OPEN: (&str, &str) = ("↵", "to open");
        const COMMANDS: (&str, &str) = (">", "for commands");
        const CLOSE: (&str, &str) = ("esc", "to close");
        match self {
            Mode::Objects => &[
                MOVE,
                OPEN,
                ("Ctrl + ↵", "to create"),
                ("?", "for text"),
                COMMANDS,
                CLOSE,
            ],
            Mode::Text => &[MOVE, OPEN, COMMANDS, CLOSE],
            Mode::Commands => &[MOVE, ("↵", "to run"), CLOSE],
        }
    }
}

/// What the list shows.
enum List<'a> {
    Objects(Vec<&'a ObjectEntry>),
    Text(&'a [HybridHit]),
    Commands(Vec<&'static Action>),
}

impl List<'_> {
    fn len(&self) -> usize {
        match self {
            List::Objects(hits) => hits.len(),
            List::Text(hits) => hits.len(),
            List::Commands(found) => found.len(),
        }
    }
}

fn list(s: &Shell) -> List<'_> {
    let search = s.get::<Search>();
    let objects = s.objects();
    let listed = |e: &&ObjectEntry| {
        !objects.is_temporary(&e.uuid) && search.default_view.as_ref() != Some(&e.uuid)
    };
    match Mode::of(&search.query()) {
        (Mode::Commands, term) => List::Commands(commands::find(s, term, &search.recent)),
        // Nothing typed: the pages opened before.
        (Mode::Text, term) if term.trim().is_empty() => {
            let pages = search.history.iter().filter_map(|r| objects.entry(&r.uuid));
            let pages = pages.filter(listed).filter(|e| titles::is_page(e));
            List::Objects(pages.take(texts::LIMIT).collect())
        }
        (Mode::Text, _) => List::Text(&search.text.hits),
        (Mode::Objects, query) => {
            let all = objects.iter().filter(listed);
            List::Objects(titles::find(query, all, &search.history))
        }
    }
}

/// Read what this device remembers of the vault.
pub fn load(s: &mut Shell) {
    s.spawn_vault(
        Lane::Files,
        |backend, vault| {
            let path = search_history::history_path(&backend.dirs().cache_dir, &vault.id);
            let history = search_history::ranked(&path, search_history::now());
            // Without the answer the view is listed like any other.
            let default_view = tree::default_view_uuid(&vault.ctx()).unwrap_or_default();
            (history, default_view)
        },
        |s, (history, default_view), _| {
            let search = s.get_mut::<Search>();
            search.history = history;
            search.default_view = default_view;
        },
    );
}

/// Open the window with `query` typed.
pub fn show(s: &mut Shell, query: &str, tx: &mut Tx) {
    window::show(s, Window::Search, tx);
    load(s);
    let search = s.get_mut::<Search>();
    search.text = Text::default();
    set_query(s, query.to_owned(), tx);
}

fn set_query(s: &mut Shell, query: String, tx: &mut Tx) {
    s.get_mut::<Search>().edit = TextEdit::new(query);
    typed(s, tx);
}

fn typed(s: &mut Shell, tx: &mut Tx) {
    let search = s.get_mut::<Search>();
    search.selected = 0;
    tx.scroll_to_instant("find-results", 0.0, 0.0);
    let query = search.edit.text_with_preedit();
    let term = match Mode::of(&query) {
        (Mode::Text, term) => term.trim(),
        _ => "",
    };
    search.text.typed(term, tx);
    search.asked = query.into_owned();
}

pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    // Rune does not tell about a word that the keyboard has not finished.
    let search = s.get::<Search>();
    if search.edit.focused && search.query() != search.asked {
        typed(s, tx);
    }
    texts::tick(s, clock);
    false
}

fn switch(s: &mut Shell, mode: Mode, tx: &mut Tx) {
    let query = s.get::<Search>().query();
    let term = match Mode::of(&query) {
        (Mode::Objects, term) => term,
        (_, term) => term.trim_start(),
    };
    let query = format!("{}{term}", mode.prefix());
    set_query(s, query, tx);
    tx.focus(FIELD, false);
}

/// The keys of the field that move and choose in the list.
fn key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let search = s.get::<Search>();
    let selected = search.selected;
    let query = search.query();
    let (mode, term) = Mode::of(&query);
    let title = term.trim().to_owned();
    match ev.key {
        Key::Down | Key::Up => {
            let len = list(s).len().max(1);
            let step = if ev.key == Key::Down { 1 } else { len - 1 };
            let selected = (selected + step) % len;
            s.get_mut::<Search>().selected = selected;
            tx.scroll_into_view_in("find-results", hit_key(selected));
        }
        Key::Enter if ev.mods.cmd && mode != Mode::Text => {
            if mode == Mode::Objects {
                open_or_create(s, title, tx);
            } else {
                choose(s, selected, tx);
            }
        }
        Key::Enter => {
            if !choose(s, selected, tx) && mode == Mode::Objects {
                open_or_create(s, title, tx);
            }
        }
        _ => return false,
    }
    true
}

/// Open the hit or run the command at `index`. False when there is none.
fn choose(s: &mut Shell, index: usize, tx: &mut Tx) -> bool {
    let uuid = match list(s) {
        List::Commands(found) => {
            let Some(action) = found.get(index) else {
                return false;
            };
            run(s, action, tx);
            return true;
        }
        List::Objects(hits) => hits.get(index).map(|e| e.uuid.clone()),
        List::Text(hits) => hits.get(index).map(|h| h.uuid.clone()),
    };
    let Some(uuid) = uuid else {
        return false;
    };
    window::close(s);
    s.open(Target::object(uuid.clone()), How::Push, tx);
    remember(s, uuid);
    true
}

fn run(s: &mut Shell, action: &'static Action, tx: &mut Tx) {
    window::close(s);
    let recent = &mut s.get_mut::<Search>().recent;
    recent.retain(|id| *id != action.id);
    recent.insert(0, action.id);
    s.run(action, tx);
}

/// Put an opened hit into the history.
fn remember(s: &mut Shell, uuid: String) {
    s.spawn_vault(
        Lane::Files,
        move |backend, vault| {
            let path = search_history::history_path(&backend.dirs().cache_dir, &vault.id);
            let now = search_history::now();
            if let Err(e) = search_history::record(&path, &uuid, now) {
                eprintln!("could not record an opened search hit: {e}");
            }
            search_history::ranked(&path, now)
        },
        |s, history, _| s.get_mut::<Search>().history = history,
    );
}

/// Forget what was opened from search in this vault.
pub fn forget(s: &mut Shell, _: &mut Tx) {
    s.spawn_vault(
        Lane::Files,
        |backend, vault| {
            search_history::clear(&search_history::history_path(
                &backend.dirs().cache_dir,
                &vault.id,
            ))
        },
        |s, result, _| match result {
            Ok(()) => s.get_mut::<Search>().history.clear(),
            Err(e) => s.fail("Could not clear the search history", e),
        },
    );
}

/// The page with exactly this title.
fn page_named(s: &Shell, title: &str) -> Option<String> {
    let objects = s.objects();
    let mut same = objects.by_title(title).into_iter();
    let page = same.find(|e| titles::is_page(e) && !objects.is_temporary(&e.uuid));
    page.map(|e| e.uuid.clone())
}

/// That page, or a new one.
fn open_or_create(s: &mut Shell, title: String, tx: &mut Tx) {
    if title.is_empty() {
        return;
    }
    window::close(s);
    if let Some(uuid) = page_named(s, &title) {
        s.open(Target::object(uuid), How::Push, tx);
        return;
    }
    let typing = s.hold_typing(tx);
    s.after_hold(move |s, _| create(s, title, typing), tx);
}

fn create(s: &mut Shell, title: String, typing: TypingHold) {
    s.spawn_vault(
        Lane::Files,
        move |_, vault| page::page_create(&vault.ctx(), title),
        move |s, created, tx| {
            let _typing = typing;
            match created {
                Ok(uuid) => {
                    s.written(tx);
                    s.open_in(Target::object(uuid), How::Push, PageMode::Write, tx);
                }
                Err(e) => s.fail("Could not create the page", e),
            }
        },
    );
}

fn hit_key(index: usize) -> String {
    format!("find-hit-{index}")
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>, k: &Kit, layer: &mut Vec<El>) {
    let search = s.get::<Search>();
    let query = search.query();
    let (mode, term) = Mode::of(&query);
    let list = list(s);
    let count = list.len();
    let mut results = col()
        .key("find-results")
        .role("listbox")
        .label("Results")
        .w_full()
        .max_h((widgets::room(cx).1 * 0.5).round())
        .padding(8.0)
        .min_h(0.0)
        // Above the keyboard of a phone there is less room than that.
        .shrink()
        .scroll(ScrollSpec::default());
    if count == 0 {
        let working = mode == Mode::Text && search.text.busy;
        results = results.children((!working).then(|| nothing(mode, term, k)));
    }
    let hits: Vec<El> = match list {
        List::Commands(found) => found.iter().map(|a| command(s, a, k)).collect(),
        List::Objects(hits) => hits.iter().map(|e| object(s, e, k)).collect(),
        List::Text(hits) => hits.iter().map(|h| text_hit(s, h, term, k)).collect(),
    };
    let accent = k.ext::<Colors>().accent;
    results = results.children(hits.into_iter().enumerate().map(|(i, hit)| {
        let hit = hit
            .key(hit_key(i))
            .role("option")
            .a11y_selected(i == search.selected)
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                choose(s, i, tx);
            });
        if i == search.selected {
            hit.fill(accent)
        } else {
            hit
        }
    }));
    let note = search.text.note.as_ref().filter(|_| mode == Mode::Text);
    let foot = if k.touch_controls() {
        // What Ctrl+Enter does. Without any hit the list offers it.
        let title = term.trim();
        let creates = mode == Mode::Objects && count > 0 && !title.is_empty();
        (creates && page_named(s, title).is_none())
            .then(|| row().w_full().padding(8.0).child(create_button(title, k)))
    } else {
        Some(hints(mode, k))
    };
    let foot = foot.map(|foot| [hairline(k.c.border_base), foot]);
    let content = col()
        .child(field(search, mode, count, k))
        .child(modes(mode, k))
        .child(hairline(k.c.border_base))
        .children(note.map(|note| {
            text(note.clone())
                .key("find-note")
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap()
                .px(16.0)
                .pt(8.0)
        }))
        .child(results)
        .children(foot.into_iter().flatten());
    let frame = Frame {
        key: "find-search",
        label: "Search",
        width: 600.0,
        top: 0.2,
        height: 0.78,
    };
    frame.build(cx, k, content, layer);
}

fn field(search: &Search, mode: Mode, count: usize, k: &Kit) -> El {
    let (label, placeholder) = mode.field();
    let input = TextInput::new(&search.edit)
        .autocorrect(false)
        .plain()
        .label(label)
        .placeholder(placeholder)
        .autofocus()
        .active_descendant((count > 0).then(|| hit_key(search.selected)))
        .on_edit(|s: &mut Shell| &mut s.get_mut::<Search>().edit)
        .on_change(typed)
        .on_key_preview(key)
        .build(k)
        .key(FIELD)
        .grow(1.0);
    let busy = mode == Mode::Text && search.text.busy;
    row()
        .w_full()
        .h(52.0)
        .px(16.0)
        .gap(10.0)
        .center_y()
        .child(
            icon(&icons::SEARCH, 18.0)
                .color(k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(input)
        .children(busy.then(|| {
            Spinner::new()
                .size(16.0)
                .color(k.c.icon_muted)
                .build(k)
                .key("find-busy")
                .label("Searching")
        }))
}

fn modes(current: Mode, k: &Kit) -> El {
    let colors = k.ext::<Colors>();
    // All three have to fit beside each other on a phone.
    let side = if k.touch_controls() { 10.0 } else { 14.0 };
    row()
        .role("group")
        .label("Search for")
        .w_full()
        .px(16.0)
        .pb(12.0)
        .gap(8.0)
        .children(Mode::ALL.map(|mode| {
            let (name, mark) = mode.name();
            let on = mode == current;
            let ink = if on { k.c.text_base } else { k.c.text_muted };
            let border = if on { colors.link } else { k.c.border_base };
            let button = row()
                .key(format!("find-mode-{}", name.to_lowercase()))
                .role("button")
                .label(name)
                .checked(on)
                .focusable(true)
                .h(widgets::target(k, 32.0))
                .px(side)
                .gap(6.0)
                .center_y()
                .radius(widgets::target(k, 32.0) / 2.0)
                .border(1.0, border)
                .hover_fill(colors.accent)
                .on_press(move |s: &mut Shell, tx: &mut Tx| switch(s, mode, tx))
                .child(icon(mark, 14.0).color(ink).a11y_hidden())
                .child(text(name).font(k.ty.ui).color(ink));
            if on {
                button.fill(colors.accent)
            } else {
                button
            }
        }))
}

fn object(s: &Shell, entry: &ObjectEntry, k: &Kit) -> El {
    let kind = titles::kind(entry);
    let hit = Row::object(s.objects(), &entry.uuid).detail(kind).build(k);
    let hit = hit.label(s.objects().label(&entry.uuid).to_owned());
    if kind.is_empty() {
        hit
    } else {
        hit.description(kind)
    }
}

fn command(s: &Shell, action: &Action, k: &Kit) -> El {
    let label = (action.label)(s);
    let keys = action.keys.first().map(|c| c.label());
    Row::new(action.icon(s), label.clone())
        .keys(keys)
        .build(k)
        .label(label)
}

/// A page found by its text: title, section, and up to two lines around the
/// words, which stand out.
fn text_hit(s: &Shell, hit: &HybridHit, query: &str, k: &Kit) -> El {
    let snippet = hit.snippet.as_ref().map(|snippet| {
        let bold = terms::marks(snippet, query).into_iter();
        let bold = bold.map(|r| Span::new(r.start, r.end).bold().color(k.c.text_base));
        rich(snippet.clone(), bold.collect())
            .font(k.ty.ui.lh(18.0))
            .color(k.c.text_muted)
            .max_lines(2)
    });
    let section = hit.section.as_ref().map(|section| {
        text(section.clone())
            .font(k.ty.small)
            .color(k.c.text_muted)
            .truncate()
    });
    let title = text(hit.title.clone())
        .font(k.ty.ui)
        .color(k.c.text_base)
        .truncate();
    row()
        .label(hit.title.clone())
        .w_full()
        .min_h(widgets::target(k, 0.0))
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .radius(k.radius.sm)
        .hover_fill(k.ext::<Colors>().accent)
        .child(
            // Beside the title.
            el().pt(2.0).child(
                icon(s.objects().icon(&hit.uuid), 16.0)
                    .color(k.c.icon_muted)
                    .a11y_hidden(),
            ),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(title)
                .children(section)
                .children(snippet),
        )
}

/// Makes a page with the title that is typed.
fn create_button(title: &str, k: &Kit) -> El {
    let words = format!("Create page \"{title}\"");
    let button = rune_kit::Button::new(words.clone())
        .variant(rune_kit::ButtonVariant::Outline)
        .icon(&icons::FILE_TEXT)
        .label_with(move |font, ink| text(words).font(font).color(ink).truncate())
        .on_press(|s: &mut Shell, tx: &mut Tx| {
            let title = s.get::<Search>().query().trim().to_owned();
            open_or_create(s, title, tx);
        })
        .build(k)
        .key("find-create");
    // A long title is cut there.
    if k.touch_controls() {
        button.w_full()
    } else {
        button
    }
}

fn nothing(mode: Mode, term: &str, k: &Kit) -> El {
    let term = if mode == Mode::Objects {
        term
    } else {
        term.trim()
    };
    let said = match mode {
        Mode::Objects => format!("Nothing found matching \"{term}\""),
        Mode::Text if term.is_empty() => "Type to search the text of pages".to_owned(),
        Mode::Text => format!("No page says \"{term}\""),
        Mode::Commands => format!("No commands match \"{term}\""),
    };
    let creates = mode == Mode::Objects && !term.trim().is_empty();
    let create = creates.then(|| create_button(term, k));
    col()
        .w_full()
        .padding(24.0)
        .gap(12.0)
        .items_center()
        .child(
            text(said)
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .wrap()
                .max_w(480.0),
        )
        .children(create)
}

fn hints(mode: Mode, k: &Kit) -> El {
    let hint = |(keys, what): &(&'static str, &'static str)| {
        row()
            .gap(4.0)
            .center_y()
            .child(keycap(keys, k))
            .child(text(*what).font(k.ty.small).color(k.c.text_muted).nowrap())
    };
    row()
        .w_full()
        .flex_wrap()
        .px(16.0)
        .py(8.0)
        .gap(12.0)
        .children(mode.hints().iter().map(hint))
}

/// A key as it looks on the keyboard.
pub fn keycap(name: &str, k: &Kit) -> El {
    el().px(5.0)
        .py(1.0)
        .radius(k.radius.sm)
        .border(1.0, k.c.border_base)
        .fill(k.c.layer_02)
        .child(
            text(name.to_owned())
                .font(k.ty.small)
                .color(k.c.text_base)
                .nowrap(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_letter_decides_what_is_searched() {
        assert_eq!(Mode::of("137"), (Mode::Objects, "137"));
        assert_eq!(Mode::of(">137"), (Mode::Commands, "137"));
        assert_eq!(Mode::of("? 137"), (Mode::Text, " 137"));
        assert_eq!(Mode::of(" >137"), (Mode::Objects, " >137"));
    }
}
