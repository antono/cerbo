//! A whole row in a dialog, one field per column.

use std::collections::BTreeMap;

use cerbo_core::database::Column;
use cerbo_core::database_edit::DatabaseEdit;
use cerbruno_shell::{Shell, widgets};
use rune::{El, TextEdit, Tx, col, el, row, text};
use rune_kit::{Checkbox, DateTimeFieldState, Kit, TextInput};

use super::dialogs::{self, Dialog, Frame, field, problem};
use super::edit::{Editor, placeholder, time_field};
use super::keys::is_bool;
use super::look::{self, Around};
use super::pick::Picker;
use super::{Databases, RowRef, around, ask_class, cells, confirm_delete_row, say};
use crate::choose::quiet;

pub struct RowForm {
    table: String,
    columns: Vec<Column>,
    /// The row to change, with its values when the form opened.
    row: Option<(RowRef, Vec<String>)>,
    fields: Vec<Field>,
    /// The field whose list is open.
    pub picker: Option<(usize, Picker)>,
}

enum Field {
    Typed(Editor),
    /// Yes or no, or chosen from a list.
    Set(String),
}

fn form(s: &mut Shell) -> Option<&mut RowForm> {
    match &mut s.get_mut::<Databases>().dialog {
        Some(Dialog::Form(form)) => Some(form),
        _ => None,
    }
}

fn field_key(i: usize) -> String {
    format!("data-field-{i}")
}

impl RowForm {
    pub fn open(s: &mut Shell, row: Option<usize>, tx: &mut Tx) {
        let Some(table) = s.get::<Databases>().table() else {
            return;
        };
        let row = row.and_then(|at| Some((RowRef::of(table, at), table.rows.get(at)?.clone())));
        let fields = table.columns.iter().enumerate().map(|(i, column)| {
            let value = row.as_ref().map_or("", |(_, values)| values[i].as_str());
            if is_bool(column) || look::is_picked(column) {
                Field::Set(value.to_owned())
            } else {
                Field::Typed(Editor::open(column, value, None, tx))
            }
        });
        let form = RowForm {
            table: table.name.clone(),
            columns: table.columns.clone(),
            fields: fields.collect(),
            row,
            picker: None,
        };
        dialogs::open(s, Dialog::Form(Box::new(form)), tx);
    }

    fn stored(&self, i: usize) -> &str {
        self.row.as_ref().map_or("", |(_, values)| &values[i])
    }

    fn value(&self, i: usize) -> String {
        match &self.fields[i] {
            Field::Set(value) => value.clone(),
            Field::Typed(editor) => {
                let value = editor.value(&self.columns[i], self.stored(i));
                value.unwrap_or_default()
            }
        }
    }

    fn is_incomplete(&self, i: usize) -> bool {
        matches!(&self.fields[i], Field::Typed(editor) if editor.is_incomplete())
    }

    /// Only what the person changed is checked: a stored value that does not
    /// fit does not stop the others.
    fn problem(&self, i: usize, around: Around) -> Option<String> {
        if self.is_incomplete(i) {
            return Some(look::refusal_of(&self.columns[i]));
        }
        let value = self.value(i);
        if value == self.stored(i) {
            return None;
        }
        look::refusal(&self.columns[i], &value, around)
    }

    /// What the person changed, for a message.
    pub fn typed(&self) -> Option<String> {
        let changed = |i: &usize| self.is_incomplete(*i) || self.value(*i) != self.stored(*i);
        let all = (0..self.columns.len()).filter(changed);
        let all = all.map(|i| format!("{} \"{}\"", self.columns[i].name, self.value(i)));
        let all = all.collect::<Vec<_>>().join(", ");
        (!all.is_empty()).then_some(all)
    }

    fn picking(&self) -> Option<usize> {
        self.picker.as_ref().map(|(i, _)| *i)
    }

    pub fn picked(&mut self, value: String, tx: &mut Tx) {
        if let Some(i) = self.picking() {
            self.fields[i] = Field::Set(value);
        }
        self.stop_picking(tx);
    }

    pub fn stop_picking(&mut self, tx: &mut Tx) {
        if let Some((i, _)) = self.picker.take() {
            tx.focus(field_key(i), true);
        }
    }

    pub fn view(&self, s: &Shell, k: &Kit, layer: &mut Vec<El>) {
        let Some(around) = around(s) else { return };
        let fields = (0..self.columns.len()).map(|i| {
            let wrong = self.problem(i, around);
            let input = self.input(i, wrong.is_some(), around, k);
            col()
                .key(format!("data-form-{i}"))
                .w_full()
                .gap(4.0)
                .child(field(k, &self.columns[i].name, input))
                .children(wrong.map(|wrong| problem(k, &wrong)))
        });
        let delete = self.row.as_ref().map(|(row, _)| {
            let (table, row) = (self.table.clone(), row.clone());
            widgets::danger(k, "Delete row")
                .on_press(move |s: &mut Shell| {
                    dialogs::close(s);
                    // Rows may have come or gone since the form opened.
                    let shown = s.get::<Databases>().table();
                    let shown = shown.filter(|t| t.name == table);
                    match shown.and_then(|t| row.find_in(t)) {
                        Some(at) => confirm_delete_row(s, at),
                        None => say(s, Some("The row no longer exists.".to_owned())),
                    }
                })
                .build(k)
                .key("data-form-delete")
        });
        let what = if self.row.is_some() {
            "Edit row"
        } else {
            "New row"
        };
        Frame {
            title: format!("{what} · {}", self.table),
            confirm: "Save",
            fields: fields.collect(),
            extra: delete,
            blocked: false,
            save,
        }
        .build(s, k, layer);
        if let Some((i, picker)) = &self.picker {
            picker.view(s, k, field_key(*i), layer);
        }
    }

    fn input(&self, i: usize, wrong: bool, around: Around, k: &Kit) -> El {
        let column = &self.columns[i];
        match &self.fields[i] {
            Field::Set(value) if is_bool(column) => {
                let checkbox = Checkbox::new(value == "true")
                    .label(column.name.clone())
                    .hide_label()
                    .on_toggle(move |s: &mut Shell| {
                        if let Some(Field::Set(value)) = form(s).map(|f| &mut f.fields[i]) {
                            *value = super::keys::toggled(value).to_owned();
                        }
                    })
                    .build(k)
                    .key(field_key(i));
                row().child(checkbox)
            }
            Field::Set(value) => {
                let shown = look::look(column, value, around).text;
                let shown = if shown.is_empty() { "None" } else { &shown };
                row()
                    .key(field_key(i))
                    .role("button")
                    .label(format!("{}: {shown}", column.name))
                    .w_full()
                    .min_h(widgets::target(k, 36.0))
                    .px(10.0)
                    .center_y()
                    .radius(k.radius.sm)
                    .border(1.0, border(k, wrong))
                    .focusable(true)
                    .child(
                        text(shown.to_owned())
                            .font(k.ty.ui)
                            .color(k.c.text_base)
                            .truncate(),
                    )
                    .on_press(move |s: &mut Shell, tx: &mut Tx| pick(s, i, tx))
            }
            Field::Typed(Editor::Time(state)) => time_field(state, "data-field-time", &column.name)
                .key(field_key(i))
                .invalid(wrong)
                .on_edit(move |s: &mut Shell| time(s, i))
                .build(k),
            Field::Typed(Editor::Text(edit)) => {
                let input = TextInput::new(edit)
                    .autocorrect(false)
                    .label(column.name.clone())
                    .placeholder(placeholder(column))
                    .width(None)
                    .invalid(wrong)
                    .on_edit_opt(move |s: &mut Shell| typed(s, i))
                    .on_submit(save)
                    .build(k)
                    .key(field_key(i))
                    .grow(1.0);
                let quiet_text = |line: &str| quiet(k, line).nowrap();
                let unit = column
                    .unit
                    .as_ref()
                    .filter(|_| column.column_type == "number");
                let value = self.value(i);
                let words = column.column_type == "duration" && !wrong && !value.is_empty();
                col()
                    .w_full()
                    .gap(4.0)
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .center_y()
                            .child(input)
                            .children(unit.map(|unit| quiet_text(unit))),
                    )
                    .children(words.then(|| quiet_text(&cells::duration_words(&value))))
            }
            Field::Typed(Editor::Pick(_)) => el(),
        }
    }
}

fn border(k: &Kit, wrong: bool) -> rune::Color {
    if wrong {
        k.c.danger.fg
    } else {
        k.c.border_base
    }
}

fn typed(s: &mut Shell, i: usize) -> Option<&mut TextEdit> {
    match form(s)?.fields.get_mut(i)? {
        Field::Typed(Editor::Text(edit)) => Some(edit),
        _ => None,
    }
}

fn time(s: &mut Shell, i: usize) -> &mut DateTimeFieldState {
    let d = s.get_mut::<Databases>();
    match &mut d.dialog {
        Some(Dialog::Form(form)) => match form.fields.get_mut(i) {
            Some(Field::Typed(Editor::Time(state))) => state,
            _ => &mut d.no_time,
        },
        _ => &mut d.no_time,
    }
}

fn pick(s: &mut Shell, i: usize, tx: &mut Tx) {
    let Some(form) = form(s) else { return };
    let column = form.columns[i].clone();
    let class = column
        .class
        .clone()
        .filter(|_| column.column_type == "page");
    let mut picker = Picker::new(column, &form.value(i));
    picker.highlight_current(s);
    picker.focus(tx);
    if let Some(form) = self::form(s) {
        form.picker = Some((i, picker));
    }
    if let Some(class) = class {
        ask_class(s, class, super::CLASS_TRIES);
    }
}

fn save(s: &mut Shell, tx: &mut Tx) {
    // The reason is under the field.
    if let Err(wrong) = store(s) {
        tx.focus(field_key(wrong), true);
    }
}

/// Save what the person changed; fails with the first field that does not fit.
pub fn store(s: &mut Shell) -> Result<(), usize> {
    let Some(around) = around(s) else {
        return Ok(());
    };
    let Some(Dialog::Form(form)) = &s.get::<Databases>().dialog else {
        return Ok(());
    };
    let all = 0..form.columns.len();
    if let Some(wrong) = all.clone().find(|i| form.problem(*i, around).is_some()) {
        return Err(wrong);
    }
    let cells: BTreeMap<_, _> = all
        .map(|i| (form.columns[i].name.clone(), form.value(i), form.stored(i)))
        .filter(|(_, value, stored)| value != stored)
        .map(|(name, value, _)| (name, value))
        .collect();
    let table = form.table.clone();
    match form.row.clone() {
        Some(_) if cells.is_empty() => dialogs::close(s),
        Some((row, _)) => dialogs::save(s, move |files| {
            let id = files.row_id(&table, row)?;
            files.edit(DatabaseEdit::UpdateRow { table, id, cells })
        }),
        None => dialogs::save(s, move |files| {
            files.ids(&table)?;
            files.edit(DatabaseEdit::AddRow { table, cells })
        }),
    }
    Ok(())
}
