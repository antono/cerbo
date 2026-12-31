//! Databases: their state, and how an edit gets to the files. Core applies an
//! edit to the files as they are now and answers with the whole database.

mod cells;
mod column;
mod dialogs;
mod draft;
mod edit;
mod form;
mod grid;
mod keys;
mod look;
mod pick;
mod terms;
mod vocabulary;

use std::collections::HashMap;

use cerbo_core::CerboContext;
use cerbo_core::database::{Column, Database, Table, database_read, parse_csv, table_path};
use cerbo_core::database_edit::{DatabaseEdit, EditResult, database_edit};
use cerbo_core::object::{ObjectType, object_path};
use cerbo_core::ontology;
use cerbruno_backend::{index, no_panic};
use cerbruno_shell::{Confirm, Event, Flush, Lane, Shell, Target, Viewer};
use rune::Tx;
use rune_kit::DateTimeFieldState;

use dialogs::Dialog;
use edit::Editing;
use keys::Cell;
use look::{Around, ClassPages};
use terms::Terms;
use vocabulary::Vocabulary;

pub const VIEWER: Viewer = Viewer {
    id: "database",
    fits,
    view: grid::view,
    header: Some(crate::header),
    tabs: &["links", "agent", "history"],
};

pub use dialogs::{field, overlay, problem};
pub use edit::on_grid_key;

/// How often a class is asked for while the index is busy, 1 s apart.
const CLASS_TRIES: u8 = 5;

/// The open database and what the person does in it.
#[derive(Default)]
pub struct Databases {
    uuid: Option<String>,
    data: Option<Database>,
    /// Why it cannot be read.
    unreadable: Option<String>,
    /// The table whose tab is selected.
    table: usize,
    widths: Vec<f32>,
    selected: Option<Cell>,
    editing: Option<Editing>,
    /// Why the last change was refused.
    message: Option<String>,
    menu: Option<Menu>,
    dialog: Option<Dialog>,
    /// Which dialog it is, so that a late answer does not close another one.
    dialog_number: u32,
    /// Its edits are on their way.
    saving: bool,
    /// Why they were refused.
    refusal: Option<String>,
    /// The list of classes or properties in a dialog.
    terms: Option<Terms>,
    /// What a date field changes that is being closed.
    no_time: DateTimeFieldState,
    /// The pages of each class that a `page` column names.
    classes: HashMap<String, ClassPages>,
    /// Classes to ask for again: when, and how often still.
    ask_again: Vec<(String, f64, u8)>,
    clock: f64,
    /// Read when somebody first looks for a term.
    vocabulary: Option<Vocabulary>,
    /// What waits for git before it writes, and how many edits are on their way.
    waiting: Vec<Later>,
    running: usize,
    /// Somebody waited for the edits since the last tick, to leave the
    /// database.
    awaited: bool,
    /// Why one of them was refused then.
    lost: Option<String>,
    /// The files changed and were not read again yet.
    stale: bool,
}

/// The one menu that is open.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Menu {
    Table,
    Column(String),
    Row(usize),
}

impl Databases {
    fn table(&self) -> Option<&Table> {
        self.data.as_ref()?.tables.get(self.table)
    }

    fn cell(&self, at: Cell) -> Option<&str> {
        let row = self.table()?.rows.get(at.row)?;
        row.get(at.column).map(String::as_str)
    }

    fn cell_mut(&mut self, at: Cell) -> Option<&mut String> {
        let table = self.data.as_mut()?.tables.get_mut(self.table)?;
        table.rows.get_mut(at.row)?.get_mut(at.column)
    }

    /// Where a cell is now that was in this row and column of `table`.
    fn find(&self, table: &str, row: &RowRef, column: &Column) -> Option<Cell> {
        let table = self.table().filter(|t| t.name == table)?;
        let is = |c: &Column| c.name == column.name && same_kind(c, column);
        Some(Cell {
            // The rows stay where they are until the last edit is done.
            row: if self.is_saving() {
                row.at
            } else {
                row.find_in(table)?
            },
            column: table.columns.iter().position(is)?,
        })
    }

    /// Whether the person is not in the middle of something, so that an editor
    /// may open.
    fn is_idle(&self) -> bool {
        self.editing.is_none() && self.dialog.is_none()
    }

    /// Whether edits are not in the files yet.
    fn is_saving(&self) -> bool {
        self.running + self.waiting.len() > 0
    }

    /// Whether what is on screen may be replaced by what the files say.
    fn is_free(&self) -> bool {
        self.editing.is_none() && !self.is_saving()
    }
}

/// Where `is` holds in `all`: at `at` if it does there, else at the first.
fn place_of<T>(all: &[T], at: usize, is: impl Fn(&T) -> bool) -> Option<usize> {
    if all.get(at).is_some_and(&is) {
        return Some(at);
    }
    all.iter().position(is)
}

/// Whether an editor for one column can edit the other.
fn same_kind(a: &Column, b: &Column) -> bool {
    a.column_type == b.column_type && a.multiple == b.multiple
}

/// A row, also of a table written by hand whose rows have no id yet.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RowRef {
    id: String,
    at: usize,
    /// Its values if it has no id: only they tell which one it is.
    values: Vec<String>,
}

impl RowRef {
    fn of(table: &Table, at: usize) -> RowRef {
        let id = table.ids.get(at).cloned().unwrap_or_default();
        let values = table.rows.get(at).filter(|_| id.is_empty());
        RowRef {
            values: values.cloned().unwrap_or_default(),
            id,
            at,
        }
    }

    /// Where it is in `table` now. Rows of a damaged table can share an id.
    fn find_in(&self, table: &Table) -> Option<usize> {
        if self.id.is_empty() {
            return place_of(&table.rows, self.at, |row| *row == self.values);
        }
        place_of(&table.ids, self.at, |id| *id == self.id)
    }
}

/// The files of one database, for a job.
struct Files<'a> {
    ctx: &'a CerboContext,
    uuid: &'a str,
}

impl Files<'_> {
    fn edit(&self, edit: DatabaseEdit) -> Result<EditResult, String> {
        if let Some(name) = rewritten(&edit) {
            self.check(name)?;
        }
        database_edit(self.ctx, self.uuid, edit)
    }

    /// Core writes a table again as it read it. Cells without a column of
    /// their own are not read, so they would be lost.
    fn check(&self, name: &str) -> Result<(), String> {
        let path = table_path(&object_path(self.ctx, self.uuid), name);
        // Core tells why a file cannot be read.
        let text = std::fs::read_to_string(path).unwrap_or_default();
        match without_column(&text) {
            Some(what) => Err(format!("table \"{name}\" cannot be edited: {what}")),
            None => Ok(()),
        }
    }

    fn table(&self, name: &str) -> Result<Option<Table>, String> {
        let data = database_read(self.ctx, self.uuid)?;
        Ok(data.tables.into_iter().find(|t| t.name == name))
    }

    /// The ids of the rows. A table written by hand gets them before its first
    /// edit of a row.
    fn ids(&self, name: &str) -> Result<Vec<String>, String> {
        let ids = self.table(name)?.map(|t| t.ids).unwrap_or_default();
        if !ids.iter().any(String::is_empty) {
            return Ok(ids);
        }
        let table = name.to_owned();
        let made = self.edit(DatabaseEdit::AssignIds { table })?.database;
        let table = made.tables.into_iter().find(|t| t.name == name);
        Ok(table.map(|t| t.ids).unwrap_or_default())
    }

    fn row_id(&self, name: &str, row: RowRef) -> Result<String, String> {
        if !row.id.is_empty() {
            self.ids(name)?;
            return Ok(row.id);
        }
        let now = self.table(name)?.and_then(|t| row.find_in(&t));
        let at = now.ok_or("this row changed elsewhere")?;
        // The rows get their ids in the order they have.
        let id = self.ids(name)?.into_iter().nth(at);
        Ok(id.unwrap_or_default())
    }
}

/// The table whose rows an edit writes again.
fn rewritten(edit: &DatabaseEdit) -> Option<&str> {
    match edit {
        DatabaseEdit::AddTable
        | DatabaseEdit::DeleteTable { .. }
        | DatabaseEdit::SetTableClass { .. } => None,
        DatabaseEdit::RenameTable { table, .. }
        | DatabaseEdit::AddColumn { table, .. }
        | DatabaseEdit::RenameColumn { table, .. }
        | DatabaseEdit::SetColumnType { table, .. }
        | DatabaseEdit::UpdateColumn { table, .. }
        | DatabaseEdit::RenameOption { table, .. }
        | DatabaseEdit::DeleteColumn { table, .. }
        | DatabaseEdit::AddRow { table, .. }
        | DatabaseEdit::UpdateRow { table, .. }
        | DatabaseEdit::DeleteRow { table, .. }
        | DatabaseEdit::AssignIds { table } => Some(table),
    }
}

/// Which cells of a CSV text belong to no column.
fn without_column(text: &str) -> Option<String> {
    let records = parse_csv(text);
    let (header, rows) = records.split_first()?;
    rows.iter().zip(1..).find_map(|(row, n)| {
        let mut cells = row.iter().enumerate().filter(|(_, cell)| !cell.is_empty());
        cells.find_map(|(i, _)| match header.get(i) {
            None => Some(format!("row {n} has more cells than the header")),
            // Only the first of them is read.
            Some(name) => header[..i]
                .contains(name)
                .then(|| format!("two columns are named \"{name}\"")),
        })
    })
}

type Later = Box<dyn FnOnce(&mut Shell) + Send>;

/// What an edit made.
struct Made {
    row: Option<String>,
    table: Option<String>,
}

pub fn init(s: &mut Shell) {
    s.insert(Databases::default());
}

fn fits(s: &Shell, target: &Target) -> Option<u8> {
    let entry = s.objects().entry(target.uuid()?)?;
    (entry.object_type == ObjectType::Database).then_some(10)
}

pub fn on_event(s: &mut Shell, event: &Event) {
    match event {
        Event::VaultClosing => {
            dialogs::close(s);
            s.insert(Databases::default());
        }
        Event::Opened(target) => open(s, target),
        Event::ObjectsChanged => {
            s.get_mut::<Databases>().vocabulary = None;
            changed(s);
            ask_classes(s);
        }
        Event::FilesChanged(uuids) => {
            if s.get::<Databases>()
                .uuid
                .as_ref()
                .is_some_and(|u| uuids.contains(u))
            {
                changed(s);
            }
        }
        Event::CloseDialogs => {
            dialogs::put_away(s);
            s.get_mut::<Databases>().menu = None;
        }
        _ => {}
    }
}

fn open(s: &mut Shell, target: &Target) {
    dialogs::put_away(s);
    let uuid = target.uuid().filter(|_| fits(s, target).is_some());
    let clock = s.get::<Databases>().clock;
    s.insert(Databases {
        uuid: uuid.map(str::to_owned),
        clock,
        ..Databases::default()
    });
    read(s);
}

fn read(s: &mut Shell) {
    let Some(uuid) = s.get::<Databases>().uuid.clone() else {
        return;
    };
    s.get_mut::<Databases>().stale = false;
    let asked = uuid.clone();
    s.spawn_vault(
        Lane::Files,
        move |_, vault| database_read(&vault.ctx_for(&uuid), &uuid),
        move |s, data, tx| {
            let d = s.get_mut::<Databases>();
            if d.uuid.as_ref() != Some(&asked) {
                return;
            }
            if !d.is_free() {
                // An edit began meanwhile.
                d.stale = true;
                return;
            }
            match data {
                Ok(data) => {
                    d.unreadable = None;
                    adopt(s, data, tx);
                    ask_classes(s);
                }
                Err(e) => d.unreadable = Some(e),
            }
        },
    );
}

fn changed(s: &mut Shell) {
    s.get_mut::<Databases>().stale = true;
    if s.get::<Databases>().is_free() {
        read(s);
    }
}

/// Show `data`. What is selected or edited stays in its row and its column,
/// wherever they are now.
fn adopt(s: &mut Shell, data: Database, tx: &mut Tx) {
    let d = s.get_mut::<Databases>();
    let before = d.data.replace(data);
    let old = before.and_then(|data| data.tables.into_iter().nth(d.table));
    let tables = d.data.as_ref().map(|data| data.tables.as_slice());
    let tables = tables.unwrap_or_default();
    let same = old
        .as_ref()
        .and_then(|old| place_of(tables, d.table, |t| t.name == old.name));
    d.table = same.unwrap_or(d.table.min(tables.len().saturating_sub(1)));
    let new = tables.get(d.table);

    let row = |at: usize| RowRef::of(old.as_ref()?, at).find_in(new?);
    let column = |at: usize| {
        let was = old.as_ref()?.columns.get(at)?;
        let at = place_of(&new?.columns, at, |c| c.name == was.name)?;
        Some((at, was, &new?.columns[at]))
    };
    d.selected = d.selected.and_then(|at| {
        let at = Cell {
            row: row(at.row).unwrap_or(at.row),
            column: column(at.column).map_or(at.column, |(at, ..)| at),
        };
        new.filter(|t| at.row < t.rows.len() && at.column < t.columns.len())?;
        Some(at)
    });
    if let Some(Menu::Row(at)) = d.menu
        && row(at) != Some(at)
    {
        d.menu = None;
    }
    let mut lost = None;
    if let Some(mut editing) = d.editing.take() {
        let Cell { row: r, column: c } = editing.at;
        let to = column(c).filter(|(_, was, is)| same_kind(was, is));
        match row(r).zip(to) {
            Some((row, (column, ..))) => {
                let at = Cell { row, column };
                if editing.at != at {
                    editing.at = at;
                    edit::keep_focus(tx);
                }
                d.editing = Some(editing);
            }
            None => {
                let was = old.as_ref().and_then(|old| old.columns.get(c));
                lost = was.and_then(|was| editing.typed(was));
                d.message = None;
            }
        }
    }
    if let Some(typed) = lost {
        s.fail(
            "The cell you were editing is gone",
            format!("Not saved: \"{typed}\""),
        );
    }
    measure(s);
}

fn measure(s: &mut Shell) {
    let widths = around(s)
        .zip(s.get::<Databases>().table())
        .map(|(around, table)| grid::widths(table, around));
    s.get_mut::<Databases>().widths = widths.unwrap_or_default();
}

fn around(s: &Shell) -> Option<Around<'_>> {
    let d = s.get::<Databases>();
    Some(Around {
        data: d.data.as_ref()?,
        objects: s.objects(),
        classes: &d.classes,
    })
}

fn select_table(s: &mut Shell, at: usize) {
    let d = s.get_mut::<Databases>();
    if d.table != at {
        d.table = at;
        d.selected = None;
        d.editing = None;
        d.message = None;
        measure(s);
    }
}

/// Run `work` on the files, show the database as it is then, and give `done`
/// the outcome.
fn change(
    s: &mut Shell,
    work: impl FnOnce(&Files) -> Result<EditResult, String> + Send + 'static,
    done: impl FnOnce(&mut Shell, Result<Made, String>, &mut Tx) + Send + 'static,
) {
    if let Some(uuid) = s.get::<Databases>().uuid.clone() {
        unheld(s, move |s| send(s, uuid, work, done));
    }
}

/// Do `act`, which writes into the vault, as soon as git lets it.
fn unheld(s: &mut Shell, act: impl FnOnce(&mut Shell) + Send + 'static) {
    s.get_mut::<Databases>().waiting.push(Box::new(act));
    send_waiting(s);
}

fn say(s: &mut Shell, message: Option<String>) {
    s.get_mut::<Databases>().message = message;
}

fn send_waiting(s: &mut Shell) {
    if s.saves_held() {
        return;
    }
    for act in std::mem::take(&mut s.get_mut::<Databases>().waiting) {
        act(s);
    }
}

fn send(
    s: &mut Shell,
    uuid: String,
    work: impl FnOnce(&Files) -> Result<EditResult, String> + Send + 'static,
    done: impl FnOnce(&mut Shell, Result<Made, String>, &mut Tx) + Send + 'static,
) {
    s.get_mut::<Databases>().running += 1;
    let edited = uuid.clone();
    s.spawn_vault(
        Lane::Files,
        move |_, vault| {
            let ctx = vault.ctx_for(&edited);
            let files = Files {
                ctx: &ctx,
                uuid: &edited,
            };
            // Without an answer the edit would be on its way for good.
            match no_panic(|| work(&files)) {
                Ok(EditResult {
                    database,
                    row_id,
                    table,
                }) => (Ok(Made { row: row_id, table }), Ok(database)),
                // A part of it may be done, or somebody else changed it.
                Err(e) => (Err(e), no_panic(|| database_read(&ctx, &edited))),
            }
        },
        move |s, (made, data), tx| {
            // Also after a refusal, as a part of it may be done.
            s.written(tx);
            let d = s.get_mut::<Databases>();
            if d.uuid.as_ref() != Some(&uuid) {
                if let Err(e) = made {
                    s.fail("Could not save the database", e);
                }
                return;
            }
            d.running = d.running.saturating_sub(1);
            if let Err(why) = &made
                && d.awaited
            {
                d.lost = Some(why.clone());
            }
            // The last answer has all of them in it.
            match data {
                Ok(data) if !d.is_saving() => {
                    adopt(s, data, tx);
                    ask_classes(s);
                }
                _ => d.stale = true,
            }
            done(s, made, tx);
        },
    );
}

fn confirm_delete_row(s: &mut Shell, at: usize) {
    s.get_mut::<Databases>().menu = None;
    let Some(table) = s.get::<Databases>().table() else {
        return;
    };
    let (name, row) = (table.name.clone(), RowRef::of(table, at));
    let values = table.rows.get(at).into_iter().flatten();
    let label = values.into_iter().find(|v| !v.is_empty());
    let label = label.map_or("this row", String::as_str);
    let ask = Confirm {
        title: "Delete row?".to_owned(),
        text: format!("\"{label}\" is removed from table {name}."),
        yes: "Delete".to_owned(),
        danger: true,
    };
    s.confirm(ask, move |s, _| edit::delete_row(s, name, row));
}

pub fn flush(s: &mut Shell, tx: &mut Tx) -> Flush {
    let d = s.get_mut::<Databases>();
    if let Some(why) = d.lost.take() {
        d.awaited = false;
        return Flush::Failed(why);
    }
    if !edit::commit(s, tx) {
        // What is typed does not fit; it stays there to be corrected.
        let editing = s.get::<Databases>().editing.as_ref();
        let why = editing.and_then(|e| e.refused.clone());
        return Flush::Failed(why.unwrap_or_default());
    }
    send_waiting(s);
    let d = s.get_mut::<Databases>();
    d.awaited = d.is_saving();
    if d.awaited {
        Flush::Saving
    } else if let Some(typed) = dialogs::typed(d) {
        // Whether to save it is up to the person.
        Flush::Failed(format!("{typed} is still in the open dialog."))
    } else {
        Flush::Clean
    }
}

pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) -> bool {
    let d = s.get_mut::<Databases>();
    d.clock = clock;
    // Whoever still waits asks again in every poll, after this. A refusal that
    // nobody asked for by the next one must not stop who leaves later: they
    // gave up, and the edit itself told the person.
    if !std::mem::take(&mut d.awaited) {
        d.lost = None;
    } else if d.lost.is_some() {
        tx.wake_at(clock);
    }
    let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut d.ask_again)
        .into_iter()
        .partition(|(_, at, _)| *at <= clock);
    if let Some(next) = later.iter().map(|(_, at, _)| *at).reduce(f64::min) {
        tx.wake_at(next);
    }
    d.ask_again = later;
    let read_now = d.stale && d.is_free();
    for (class, _, left) in due {
        ask_class(s, class, left);
    }
    if read_now {
        read(s);
    }
    send_waiting(s);
    false
}

/// The classes that the `page` columns of the database are narrowed to.
fn ask_classes(s: &mut Shell) {
    let tables = s.get::<Databases>().data.iter().flat_map(|d| &d.tables);
    let columns = tables.flat_map(|t| &t.columns);
    let mut classes: Vec<_> = columns
        .filter(|c| c.column_type == "page")
        .filter_map(|c| c.class.clone())
        .collect();
    classes.sort_unstable();
    classes.dedup();
    for class in classes {
        ask_class(s, class, CLASS_TRIES);
    }
}

/// Ask the index for the pages of `class`, and `left` times more while it
/// cannot say.
fn ask_class(s: &mut Shell, class: String, left: u8) {
    let uuid = s.get::<Databases>().uuid.clone();
    let wanted = class.clone();
    s.spawn_vault(
        Lane::Free,
        move |_, vault| index::pages_of_class(vault, &wanted),
        move |s, pages, tx| {
            if s.get::<Databases>().uuid != uuid {
                return;
            }
            let pages = match pages {
                Ok(found) => ClassPages {
                    uuids: found.pages.into_iter().map(|p| p.uuid).collect(),
                    note: found.note,
                    narrowed: found.filtered,
                },
                Err(e) => ClassPages {
                    note: Some(e),
                    ..ClassPages::default()
                },
            };
            let d = s.get_mut::<Databases>();
            if !pages.narrowed && left > 0 {
                d.ask_again.push((class.clone(), d.clock + 1.0, left - 1));
                tx.wake_at(d.clock + 1.0);
            }
            d.classes.insert(class, pages);
        },
    );
}

/// Read the classes and properties of every ontology, once.
fn ask_vocabulary(s: &mut Shell) {
    if s.get::<Databases>().vocabulary.is_some() {
        return;
    }
    let objects = s.objects().iter();
    let uuids: Vec<_> = objects
        .filter(|o| o.object_type == ObjectType::Ontology)
        .map(|o| o.uuid.clone())
        .collect();
    s.spawn_vault(
        Lane::Files,
        move |_, vault| {
            // One that cannot be read is left out.
            let read = |uuid: &String| ontology::read(&vault.ctx_for(uuid), uuid).ok();
            let all = uuids.iter().filter_map(read).map(|o| o.vocabulary);
            Vocabulary::of(all)
        },
        |s, vocabulary, _| s.get_mut::<Databases>().vocabulary = Some(vocabulary),
    );
}

#[cfg(test)]
pub mod tests {
    use cerbruno_testkit::{TestHome, Ui};

    use super::*;

    #[test]
    fn an_edit_that_panics_is_not_on_its_way_for_good() {
        let home = TestHome::new();
        let vault = home.vault("notes");
        let library = vault.library();
        let mut ui = Ui::open_page(&home, &vault, library.database, &[&crate::PLUGIN]);
        ui.rt.update(|s, _| {
            let done = |s: &mut Shell, made: Result<Made, String>, _: &mut Tx| say(s, made.err());
            change(s, |_| panic!("no luck"), done);
        });
        ui.until_said("no luck");
        assert!(!ui.shell().get::<Databases>().is_saving());
    }

    #[test]
    fn cells_that_no_column_has_are_found() {
        let more = Some("row 2 has more cells than the header".to_owned());
        assert_eq!(without_column("id,a\n1,x\n2,y,z\n"), more);
        let twice = Some("two columns are named \"a\"".to_owned());
        assert_eq!(without_column("id,a,a\n1,x,y\n"), twice);
        // Nothing would be lost with these.
        for text in ["", "id,a\n", "id,a,a\n1,x,\n", "id,a\n1,x,,\n2\n"] {
            assert_eq!(without_column(text), None, "{text}");
        }
    }

    #[test]
    fn a_row_without_an_id_is_known_by_its_values() {
        let before = table("t", &["a"], &[("", &["x"]), ("", &["y"])]);
        let row = RowRef::of(&before, 0);
        let after = table("t", &["a"], &[("", &["new"]), ("", &["x"]), ("", &["y"])]);
        assert_eq!(row.find_in(&after), Some(1));
        let gone = table("t", &["a"], &[("", &["changed"]), ("", &["y"])]);
        assert_eq!(row.find_in(&gone), None);
    }

    pub fn column(name: &str, kind: &str) -> Column {
        Column {
            name: name.into(),
            column_type: kind.into(),
            references: None,
            multiple: false,
            unit: None,
            unit_iri: None,
            property: None,
            class: None,
            options: Vec::new(),
            extra: Default::default(),
        }
    }

    pub fn table(name: &str, columns: &[&str], rows: &[(&str, &[&str])]) -> Table {
        let text = |row: &[&str]| row.iter().map(|v| (*v).to_owned()).collect();
        Table {
            name: name.into(),
            class: None,
            extra: Default::default(),
            columns: columns.iter().map(|c| column(c, "string")).collect(),
            ids: rows.iter().map(|(id, _)| (*id).to_owned()).collect(),
            rows: rows.iter().map(|(_, row)| text(row)).collect(),
        }
    }
}
