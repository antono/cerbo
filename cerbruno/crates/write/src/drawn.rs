//! Tables and pictures, drawn in the text field in place of their Markdown.

use std::ops::Range;

use cerbruno_shell::{Colors, Shell, widgets};
use pulldown_cmark::Alignment;
use rune::text::LineWidgetHeight;
use rune::{
    Cx, El, GridTrack, Image, Mods, Span, TextDecoration, TextStyle, Tx, col, el, rich, text,
};
use rune_kit::Kit;

use crate::links::{self, State};
use crate::pictures::Source;
use crate::preview::{self, Look, Picture, Piece, Shown, Table};
use crate::sheet::Sheet;
use crate::{FIELD, PAGE_WIDTH, Write, follow, paint};

/// What stands in the text instead of, or below, some of its lines.
pub struct Drawn {
    /// The lines that something is drawn instead of.
    pub instead: Vec<Range<usize>>,
    /// Each below the line that holds the byte.
    pub widgets: Vec<(usize, LineWidgetHeight, El)>,
}

/// Something drawn in the text, and where in the text one goes on after it.
pub struct Row {
    /// The key of its row, which is as wide as the page.
    pub key: String,
    /// The end of its last line.
    pub end: usize,
    /// What a text after it begins with, so that it is no part of it.
    pub gap: &'static str,
}

/// The rows of the pictures and tables, also of those not drawn now.
pub fn rows(sheet: &Sheet) -> Vec<Row> {
    let mut rows = Vec::new();
    for piece in &sheet.preview().pieces {
        let id = piece.shown.id;
        let tables = piece.shown.tables.iter().enumerate();
        rows.extend(tables.map(|(i, table)| Row {
            key: table_row_key(id, i),
            end: piece.at + table.lines.end,
            gap: "\n\n",
        }));
        let pictures = piece.shown.pictures.iter().enumerate();
        rows.extend(pictures.map(|(i, picture)| Row {
            key: picture_row_key(id, i),
            end: piece.at + picture.line.end,
            gap: "\n",
        }));
    }
    rows
}

/// The highest a picture gets: 28 lines of the old app.
const PICTURE_HEIGHT: f32 = 28.0 * paint::BODY;

/// The tables and pictures of the page, for a selection or `None` while the
/// text has no focus.
pub fn all(
    s: &Shell,
    write: &Write,
    sheet: &Sheet,
    selection: Option<(usize, usize)>,
    cx: &mut Cx<Shell>,
    k: &Kit,
) -> Drawn {
    let mut out = Drawn {
        instead: Vec::new(),
        widgets: Vec::new(),
    };
    let touched = |lines: &Range<usize>| selection.is_some_and(|sel| preview::touches(sel, lines));
    // Only the width, or every new line would draw the page twice.
    let width = cx
        .layout_with(FIELD, |[_, _, width, _]| width)
        .unwrap_or(PAGE_WIDTH);
    for piece in &sheet.preview().pieces {
        let shown = &piece.shown;
        let text = &sheet.text()[piece.at..];
        for (i, table) in shown.tables.iter().enumerate() {
            let lines = preview::shift(&table.lines, piece.at);
            if touched(&lines) {
                continue;
            }
            // The row that is made has this key then.
            let drawn = rune::memo(table_row_key(shown.id, i), sheet.generation, || {
                let state = |i: usize| links::state(s, &write.prefixes, &shown.links[i].aim);
                table_view(shown.id, i, text, shown, table, &state, k)
            });
            out.instead(lines, known(&table_key(shown.id, i), cx), drawn);
        }
        for (i, picture) in shown.pictures.iter().enumerate() {
            let line = preview::shift(&picture.line, piece.at);
            let (from, to) = selection.unwrap_or_default();
            let in_table =
                |t: &Table| t.lines.start <= picture.line.start && picture.line.end <= t.lines.end;
            if (touched(&line) && from != to) || shown.tables.iter().any(in_table) {
                continue;
            }
            let Some(view) = picture_view(shown.id, i, picture, write, width, k) else {
                continue;
            };
            let height = known(&picture_key(shown.id, i), cx);
            if picture.alone && !touched(&line) {
                out.instead(line, height, view);
            } else {
                out.widgets.push((line.end, height, view));
            }
        }
    }
    out
}

/// The space above and below what is drawn, in its row.
const AROUND: f32 = 4.0;

/// The height of the row of what has the `key`, as it was laid out last. The
/// view runs again when that changes.
///
/// `Auto` is only for the first time: with it Rune lays out the text without the
/// rows and then again with them, and both times makes every paragraph between
/// the first and the last row anew. With a few hundred tables that took five
/// times as long as all the rest of a key.
fn known(key: &str, cx: &Cx<Shell>) -> LineWidgetHeight {
    match cx.layout_with(key, |[_, _, _, height]| height) {
        Some(height) if height > 0.0 => LineWidgetHeight::Fixed(height + 2.0 * AROUND),
        _ => LineWidgetHeight::Auto,
    }
}

/// The row around what is drawn. It leaves its content as high as it wants to
/// be, or `known` would never learn of another height.
fn row() -> El {
    rune::row().w_full().items_start().py(AROUND)
}

impl Drawn {
    /// Show `view` where the `lines` are.
    fn instead(&mut self, lines: Range<usize>, height: LineWidgetHeight, view: El) {
        // Below the line before them, whose break is hidden with them.
        let at = lines.start.saturating_sub(1);
        self.widgets.push((at, height, view));
        self.instead.push(lines);
    }
}

/// `None` until the picture can be shown.
fn picture_view(
    id: u64,
    i: usize,
    picture: &Picture,
    write: &Write,
    width: f32,
    k: &Kit,
) -> Option<El> {
    let key = picture_key(id, i);
    let name = match picture.alt.trim() {
        "" => picture.title.trim(),
        alt => alt,
    };
    let view = match write.pictures.get(&picture.src)? {
        Source::Unknown | Source::Reading(_) => return None,
        Source::Shown(image) => {
            let [w, h] = fitted(image, width)?;
            el().size(w, h)
                .pixels(image.pixels())
                .role("image")
                .label(name.to_owned())
        }
        Source::NotDownloaded => {
            let name = if name.is_empty() { "Picture" } else { name };
            let said = format!("{name}: not downloaded");
            let look = Span::new(0, said.len()).italic();
            rich(said, vec![look])
                .font(TextStyle::new(paint::BODY, 400.0).lh(paint::LINE))
                .color(k.c.text_muted)
                .min_h(widgets::target(k, 0.0))
                .help(
                    "Not downloaded: its bytes are still on the LFS server; the next sync \
                     downloads it",
                )
        }
    };
    let view = view.key(key).on_press(move |s: &mut Shell, tx: &mut Tx| {
        let place = |p: &Piece| Some(p.shown.pictures.get(i)?.range.start);
        put_caret(s, id, place, tx);
    });
    let row = row().child(view);
    // Beside the picture one goes on after it, as beside a line of text.
    let after = move |p: &Piece| Some(p.shown.pictures.get(i)?.line.end);
    Some(
        row.key(picture_row_key(id, i))
            .on_background_press(move |s: &mut Shell, tx: &mut Tx| put_caret(s, id, after, tx)),
    )
}

fn picture_key(id: u64, picture: usize) -> String {
    format!("write-picture-{id}-{picture}")
}

fn picture_row_key(id: u64, picture: usize) -> String {
    format!("write-row-{id}-picture-{picture}")
}

/// The size of the picture in a page `width` points wide.
fn fitted(image: &Image, width: f32) -> Option<[f32; 2]> {
    let [w, h] = image.intrinsic_size()?;
    let scale = (width / w).min(PICTURE_HEIGHT / h).min(1.0);
    (scale > 0.0).then_some([w * scale, h * scale])
}

/// Write in the Markdown of something drawn in the block `id`.
fn put_caret(s: &mut Shell, id: u64, place: impl Fn(&Piece) -> Option<usize>, tx: &mut Tx) {
    let sheet = s.get::<Write>().sheet.borrow();
    let pieces = &sheet.preview().pieces;
    let piece = pieces.iter().find(|p| p.shown.id == id);
    let at = piece.and_then(|p| Some(p.at + place(p)?));
    drop(sheet);
    if let (Some(at), Some(edit)) = (at, s.doc_edit()) {
        edit.set_caret(at);
        tx.focus(FIELD, false);
    }
}

fn table_row_key(id: u64, table: usize) -> String {
    format!("write-row-{id}-table-{table}")
}

fn table_key(id: u64, table: usize) -> String {
    format!("write-table-{id}-{table}")
}

fn cell_key(id: u64, table: usize, row: usize, column: usize) -> String {
    format!("write-cell-{id}-{table}-{row}-{column}")
}

fn table_view(
    id: u64,
    index: usize,
    text: &str,
    shown: &Shown,
    table: &Table,
    state: &impl Fn(usize) -> State,
    k: &Kit,
) -> El {
    let columns = table.aligns.len();
    let mut cells = Vec::new();
    for (r, row) in table.rows.iter().enumerate() {
        for c in 0..columns {
            let cell = Cell::of(text, shown, row.get(c), r == 0, state, k);
            let align = table.aligns[c];
            cells.push(cell.view(cell_key(id, index, r, c), align, r == 0, k));
        }
    }
    let grid = el()
        .key(table_key(id, index))
        .role("table")
        .grid_columns(&vec![GridTrack::auto(); columns])
        .gap(1.0)
        .padding(1.0)
        // The lines are what shows between the cells.
        .fill(k.c.border_base)
        .children(cells)
        .on_press_with(Mods::CMD, move |_: &mut Shell, tx: &mut Tx| {
            on_link(id, index, true, tx);
        })
        .on_middle_press(move |_: &mut Shell, tx: &mut Tx| on_link(id, index, false, tx))
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            write_in(s, id, index, tx);
        });
    let after = move |p: &Piece| Some(p.shown.tables.get(index)?.lines.end);
    // As wide as its cells, and no wider than the page.
    row()
        .child(grid.max_w_full())
        .on_background_press(move |s: &mut Shell, tx: &mut Tx| put_caret(s, id, after, tx))
}

fn write_in(s: &mut Shell, id: u64, index: usize, tx: &mut Tx) {
    put_caret(s, id, |p| Some(p.shown.tables.get(index)?.lines.start), tx);
}

/// Follow the link under the pointer; `or_write` puts the caret into the table
/// when there is none.
fn on_link(id: u64, index: usize, or_write: bool, tx: &mut Tx) {
    let Some(point) = tx.press_point().map(|p| p.window()) else {
        return;
    };
    tx.text_at_in(
        table_key(id, index),
        point.x,
        point.y,
        false,
        move |s: &mut Shell, hit, tx| {
            let aim = hit.and_then(|hit| {
                let sheet = s.get::<Write>().sheet.borrow();
                let piece = sheet.preview().pieces.iter().find(|p| p.shown.id == id)?;
                let table = piece.shown.tables.get(index)?;
                let rows = table.rows.iter().enumerate();
                let mut cells = rows.flat_map(|(r, row)| {
                    let cells = row.iter().enumerate();
                    cells.map(move |(c, cell)| (cell_key(id, index, r, c), cell))
                });
                let (_, cell) = cells.find(|(key, _)| Some(key.as_str()) == hit.key())?;
                let parts = parts(&sheet.text()[piece.at..], &piece.shown, cell);
                // The place in what is shown leads to the place in the text.
                let mut left = hit.offset();
                let part = parts.iter().find(|(range, _)| {
                    let here = left < range.len();
                    if !here {
                        left -= range.len();
                    }
                    here
                })?;
                let at = part.0.start + left;
                let link = piece.shown.links.iter().find(|l| l.text.contains(&at))?;
                Some(link.aim.clone())
            });
            let followed = aim.is_some_and(|aim| follow(s, &aim, tx));
            if !followed && or_write {
                write_in(s, id, index, tx);
            }
        },
    );
}

/// The visible parts of a cell and how each looks.
fn parts(text: &str, shown: &Shown, cell: &Range<usize>) -> Vec<(Range<usize>, Look)> {
    let mut cuts = vec![cell.start, cell.end];
    let mut cut = |range: &Range<usize>| {
        cuts.extend(
            [range.start, range.end]
                .into_iter()
                .filter(|at| cell.contains(at)),
        );
    };
    let pipes = text[cell.clone()].match_indices("\\|");
    let escapes: Vec<Range<usize>> = pipes
        .map(|(i, _)| cell.start + i..cell.start + i + 1)
        .collect();
    shown.looks.iter().for_each(|(range, _)| cut(range));
    shown.marks().for_each(&mut cut);
    escapes.iter().for_each(&mut cut);
    cuts.sort_unstable();
    cuts.dedup();
    let within = |at: usize, range: &Range<usize>| range.contains(&at);
    cuts.windows(2)
        .map(|pair| pair[0]..pair[1])
        .filter(|r| !escapes.contains(r) && !shown.marks().any(|m| within(r.start, m)))
        .map(|r| {
            let look = shown.looks.iter().find(|(range, _)| within(r.start, range));
            let plain = Look {
                flags: 0,
                heading: 0,
            };
            // The table as a whole is fixed-width only while it is text.
            let look = look.map_or(plain, |(_, look)| look.without(preview::MONO));
            (r, look)
        })
        .collect()
}

/// A cell as it is shown.
#[derive(Default)]
struct Cell {
    text: String,
    spans: Vec<Span>,
    strikes: Vec<(usize, usize, Option<rune::Color>)>,
    lines: Vec<TextDecoration>,
}

impl Cell {
    fn of(
        text: &str,
        shown: &Shown,
        cell: Option<&Range<usize>>,
        header: bool,
        state: &impl Fn(usize) -> State,
        k: &Kit,
    ) -> Cell {
        let mut out = Cell::default();
        for (range, look) in cell.map(|c| parts(text, shown, c)).unwrap_or_default() {
            let from = out.text.len();
            out.text.push_str(&text[range.clone()]);
            let here = from..out.text.len();
            let mut links = shown.links.iter();
            let link = links
                .position(|l| l.text.contains(&range.start))
                .filter(|_| look.has(preview::LINK))
                .map(state);
            let span = paint::span(&here, look, link.as_ref(), k);
            out.spans.push(if header { span.bold() } else { span });
            if look.has(preview::STRIKE) {
                out.strikes.push((here.start, here.end, None));
            }
            if let Some((color, style)) = link.and_then(|state| state.underline(k)) {
                let line = TextDecoration::underline(here).color(color).style(style);
                out.lines.push(line);
            }
        }
        out
    }

    fn view(self, key: String, align: Alignment, header: bool, k: &Kit) -> El {
        let text = match self.text.is_empty() {
            true => text(""),
            false => rich(self.text, self.spans)
                .strikes(self.strikes)
                .text_decorations(self.lines),
        };
        let text = text
            .key(key)
            .font(TextStyle::new(paint::BODY, 400.0).lh(paint::LINE))
            .color(k.c.text_base)
            .wrap();
        let cell = col()
            .role(if header { "columnheader" } else { "cell" })
            .h_full()
            .px(0.6 * paint::BODY)
            .py(0.25 * paint::BODY)
            .fill(k.ext::<Colors>().editor);
        let cell = match align {
            Alignment::Center => cell.items_center(),
            Alignment::Right => cell.items_end(),
            Alignment::Left | Alignment::None => cell,
        };
        cell.child(text)
    }
}
