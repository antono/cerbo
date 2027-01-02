//! The dialogs of a database. One saves in the background and closes when core
//! took the edit; a refusal is shown in it.

use cerbo_core::database_edit::{DatabaseEdit, EditResult};
use cerbruno_shell::{Colors, Shell, widgets};
use rune::{Cx, El, TextEdit, Tx, col, text};
use rune_kit::{Kit, KitCx, TextInput};

use super::column::ColumnDialog;
use super::form::{self, RowForm};
use super::{Databases, Files, change, draft, terms};

pub enum Dialog {
    Rename(Box<Rename>),
    Column(Box<ColumnDialog>),
    Class(ClassDialog),
    Form(Box<RowForm>),
}

impl Dialog {
    /// What the person changed in it, for a message.
    fn typed(&self) -> Option<String> {
        match self {
            Dialog::Rename(rename) => rename.typed(),
            Dialog::Column(column) => column.typed(),
            Dialog::Class(class) => class.typed(),
            Dialog::Form(form) => form.typed(),
        }
    }
}

/// A new name for a table, or for a column of it.
pub struct Rename {
    pub table: String,
    pub column: Option<String>,
    pub edit: TextEdit,
}

/// What each row of a table is.
pub struct ClassDialog {
    pub table: String,
    pub class: String,
    /// The class it has when the dialog opens.
    pub before: String,
}

const KEY: &str = "data-dialog";
const NAME: &str = "data-rename-name";

pub fn open(s: &mut Shell, dialog: Dialog, tx: &mut Tx) {
    s.close_dialogs(tx);
    let d = s.get_mut::<Databases>();
    d.dialog = Some(dialog);
    d.dialog_number += 1;
    d.saving = false;
    d.refusal = None;
    s.modal(true);
}

pub fn close(s: &mut Shell) {
    let d = s.get_mut::<Databases>();
    d.terms = None;
    if d.dialog.take().is_some() {
        s.modal(false);
    }
}

/// What the person changed in the open dialog and did not save yet.
pub fn typed(d: &Databases) -> Option<String> {
    let dialog = d.dialog.as_ref().filter(|_| !d.saving);
    dialog.and_then(Dialog::typed)
}

/// The app closes the dialog, not the person. A row is saved as with Save, as
/// it may be long; anything else that was changed is told.
pub fn put_away(s: &mut Shell) {
    if let Some(typed) = typed(s.get::<Databases>()) {
        let is_row = matches!(s.get::<Databases>().dialog, Some(Dialog::Form(_)));
        if !is_row || form::store(s).is_err() {
            lost(s, "The dialog was closed", &typed);
        }
    }
    close(s);
}

fn lost(s: &mut Shell, why: &str, typed: &str) {
    s.fail(
        "What you changed in the dialog is not saved",
        format!("{why}\nNot saved: {typed}"),
    );
}

/// Run the edits of the open dialog; it closes when they are done.
pub fn save(
    s: &mut Shell,
    work: impl FnOnce(&Files) -> Result<EditResult, String> + Send + 'static,
) {
    let d = s.get_mut::<Databases>();
    let typed = typed(d).unwrap_or_default();
    if std::mem::replace(&mut d.saving, true) {
        return;
    }
    d.refusal = None;
    let number = d.dialog_number;
    change(s, work, move |s, made, _| {
        let d = s.get_mut::<Databases>();
        if d.dialog.is_none() || d.dialog_number != number {
            if let Err(e) = made {
                lost(s, &e, &typed);
            }
            return;
        }
        d.saving = false;
        match made {
            Ok(_) => close(s),
            Err(e) => d.refusal = Some(e),
        }
    });
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let k = cx.kit();
    let Some(dialog) = &s.get::<Databases>().dialog else {
        return;
    };
    match dialog {
        Dialog::Rename(rename) => rename.view(s, &k, layer),
        Dialog::Column(column) => column.view(s, &k, layer),
        Dialog::Class(class) => class.view(s, &k, layer),
        Dialog::Form(form) => form.view(s, &k, layer),
    }
    terms::popup(s, &k, layer);
}

/// What all these dialogs have: a title, fields, why it was refused, and the
/// buttons.
pub struct Frame<'a> {
    pub title: String,
    pub confirm: &'a str,
    pub fields: Vec<El>,
    /// Before the other buttons.
    pub extra: Option<El>,
    /// It cannot be saved like this.
    pub blocked: bool,
    pub save: fn(&mut Shell, &mut Tx),
}

impl Frame<'_> {
    pub fn build(self, s: &Shell, k: &Kit, layer: &mut Vec<El>) {
        let d = s.get::<Databases>();
        let save = self.save;
        let refusal = d.refusal.as_deref();
        let body = col()
            .w_full()
            .gap(14.0)
            .children(self.fields)
            .children(refusal.map(|why| problem(k, why).key("refusal").role("alert")));
        let buttons = self.extra.into_iter().chain([
            widgets::secondary("Cancel")
                .on_press(|s: &mut Shell| close(s))
                .build(k)
                .key("data-dialog-cancel"),
            widgets::primary(self.confirm)
                .disabled(self.blocked)
                .on_press(move |s: &mut Shell, tx: &mut Tx| save(s, tx))
                .build(k)
                .key("data-dialog-save"),
        ]);
        widgets::dialog(KEY, self.title)
            .width(460.0)
            .child(body)
            .footer(widgets::footer(k, "", buttons))
            .on_close(|s: &mut Shell| close(s))
            .build(k, layer);
    }
}

/// A name above what belongs to it.
pub fn field(k: &Kit, label: &str, content: El) -> El {
    col()
        .key(format!("field-{label}"))
        .w_full()
        .gap(6.0)
        .child(
            text(label.to_owned())
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .a11y_hidden(),
        )
        .child(content)
}

pub fn problem(k: &Kit, line: &str) -> El {
    text(line.to_owned())
        .font(k.ty.text_small)
        .color(k.ext::<Colors>().destructive)
        .wrap()
}

/// Names that do not resolve; saving is possible all the same.
pub fn warnings(s: &Shell, k: &Kit, table: &str, column: Option<&str>) -> Vec<El> {
    let data = s.get::<Databases>().data.as_ref();
    let all = data.map_or(&[][..], |d| d.warnings.as_slice());
    let lines = draft::warnings_for(all, table, column).into_iter();
    lines
        .map(|line| {
            text(line)
                .font(k.ty.text_small)
                .color(k.c.warning.fg)
                .wrap()
        })
        .collect()
}

impl Rename {
    pub fn open(s: &mut Shell, table: String, column: Option<String>, tx: &mut Tx) {
        let mut edit = TextEdit::new(column.clone().unwrap_or_else(|| table.clone()));
        edit.set_selection(0, edit.text.len());
        let rename = Rename {
            table,
            column,
            edit,
        };
        open(s, Dialog::Rename(Box::new(rename)), tx);
        tx.focus_when_shown(NAME, true);
    }

    fn name(&self) -> String {
        self.edit.text_with_preedit().trim().to_owned()
    }

    fn typed(&self) -> Option<String> {
        let before = self.column.as_ref().unwrap_or(&self.table);
        (self.name() != *before).then(|| format!("\"{}\"", self.name()))
    }

    fn view(&self, s: &Shell, k: &Kit, layer: &mut Vec<El>) {
        let blocked = self.name().is_empty();
        let name = TextInput::new(&self.edit)
            .autocorrect(false)
            .label("Name")
            .width(None)
            .on_edit_opt(|s: &mut Shell| match &mut s.get_mut::<Databases>().dialog {
                Some(Dialog::Rename(rename)) => Some(&mut rename.edit),
                _ => None,
            })
            .on_submit(|s: &mut Shell, _| Rename::save(s))
            .build(k)
            .key(NAME);
        let mut fields = vec![field(k, "Name", name)];
        if blocked {
            fields.push(problem(k, "name must not be empty"));
        }
        let what = if self.column.is_some() {
            "Rename column"
        } else {
            "Rename table"
        };
        Frame {
            title: what.to_owned(),
            confirm: "Rename",
            fields,
            extra: None,
            blocked,
            save: |s, _| Rename::save(s),
        }
        .build(s, k, layer);
    }

    fn save(s: &mut Shell) {
        let Some(Dialog::Rename(rename)) = &s.get::<Databases>().dialog else {
            return;
        };
        let name = rename.name().to_owned();
        if name.is_empty() {
            return;
        }
        let table = rename.table.clone();
        let edit = match rename.column.clone() {
            Some(column) => DatabaseEdit::RenameColumn {
                table,
                column,
                name,
            },
            None => DatabaseEdit::RenameTable { table, name },
        };
        save(s, move |files| files.edit(edit));
    }
}

impl ClassDialog {
    fn typed(&self) -> Option<String> {
        (self.class != self.before).then(|| format!("\"{}\"", self.class))
    }

    fn view(&self, s: &Shell, k: &Kit, layer: &mut Vec<El>) {
        let class = terms::field(k, terms::For::Row, &self.class);
        let mut fields = vec![field(k, "What each row is", class)];
        fields.extend(warnings(s, k, &self.table, None));
        Frame {
            title: format!("Class of table {}", self.table),
            confirm: "Save",
            fields,
            extra: None,
            blocked: false,
            save: |s, _| ClassDialog::save(s),
        }
        .build(s, k, layer);
    }

    fn save(s: &mut Shell) {
        let Some(Dialog::Class(dialog)) = &s.get::<Databases>().dialog else {
            return;
        };
        let edit = DatabaseEdit::SetTableClass {
            table: dialog.table.clone(),
            class: Some(dialog.class.trim().to_owned()).filter(|c| !c.is_empty()),
        };
        save(s, move |files| files.edit(edit));
    }
}
