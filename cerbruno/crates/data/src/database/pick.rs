//! Choosing the value of a cell from a list: a row, a page, an option or a
//! file, and in a column with several values which of them in which order.

use cerbo_core::class_pages;
use cerbo_core::database::Column;
use cerbo_core::object::{self, ObjectEntry};
use cerbruno_shell::{Colors, Lane, Shell, icons, widgets};
use rune::{El, FileDialogOptions, FileDialogResult, Key, KeyEvent, TextEdit, Tx, el, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, Popover};

use super::dialogs::Dialog;
use super::edit::{self, Editor};
use super::keys;
use super::look::{self, Around, label_of, title};
use super::{CLASS_TRIES, Databases, around, ask_class, unheld};
use crate::choose::{Acts, Choice, List, Search, quiet};

pub struct Picker {
    column: Column,
    /// The values chosen so far; at most one in a plain column.
    values: Vec<String>,
    /// The list is shown, not only the values.
    adding: bool,
    search: Search,
    error: Option<String>,
}

const SEARCH: &str = "data-pick-search";
const DONE: &str = "data-pick-done";
/// Not a value a cell can have.
const CREATE: &str = "\ncreate";
const ADD_FILE: &str = "\nfile";

const ACTS: Acts = Acts {
    search: |s| Some(&mut active(s)?.search),
    choose,
    cancel,
};

impl Picker {
    pub fn new(column: Column, value: &str) -> Picker {
        let values: Vec<_> = column
            .values(value)
            .into_iter()
            .map(str::to_owned)
            .collect();
        Picker {
            adding: !column.multiple || values.is_empty(),
            column,
            values,
            search: Search::default(),
            error: None,
        }
    }

    /// Start with the list and with `typed` in its search field.
    pub fn search_for(&mut self, typed: String) {
        let mut edit = TextEdit::new(typed);
        edit.set_selection(edit.text.len(), edit.text.len());
        self.adding = true;
        // "None" comes first, and nobody types to find that.
        let at = usize::from(!self.several());
        self.search = Search { edit, at };
    }

    /// Start on the value the cell has, if nothing is searched for.
    pub fn highlight_current(&mut self, s: &Shell) {
        if !self.search.query().is_empty() {
            return;
        }
        let now = self.values.first().filter(|_| !self.column.multiple);
        let choices = around(s).map(|around| self.choices(around));
        let at = choices
            .zip(now)
            .and_then(|(choices, now)| choices.iter().position(|c| c.id == *now));
        self.search = Search::starting_at(at.unwrap_or(0));
    }

    pub fn focus(&self, tx: &mut Tx) {
        tx.focus_when_shown(if self.adding { SEARCH } else { DONE }, true);
    }

    fn several(&self) -> bool {
        self.column.multiple
    }

    /// The class its pages must have.
    fn class(&self) -> Option<&str> {
        let class = self.column.class.as_deref();
        class.filter(|_| self.column.column_type == "page")
    }

    fn choices(&self, around: Around) -> Vec<Choice> {
        let all = options(&self.column, around);
        let query = self.search.query();
        let exists = all
            .iter()
            .any(|o| o.label.to_lowercase() == query.to_lowercase());
        let mut choices = Vec::new();
        if !self.several() {
            choices.push(Choice::none());
        }
        choices.extend(
            all.into_iter()
                .filter(|o| !self.several() || !self.values.contains(&o.id))
                .filter(|o| self.search.finds(&o.label)),
        );
        if let Some(class) = self.class().filter(|_| !query.is_empty() && !exists) {
            choices.push(Choice::new(CREATE, format!("Create «{query}» as {class}")));
        }
        if self.column.column_type == "file" {
            choices.push(Choice::new(ADD_FILE, "Add a file…"));
        }
        choices
    }

    /// The popup beside the element `anchor`.
    pub fn view(&self, s: &Shell, k: &Kit, anchor: String, layer: &mut Vec<El>) {
        let Some(around) = around(s) else { return };
        let mut popup = Popover::new("data-pick")
            .anchor_key(anchor)
            .label(self.column.name.clone())
            .padding(8.0)
            .width(300.0)
            .open(true)
            .focus_return(false)
            .on_close_tx(cancel);
        if self.several() && !self.values.is_empty() {
            popup = popup.child(self.chips(around, k));
        }
        if self.adding {
            let class = self.class().and_then(|c| around.classes.get(c));
            let current = self.values.first().map_or("", String::as_str);
            popup = popup.child(
                List {
                    key: SEARCH,
                    label: &self.column.name,
                    placeholder: "Search…",
                    search: &self.search,
                    choices: self.choices(around),
                    current: (!self.several()).then_some(current),
                    note: class.and_then(|c| c.note.as_deref()),
                    empty: "Nothing matches.",
                    acts: ACTS,
                }
                .build(k),
            );
        } else {
            popup = popup.child(self.buttons(k));
        }
        if let Some(error) = &self.error {
            popup = popup.child(quiet(k, error).role("alert").color(k.c.danger.fg));
        }
        popup.build_overlay(k, layer);
    }

    fn chips(&self, around: Around, k: &Kit) -> El {
        let last = self.values.len() - 1;
        let side = widgets::target(k, 20.0);
        // Three large buttons leave less of the popup.
        let widest = if k.touch_controls() { 136.0 } else { 180.0 };
        let chips = self.values.iter().enumerate().map(|(i, value)| {
            let shown = look::look_of_one(&self.column, value, around).text;
            let button = |icon, label: String, off: bool, act: fn(&mut Vec<String>, usize)| {
                IconButton::new(icon)
                    .variant(IconButtonVariant::Ghost)
                    .size_px(side, side)
                    .label(label)
                    .disabled(off)
                    .on_press(move |s: &mut Shell| {
                        if let Some(picker) = active(s) {
                            act(&mut picker.values, i);
                        }
                    })
                    .build(k)
            };
            row()
                .key(format!("data-pick-chip-{i}"))
                .role("listitem")
                .label(shown.clone())
                .center_y()
                .pt(1.0)
                .pb(1.0)
                .px(4.0)
                .radius(12.0)
                .border(1.0, k.c.border_base)
                .fill(k.ext::<Colors>().sidebar)
                .child(
                    text(shown.clone())
                        .px(4.0)
                        .font(k.ty.small)
                        .color(k.c.text_base)
                        .truncate()
                        .max_w(widest),
                )
                .child(
                    button(
                        &icons::CHEVRON_LEFT,
                        format!("Move {shown} earlier"),
                        i == 0,
                        |values, i| values.swap(i, i - 1),
                    )
                    .key("earlier"),
                )
                .child(
                    button(
                        &icons::CHEVRON_RIGHT,
                        format!("Move {shown} later"),
                        i == last,
                        |values, i| values.swap(i, i + 1),
                    )
                    .key("later"),
                )
                .child(
                    button(&icons::X, format!("Remove {shown}"), false, |values, i| {
                        values.remove(i);
                    })
                    .key("remove"),
                )
        });
        row()
            .key("data-pick-chips")
            .role("list")
            .label("Values")
            .w_full()
            .flex_wrap()
            .gap(4.0)
            .pb(6.0)
            .on_key(on_button_key)
            .children(chips.collect::<Vec<_>>())
    }

    fn buttons(&self, k: &Kit) -> El {
        row()
            .w_full()
            .gap(8.0)
            .on_key(on_button_key)
            .child(
                widgets::secondary("Add")
                    .icon(&icons::PLUS)
                    .on_press(|s: &mut Shell, tx: &mut Tx| {
                        if let Some(picker) = active(s) {
                            picker.adding = true;
                            picker.search = Search::default();
                            picker.focus(tx);
                        }
                    })
                    .build(k)
                    .key("data-pick-add"),
            )
            .child(el().grow(1.0))
            .child(
                widgets::primary("Done")
                    .on_press(done)
                    .build(k)
                    .key(DONE)
                    .on_key(|s: &mut Shell, ev, tx| {
                        let escape = ev.key == Key::Escape;
                        if escape {
                            close(s, tx);
                        }
                        escape
                    }),
            )
    }
}

/// A button of the picker has the focus: these keys mean nothing here, and
/// they must not go on to the command that deletes the database.
fn on_button_key(_: &mut Shell, ev: &KeyEvent, _: &mut Tx) -> bool {
    keys::erases(ev)
}

/// The values the column can have.
fn options(column: &Column, around: Around) -> Vec<Choice> {
    let link = |entry: &ObjectEntry| Choice::new(format!("cerbo:///{}", entry.uuid), title(entry));
    match column.column_type.as_str() {
        "ref" => look::target(column, around.data)
            .map(|table| {
                let rows = table.ids.iter().zip(&table.rows);
                rows.filter(|(id, _)| !id.is_empty())
                    .map(|(id, row)| Choice::new(id, label_of(row)))
                    .collect()
            })
            .unwrap_or_default(),
        "enum" => {
            let options = column.options.iter();
            options.map(|o| Choice::new(&o.value, &o.value)).collect()
        }
        "file" => {
            let files = around.objects.iter().filter(|o| look::is_file(o));
            sorted(files.map(link).collect())
        }
        "page" => {
            let class = column.class.as_ref().and_then(|c| around.classes.get(c));
            let narrowed = class.filter(|c| c.narrowed);
            let pages = around
                .objects
                .iter()
                .filter(|o| look::is_page(o, around.objects))
                .filter(|o| narrowed.is_none_or(|c| c.uuids.contains(&o.uuid)));
            sorted(pages.map(link).collect())
        }
        _ => Vec::new(),
    }
}

fn sorted(mut choices: Vec<Choice>) -> Vec<Choice> {
    choices.sort_by_cached_key(|c| c.label.to_lowercase());
    choices
}

/// The picker on screen: of the row form, else of the cell being edited.
fn active(s: &mut Shell) -> Option<&mut Picker> {
    let d = s.get_mut::<Databases>();
    if let Some(Dialog::Form(form)) = &mut d.dialog {
        return form.picker.as_mut().map(|(_, picker)| picker);
    }
    match &mut d.editing.as_mut()?.editor {
        Editor::Pick(picker) => Some(picker),
        _ => None,
    }
}

fn choose(s: &mut Shell, id: &str, tx: &mut Tx) {
    match id {
        CREATE => create_page(s),
        ADD_FILE => add_file(s, tx),
        value => take(s, value.to_owned(), tx),
    }
}

fn take(s: &mut Shell, value: String, tx: &mut Tx) {
    let Some(picker) = active(s) else { return };
    picker.error = None;
    if !picker.several() {
        return finish(s, value, tx);
    }
    if !value.is_empty() && !picker.values.contains(&value) {
        picker.values.push(value);
    }
    picker.adding = false;
    picker.focus(tx);
}

fn done(s: &mut Shell, tx: &mut Tx) {
    if let Some(value) = active(s).map(|p| p.values.join("\n")) {
        finish(s, value, tx);
    }
}

fn finish(s: &mut Shell, value: String, tx: &mut Tx) {
    if let Some(Dialog::Form(form)) = &mut s.get_mut::<Databases>().dialog {
        form.picked(value, tx);
    } else {
        edit::picked(s, value, tx);
    }
}

/// Escape in the list goes back to the values, if there are some.
fn cancel(s: &mut Shell, tx: &mut Tx) {
    match active(s) {
        Some(picker) if picker.adding && picker.several() && !picker.values.is_empty() => {
            picker.adding = false;
            picker.focus(tx);
        }
        _ => close(s, tx),
    }
}

/// Nothing chosen here is kept.
fn close(s: &mut Shell, tx: &mut Tx) {
    if let Some(Dialog::Form(form)) = &mut s.get_mut::<Databases>().dialog {
        form.stop_picking(tx);
    } else {
        edit::cancel(s, tx);
    }
}

fn fail(s: &mut Shell, why: String) {
    if let Some(picker) = active(s) {
        picker.error = Some(why);
    }
}

/// What a job made for the column: its uuid, or why there is none.
fn made(s: &mut Shell, column: &str, made: Result<String, String>, tx: &mut Tx) {
    match made {
        Ok(uuid) => {
            s.reload_objects();
            // Somebody may have closed the picker meanwhile.
            if active(s).is_some_and(|p| p.column.name == column) {
                take(s, format!("cerbo:///{uuid}"), tx);
            }
        }
        Err(e) => fail(s, e),
    }
}

fn create_page(s: &mut Shell) {
    let Some(picker) = active(s) else { return };
    let Some(class) = picker.class().map(str::to_owned) else {
        return;
    };
    let (column, title) = (picker.column.name.clone(), picker.search.query().to_owned());
    let wanted = class.clone();
    unheld(s, move |s| {
        s.spawn_vault(
            Lane::Files,
            move |_, vault| class_pages::page_create_of_class(&vault.ctx(), title, &wanted, None),
            move |s, uuid, tx| {
                let is_new = uuid.is_ok();
                made(s, &column, uuid, tx);
                if is_new {
                    ask_class(s, class, CLASS_TRIES);
                }
            },
        );
    });
}

fn add_file(s: &mut Shell, tx: &mut Tx) {
    let Some(column) = active(s).map(|p| p.column.name.clone()) else {
        return;
    };
    let options = FileDialogOptions::default();
    tx.open_file(
        options,
        move |s: &mut Shell, chosen: FileDialogResult, _| {
            let path = match chosen {
                Ok(path) => path,
                Err(e) => return fail(s, e.to_string()),
            };
            let (Some(path), Some(uuid)) = (path, s.get::<Databases>().uuid.clone()) else {
                return;
            };
            unheld(s, move |s| {
                s.spawn_vault(
                    Lane::Files,
                    move |_, vault| object::attachment_add(&vault.ctx_for(&uuid), &uuid, &path),
                    move |s, added, tx| made(s, &column, added, tx),
                );
            });
        },
    );
}
