//! The SPARQL console.

use cerbruno_backend::index::{self, IndexError, Latest};
use cerbruno_shell::{Chord, Colors, How, Lane, Shell, Target, icons, selectable, widgets};
use rune::{Cx, El, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle, Tx, col, el, hairline, row};
use rune::{text, text_input};
use rune_kit::{IconButton, IconButtonVariant, Kit};

use crate::answers::{Answer, Cell};
use crate::search::keycap;
use crate::window::{self, Frame, Window};

/// Every page by its title.
const EXAMPLE: &str = "SELECT ?page ?title
WHERE { ?page schema:name ?title }
ORDER BY ?title";
/// How core starts its refusal of an update.
const READ_ONLY: &str = "SPARQL updates are not allowed";

const MONO: TextStyle = TextStyle::new(13.0, 400.0).mono().lh(20.0);
/// How high a row is for a mouse.
const ROW: f32 = 30.0;

#[derive(Default)]
pub struct Console {
    edit: TextEdit,
    latest: Latest,
    running: bool,
    answer: Option<Result<Answer, String>>,
}

pub fn show(s: &mut Shell, tx: &mut Tx) {
    window::show(s, Window::Console, tx);
    let last = s.settings().last_sparql_query.clone();
    let console = s.get_mut::<Console>();
    // An answer still on its way was for the console before.
    console.latest.ask();
    *console = Console {
        edit: TextEdit::new(last.unwrap_or_else(|| EXAMPLE.to_owned())),
        latest: console.latest.clone(),
        ..Console::default()
    };
}

fn run(s: &mut Shell, _: &mut Tx) {
    let console = s.get_mut::<Console>();
    let query = console.edit.text.clone();
    if console.running || query.trim().is_empty() {
        return;
    }
    console.running = true;
    let question = console.latest.ask();
    let asked = query.clone();
    s.change_settings(move |settings| settings.last_sparql_query = Some(asked.clone()));
    if s.vault().is_none() {
        let console = s.get_mut::<Console>();
        console.running = false;
        console.answer = Some(Err("No vault is open.".to_owned()));
        return;
    }
    s.spawn_vault(
        Lane::Index,
        move |_, vault| {
            let output = index::sparql(vault, &query).map_err(explain)?;
            // Without the prefixes the names are only longer.
            let prefixes = index::prefixes(vault).unwrap_or_default();
            Ok(Answer::new(output, &prefixes, &vault.id))
        },
        move |s, answer, tx| {
            if question.is_latest() {
                let console = s.get_mut::<Console>();
                console.running = false;
                console.answer = Some(answer);
                tx.scroll_to_instant("find-rows", 0.0, 0.0);
            }
        },
    );
}

fn explain(e: IndexError) -> String {
    match e {
        IndexError::Busy => {
            "The index is busy: another Cerbo process is using it. Try again in a moment."
        }
        IndexError::Failed(e) if e.starts_with(READ_ONLY) => {
            "Only read-only queries are allowed (SELECT, ASK, CONSTRUCT, DESCRIBE)."
        }
        other => return other.to_string(),
    }
    .to_owned()
}

fn key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // The field has the focus also while words of the answer are selected.
    if Chord::ctrl('c').matches(ev, tx)
        && let Some(words) = tx.text_selection().map(|chosen| chosen.text.clone())
    {
        tx.copy(words);
        return true;
    }
    let is_run = ev.key == Key::Enter && ev.mods.cmd;
    if is_run {
        run(s, tx);
    }
    is_run
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>, k: &Kit, layer: &mut Vec<El>) {
    let console = s.get::<Console>();
    let header = row()
        .w_full()
        .h(48.0)
        .px(16.0)
        .center_y()
        .child(
            text("SPARQL Console")
                .role("heading")
                .font(TextStyle::new(15.0, 600.0).lh(22.0))
                .color(k.c.text_base)
                .grow(1.0),
        )
        .child(close_key("find-console-close", k));
    let field = text_input(&console.edit, MONO)
        .key("find-query")
        .label("SPARQL query")
        .autocorrect(false)
        .w_full()
        .min_h(6.0 * MONO.line_height)
        .color(k.c.text_base)
        .return_inserts_newline(true)
        .autofocus()
        .on_edit(|s: &mut Shell| &mut s.get_mut::<Console>().edit)
        .on_key_preview(key);
    let field = col()
        .key("find-query-box")
        .w_full()
        .h(6.0 * MONO.line_height + 18.0)
        .padding(8.0)
        .radius(k.radius.md)
        .border(1.0, k.c.border_base)
        .scroll(ScrollSpec::default())
        .child(field);
    let empty = widgets::is_blank(&console.edit);
    let button = widgets::primary(if console.running { "Running…" } else { "Run" })
        .icon(&icons::PLAY)
        .disabled(console.running || empty)
        .on_press(run)
        .build(k)
        .key("find-run");
    let small = |words: &str| {
        text(words.to_owned())
            .font(k.ty.small)
            .color(k.c.text_muted)
    };
    let count = match &console.answer {
        Some(Ok(Answer::Table { rows, .. })) if rows.len() == 1 => "1 row".to_owned(),
        Some(Ok(Answer::Table { rows, .. })) => format!("{} rows", rows.len()),
        _ => String::new(),
    };
    let touch = k.touch_controls();
    let hint = match touch {
        true => "read-only, prefixes predeclared",
        false => "to run · read-only, prefixes predeclared",
    };
    let bar = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(button)
        .children((!touch).then(|| keycap("Ctrl + ↵", k)))
        .child(small(hint).truncate())
        .child(el().grow(1.0))
        .child(small(&count).key("find-count").role("status").nowrap());
    let content = col()
        .child(header)
        .child(hairline(k.c.border_base))
        .child(
            col()
                .w_full()
                .padding(16.0)
                .gap(12.0)
                .child(field)
                .child(bar),
        )
        .child(hairline(k.c.border_base))
        .child(results(console, k));
    let frame = Frame {
        key: "find-console",
        label: "SPARQL Console",
        width: 960.0,
        top: 0.08,
        height: 0.84,
    };
    frame.build(cx, k, content, layer);
}

/// The key that closes a window, which can be pressed as well. Fingers get a
/// button instead.
pub fn close_key(key: &'static str, k: &Kit) -> El {
    if k.touch_controls() {
        return IconButton::new(&icons::X)
            .variant(IconButtonVariant::Ghost)
            .label("Close")
            .on_press(window::close)
            .build(k)
            .key(key);
    }
    keycap("Esc", k)
        .key(key)
        .role("button")
        .label("Close")
        .help("Close (Esc)")
        .focusable(true)
        .hover_fill(k.ext::<Colors>().accent)
        .on_press(|s: &mut Shell, _: &mut Tx| window::close(s))
}

fn results(console: &Console, k: &Kit) -> El {
    let answer = match &console.answer {
        None => return quiet("Run a query to see results.", k),
        Some(Err(e)) => {
            let why = text(e.clone())
                .key("find-error")
                .role("alert")
                .font(MONO)
                .color(k.c.danger.fg)
                .wrap_anywhere();
            return scrolled(words(why, k));
        }
        Some(Ok(answer)) => answer,
    };
    let content = match answer {
        Answer::Table { rows, .. } if rows.is_empty() => return quiet("No results.", k),
        Answer::Table { names, rows, .. } => table(names, rows, k),
        Answer::Boolean(yes) => scrolled(
            text(yes.to_string())
                .key("find-boolean")
                .font(TextStyle::new(20.0, 600.0).lh(28.0))
                .color(k.c.text_base),
        ),
        Answer::Turtle { text: turtle, .. } => {
            let empty = turtle.trim().is_empty();
            let shown = if empty { "# Empty graph" } else { turtle };
            let shown = text(shown.to_owned())
                .key("find-turtle")
                .font(MONO)
                .color(k.c.text_base)
                .wrap_anywhere();
            scrolled(words(shown, k))
        }
    };
    let notice = answer.notice().map(|words| {
        text(words)
            .key("find-cut")
            .font(k.ty.small)
            .color(k.c.text_muted)
            .wrap()
            .px(16.0)
            .pt(8.0)
    });
    col()
        .w_full()
        .min_h(0.0)
        .shrink()
        .children(notice)
        .child(content)
}

fn quiet(words: &'static str, k: &Kit) -> El {
    row().w_full().center().padding(32.0).child(
        text(words)
            .key("find-quiet")
            .font(k.ty.ui)
            .color(k.c.text_muted),
    )
}

/// A text of the answer, to select. The field keeps the focus: if it lost it, the
/// window would give it back at once, and that ends the selection.
fn words(text: El, k: &Kit) -> El {
    selectable(text, k).preserve_focus_on_press(true)
}

fn scrolled(content: El) -> El {
    col()
        .key("find-answer")
        .w_full()
        .min_h(0.0)
        .shrink()
        .padding(16.0)
        .scroll(ScrollSpec::default())
        .child(content)
}

fn table(names: &[String], rows: &[Vec<Cell>], k: &Kit) -> El {
    let height = widgets::target(k, ROW);
    let line = move || row().w_full().h(height).px(16.0).gap(16.0).center_y();
    let head = line().role("row").children(names.iter().map(|name| {
        text(name.clone())
            .role("columnheader")
            .font(k.ty.ui_medium)
            .color(k.c.text_muted)
            .truncate()
            .w(0.0)
            .grow(1.0)
    }));
    let (kit, border) = (k.clone(), k.c.border_base);
    let body = col().w_full().virtual_rows(
        rows.len(),
        height,
        |_: &Shell, i| format!("find-row-{i}").into(),
        move |s: &Shell, i| {
            let Some(Ok(Answer::Table { rows, .. })) = &s.get::<Console>().answer else {
                return el();
            };
            let cells = rows[i].iter().enumerate();
            line()
                .role("row")
                .border_sides([1.0, 0.0, 0.0, 0.0], border)
                .children(cells.map(|(j, c)| cell(s, c, format!("find-cell-{i}-{j}"), &kit)))
        },
    );
    col()
        .role("table")
        .label("Results")
        .w_full()
        .min_h(0.0)
        .shrink()
        .child(head)
        .child(
            col()
                .key("find-rows")
                .w_full()
                .h(rows.len() as f32 * height)
                .min_h(0.0)
                .shrink()
                .scroll(ScrollSpec::default())
                .child(body),
        )
}

fn cell(s: &Shell, cell: &Cell, key: String, k: &Kit) -> El {
    let quiet = |words: &str| text(words.to_owned()).font(k.ty.ui).color(k.c.text_muted);
    let place = row().role("cell").w(0.0).grow(1.0).min_w(0.0).gap(4.0);
    match cell {
        Cell::Empty => place,
        Cell::Blank(id) => place.child(quiet(id).truncate()),
        Cell::Literal { text: words, hint } => place
            .help(words.clone())
            .child(
                text(words.clone())
                    .font(k.ty.ui)
                    .color(k.c.text_base)
                    .truncate(),
            )
            .children((!hint.is_empty()).then(|| quiet(hint).nowrap())),
        Cell::Iri {
            text: short,
            iri,
            uuid,
        } => {
            // An object that is gone keeps its address.
            let object = uuid.as_ref().filter(|u| s.objects().entry(u).is_some());
            let Some(uuid) = object.cloned() else {
                return place.help(iri.clone()).child(quiet(short).truncate());
            };
            let title = s.objects().label(&uuid).to_owned();
            place.child(
                text(title.clone())
                    .key(key)
                    .role("link")
                    .label(title)
                    .help(iri.clone())
                    .focusable(true)
                    .font(k.ty.ui)
                    .color(k.ext::<Colors>().link)
                    .truncate()
                    // The words are 18 high, in a row with room for a finger.
                    .hit_slop(widgets::slop(k, 18.0))
                    .on_press(move |s: &mut Shell, tx: &mut Tx| {
                        window::close(s);
                        s.open(Target::object(uuid.clone()), How::Push, tx);
                    }),
            )
        }
    }
}
