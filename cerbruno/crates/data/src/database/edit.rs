//! Editing one cell in place.

use std::collections::BTreeMap;

use cerbo_core::database::Column;
use cerbo_core::database_edit::DatabaseEdit;
use cerbruno_shell::{Shell, widgets};
use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row, text_input};
use rune_kit::{
    DateTimeField, DateTimeFieldState, DateTimeValue, DateValue, HourCycle, Kit, TimeValue,
};

use super::dialogs::problem;
use super::keys::{self, Act, Cell};
use super::pick::Picker;
use super::{Databases, RowRef, around, ask_class, cells, change, grid, look, say};

pub struct Editing {
    pub at: Cell,
    pub editor: Editor,
    /// What the cell had when the editor opened.
    original: String,
    /// Why the last try to save it was refused. It shows in the cell.
    pub refused: Option<String>,
}

impl Editing {
    /// What the person typed into a cell of `column`, if it is not what the
    /// cell had.
    pub fn typed(&self, column: &Column) -> Option<String> {
        let value = self.editor.value(column, &self.original)?;
        (!value.is_empty() && value != self.original).then_some(value)
    }
}

pub enum Editor {
    Text(Box<TextEdit>),
    Time(Box<DateTimeFieldState>),
    Pick(Box<Picker>),
}

const TEXT: &str = "data-cell-input";
const TIME: &str = "data-cell-time";

impl Editor {
    /// For `value` as it is stored, or for `typed` in its place. A list is
    /// searched for `typed`.
    pub fn new(column: &Column, value: &str, typed: Option<String>) -> Editor {
        if look::is_picked(column) {
            let mut picker = Picker::new(column.clone(), value);
            if let Some(typed) = typed.filter(|t| !t.trim().is_empty()) {
                picker.search_for(typed);
            }
            Editor::Pick(Box::new(picker))
        } else if column.column_type == "datetime" {
            // A single typed digit is no time yet.
            let time = typed.as_deref().and_then(cells::local_time);
            let time = time.or_else(|| cells::local_time(value));
            Editor::Time(Box::new(DateTimeFieldState::new(time.and_then(to_field))))
        } else {
            Editor::text(column, value, typed)
        }
    }

    /// [`Editor::new`] for what the person just pressed. After a tap a date and
    /// time is one text: phones show their keyboard only for a text field, and
    /// its parts are none.
    pub fn open(column: &Column, value: &str, typed: Option<String>, tx: &Tx) -> Editor {
        if column.column_type == "datetime" && tx.touch_tap() {
            Editor::text(column, value, typed)
        } else {
            Editor::new(column, value, typed)
        }
    }

    fn text(column: &Column, value: &str, typed: Option<String>) -> Editor {
        let text = typed.unwrap_or_else(|| cells::editor_text(column, value));
        let mut edit = TextEdit::new(text);
        edit.set_selection(edit.text.len(), edit.text.len());
        Editor::Text(Box::new(edit))
    }

    /// What a typed editor would store in place of `original`; a picker stores
    /// its value itself.
    pub fn value(&self, column: &Column, original: &str) -> Option<String> {
        match self {
            // An unchanged text keeps the stored form, such as `PT120M`.
            Editor::Text(edit) if edit.text == cells::editor_text(column, original) => {
                Some(original.to_owned())
            }
            Editor::Text(edit) if column.column_type == "datetime" => {
                Some(cells::typed_time(&edit.text, original))
            }
            Editor::Text(edit) => Some(cells::stored_text(column, &edit.text)),
            // What is stored is no time and nobody gave another one.
            Editor::Time(time)
                if time.value().is_none() && cells::local_time(original).is_none() =>
            {
                Some(original.to_owned())
            }
            Editor::Time(time) => Some(cells::stored_time(
                time.value().and_then(from_field),
                original,
            )),
            Editor::Pick(_) => None,
        }
    }

    /// Some parts of a date and a time are there, but not all.
    pub fn is_incomplete(&self) -> bool {
        matches!(self, Editor::Time(time) if time.value().is_none() && time.has_draft())
    }

    fn focus(&self, tx: &mut Tx) {
        match self {
            Editor::Text(_) => tx.focus_when_shown(TEXT, false),
            Editor::Time(_) => tx.focus_when_shown(format!("{TIME}-year"), false),
            Editor::Pick(picker) => picker.focus(tx),
        }
    }
}

fn is_editor(key: &str) -> bool {
    key == TEXT || key.starts_with(TIME)
}

/// The editor moves with its cell to another place in the grid: the part of it
/// that has the focus gets it again there.
pub fn keep_focus(tx: &mut Tx) {
    let key = tx.focused().filter(|key| is_editor(key)).map(str::to_owned);
    if let Some(key) = key {
        tx.focus_when_shown(key, false);
    }
}

fn to_field(time: NaiveDateTime) -> Option<DateTimeValue> {
    let small = |n: u32| u8::try_from(n).ok();
    let date = DateValue::new(time.year(), small(time.month())?, small(time.day())?)?;
    let hour = TimeValue::hm(small(time.hour())?, small(time.minute())?)?;
    Some(DateTimeValue::new(date, hour))
}

fn from_field(value: DateTimeValue) -> Option<NaiveDateTime> {
    let (date, time) = (value.date(), value.time());
    NaiveDate::from_ymd_opt(date.year(), date.month().into(), date.day().into())?.and_hms_opt(
        time.hour().into(),
        time.minute().into(),
        0,
    )
}

/// A date and a time in parts, as `yyyy-mm-dd hh:mm`.
pub fn time_field(state: &DateTimeFieldState, key: &'static str, label: &str) -> DateTimeField {
    DateTimeField::new(state)
        .key(key)
        .label(label.to_owned())
        .hour_cycle(HourCycle::H24)
        .allow_empty(true)
}

pub fn placeholder(column: &Column) -> &'static str {
    match column.column_type.as_str() {
        "date" => "YYYY-MM-DD",
        "datetime" => "YYYY-MM-DD hh:mm",
        "duration" => "h:mm or PT2H30M",
        _ => "",
    }
}

/// Start editing the cell, or turn yes into no.
pub fn start(s: &mut Shell, at: Cell, typed: Option<String>, tx: &mut Tx) {
    let d = s.get_mut::<Databases>();
    let Some(column) = d.table().and_then(|t| t.columns.get(at.column)).cloned() else {
        return;
    };
    let value = d.cell(at).unwrap_or_default().to_owned();
    d.selected = Some(at);
    if keys::is_bool(&column) {
        return save(s, at, keys::toggled(&value).to_owned());
    }
    let mut editor = Editor::open(&column, &value, typed, tx);
    if let Editor::Pick(picker) = &mut editor {
        picker.highlight_current(s);
    }
    editor.focus(tx);
    let d = s.get_mut::<Databases>();
    d.message = None;
    d.editing = Some(Editing {
        at,
        editor,
        original: value,
        refused: None,
    });
    if let ("page", Some(class)) = (column.column_type.as_str(), column.class) {
        ask_class(s, class, super::CLASS_TRIES);
    }
}

/// Save what is typed. False while it is refused, and then it is still edited.
pub fn commit(s: &mut Shell, tx: &mut Tx) -> bool {
    let d = s.get::<Databases>();
    let (Some(editing), Some(table)) = (&d.editing, d.table()) else {
        return true;
    };
    let (at, original) = (editing.at, &editing.original);
    let Some(column) = table.columns.get(at.column) else {
        return true;
    };
    let Some(value) = editing.editor.value(column, original) else {
        // A picker keeps nothing by itself.
        return true;
    };
    let refusal = if editing.editor.is_incomplete() {
        Some(look::refusal_of(column))
    } else if value == *original {
        stop(s);
        return true;
    } else {
        around(s).and_then(|around| look::refusal(column, &value, around))
    };
    if let Some(why) = refusal {
        refuse(s, why, tx);
        return false;
    }
    save(s, at, value);
    true
}

/// Show in the cell why its value is not saved.
fn refuse(s: &mut Shell, why: String, tx: &mut Tx) {
    if let Some(editing) = &mut s.get_mut::<Databases>().editing {
        editing.refused = Some(why);
        // The reason makes the cell higher.
        tx.scroll_into_view(grid::cell_key(editing.at));
    }
}

/// Save what is typed because the person goes on with something else. A value
/// that is refused keeps the focus: it can be corrected, or given up with
/// Escape.
pub fn leave(s: &mut Shell, tx: &mut Tx) -> bool {
    let saved = commit(s, tx);
    if !saved && let Some(editing) = &s.get::<Databases>().editing {
        editing.editor.focus(tx);
    }
    saved
}

/// Close the editor and keep the cell as it was.
pub fn stop(s: &mut Shell) {
    let d = s.get_mut::<Databases>();
    d.editing = None;
    d.message = None;
}

/// Store `value` in the cell. It shows at once; if core refuses it, the stored
/// value comes back and what was typed is there to be corrected.
pub fn save(s: &mut Shell, at: Cell, value: String) {
    stop(s);
    let d = s.get_mut::<Databases>();
    let Some(table) = d.table() else { return };
    let Some(column) = table.columns.get(at.column).cloned() else {
        return;
    };
    let (name, row) = (table.name.clone(), RowRef::of(table, at.row));
    let Some(cell) = d.cell_mut(at).filter(|cell| **cell != value) else {
        return;
    };
    let before = std::mem::replace(cell, value.clone());
    let (table, to) = (name.clone(), row.clone());
    let cells = BTreeMap::from([(column.name.clone(), value.clone())]);
    change(
        s,
        move |files| {
            let id = files.row_id(&table, to)?;
            files.edit(DatabaseEdit::UpdateRow { table, id, cells })
        },
        move |s, made, tx| {
            let Err(why) = made else { return };
            let d = s.get_mut::<Databases>();
            // The cell may be in another place by now, or nowhere.
            let gone = why.contains("no longer exists");
            let place = d.find(&name, &row, &column).filter(|_| !gone);
            if d.is_saving()
                && let Some(cell) = place.and_then(|at| d.cell_mut(at))
                && *cell == value
            {
                // The files are shown again only after the other edits.
                *cell = before;
            }
            let typed = !look::is_picked(&column) && !keys::is_bool(&column);
            match place.filter(|_| d.is_idle()) {
                Some(at) if typed => {
                    start(s, at, Some(value), tx);
                    return refuse(s, why, tx);
                }
                // There is no place to correct it, so it is shown to be copied.
                None if typed && !value.is_empty() => {
                    let what = format!("{why}\nNot saved: \"{value}\"");
                    return s.fail("Could not save the cell", what);
                }
                _ => {}
            }
            say(s, Some(why));
        },
    );
}

pub fn add_row(s: &mut Shell) {
    let Some(table) = s.get::<Databases>().table() else {
        return;
    };
    let name = table.name.clone();
    change(
        s,
        move |files| {
            files.ids(&name)?;
            files.edit(DatabaseEdit::AddRow {
                table: name,
                cells: BTreeMap::new(),
            })
        },
        |s, made, tx| {
            let id = match made {
                Ok(made) => made.row,
                Err(why) => return say(s, Some(why)),
            };
            if !s.get::<Databases>().is_idle() {
                // The person went on with something else.
                return;
            }
            say(s, None);
            let table = s.get::<Databases>().table();
            let row = table.and_then(|t| t.ids.iter().position(|i| Some(i) == id.as_ref()));
            let has_columns = table.is_some_and(|t| !t.columns.is_empty());
            if let Some(row) = row.filter(|_| has_columns) {
                let at = Cell { row, column: 0 };
                start(s, at, None, tx);
                if s.get::<Databases>().editing.is_none() {
                    tx.focus(grid::KEY, false);
                }
                tx.scroll_into_view(grid::cell_key(at));
            }
        },
    );
}

pub fn delete_row(s: &mut Shell, table: String, row: RowRef) {
    change(
        s,
        move |files| {
            let id = files.row_id(&table, row)?;
            files.edit(DatabaseEdit::DeleteRow { table, id })
        },
        |s, made, _| {
            s.get_mut::<Databases>().selected = None;
            say(s, made.err());
        },
    );
}

/// The keys of the grid: it or a button in it has the focus, or nothing has it
/// while a cell is selected.
pub fn on_grid_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let d = s.get::<Databases>();
    if d.editing.is_some() {
        if ev.key == Key::Escape {
            cancel(s, tx);
            return true;
        }
        // What the editor left must not delete the database.
        return keys::erases(ev);
    }
    let on_grid = tx.focused() == Some(grid::KEY);
    let on_button = tx.focused().is_some() && !on_grid;
    let at = match d.selected {
        Some(at) => at,
        None if on_grid && !keys::erases(ev) => Cell { row: 0, column: 0 },
        None => return false,
    };
    let Some(act) = d.table().and_then(|table| keys::act(ev, at, table)) else {
        return false;
    };
    match act {
        Act::Clear => save(s, at, String::new()),
        // A button in the grid has keys of its own.
        _ if on_button => return false,
        Act::Go(to) => select(s, to, tx),
        Act::Edit(typed) => start(s, at, typed, tx),
        Act::Toggle => start(s, at, None, tx),
    }
    true
}

pub fn select(s: &mut Shell, at: Cell, tx: &mut Tx) {
    s.get_mut::<Databases>().selected = Some(at);
    tx.focus(grid::KEY, false);
    tx.scroll_into_view(grid::cell_key(at));
}

pub fn on_cell_press(s: &mut Shell, at: Cell, tx: &mut Tx) {
    let d = s.get::<Databases>();
    if let Some(editing) = &d.editing {
        if editing.refused.is_some() {
            leave(s, tx);
        }
        return;
    }
    let column = d.table().and_then(|t| t.columns.get(at.column));
    let is_bool = column.is_some_and(keys::is_bool);
    // A finger has no Enter: the next tap edits, however late it comes.
    let again = tx.touch_tap() && d.selected == Some(at);
    select(s, at, tx);
    if is_bool || again {
        start(s, at, None, tx);
    }
}

fn on_editor_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let d = s.get::<Databases>();
    let Some(editing) = &d.editing else {
        return false;
    };
    let at = editing.at;
    let in_parts = matches!(editing.editor, Editor::Time(_));
    match ev.key {
        Key::Escape => {
            stop(s);
            select(s, at, tx);
        }
        Key::Enter => {
            if commit(s, tx) {
                select(s, at, tx);
            }
        }
        // Tab walks the parts of a date and a time.
        Key::Tab if !in_parts => {
            let next = d.table().and_then(|t| keys::next(at, t, ev.mods.shift));
            if commit(s, tx) {
                select(s, next.unwrap_or(at), tx);
            }
        }
        _ => return false,
    }
    true
}

fn text_of(s: &mut Shell) -> Option<&mut TextEdit> {
    match &mut s.get_mut::<Databases>().editing.as_mut()?.editor {
        Editor::Text(edit) => Some(edit),
        _ => None,
    }
}

fn on_focus(s: &mut Shell, focused: bool, tx: &mut Tx) {
    // An editor that moved with its cell has the focus in its new place.
    if focused || tx.focused().is_some_and(is_editor) {
        return;
    }
    // What was opened meanwhile, or is typed into, needs the focus itself.
    let menu = s.get::<Databases>().menu.is_some();
    if menu || s.dialog_open() || tx.text_focused() {
        commit(s, tx);
    } else {
        leave(s, tx);
    }
}

/// The editor inside a cell. A picker is drawn beside its cell instead.
pub fn view(editing: &Editing, column: &Column, k: &Kit) -> Option<El> {
    let refused = editing.refused.as_deref();
    let editor = match &editing.editor {
        Editor::Text(edit) => {
            let hint = placeholder(column);
            let field = text_input(edit, grid::font())
                .key(TEXT)
                .label(column.name.clone())
                .color(k.c.text_base)
                .placeholder(hint, k.c.text_muted)
                .invalid(refused.is_some())
                .w_full()
                .hit_slop(widgets::slop(k, grid::font().line_px()))
                .on_edit_opt(text_of)
                .on_input_key(on_editor_key)
                .on_focus_change(on_focus);
            // A hint of two lines would move the rows under it.
            if hint.is_empty() {
                field
            } else {
                field.single_line()
            }
        }
        Editor::Time(state) => time_field(state, TIME, &column.name)
            .plain()
            .invalid(refused.is_some())
            .on_edit(|s: &mut Shell| {
                let d = s.get_mut::<Databases>();
                match d.editing.as_mut().map(|e| &mut e.editor) {
                    Some(Editor::Time(state)) => state,
                    _ => &mut d.no_time,
                }
            })
            .on_key(on_editor_key)
            .on_focus_change(on_focus)
            .build(k),
        Editor::Pick(_) => return None,
    };
    let why = refused.map(|why| {
        problem(k, why)
            .key("data-cell-refusal")
            .role("alert")
            .label(why.to_owned())
    });
    // A finger has no Escape to give it up.
    let discard = refused.filter(|_| k.touch_controls()).map(|_| {
        let button = widgets::secondary("Discard").on_press(cancel).build(k);
        row().child(button.key("data-cell-discard"))
    });
    Some(
        col()
            .key("data-cell-editor")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .gap(4.0)
            .child(editor)
            .children(why)
            .children(discard),
    )
}

/// A chosen value goes into the cell; core looks whether it is there.
pub fn picked(s: &mut Shell, value: String, tx: &mut Tx) {
    if let Some(at) = s.get::<Databases>().editing.as_ref().map(|e| e.at) {
        save(s, at, value);
        select(s, at, tx);
    }
}

pub fn cancel(s: &mut Shell, tx: &mut Tx) {
    if let Some(at) = s.get::<Databases>().editing.as_ref().map(|e| e.at) {
        stop(s);
        select(s, at, tx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::tests::column;

    #[test]
    fn a_time_that_was_refused_is_there_again() {
        let column = column("at", "datetime");
        let time = "2026-12-31T13:07";
        let editor = Editor::new(&column, "", Some(time.into()));
        assert_eq!(editor.value(&column, "").as_deref(), Some(time));
        // A digit that opens the editor does not empty the cell.
        let editor = Editor::new(&column, time, Some("2".into()));
        assert_eq!(editor.value(&column, time).as_deref(), Some(time));
    }
}
