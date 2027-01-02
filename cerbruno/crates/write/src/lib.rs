//! Write mode: the Markdown of the open page with live preview. The syntax is
//! hidden except where the caret is; the text itself is never changed.

mod attach;
mod drawn;
mod format;
mod fragment;
mod links;
mod mode;
mod notice;
mod paint;
mod picker;
mod pictures;
mod place;
pub mod preview;
mod sheet;
mod title;
mod trigger;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use cerbruno_shell::{
    ChatItem, Colors, Event, Flush, Mode, Plugin, Shell, Target, Viewer, icons, widgets,
};
use rune::{
    Cx, El, Icon, InputPress, Key, KeyEvent, ScrollPos, ScrollSpec, TextEdit, TextStyle, Tx, col,
    row, text_input,
};
use rune_kit::{IconButton, IconButtonVariant, Kit, KitCx};

use format::{Change, Format};
use links::Prefixes;
use picker::Picker;
use pictures::Pictures;
use place::Places;
use sheet::Sheet;

pub static PLUGIN: Plugin = Plugin {
    name: "write",
    init: |s| {
        s.insert(Write::default());
        s.services_mut().quit_checks.push(attach::QUIT);
    },
    actions: &[mode::ACTION],
    parts: &[mode::BUTTON],
    viewers: &[Viewer {
        id: "write",
        fits,
        view: editor,
        header: Some(toolbar),
        tabs: &["attachments", "links", "outline", "agent", "history"],
    }],
    on_event: Some(on_event),
    on_key: Some(mode::on_key),
    tick: Some(tick),
    overlay: Some(overlay),
    flush: Some(flush),
    ..Plugin::EMPTY
};

const FIELD: &str = "write-field";
const PAGE_WIDTH: f32 = 720.0;
/// Above and beside the text.
const PADDING: f32 = 32.0;
/// Below the text with fingers, so that its end is not under the round button.
const TOUCH_BOTTOM: f32 = 80.0;
/// How long typing pauses before the slower work starts, in seconds.
const QUIET: f64 = 0.15;
/// After a pause this long, undo takes back only what is typed from then on.
const UNDO_PAUSE: f64 = 0.5;

#[derive(Default)]
pub(crate) struct Write {
    /// Also brought up to date while drawing, which only reads the state.
    sheet: RefCell<Sheet>,
    prefixes: Prefixes,
    pictures: Pictures,
    picker: Picker,
    /// The lines drawn as something else, as the text is on the screen.
    drawn: RefCell<Vec<Range<usize>>>,
    /// Where the caret was when an arrow key was pressed, and whether the key
    /// moves it by one character.
    left: Option<(usize, bool)>,
    places: Places,
    /// Something is dragged over the page.
    over: Option<attach::Over>,
    /// The character under the pointer.
    hover: Option<usize>,
    /// When to do what a key does not wait for, on the window's clock.
    quiet: Option<f64>,
    /// When to store the place in the page.
    store: Option<f64>,
    /// When what was typed becomes an undo step of its own.
    pause: Option<f64>,
    /// Pages that were saved and wait for their title, and how many are getting
    /// theirs.
    untitled: BTreeSet<String>,
    renaming: usize,
    /// What waits to be stored in the vault.
    attaching: Vec<(attach::Goal, Vec<attach::Found>)>,
    /// What is being stored or linked has a copy, until its answer came.
    storing: Arc<()>,
    /// The same for what is being downloaded.
    downloading: Arc<()>,
    /// The page could not be saved.
    failed: bool,
    /// Somebody wanted to leave a page that cannot be saved.
    held_back: bool,
}

fn page_key(uuid: &str) -> String {
    format!("write-page-{uuid}")
}

fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::VaultOpened | Event::PrefixesChanged => links::load_prefixes(s),
        Event::VaultClosing => {
            place::closing(s);
            title::write_now(s);
            attach::write_now(s);
            picker::close(s);
            picker::forget(s);
            let write = s.get_mut::<Write>();
            // What still runs for this vault never answers.
            write.renaming = 0;
            // Nothing of its objects and prefixes is true for the next one.
            write.prefixes.clear();
            write.sheet.get_mut().repaint();
        }
        Event::ObjectsChanged => {
            s.get_mut::<Write>().sheet.get_mut().repaint();
            picker::forget(s);
            // One of them may be a new vocabulary.
            links::load_prefixes(s);
            later(s, tx);
            pictures::look_again(s);
        }
        Event::FilesChanged(_) => pictures::look_again(s),
        Event::Opened(_) => {
            s.get_mut::<Write>().pictures.clear();
            shown(s, tx);
        }
        Event::ModeChanged(_) => shown(s, tx),
        Event::DocChanged if s.mode() == Mode::Write => {
            later(s, tx);
            let now = tx.clock();
            let write = s.get_mut::<Write>();
            write.store = Some(now + place::STORE_AFTER);
            write.pause = Some(now + UNDO_PAUSE);
            tx.wake_at(now + place::STORE_AFTER);
            tx.wake_at(now + UNDO_PAUSE);
            selected(s);
        }
        Event::DocSaved(uuid) => title::saved(s, uuid),
        Event::InsertAtCaret(text) if s.mode() == Mode::Write => {
            if let Some((from, to)) = s.doc().map(|d| d.edit().range()) {
                attach::insert(s, from..to, text.clone(), tx);
            }
        }
        Event::EditTitle if s.doc_for(s.target()).is_some() => title::select(s, tx),
        _ => {}
    }
}

fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    if s.mode() == Mode::Write {
        picker::view(s, cx, layer);
        attach::view(s, cx, layer);
    }
}

/// How often a text was parsed since the app started, for the tests of the
/// speed.
pub fn parses(s: &Shell) -> u64 {
    s.get::<Write>().sheet.borrow().parses
}

/// Do the slower work once nobody types.
fn later(s: &mut Shell, tx: &mut Tx) {
    let at = tx.clock() + QUIET;
    s.get_mut::<Write>().quiet = Some(at);
    tx.wake_at(at);
}

/// Another page is open, or this one in another mode.
fn shown(s: &mut Shell, tx: &mut Tx) {
    picker::close(s);
    s.facts_mut().selection = None;
    if s.mode() != Mode::Write || s.doc().is_none() {
        return place::leave(s);
    }
    let now = tx.clock();
    let write = s.get_mut::<Write>();
    write.quiet = Some(now);
    write.store = None;
    tx.wake_at(now);
    place::restore(s, tx);
}

fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let due = |at: &mut Option<f64>| at.take_if(|at| clock >= *at).is_some();
    let write = s.get_mut::<Write>();
    let (quiet, store) = (due(&mut write.quiet), due(&mut write.store));
    if due(&mut write.pause)
        && let Some(edit) = s.doc_edit()
    {
        edit.break_history_group();
    }
    if quiet && s.mode() == Mode::Write {
        // It may come before the page is drawn.
        if let Some(doc) = s.doc() {
            let write = s.get::<Write>();
            write.sheet.borrow_mut().show(doc.text());
        }
        sheet::tint(s);
        pictures::load(s);
        picker::prepare(s);
    }
    if store {
        place::keep(s);
    }
    // They may have waited for git.
    title::write(s);
    attach::write(s);
    notice::tick(s);
    picker::follow_unfinished(s, tx)
        | picker::left(s)
        | pictures::show_read(&mut s.get_mut::<Write>().pictures)
}

fn flush(s: &mut Shell, _: &mut Tx) -> Flush {
    notice::hold_back(s);
    let (naming, attaching) = (title::write(s), attach::write(s));
    let place = place::flush(s);
    if notice::is_gone(s) {
        // Says more than the error of the system.
        return Flush::Failed("This page was deleted.".to_owned());
    }
    match place {
        Flush::Clean if !naming && !attaching => Flush::Clean,
        _ => Flush::Saving,
    }
}

fn fits(s: &Shell, target: &Target) -> Option<u8> {
    (s.doc_for(target).is_some() && s.mode() == Mode::Write).then_some(10)
}

/// Change the text for the person: one undo step.
fn change(s: &mut Shell, change: Change, tx: &mut Tx) {
    let Some(edit) = s.doc_edit() else {
        return;
    };
    let mut text = edit.text.clone();
    text.replace_range(change.range, &change.with);
    edit.replace_text_recorded(text);
    edit.set_selection(change.select.0, change.select.1);
    place::here(s);
    s.doc_typed(tx);
}

/// Tell the others which passage is selected.
fn selected(s: &mut Shell) {
    let quote = s.doc().and_then(|doc| {
        let (from, to) = doc.edit().range();
        let quote = doc.text()[from..to].trim();
        (!quote.is_empty()).then(|| ChatItem {
            uuid: Some(doc.uuid().to_owned()),
            title: s.objects().label(doc.uuid()).to_owned(),
            quote: Some(quote.to_owned()),
            comment: None,
        })
    });
    s.facts_mut().selection = quote;
}

const FORMATS: [(&str, &Icon, Format); 7] = [
    ("Bold", &icons::BOLD, Format::Wrap("**")),
    ("Italic", &icons::ITALIC, Format::Wrap("*")),
    ("Strikethrough", &icons::STRIKETHROUGH, Format::Wrap("~~")),
    ("Inline code", &icons::CODE, Format::Wrap("`")),
    ("Link", &icons::LINK, Format::Link),
    ("Bulleted list", &icons::LIST, Format::Lines("- ")),
    ("Quote", &icons::TEXT_QUOTE, Format::Lines("> ")),
];

/// What the keyboard does with Tab.
const INDENTS: [(&str, &Icon, Format); 2] = [
    ("Outdent", &OUTDENT, Format::Outdent),
    ("Indent", &INDENT, Format::Indent),
];

// Lucide's, as those of the shell.
static REDO: Icon = Icon::svg(
    "redo-2",
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m15 14 5-5-5-5"/><path d="M20 9H9.5A5.5 5.5 0 0 0 4 14.5A5.5 5.5 0 0 0 9.5 20H13"/></svg>"#,
);
static INDENT: Icon = Icon::svg(
    "list-indent-increase",
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 5H11"/><path d="M21 12H11"/><path d="M21 19H11"/><path d="m3 8 4 4-4 4"/></svg>"#,
);
static OUTDENT: Icon = Icon::svg(
    "list-indent-decrease",
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 5H11"/><path d="M21 12H11"/><path d="M21 19H11"/><path d="m7 8-4 4 4 4"/></svg>"#,
);

fn tool(label: &str, icon: &'static Icon) -> IconButton {
    IconButton::new(icon)
        .variant(IconButtonVariant::Ghost)
        .label(label)
        .help(label)
}

fn toolbar(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let touch = k.touch_controls();
    let indents: &'static [(&str, &Icon, Format)] = if touch { &INDENTS } else { &[] };
    let buttons = FORMATS.iter().chain(indents).map(|(label, icon, format)| {
        tool(label, icon)
            .on_press(|s: &mut Shell, tx: &mut Tx| {
                press_format(s, *format, tx);
                tx.focus(FIELD, false);
            })
            .build(&k)
    });
    row()
        .key("write-formats")
        .role("toolbar")
        .label("Formatting")
        .w_full()
        .px(12.0)
        .py(4.0)
        .gap(2.0)
        // Those for fingers need two lines on a phone.
        .flex_wrap()
        .children(buttons)
        .children(touch.then(|| touch_tools(s, &k)).into_iter().flatten())
}

type Step = fn(&mut TextEdit);

/// What only keys do otherwise. The link comes last, so that nothing moves when
/// the caret enters one.
fn touch_tools(s: &Shell, k: &Kit) -> Vec<El> {
    let (undo, redo) = s.doc().map_or((0, 0), |d| d.edit().history_len());
    let steps: [(&str, &'static Icon, usize, Step); 2] = [
        ("Undo", &icons::UNDO2, undo, TextEdit::undo),
        ("Redo", &REDO, redo, TextEdit::redo),
    ];
    let steps = steps.into_iter().map(|(label, icon, left, step)| {
        tool(label, icon)
            .disabled(left == 0)
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                take_step(s, step, tx);
                tx.focus(FIELD, false);
            })
            .build(k)
    });
    let link = link_at_caret(s).map(|aim| {
        tool("Open link", &icons::EXTERNAL_LINK)
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                follow(s, &aim, tx);
            })
            .build(k)
    });
    steps.chain(link).collect()
}

/// Undo or redo, as their keys do in the field.
fn take_step(s: &mut Shell, step: Step, tx: &mut Tx) {
    let Some(edit) = s.doc_edit() else {
        return;
    };
    step(edit);
    s.get_mut::<Write>().picker.undoing = true;
    typed(s, tx);
}

/// The link the caret is in, when it leads somewhere.
fn link_at_caret(s: &Shell) -> Option<preview::Aim> {
    let doc = s.doc()?;
    let aim = {
        // The toolbar is drawn before the text.
        let mut sheet = s.get::<Write>().sheet.borrow_mut();
        sheet.show(doc.text());
        sheet.preview().link(doc.edit().range().0)?.aim.clone()
    };
    links::href(s, &aim).is_some().then_some(aim)
}

fn press_format(s: &mut Shell, format: Format, tx: &mut Tx) {
    if let Some(doc) = s.doc() {
        let made = format.change(doc.text(), doc.edit().range());
        change(s, made, tx);
    }
}

/// The caret moved. An arrow key does not jump over hidden syntax, a table or a
/// picture: it stops where they begin, and that shows the Markdown.
fn moved(s: &mut Shell, tx: &mut Tx) {
    place::here(s);
    if let Some((from, sideways)) = s.get_mut::<Write>().left.take()
        && let Some(at) = stop(s, from, sideways)
        && let Some(edit) = s.doc_edit()
    {
        edit.set_caret(at);
    }
    picker::follow(s, false, tx);
    selected(s);
}

/// The person typed, or took something back.
fn typed(s: &mut Shell, tx: &mut Tx) {
    place::here(s);
    s.doc_typed(tx);
    let undone = std::mem::take(&mut s.get_mut::<Write>().picker.undoing);
    picker::follow(s, !undone, tx);
}

/// Where the caret stops on its way from `from` to where it is.
fn stop(s: &Shell, from: usize, sideways: bool) -> Option<usize> {
    let (start, to) = s.doc()?.edit().range();
    if start != to {
        return None;
    }
    let write = s.get::<Write>();
    let mut places: Vec<(usize, usize)> = Vec::new();
    places.extend(write.drawn.borrow().iter().map(|b| (b.start, b.end)));
    if sideways {
        let sheet = write.sheet.borrow();
        let (hidden, _) = sheet.preview().hidden(Some((from, from)));
        places.extend(hidden.iter().map(|h| (h.start, h.end)));
    }
    match from < to {
        true => {
            let starts = places.iter().map(|p| p.0);
            starts.filter(|at| from < *at && *at < to).min()
        }
        false => {
            let ends = places.iter().map(|p| p.1);
            ends.filter(|at| to < *at && *at < from).max()
        }
    }
}

/// Keys of the text field that are more than typing.
fn on_field_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = ev.mods;
    if picker::on_key(s, ev, tx) {
        return true;
    }
    s.get_mut::<Write>().picker.undoing = mods.cmd && matches!(ev.key, Key::Command('z' | 'y'));
    let sideways = matches!(ev.key, Key::Left | Key::Right);
    let arrow = sideways || matches!(ev.key, Key::Up | Key::Down);
    let from = s
        .doc()
        .map(|d| (d.edit().range().1, sideways && !mods.cmd && !mods.alt));
    s.get_mut::<Write>().left = from.filter(|_| arrow && !mods.shift);
    let plain = !mods.cmd && !mods.alt;
    let made = {
        let Some(doc) = s.doc() else {
            return false;
        };
        let (text, selection) = (doc.text(), doc.edit().range());
        // With more carets each key only types.
        let one = !doc.edit().has_extra_carets() && doc.edit().preedit().is_none();
        match &ev.key {
            Key::Escape if plain && !mods.shift => {
                s.set_mode(Mode::Read, tx);
                return true;
            }
            Key::Command('b') if !mods.shift && !mods.alt => {
                Some(Format::Wrap("**").change(text, selection))
            }
            Key::Command('i') if !mods.shift && !mods.alt => {
                Some(Format::Wrap("*").change(text, selection))
            }
            Key::Tab if plain && one && mods.shift => Some(Format::Outdent.change(text, selection)),
            Key::Tab if plain && one => Some(Format::Indent.change(text, selection)),
            Key::Enter if plain && one && !mods.shift && selection.0 == selection.1 => {
                let code = s
                    .get::<Write>()
                    .sheet
                    .borrow()
                    .preview()
                    .in_code(selection.0);
                format::enter(text, selection.0).filter(|_| !code)
            }
            _ => None,
        }
    };
    match made {
        Some(made) => {
            change(s, made, tx);
            true
        }
        None => false,
    }
}

/// A press on the text: a task box is ticked, a link followed with Ctrl.
fn on_field_press(s: &mut Shell, press: &InputPress, tx: &mut Tx) -> bool {
    let Some(at) = press.glyph_offset() else {
        return false;
    };
    let sheet = s.get::<Write>().sheet.borrow();
    if press.mods().cmd {
        let aim = sheet.preview().link(at).map(|l| l.aim.clone());
        drop(sheet);
        return aim.is_some_and(|aim| follow(s, &aim, tx));
    }
    let Some(mark) = sheet.preview().task(at) else {
        return false;
    };
    let caret = s.doc().map(|d| d.edit().range());
    let shown = |(from, to): (usize, usize)| {
        let text = sheet.text();
        let line = text[..mark.start].rfind('\n').map_or(0, |i| i + 1);
        let end = text[mark.end..]
            .find('\n')
            .map_or(text.len(), |i| mark.end + i);
        s.doc().is_some_and(|d| d.edit().focused) && from <= end && to >= line
    };
    // While its line shows the Markdown, a click there places the caret.
    if caret.is_some_and(shown) {
        return false;
    }
    let done = &sheet.text()[mark.clone()] != "[ ]";
    drop(sheet);
    let with = if done { " " } else { "x" };
    s.doc_replace(mark.start + 1..mark.start + 2, with, tx);
    true
}

/// The pointer is over another character.
fn hovered(s: &mut Shell, at: Option<usize>, tx: &mut Tx) {
    let before = over_selection(s);
    s.get_mut::<Write>().hover = at;
    if over_selection(s) == before {
        // Nothing that is drawn depends on it.
        tx.live_only();
    }
}

/// Whether the pointer is over the selected text, ready to drag it away.
fn over_selection(s: &Shell) -> bool {
    let selection = s.doc().map(|d| d.edit().range());
    let at = s.get::<Write>().hover;
    selection
        .zip(at)
        .is_some_and(|((from, to), at)| (from..to).contains(&at))
}

/// Open what the link leads to; false when it leads nowhere.
fn follow(s: &mut Shell, aim: &preview::Aim, tx: &mut Tx) -> bool {
    let Some(href) = links::href(s, aim) else {
        return false;
    };
    let from = s.doc().map(|d| d.uuid().to_owned());
    s.emit(Event::OpenLink { href, from }, tx);
    true
}

fn editor(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let Some(doc) = s.doc() else {
        return col();
    };
    let write = s.get::<Write>();
    let mut sheet = write.sheet.borrow_mut();
    sheet.show(doc.text());
    let edit = doc.edit();
    let selection = edit.focused.then(|| edit.range());
    let (mut hidden, replaced) = sheet.preview().hidden(selection);
    let page = sheet.paint(&k, |aim| links::state(s, &write.prefixes, aim));
    let drawn = drawn::all(s, write, &sheet, selection, cx, &k);
    hidden.extend(drawn.instead.iter().map(|lines| {
        // With the break before them, so that no empty line stays.
        lines.start.saturating_sub(1)..lines.end
    }));
    write.drawn.replace(drawn.instead);
    let field = text_input(edit, TextStyle::new(paint::BODY, 400.0).lh(paint::LINE))
        .key(FIELD)
        .label(format!("Text of {}", s.objects().label(doc.uuid())))
        .w_full()
        .grow(1.0)
        .color(k.c.text_base)
        .conceal(hidden)
        .replace_ranges(replaced)
        .line_fills(page.fills)
        .strikes(page.strikes)
        .text_decorations(page.lines)
        .line_widgets(drawn.widgets)
        // The last one: each of these builders maps all the ranges set so far.
        .spans(page.spans)
        .return_inserts_newline(true)
        .on_edit_opt(Shell::doc_edit)
        .on_input_change(typed)
        .on_input_key(on_field_key)
        .on_input_paste(attach::paste)
        .on_input_selection(moved)
        .on_hover_offset(hovered);
    // The kit drags a selection only where nobody else asks for the press.
    let field = match over_selection(s) {
        true => field,
        false => field.on_input_press(on_field_press),
    };
    let page = attach::target(col())
        // A key per page, so each opens at its own place.
        .key(page_key(doc.uuid()))
        .fill(k.ext::<Colors>().editor);
    let page = match write.over {
        Some(_) => attach::outlined(page, &k),
        None => page,
    };
    let uuid = doc.uuid().to_owned();
    let bottom = match k.touch_controls() {
        true => TOUCH_BOTTOM,
        false => PADDING,
    };
    // What the format toolbar above it leaves.
    let editor = col().w_full().grow(1.0).min_h(0.0);
    editor.children(notice::view(s, doc, &k)).child(
        page.w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .on_scroll_offset_state(move |s: &mut Shell, at: ScrollPos, tx: &mut Tx| {
                place::scrolled(s, &uuid, at, tx);
            })
            .child(
                col()
                    .w_full()
                    .center()
                    .px(widgets::page_side(s, &k))
                    .pt(PADDING)
                    .pb(bottom)
                    // The field takes the clicks below a short text too.
                    .grow(1.0)
                    .child(col().w_full().max_w(PAGE_WIDTH).grow(1.0).child(field)),
            ),
    )
}
