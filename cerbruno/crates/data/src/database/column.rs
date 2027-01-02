//! The dialog that adds or changes a column.

use cerbo_core::database::{Column, database_read};
use cerbo_core::database_edit::{DatabaseEdit, EditResult};
use cerbruno_shell::{Shell, icons, widgets};
use rune::{El, Key, TextEdit, Tx, col, icon, row, text};
use rune_kit::{
    IconButton, IconButtonVariant, Kit, Select, SelectAppearance, SelectOption, SelectState,
    Switch, TextInput,
};

use super::dialogs::{self, Dialog, Frame, field, problem};
use super::draft::{self, Draft, OptionLine, Rename};
use super::look::TYPES;
use super::terms::{self, For};
use super::{Databases, Files, ask_vocabulary};
use crate::choose::quiet;

pub struct ColumnDialog {
    table: String,
    /// The column to change; none for a new one.
    column: Option<String>,
    name: TextEdit,
    kind: String,
    /// The tables a row can be from, and the one it is from.
    tables: Vec<String>,
    points_to: Option<String>,
    multiple: bool,
    unit: TextEdit,
    unit_iri: TextEdit,
    pub property: String,
    pub class: String,
    options: Vec<OptionEdit>,
    options_made: u32,
    /// The part about names in ontologies is unfolded.
    meaning: bool,
    kinds_open: SelectState,
    tables_open: SelectState,
    /// The draft when the dialog opened.
    before: Draft,
}

struct OptionEdit {
    number: u32,
    before: Option<String>,
    value: TextEdit,
    iri: TextEdit,
}

const NAME: &str = "data-column-name";

fn dialog(s: &mut Shell) -> Option<&mut ColumnDialog> {
    match &mut s.get_mut::<Databases>().dialog {
        Some(Dialog::Column(dialog)) => Some(dialog),
        _ => None,
    }
}

fn option_key(number: u32) -> String {
    format!("data-option-{number}")
}

impl ColumnDialog {
    pub fn open(s: &mut Shell, column: Option<Column>, tx: &mut Tx) {
        let d = s.get::<Databases>();
        let (Some(data), Some(table)) = (&d.data, d.table()) else {
            return;
        };
        let now = match &column {
            Some(column) => Draft::from(column),
            None => Draft {
                kind: "string".to_owned(),
                ..Draft::default()
            },
        };
        let tables: Vec<_> = data.tables.iter().map(|t| t.name.clone()).collect();
        let name = column.as_ref().map(|c| c.name.as_str());
        let warned = name.is_some_and(|name| {
            !draft::warnings_for(&data.warnings, &table.name, Some(name)).is_empty()
        });
        let mut dialog = ColumnDialog {
            table: table.name.clone(),
            column: name.map(str::to_owned),
            name: TextEdit::new(now.name),
            kind: now.kind,
            points_to: now.table.or_else(|| tables.first().cloned()),
            tables,
            multiple: now.multiple,
            unit: TextEdit::new(now.unit),
            unit_iri: TextEdit::new(now.unit_iri),
            property: now.property,
            class: now.class,
            options: Vec::new(),
            options_made: 0,
            // What does not resolve must be seen.
            meaning: warned,
            kinds_open: SelectState::default(),
            tables_open: SelectState::default(),
            before: Draft::default(),
        };
        for line in now.options {
            dialog.add_option(line);
        }
        dialog.before = dialog.draft();
        let is_new = dialog.column.is_none();
        dialogs::open(s, Dialog::Column(Box::new(dialog)), tx);
        if is_new {
            tx.focus_when_shown(NAME, true);
        }
        if warned {
            ask_vocabulary(s);
        }
    }

    fn add_option(&mut self, line: OptionLine) -> u32 {
        self.options_made += 1;
        self.options.push(OptionEdit {
            number: self.options_made,
            before: line.before,
            value: TextEdit::new(line.value),
            iri: TextEdit::new(line.iri),
        });
        self.options_made
    }

    fn draft(&self) -> Draft {
        let options = self.options.iter().map(|o| OptionLine {
            before: o.before.clone(),
            value: o.value.text_with_preedit().into_owned(),
            iri: o.iri.text_with_preedit().into_owned(),
        });
        Draft {
            name: self.name.text_with_preedit().into_owned(),
            kind: self.kind.clone(),
            table: self.points_to.clone(),
            multiple: self.multiple,
            unit: self.unit.text_with_preedit().into_owned(),
            unit_iri: self.unit_iri.text_with_preedit().into_owned(),
            property: self.property.clone(),
            class: self.class.clone(),
            options: options.collect(),
        }
    }

    /// What the person changed, for a message.
    pub fn typed(&self) -> Option<String> {
        let now = self.draft();
        (now != self.before).then(|| format!("column \"{}\"", now.name))
    }

    pub fn view(&self, s: &Shell, k: &Kit, layer: &mut Vec<El>) {
        let is_new = self.column.is_none();
        let wrong = self.draft().problem(is_new);
        let told = !is_new || !self.name.text_with_preedit().is_empty();
        let mut fields = Vec::new();
        if is_new {
            let name = TextInput::new(&self.name)
                .autocorrect(false)
                .label("Name")
                .width(None)
                .invalid(wrong.is_some() && told)
                .on_edit_opt(|s: &mut Shell| Some(&mut dialog(s)?.name))
                .on_submit(|s: &mut Shell, _| save(s))
                .build(k)
                .key(NAME);
            fields.push(field(k, "Name", name));
        }
        // The lists are above the dialog, so they are drawn after it.
        let mut lists = Vec::new();
        fields.push(field(k, "Type", self.kinds(k, &mut lists)));
        if self.kind == "ref" {
            let label = "Points to table";
            fields.push(field(k, label, self.targets(k, &mut lists)));
        }
        if draft::has_several(&self.kind) {
            fields.push(self.several(k));
        }
        if self.kind == "number" {
            let unit = TextInput::new(&self.unit)
                .autocorrect(false)
                .label("Unit")
                .placeholder("GiB, EUR…")
                .width(None)
                .on_edit_opt(|s: &mut Shell| Some(&mut dialog(s)?.unit))
                .on_submit(|s: &mut Shell, _| save(s))
                .build(k)
                .key("data-column-unit");
            fields.push(field(k, "Unit", unit));
        }
        if self.kind == "enum" {
            fields.push(self.options(k));
        }
        if let Some(column) = &self.column {
            fields.extend(dialogs::warnings(s, k, &self.table, Some(column)));
        }
        fields.push(self.meaning(k));
        if let Some(wrong) = wrong.as_ref().filter(|_| told) {
            fields.push(problem(k, wrong).key("problem"));
        }
        Frame {
            title: match &self.column {
                Some(column) => format!("Edit column {column}"),
                None => "Add column".to_owned(),
            },
            confirm: if is_new { "Add" } else { "Save" },
            fields,
            extra: None,
            blocked: wrong.is_some(),
            save: |s, _| save(s),
        }
        .build(s, k, layer);
        layer.append(&mut lists);
    }

    fn kinds(&self, k: &Kit, layer: &mut Vec<El>) -> El {
        let types = TYPES.map(|(id, label)| SelectOption::new(id, label));
        Select::options("data-column-type", types)
            .current(Some(self.kind.as_str()))
            .label("Column type")
            .appearance(SelectAppearance::Field)
            .fill()
            .match_trigger_width()
            .open_state(&self.kinds_open, |s: &mut Shell| {
                // The list closes with its dialog, so there always is one.
                &mut dialog(s).expect("its dialog is open").kinds_open
            })
            .on_choose(|s: &mut Shell, id: &str, _: &mut Tx| {
                if let Some(dialog) = dialog(s) {
                    dialog.kind = id.to_owned();
                }
            })
            .build(k, layer)
    }

    fn targets(&self, k: &Kit, layer: &mut Vec<El>) -> El {
        let tables = self.tables.iter().map(|t| SelectOption::new(t, t));
        Select::options("data-column-table", tables)
            .current(self.points_to.as_deref())
            .label("Table it points to")
            .appearance(SelectAppearance::Field)
            .fill()
            .match_trigger_width()
            .open_state(&self.tables_open, |s: &mut Shell| {
                &mut dialog(s).expect("its dialog is open").tables_open
            })
            .on_choose(|s: &mut Shell, id: &str, _: &mut Tx| {
                if let Some(dialog) = dialog(s) {
                    dialog.points_to = Some(id.to_owned());
                }
            })
            .build(k, layer)
    }

    fn several(&self, k: &Kit) -> El {
        let name = text("Several values")
            .font(k.ty.ui_medium)
            .color(k.c.text_base)
            .grow(1.0)
            .a11y_hidden();
        let switch = Switch::new(self.multiple)
            .key("data-column-several")
            .label("Several values")
            .hide_label()
            .on_toggle(|s: &mut Shell| {
                if let Some(dialog) = dialog(s) {
                    dialog.multiple = !dialog.multiple;
                }
            })
            .build(k);
        let line = row().key("several").w_full().center_y();
        line.child(name).child(switch)
    }

    fn options(&self, k: &Kit) -> El {
        let count = self.options.len();
        let lines = self.options.iter().enumerate().map(|(i, option)| {
            let (n, number) = (i + 1, option.number);
            let value = TextInput::new(&option.value)
                .autocorrect(false)
                .label(format!("Option {n}"))
                .width(None)
                .on_edit_opt(move |s: &mut Shell| Some(&mut line(s, number)?.value))
                .on_key_preview(|s: &mut Shell, ev, tx| {
                    let enter = ev.key == Key::Enter;
                    if enter {
                        new_option(s, tx);
                    }
                    enter
                })
                .build(k)
                .key(option_key(number))
                .grow(1.0);
            let button = |icon, label: String, off: bool, act: fn(&mut Vec<OptionEdit>, usize)| {
                IconButton::new(icon)
                    .variant(IconButtonVariant::Ghost)
                    .label(label)
                    .disabled(off)
                    .on_press(move |s: &mut Shell| {
                        if let Some(dialog) = dialog(s) {
                            act(&mut dialog.options, i);
                        }
                    })
                    .build(k)
            };
            let first = row()
                .w_full()
                .gap(2.0)
                .center_y()
                .child(value)
                .child(
                    button(
                        &icons::ARROW_UP,
                        format!("Move option {n} up"),
                        i == 0,
                        |all, i| all.swap(i, i - 1),
                    )
                    .key("up"),
                )
                .child(
                    button(
                        &icons::ARROW_DOWN,
                        format!("Move option {n} down"),
                        n == count,
                        |all, i| all.swap(i, i + 1),
                    )
                    .key("down"),
                )
                .child(
                    button(
                        &icons::TRASH2,
                        format!("Remove option {n}"),
                        false,
                        |all, i| {
                            all.remove(i);
                        },
                    )
                    .key("remove"),
                );
            let iri = self.meaning.then(|| {
                TextInput::new(&option.iri)
                    .autocorrect(false)
                    .label(format!("IRI of option {n}"))
                    .placeholder("IRI of the individual, e.g. hw:RTX4090")
                    .width(None)
                    .on_edit_opt(move |s: &mut Shell| Some(&mut line(s, number)?.iri))
                    .build(k)
                    .key(format!("{}-iri", option_key(number)))
            });
            col()
                .key(format!("data-option-line-{number}"))
                .w_full()
                .gap(4.0)
                .child(first)
                .children(iri)
        });
        let add = widgets::secondary("Add option")
            .icon(&icons::PLUS)
            .on_press(new_option)
            .build(k)
            .key("data-option-add");
        let lines = col().w_full().gap(6.0).children(lines.collect::<Vec<_>>());
        field(k, "Options", lines.child(row().child(add)))
    }

    fn meaning(&self, k: &Kit) -> El {
        let mark = if self.meaning {
            &icons::CHEVRON_DOWN
        } else {
            &icons::CHEVRON_RIGHT
        };
        let toggle = row()
            .key("data-column-meaning")
            .role("button")
            .label("Meaning")
            .expanded(self.meaning)
            .min_h(widgets::target(k, 0.0))
            .gap(4.0)
            .center_y()
            .focusable(true)
            .child(icon(mark, 14.0).color(k.c.icon_muted).a11y_hidden())
            .child(
                text("Meaning")
                    .font(k.ty.ui_medium)
                    .color(k.c.text_base)
                    .a11y_hidden(),
            )
            .on_press(|s: &mut Shell| {
                if let Some(dialog) = dialog(s) {
                    dialog.meaning = !dialog.meaning;
                }
                ask_vocabulary(s);
            });
        let mut parts = col()
            .key("meaning")
            .w_full()
            .gap(10.0)
            .child(row().child(toggle));
        if !self.meaning {
            return parts;
        }
        let property = terms::field(k, For::Property, &self.property);
        parts = parts.child(field(k, "Property", property));
        if draft::has_class(&self.kind) {
            let class = terms::field(k, For::Class, &self.class);
            parts = parts.child(field(k, "Class of the values", class));
        }
        match self.kind.as_str() {
            "number" => {
                let iri = TextInput::new(&self.unit_iri)
                    .autocorrect(false)
                    .label("Unit IRI")
                    .placeholder("e.g. qudt:GigaBYTE")
                    .width(None)
                    .on_edit_opt(|s: &mut Shell| Some(&mut dialog(s)?.unit_iri))
                    .on_submit(|s: &mut Shell, _| save(s))
                    .build(k)
                    .key("data-column-unit-iri");
                parts.child(field(k, "Unit IRI", iri))
            }
            "enum" => parts.child(quiet(k, "An option's IRI is set in its row above.")),
            _ => parts,
        }
    }
}

fn line(s: &mut Shell, number: u32) -> Option<&mut OptionEdit> {
    dialog(s)?.options.iter_mut().find(|o| o.number == number)
}

fn new_option(s: &mut Shell, tx: &mut Tx) {
    if let Some(dialog) = dialog(s) {
        let number = dialog.add_option(OptionLine::default());
        tx.focus_when_shown(option_key(number), true);
    }
}

fn save(s: &mut Shell) {
    let Some(dialog) = dialog(s) else { return };
    let (draft, table) = (dialog.draft(), dialog.table.clone());
    let column = dialog.column.clone();
    if draft.problem(column.is_none()).is_some() {
        return;
    }
    dialogs::save(s, move |files| match column {
        Some(column) => change(files, &draft, &table, &column),
        None => add(files, &draft, &table),
    });
}

fn add(files: &Files, draft: &Draft, table: &str) -> Result<EditResult, String> {
    let (add, more) = draft.add(table);
    let added = files.edit(add)?;
    let Some(more) = more else { return Ok(added) };
    files
        .edit(more)
        .map_err(|e| format!("The column was added, but its settings were refused: {e}"))
}

/// Renamed options first, as their cells follow, then the rest.
fn change(files: &Files, draft: &Draft, table: &str, column: &str) -> Result<EditResult, String> {
    let data = database_read(files.ctx, files.uuid)?;
    let tables = data.tables.iter().filter(|t| t.name == table);
    let now = tables
        .flat_map(|t| &t.columns)
        .find(|c| c.name == column)
        .ok_or_else(|| format!("column \"{column}\" no longer exists"))?;
    let rename = |step: Rename| {
        files.edit(DatabaseEdit::RenameOption {
            table: table.to_owned(),
            column: column.to_owned(),
            option: step.from,
            name: step.to,
        })
    };
    let mut done: Vec<Rename> = Vec::new();
    let mut all = || {
        for step in draft.rename_steps(now) {
            rename(step.clone())?;
            done.push(step);
        }
        files.edit(draft.update(table, column))
    };
    all().inspect_err(|_| {
        // Do not leave the column half changed.
        for Rename { from, to } in done.into_iter().rev() {
            if rename(Rename { from: to, to: from }).is_err() {
                break;
            }
        }
    })
}
