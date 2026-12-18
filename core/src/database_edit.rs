//! Changing a database (spec `database-editing`): tables, columns and rows.
//!
//! Every edit is applied in core to the files as they are now (design D1):
//! [`database_edit`] re-reads the database, applies one [`DatabaseEdit`],
//! checks it, and writes the changed table and `schema.toml` atomically in
//! the canonical form. A row is addressed by its id, so a stale grid in
//! another window cannot overwrite rows it never saw.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::CerboContext;
use crate::database::{
    self, Column, Database, EnumOption, Table, CLASS_TYPES, COLUMN_TYPES, ID_COLUMN, MULTIPLE_TYPES, ensure_ids,
    expected_value, new_row_id, page_link_uuid, table_path, write_schema, write_table,
};
use crate::object::{object_path, ObjectMeta, ObjectType};

/// Name of the table and column of a new database.
pub const FIRST_TABLE: &str = "Table";
pub const FIRST_COLUMN: &str = "Name";
/// Longest table name.
const MAX_TABLE_NAME: usize = 100;

/// One edits at a time, so two edits never read the same file and both write.
static EDIT_LOCK: Mutex<()> = Mutex::new(());

/// One change to a database, as the desktop sends it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DatabaseEdit {
    AddTable,
    RenameTable { table: String, name: String },
    DeleteTable { table: String },
    AddColumn {
        table: String,
        name: String,
        #[serde(rename = "type")]
        column_type: String,
        #[serde(rename = "ref", default)]
        references: Option<String>,
    },
    RenameColumn { table: String, column: String, name: String },
    /// Alias of `UpdateColumn` with only a type (and `ref`).
    SetColumnType {
        table: String,
        column: String,
        #[serde(rename = "type")]
        column_type: String,
        #[serde(rename = "ref", default)]
        references: Option<String>,
    },
    /// Change a column's type and other attributes; what is not given stays.
    /// An empty `unit`, `unit_iri`, `property` or `class` clears it; `options`
    /// replaces the whole list.
    UpdateColumn {
        table: String,
        column: String,
        #[serde(rename = "type", default)]
        column_type: Option<String>,
        #[serde(rename = "ref", default)]
        references: Option<String>,
        #[serde(default)]
        multiple: Option<bool>,
        #[serde(default)]
        unit: Option<String>,
        #[serde(default, alias = "unit_iri")]
        unit_iri: Option<String>,
        #[serde(default)]
        property: Option<String>,
        #[serde(default)]
        class: Option<String>,
        #[serde(default)]
        options: Option<Vec<EnumOption>>,
    },
    /// Rename an option of an `enum` column and the cells that hold it.
    RenameOption { table: String, column: String, option: String, name: String },
    /// Set what each row of a table is; empty or absent clears it.
    SetTableClass { table: String, #[serde(default)] class: Option<String> },
    DeleteColumn { table: String, column: String },
    /// Cells by column name; columns not named are empty. A multiple cell is
    /// a string with line breaks or an array of values.
    AddRow {
        table: String,
        #[serde(default, deserialize_with = "cells_from_json")]
        cells: BTreeMap<String, String>,
    },
    /// Only the cells that changed, by column name.
    UpdateRow {
        table: String,
        id: String,
        #[serde(deserialize_with = "cells_from_json")]
        cells: BTreeMap<String, String>,
    },
    DeleteRow { table: String, id: String },
    /// Give a table without ids its ids (spec "Ids for a table without
    /// them"); sent before the first row edit of such a table.
    AssignIds { table: String },
}

/// Cells by column name; a value is a string or an array of strings, which is
/// stored one value per line (spec "Multiple values").
fn cells_from_json<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Cell {
        One(String),
        Many(Vec<String>),
    }
    let cells: BTreeMap<String, Cell> = BTreeMap::deserialize(d)?;
    Ok(cells
        .into_iter()
        .map(|(k, v)| match v {
            Cell::One(s) => (k, s),
            Cell::Many(values) => (k, values.join("\n")),
        })
        .collect())
}

/// The database after an edit, and the id of the row `AddRow` made.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditResult {
    pub database: Database,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_id: Option<String>,
    /// The name of the table `AddTable` made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
}

/// Apply `edit` to database `uuid` and return the database as it is now. The
/// database is reindexed afterwards, like a page write (spec
/// `semantic-graph-index`, "Index follows database changes"), also when the
/// edit failed half way and left a file written.
pub fn database_edit(ctx: &CerboContext, uuid: &str, edit: DatabaseEdit) -> Result<EditResult, String> {
    let result = {
        let _guard = EDIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        apply_edit(ctx, uuid, edit)
    };
    if let Ok(id) = Uuid::parse_str(uuid) {
        crate::object::sync_index(ctx, &id.hyphenated().to_string());
    }
    result
}

fn apply_edit(ctx: &CerboContext, uuid: &str, edit: DatabaseEdit) -> Result<EditResult, String> {
    let mut db = database::database_read(ctx, uuid)?;
    let dir = object_path(ctx, &db.uuid);
    let mut result = EditResult { database: db.clone(), row_id: None, table: None };

    match edit {
        DatabaseEdit::AddTable => {
            let name = (1..)
                .map(|n| if n == 1 { FIRST_TABLE.to_string() } else { format!("{FIRST_TABLE} {n}") })
                .find(|n| !db.tables.iter().any(|t| t.name.eq_ignore_ascii_case(n)))
                .unwrap();
            let table = new_table(&name);
            write_table(&dir, &table)?;
            db.tables.push(table);
            write_schema(&dir, &db.tables)?;
            result.table = Some(name);
        }
        DatabaseEdit::RenameTable { table, name } => {
            let i = table_index(&db, &table)?;
            let name = table_name(&db, &name, Some(i))?;
            if name != table {
                let mut renamed = db.tables[i].clone();
                ensure_ids(&mut renamed)?;
                renamed.name = name.clone();
                // The old file goes first: on a case-insensitive disk a
                // case-only rename names the same file.
                remove_table_file(&dir, &table)?;
                write_table(&dir, &renamed)?;
                db.tables[i] = renamed;
                for t in &mut db.tables {
                    for c in &mut t.columns {
                        if c.references.as_deref() == Some(table.as_str()) {
                            c.references = Some(name.clone());
                        }
                    }
                }
                write_schema(&dir, &db.tables)?;
            }
        }
        DatabaseEdit::DeleteTable { table } => {
            let i = table_index(&db, &table)?;
            let users: Vec<String> = db
                .tables
                .iter()
                .filter(|t| t.name != table)
                .flat_map(|t| {
                    t.columns
                        .iter()
                        .filter(|c| c.column_type == "ref" && c.references.as_deref() == Some(table.as_str()))
                        .map(move |c| format!("{}.{}", t.name, c.name))
                })
                .collect();
            if !users.is_empty() {
                return Err(format!("table {table:?} cannot be deleted: {} points to it", users.join(", ")));
            }
            db.tables.remove(i);
            remove_table_file(&dir, &table)?;
            write_schema(&dir, &db.tables)?;
        }
        DatabaseEdit::AddColumn { table, name, column_type, references } => {
            let i = table_index(&db, &table)?;
            let column = column_of(&db, &db.tables[i], None, &name, &column_type, references)?;
            let t = &mut db.tables[i];
            ensure_ids(t)?;
            t.columns.push(column);
            for row in &mut t.rows {
                row.push(String::new());
            }
            write_table(&dir, t)?;
            write_schema(&dir, &db.tables)?;
        }
        DatabaseEdit::RenameColumn { table, column, name } => {
            let i = table_index(&db, &table)?;
            let c = column_index(&db.tables[i], &column)?;
            let current = db.tables[i].columns[c].clone();
            let renamed = column_of(&db, &db.tables[i], Some(c), &name, &current.column_type, current.references)?;
            let t = &mut db.tables[i];
            ensure_ids(t)?;
            t.columns[c].name = renamed.name;
            write_table(&dir, t)?;
            write_schema(&dir, &db.tables)?;
        }
        DatabaseEdit::SetColumnType { table, column, column_type, references } => {
            let patch = ColumnPatch { column_type: Some(column_type), references, ..ColumnPatch::default() };
            update_column(ctx, &mut db, &dir, &table, &column, patch)?;
        }
        DatabaseEdit::UpdateColumn {
            table,
            column,
            column_type,
            references,
            multiple,
            unit,
            unit_iri,
            property,
            class,
            options,
        } => {
            let patch = ColumnPatch { column_type, references, multiple, unit, unit_iri, property, class, options };
            update_column(ctx, &mut db, &dir, &table, &column, patch)?;
        }
        DatabaseEdit::RenameOption { table, column, option, name } => {
            let i = table_index(&db, &table)?;
            let c = column_index(&db.tables[i], &column)?;
            let col = db.tables[i].columns[c].clone();
            if col.column_type != "enum" {
                return Err(format!("column {column:?} is not an enum column"));
            }
            let o = col
                .options
                .iter()
                .position(|x| x.value == option)
                .ok_or_else(|| format!("column {column:?} has no option {option:?}"))?;
            check_option_value(&name)?;
            if name != option {
                if col.options.iter().any(|x| x.value == name) {
                    return Err(format!("column {column:?} already has an option {name:?}"));
                }
                let t = &mut db.tables[i];
                ensure_ids(t)?;
                t.columns[c].options[o].value = name.clone();
                for row in &mut t.rows {
                    if col.values(&row[c]).contains(&option.as_str()) {
                        row[c] = row[c].split('\n').map(|v| if v == option { name.as_str() } else { v }).collect::<Vec<_>>().join("\n");
                    }
                }
                write_table(&dir, t)?;
                write_schema(&dir, &db.tables)?;
            }
        }
        DatabaseEdit::SetTableClass { table, class } => {
            let i = table_index(&db, &table)?;
            db.tables[i].class = semantic_name(Some(class.as_deref().unwrap_or("")), None)?;
            write_schema(&dir, &db.tables)?;
        }
        DatabaseEdit::DeleteColumn { table, column } => {
            let i = table_index(&db, &table)?;
            let c = column_index(&db.tables[i], &column)?;
            let t = &mut db.tables[i];
            ensure_ids(t)?;
            t.columns.remove(c);
            for row in &mut t.rows {
                row.remove(c);
            }
            write_table(&dir, t)?;
            write_schema(&dir, &db.tables)?;
        }
        DatabaseEdit::AddRow { table, cells } => {
            let i = table_index(&db, &table)?;
            let mut row = vec![String::new(); db.tables[i].columns.len()];
            for (name, value) in &cells {
                let c = column_index(&db.tables[i], name)?;
                check_value(ctx, &db, &db.tables[i].columns[c], value)?;
                row[c] = value.clone();
            }
            let t = &mut db.tables[i];
            ensure_ids(t)?;
            let id = new_row_id();
            t.ids.push(id.clone());
            t.rows.push(row);
            write_table(&dir, t)?;
            write_schema(&dir, &db.tables)?;
            result.row_id = Some(id);
        }
        DatabaseEdit::UpdateRow { table, id, cells } => {
            let i = table_index(&db, &table)?;
            let r = row_index(&db.tables[i], &id)?;
            let mut changes = Vec::new();
            for (name, value) in &cells {
                let c = column_index(&db.tables[i], name)?;
                // Only what the person changed is checked: a stored invalid
                // cell left as it is never blocks the row.
                if &db.tables[i].rows[r][c] != value {
                    check_value(ctx, &db, &db.tables[i].columns[c], value)?;
                    changes.push((c, value.clone()));
                }
            }
            if !changes.is_empty() {
                let t = &mut db.tables[i];
                ensure_ids(t)?;
                for (c, value) in changes {
                    t.rows[r][c] = value;
                }
                write_table(&dir, t)?;
                write_schema(&dir, &db.tables)?;
            }
        }
        DatabaseEdit::AssignIds { table } => {
            let i = table_index(&db, &table)?;
            let t = &mut db.tables[i];
            if t.ids.iter().any(String::is_empty) || t.ids.is_empty() {
                ensure_ids(t)?;
                write_table(&dir, t)?;
                write_schema(&dir, &db.tables)?;
            }
        }
        DatabaseEdit::DeleteRow { table, id } => {
            let i = table_index(&db, &table)?;
            let r = row_index(&db.tables[i], &id)?;
            let t = &mut db.tables[i];
            t.ids.remove(r);
            t.rows.remove(r);
            write_table(&dir, t)?;
            write_schema(&dir, &db.tables)?;
        }
    }
    result.database = database::database_read(ctx, &db.uuid)?;
    Ok(result)
}

/// Create a database titled `title` in folder `virtual_path` with its first
/// table (spec `database-editing`, "New database"). Returns its id.
pub fn database_create(ctx: &CerboContext, title: &str, virtual_path: Option<String>) -> Result<String, String> {
    let path = virtual_path.filter(|p| !p.is_empty());
    if let Some(p) = &path {
        crate::vault::validate_virtual_path(p).map_err(|e| format!("invalid virtualPath {p:?}: {e}"))?;
    }
    let uuid = crate::object::object_create(ctx, None, ObjectType::Database, title.to_string())?;
    let dir = object_path(ctx, &uuid);
    let table = new_table(FIRST_TABLE);
    write_table(&dir, &table)?;
    write_schema(&dir, std::slice::from_ref(&table))?;
    crate::object::sync_index(ctx, &uuid);
    if path.is_some() {
        crate::page::page_update_virtual_path(ctx, uuid.clone(), path)?;
    }
    Ok(uuid)
}

fn new_table(name: &str) -> Table {
    Table::new(name, vec![Column::plain(FIRST_COLUMN)])
}

fn remove_table_file(dir: &std::path::Path, name: &str) -> Result<(), String> {
    match std::fs::remove_file(table_path(dir, name)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}/{name}.csv: {e}", database::TABLES_DIR)),
    }
}

fn table_index(db: &Database, name: &str) -> Result<usize, String> {
    db.tables.iter().position(|t| t.name == name).ok_or_else(|| format!("there is no table {name:?}"))
}

fn column_index(table: &Table, name: &str) -> Result<usize, String> {
    table
        .columns
        .iter()
        .position(|c| c.name == name)
        .ok_or_else(|| format!("table {:?} has no column {name:?}", table.name))
}

fn row_index(table: &Table, id: &str) -> Result<usize, String> {
    table
        .ids
        .iter()
        .position(|i| i == id)
        .ok_or_else(|| format!("the row no longer exists in table {:?}", table.name))
}

/// A table name, trimmed, after the rules of spec "Tables". `except` is the
/// table being renamed.
fn table_name(db: &Database, name: &str, except: Option<usize>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a table needs a name".into());
    }
    if name.chars().count() > MAX_TABLE_NAME {
        return Err(format!("a table name has at most {MAX_TABLE_NAME} characters"));
    }
    if name.contains(['/', '\\']) || name.starts_with('.') || name.chars().any(char::is_control) {
        return Err(format!("{name:?} cannot name a table: no / or \\, no leading dot"));
    }
    if db.tables.iter().enumerate().any(|(i, t)| Some(i) != except && t.name.eq_ignore_ascii_case(name)) {
        return Err(format!("there is already a table {name:?}"));
    }
    Ok(name.to_string())
}

/// A column checked after the rules of spec "Columns". `except` is the
/// position of the column being renamed or retyped.
fn column_of(
    db: &Database,
    table: &Table,
    except: Option<usize>,
    name: &str,
    column_type: &str,
    references: Option<String>,
) -> Result<Column, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a column needs a name".into());
    }
    if name == ID_COLUMN {
        return Err(format!("{ID_COLUMN:?} is reserved for the row ids"));
    }
    if name.chars().any(char::is_control) {
        return Err("a column name has no line breaks".into());
    }
    if table.columns.iter().enumerate().any(|(i, c)| Some(i) != except && c.name == name) {
        return Err(format!("table {:?} already has a column {name:?}", table.name));
    }
    if !COLUMN_TYPES.contains(&column_type) {
        return Err(format!("{column_type:?} is not a column type: {}", COLUMN_TYPES.join(", ")));
    }
    let references = if column_type == "ref" {
        let target = references.ok_or("a ref column needs the table it points to")?;
        if !db.tables.iter().any(|t| t.name == target) {
            return Err(format!("there is no table {target:?} to point to"));
        }
        Some(target)
    } else {
        None
    };
    Ok(Column { column_type: column_type.to_string(), references, ..Column::plain(name) })
}

/// What an `UpdateColumn` changes; `None` leaves an attribute as it is.
#[derive(Default)]
struct ColumnPatch {
    column_type: Option<String>,
    references: Option<String>,
    multiple: Option<bool>,
    unit: Option<String>,
    unit_iri: Option<String>,
    property: Option<String>,
    class: Option<String>,
    options: Option<Vec<EnumOption>>,
}

/// A semantic name as given: trimmed, empty means none, no control characters.
/// Whether it resolves is not checked here: an unknown prefix is kept and
/// reported as a warning (spec `database-semantics`).
fn semantic_name(given: Option<&str>, current: Option<&str>) -> Result<Option<String>, String> {
    match given {
        None => Ok(current.map(str::to_string)),
        Some(name) => {
            let name = name.trim();
            if name.chars().any(char::is_control) {
                return Err(format!("{name:?} cannot be a name: no line breaks or control characters"));
            }
            Ok(Some(name.to_string()).filter(|n| !n.is_empty()))
        }
    }
}

/// An option value after the rules of spec "Columns": non-empty, no line break.
fn check_option_value(value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err("an option needs a value".into());
    }
    if value.contains(['\n', '\r']) {
        return Err(format!("option {value:?} has a line break"));
    }
    Ok(())
}

/// The options as given, each checked and none repeated. An option keeps the
/// attributes this version does not know from the `current` one of its value
/// (design D5).
fn checked_options(options: &[EnumOption], current: &[EnumOption]) -> Result<Vec<EnumOption>, String> {
    let mut seen = std::collections::HashSet::new();
    options
        .iter()
        .map(|o| {
            check_option_value(&o.value)?;
            if !seen.insert(o.value.as_str()) {
                return Err(format!("option {:?} is listed twice", o.value));
            }
            let extra = match current.iter().find(|c| c.value == o.value) {
                Some(c) if o.extra.is_empty() => c.extra.clone(),
                _ => o.extra.clone(),
            };
            Ok(EnumOption { value: o.value.clone(), iri: semantic_name(o.iri.as_deref(), None)?, extra })
        })
        .collect()
}

/// Apply `patch` to column `column` of `table` and write it (spec "Columns",
/// "Changing a column type"). A change of what a cell may hold is refused
/// while a stored cell would not fit, and nothing is converted.
fn update_column(
    ctx: &CerboContext,
    db: &mut Database,
    dir: &std::path::Path,
    table: &str,
    column: &str,
    patch: ColumnPatch,
) -> Result<(), String> {
    let i = table_index(db, table)?;
    let c = column_index(&db.tables[i], column)?;
    let cur = db.tables[i].columns[c].clone();
    let column_type = patch.column_type.clone().unwrap_or_else(|| cur.column_type.clone());
    let references = patch.references.clone().or_else(|| cur.references.clone());
    let mut col = column_of(db, &db.tables[i], Some(c), column, &column_type, references)?;

    col.multiple = patch.multiple.unwrap_or(cur.multiple && MULTIPLE_TYPES.contains(&column_type.as_str()));
    if col.multiple && !MULTIPLE_TYPES.contains(&column_type.as_str()) {
        return Err(format!("only {} columns can hold several values", MULTIPLE_TYPES.join(", ")));
    }
    col.property = semantic_name(patch.property.as_deref(), cur.property.as_deref())?;
    let only = |given: &Option<String>, allowed: bool, what: &str| -> Result<(), String> {
        match given {
            Some(v) if allowed && !v.trim().is_empty() => Ok(()),
            Some(v) if !allowed && !v.trim().is_empty() => Err(format!("{what} does not apply to a {column_type} column")),
            _ => Ok(()),
        }
    };
    let is_number = column_type == "number";
    only(&patch.unit, is_number, "a unit")?;
    only(&patch.unit_iri, is_number, "a unit IRI")?;
    only(&patch.class, CLASS_TYPES.contains(&column_type.as_str()), "a class")?;
    col.unit = if is_number { semantic_name(patch.unit.as_deref(), cur.unit.as_deref())? } else { None };
    col.unit_iri = if is_number { semantic_name(patch.unit_iri.as_deref(), cur.unit_iri.as_deref())? } else { None };
    col.class = if CLASS_TYPES.contains(&column_type.as_str()) {
        semantic_name(patch.class.as_deref(), cur.class.as_deref())?
    } else {
        None
    };
    col.extra = cur.extra.clone();

    let was_enum = cur.column_type == "enum";
    if column_type == "enum" {
        let given = match &patch.options {
            Some(o) => checked_options(o, &cur.options)?,
            None if was_enum => cur.options.clone(),
            None => Vec::new(),
        };
        col.options = if given.is_empty() && !was_enum {
            // A new enum takes the column's distinct values as options.
            let mut seen = std::collections::HashSet::new();
            let values: Vec<EnumOption> = db.tables[i]
                .rows
                .iter()
                .flat_map(|row| col.values(&row[c]))
                .filter(|v| seen.insert(*v))
                .map(|v| EnumOption { value: v.to_string(), iri: None, ..Default::default() })
                .collect();
            checked_options(&values, &[])?
        } else {
            given
        };
        if was_enum && patch.options.is_some() {
            for old in &cur.options {
                if col.options.iter().any(|o| o.value == old.value) {
                    continue;
                }
                let users = db.tables[i].rows.iter().filter(|row| cur.values(&row[c]).contains(&old.value.as_str())).count();
                if users > 0 {
                    return Err(format!("option {:?} cannot be deleted: {users} cells use it", old.value));
                }
            }
        }
    } else if patch.options.as_ref().is_some_and(|o| !o.is_empty()) {
        return Err(format!("options belong to an enum column, not a {column_type} column"));
    }

    if cur.multiple && !col.multiple {
        let t = &db.tables[i];
        if let Some(r) = t.rows.iter().position(|row| cur.values(&row[c]).len() > 1) {
            let row = if t.ids[r].is_empty() { format!("{}", r + 1) } else { t.ids[r].clone() };
            return Err(format!(
                "column {column:?} stays multiple: the cell of row {row} holds {} values",
                cur.values(&t.rows[r][c]).len()
            ));
        }
    }

    let stored_form_changes = col.column_type != cur.column_type
        || col.multiple != cur.multiple
        || col.options != cur.options
        || col.references != cur.references;
    if stored_form_changes {
        let misfits: Vec<&String> = db.tables[i]
            .rows
            .iter()
            .map(|row| &row[c])
            .filter(|v| check_value(ctx, db, &col, v).is_err())
            .collect();
        if let Some(first) = misfits.first() {
            let what = if col.column_type != cur.column_type { "keeps its type" } else { "is not changed" };
            return Err(format!(
                "column {column:?} {what}: {} cells do not fit {}, starting with {first:?}",
                misfits.len(),
                expected_value(&col.column_type)
            ));
        }
    }

    let t = &mut db.tables[i];
    t.columns[c] = col;
    if stored_form_changes {
        ensure_ids(t)?;
        write_table(dir, t)?;
    }
    write_schema(dir, &db.tables)
}

/// Whether `value` may be stored in `column`: its form and, in a `multiple`
/// column, every value and no repeat (spec "Column types", "Multiple
/// values"); and for `ref`, `page` and `file` that the row, the page or the
/// attachment exists.
fn check_value(ctx: &CerboContext, db: &Database, column: &Column, value: &str) -> Result<(), String> {
    let refused = || format!("{:?}: expected {}", column.name, expected_value(&column.column_type));
    if value.is_empty() {
        return Ok(());
    }
    if !column.fits(value) {
        return Err(refused());
    }
    for value in column.values(value) {
        match column.column_type.as_str() {
            "ref" => {
                let target = column.references.as_deref().and_then(|r| db.tables.iter().find(|t| t.name == r));
                if !target.is_some_and(|t| t.ids.iter().any(|id| id == value)) {
                    return Err(refused());
                }
            }
            "page" => {
                let uuid = page_link_uuid(value).ok_or_else(refused)?;
                if !object_path(ctx, &uuid).join(crate::layout::PAGE_FILE).is_file() {
                    return Err(refused());
                }
            }
            "file" => {
                let uuid = page_link_uuid(value).ok_or_else(refused)?;
                let meta = ObjectMeta::read_from_file(&object_path(ctx, &uuid).join("meta.ttl"));
                if !meta.is_ok_and(|m| m.object_type == ObjectType::Attachment) {
                    return Err(refused());
                }
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{SCHEMA_FILE, database_read};
    use std::fs;
    use tempfile::TempDir;

    fn vault() -> (TempDir, CerboContext) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v");
        crate::layout::make_test_vault(&root);
        let ctx = CerboContext { config_dir: root, cache_dir: tmp.path().join("cache") };
        (tmp, ctx)
    }

    fn edit(ctx: &CerboContext, db: &str, e: DatabaseEdit) -> Result<EditResult, String> {
        database_edit(ctx, db, e)
    }

    fn cells(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn csv(ctx: &CerboContext, db: &str, table: &str) -> String {
        fs::read_to_string(table_path(&object_path(ctx, db), table)).unwrap()
    }

    fn add_column(ctx: &CerboContext, db: &str, table: &str, name: &str, ty: &str, r: Option<&str>) -> Result<EditResult, String> {
        edit(ctx, db, DatabaseEdit::AddColumn { table: table.into(), name: name.into(), column_type: ty.into(), references: r.map(Into::into) })
    }

    /// A database "Library" with `books(title, pages:number)` and `authors(Name)`.
    fn library(ctx: &CerboContext) -> String {
        let db = database_create(ctx, "Library", None).unwrap();
        edit(ctx, &db, DatabaseEdit::RenameTable { table: FIRST_TABLE.into(), name: "books".into() }).unwrap();
        edit(ctx, &db, DatabaseEdit::RenameColumn { table: "books".into(), column: FIRST_COLUMN.into(), name: "title".into() }).unwrap();
        add_column(ctx, &db, "books", "pages", "number", None).unwrap();
        let t = edit(ctx, &db, DatabaseEdit::AddTable).unwrap();
        edit(ctx, &db, DatabaseEdit::RenameTable { table: t.table.unwrap(), name: "authors".into() }).unwrap();
        db
    }

    #[test]
    fn a_new_database_has_one_table_with_one_column() {
        let (_tmp, ctx) = vault();
        let db = database_create(&ctx, "Untitled database", None).unwrap();
        let dir = object_path(&ctx, &db);
        assert!(dir.join("meta.ttl").is_file());
        assert_eq!(csv(&ctx, &db, "Table"), "id,Name\n");
        let schema = fs::read_to_string(dir.join(SCHEMA_FILE)).unwrap();
        assert!(schema.contains("name = \"Table\"") && schema.contains("name = \"Name\""), "{schema}");
        let read = database_read(&ctx, &db).unwrap();
        assert_eq!(read.tables.len(), 1);
        assert_eq!(read.tables[0].columns, vec![Column::plain("Name")]);
        assert!(database_create(&ctx, "x", Some("/bad".into())).is_err());
    }

    #[test]
    fn rows_are_added_updated_and_deleted_by_id() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        let added = edit(&ctx, &db, DatabaseEdit::AddRow { table: "books".into(), cells: cells(&[("title", "Dune")]) }).unwrap();
        let id = added.row_id.unwrap();
        assert_eq!(uuid::Uuid::parse_str(&id).unwrap().get_version_num(), 7);
        let second = edit(&ctx, &db, DatabaseEdit::AddRow { table: "books".into(), cells: BTreeMap::new() }).unwrap();
        let books = &second.database.tables[0];
        assert_eq!(books.ids.last(), second.row_id.as_ref(), "a new row is last");
        assert_eq!(books.rows, vec![vec!["Dune", ""], vec!["", ""]]);

        edit(&ctx, &db, DatabaseEdit::UpdateRow { table: "books".into(), id: id.clone(), cells: cells(&[("pages", "412")]) }).unwrap();
        assert!(csv(&ctx, &db, "books").contains(&format!("{id},Dune,412\n")));

        edit(&ctx, &db, DatabaseEdit::DeleteRow { table: "books".into(), id: id.clone() }).unwrap();
        let err = edit(&ctx, &db, DatabaseEdit::UpdateRow { table: "books".into(), id, cells: cells(&[("title", "x")]) }).unwrap_err();
        assert!(err.contains("no longer exists"), "{err}");
    }

    #[test]
    fn a_value_that_does_not_fit_is_not_saved() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        let id = edit(&ctx, &db, DatabaseEdit::AddRow { table: "books".into(), cells: cells(&[("title", "Dune")]) }).unwrap().row_id.unwrap();
        let before = csv(&ctx, &db, "books");
        let err = edit(&ctx, &db, DatabaseEdit::UpdateRow { table: "books".into(), id, cells: cells(&[("pages", "abc")]) }).unwrap_err();
        assert!(err.contains("\"pages\"") && err.contains("a number"), "{err}");
        assert_eq!(csv(&ctx, &db, "books"), before);
        assert!(edit(&ctx, &db, DatabaseEdit::AddRow { table: "books".into(), cells: cells(&[("pages", "many")]) }).is_err());
        assert_eq!(csv(&ctx, &db, "books"), before);
    }

    #[test]
    fn an_invalid_stored_cell_does_not_block_other_changes() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        let dir = object_path(&ctx, &db);
        crate::fsio::write_atomic_str(&table_path(&dir, "books"), "id,title,pages\nb1,Dune,many\n").unwrap();
        edit(&ctx, &db, DatabaseEdit::UpdateRow { table: "books".into(), id: "b1".into(), cells: cells(&[("title", "Dune!"), ("pages", "many")]) }).unwrap();
        assert_eq!(csv(&ctx, &db, "books"), "id,title,pages\nb1,Dune!,many\n");
    }

    #[test]
    fn a_hand_written_table_gets_ids_in_its_order() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        let dir = object_path(&ctx, &db);
        crate::fsio::write_atomic_str(&table_path(&dir, "books"), "title,pages\nC,1\nA,2\nB,3\n").unwrap();
        let result = edit(&ctx, &db, DatabaseEdit::AssignIds { table: "books".into() }).unwrap();
        let books = &result.database.tables[0];
        assert!(books.ids.iter().all(|i| !i.is_empty()));
        let text = csv(&ctx, &db, "books");
        assert!(text.starts_with("id,title,pages\n"), "{text}");
        let titles: Vec<&str> = text.lines().skip(1).map(|l| l.split(',').nth(1).unwrap()).collect();
        assert_eq!(titles, ["C", "A", "B"]);

        crate::fsio::write_atomic_str(&table_path(&dir, "books"), "id,title\n7,A\n7,B\n").unwrap();
        let err = edit(&ctx, &db, DatabaseEdit::AddRow { table: "books".into(), cells: BTreeMap::new() }).unwrap_err();
        assert!(err.contains("\"books\"") && err.contains("7"), "{err}");
        assert_eq!(csv(&ctx, &db, "books"), "id,title\n7,A\n7,B\n");
    }

    #[test]
    fn ref_and_page_cells_must_point_to_something() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "author", "ref", Some("authors")).unwrap();
        add_column(&ctx, &db, "books", "notes", "page", None).unwrap();
        let ursula = edit(&ctx, &db, DatabaseEdit::AddRow { table: "authors".into(), cells: cells(&[("Name", "Ursula")]) }).unwrap().row_id.unwrap();
        let page = crate::page::page_create(&ctx, "Reading".into()).unwrap();

        let ok = edit(
            &ctx,
            &db,
            DatabaseEdit::AddRow { table: "books".into(), cells: cells(&[("author", &ursula), ("notes", &format!("cerbo:///{page}"))]) },
        );
        assert!(ok.is_ok(), "{ok:?}");
        assert!(edit(&ctx, &db, DatabaseEdit::AddRow { table: "books".into(), cells: cells(&[("author", "nobody")]) }).is_err());
        let missing = "cerbo:///b7000137-0000-4000-8000-000000000099";
        assert!(edit(&ctx, &db, DatabaseEdit::AddRow { table: "books".into(), cells: cells(&[("notes", missing)]) }).is_err());
        assert!(add_column(&ctx, &db, "books", "x", "ref", Some("nope")).is_err());
        assert!(add_column(&ctx, &db, "books", "y", "ref", None).is_err());
    }

    #[test]
    fn tables_are_added_renamed_with_their_refs_and_deleted_unless_referenced() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "author", "ref", Some("authors")).unwrap();
        let dir = object_path(&ctx, &db);

        edit(&ctx, &db, DatabaseEdit::RenameTable { table: "authors".into(), name: "people".into() }).unwrap();
        assert!(table_path(&dir, "people").is_file() && !table_path(&dir, "authors").exists());
        let read = database_read(&ctx, &db).unwrap();
        assert_eq!(read.tables[0].columns[2].references.as_deref(), Some("people"));

        let err = edit(&ctx, &db, DatabaseEdit::DeleteTable { table: "people".into() }).unwrap_err();
        assert!(err.contains("books.author"), "{err}");
        assert!(table_path(&dir, "people").is_file());

        edit(&ctx, &db, DatabaseEdit::DeleteColumn { table: "books".into(), column: "author".into() }).unwrap();
        edit(&ctx, &db, DatabaseEdit::DeleteTable { table: "people".into() }).unwrap();
        assert!(!table_path(&dir, "people").exists());
        assert_eq!(database_read(&ctx, &db).unwrap().tables.len(), 1);

        let added = edit(&ctx, &db, DatabaseEdit::AddTable).unwrap();
        assert_eq!(added.table.as_deref(), Some("Table"));
        assert_eq!(edit(&ctx, &db, DatabaseEdit::AddTable).unwrap().table.as_deref(), Some("Table 2"));
    }

    #[test]
    fn table_names_follow_the_rules() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        for bad in ["", "  ", "a/b", "a\\b", ".hidden", "Authors", &"x".repeat(101)] {
            let err = edit(&ctx, &db, DatabaseEdit::RenameTable { table: "books".into(), name: bad.into() });
            assert!(err.is_err(), "{bad:?}");
        }
        // Its own name, other case: allowed.
        edit(&ctx, &db, DatabaseEdit::RenameTable { table: "books".into(), name: "Books".into() }).unwrap();
        assert!(table_path(&object_path(&ctx, &db), "Books").is_file());
    }

    #[test]
    fn columns_are_added_renamed_retyped_and_deleted() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        let id = edit(&ctx, &db, DatabaseEdit::AddRow { table: "books".into(), cells: cells(&[("title", "Dune")]) }).unwrap().row_id.unwrap();

        let added = add_column(&ctx, &db, "books", "read on", "date", None).unwrap();
        let books = &added.database.tables[0];
        assert_eq!(books.columns.last().unwrap().name, "read on");
        assert_eq!(books.rows[0].last().unwrap(), "");
        let schema = fs::read_to_string(object_path(&ctx, &db).join(SCHEMA_FILE)).unwrap();
        assert!(schema.contains("name = \"read on\"\ntype = \"date\""), "{schema}");

        let err = add_column(&ctx, &db, "books", "id", "string", None).unwrap_err();
        assert!(err.contains("reserved"), "{err}");
        assert!(add_column(&ctx, &db, "books", "title", "string", None).is_err());
        assert!(add_column(&ctx, &db, "books", "z", "money", None).is_err());

        // Retype refused while cells do not fit; nothing converted.
        edit(&ctx, &db, DatabaseEdit::UpdateRow { table: "books".into(), id, cells: cells(&[("title", "many")]) }).unwrap();
        edit(&ctx, &db, DatabaseEdit::AddRow { table: "books".into(), cells: cells(&[("title", "n/a")]) }).unwrap();
        let err = edit(
            &ctx,
            &db,
            DatabaseEdit::SetColumnType { table: "books".into(), column: "title".into(), column_type: "number".into(), references: None },
        )
        .unwrap_err();
        assert!(err.contains("2 cells") && err.contains("\"many\""), "{err}");
        edit(
            &ctx,
            &db,
            DatabaseEdit::SetColumnType { table: "books".into(), column: "pages".into(), column_type: "string".into(), references: None },
        )
        .unwrap();

        edit(&ctx, &db, DatabaseEdit::RenameColumn { table: "books".into(), column: "read on".into(), name: "finished".into() }).unwrap();
        edit(&ctx, &db, DatabaseEdit::DeleteColumn { table: "books".into(), column: "title".into() }).unwrap();
        let read = database_read(&ctx, &db).unwrap();
        let names: Vec<_> = read.tables[0].columns.iter().map(|c| (c.name.as_str(), c.column_type.as_str())).collect();
        assert_eq!(names, [("pages", "string"), ("finished", "date")]);
        assert!(csv(&ctx, &db, "books").starts_with("id,pages,finished\n"));
    }

    /// The edit shape the desktop sends.
    #[test]
    fn edits_read_from_json() {
        let e: DatabaseEdit = serde_json::from_str(r#"{"kind":"addColumn","table":"books","name":"author","type":"ref","ref":"authors"}"#).unwrap();
        assert_eq!(
            e,
            DatabaseEdit::AddColumn { table: "books".into(), name: "author".into(), column_type: "ref".into(), references: Some("authors".into()) }
        );
        let e: DatabaseEdit = serde_json::from_str(r#"{"kind":"updateRow","table":"books","id":"01","cells":{"pages":"137"}}"#).unwrap();
        assert!(matches!(e, DatabaseEdit::UpdateRow { .. }));
        let e: DatabaseEdit = serde_json::from_str(r#"{"kind":"addTable"}"#).unwrap();
        assert_eq!(e, DatabaseEdit::AddTable);
        let e: DatabaseEdit = serde_json::from_str(r#"{"kind":"assignIds","table":"books"}"#).unwrap();
        assert_eq!(e, DatabaseEdit::AssignIds { table: "books".into() });
    }

    fn update(ctx: &CerboContext, db: &str, table: &str, column: &str, f: impl FnOnce(&mut ColumnPatch)) -> Result<EditResult, String> {
        let mut p = ColumnPatch::default();
        f(&mut p);
        let e = DatabaseEdit::UpdateColumn {
            table: table.into(),
            column: column.into(),
            column_type: p.column_type,
            references: p.references,
            multiple: p.multiple,
            unit: p.unit,
            unit_iri: p.unit_iri,
            property: p.property,
            class: p.class,
            options: p.options,
        };
        edit(ctx, db, e)
    }

    fn options(values: &[&str]) -> Vec<EnumOption> {
        values.iter().map(|v| EnumOption { value: v.to_string(), iri: None, ..Default::default() }).collect()
    }

    fn column<'a>(ctx: &CerboContext, db: &str, table: &str, name: &str) -> Column {
        let read = database_read(ctx, db).unwrap();
        read.tables.iter().find(|t| t.name == table).unwrap().columns.iter().find(|c| c.name == name).unwrap().clone()
    }

    fn add_row(ctx: &CerboContext, db: &str, table: &str, c: &[(&str, &str)]) -> Result<String, String> {
        edit(ctx, db, DatabaseEdit::AddRow { table: table.into(), cells: cells(c) }).map(|r| r.row_id.unwrap())
    }

    /// An attachment object with no file, enough to be a live `Attachment`.
    fn attachment(ctx: &CerboContext) -> String {
        let uuid = uuid::Uuid::new_v4().hyphenated().to_string();
        let dir = object_path(ctx, &uuid);
        fs::create_dir_all(&dir).unwrap();
        let meta = ObjectMeta {
            object_type: ObjectType::Attachment,
            title: "case.jpg".into(),
            created: "2026-12-18T00:00:00Z".into(),
            modified: "2026-12-18T00:00:00Z".into(),
            original_url: None,
            mime_type: Some("image/jpeg".into()),
            slug: None,
            virtual_path: None,
        };
        meta.write_to_file(&dir.join("meta.ttl"), &uuid).unwrap();
        uuid
    }

    #[test]
    fn new_types_accept_their_values_and_refuse_the_rest() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        for (name, ty) in [("when", "datetime"), ("took", "duration"), ("site", "url"), ("mail", "email")] {
            add_column(&ctx, &db, "books", name, ty, None).unwrap();
        }
        let ok = add_row(
            &ctx,
            &db,
            "books",
            &[("when", "2026-12-18T09:30:00+01:00"), ("took", "PT2H30M"), ("site", "https://example.org"), ("mail", "a@example.org")],
        );
        assert!(ok.is_ok(), "{ok:?}");
        for (name, bad) in [("when", "2026-12-18 9:30"), ("took", "2 hours"), ("site", "example.org"), ("mail", "nobody")] {
            let err = add_row(&ctx, &db, "books", &[(name, bad)]).unwrap_err();
            assert!(err.contains(name) && err.contains("expected"), "{err}");
        }
    }

    #[test]
    fn enum_values_must_be_options() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "priority", "string", None).unwrap();
        update(&ctx, &db, "books", "priority", |p| {
            p.column_type = Some("enum".into());
            p.options = Some(options(&["low", "high"]));
        })
        .unwrap();
        assert!(add_row(&ctx, &db, "books", &[("priority", "low")]).is_ok());
        let err = add_row(&ctx, &db, "books", &[("priority", "medium")]).unwrap_err();
        assert!(err.contains("one of the column's options"), "{err}");
    }

    #[test]
    fn a_file_cell_needs_an_attachment_not_a_page() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "cover", "file", None).unwrap();
        let file = attachment(&ctx);
        assert!(add_row(&ctx, &db, "books", &[("cover", &format!("cerbo:///{file}"))]).is_ok());
        let page = crate::page::page_create(&ctx, "Reading".into()).unwrap();
        let err = add_row(&ctx, &db, "books", &[("cover", &format!("cerbo:///{page}"))]).unwrap_err();
        assert!(err.contains("an attachment of the vault"), "{err}");
        let gone = "cerbo:///b7000137-0000-4000-8000-000000000099";
        assert!(add_row(&ctx, &db, "books", &[("cover", gone)]).is_err());
    }

    #[test]
    fn a_multiple_cell_holds_lines_without_repeats_and_reads_from_an_array() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "Tags", "enum", None).unwrap();
        update(&ctx, &db, "books", "Tags", |p| {
            p.multiple = Some(true);
            p.options = Some(options(&["gpu", "linux"]));
        })
        .unwrap();
        let id = add_row(&ctx, &db, "books", &[("Tags", "gpu\nlinux")]).unwrap();
        // One row, one line in the file, the values escaped.
        assert!(csv(&ctx, &db, "books").contains(&format!("{id},,,gpu\\nlinux")), "{}", csv(&ctx, &db, "books"));
        assert_eq!(database_read(&ctx, &db).unwrap().tables[0].rows[0][2], "gpu\nlinux");
        assert!(add_row(&ctx, &db, "books", &[("Tags", "gpu\ngpu")]).is_err());
        assert!(add_row(&ctx, &db, "books", &[("Tags", "gpu\nwindows")]).is_err());
        let e: DatabaseEdit = serde_json::from_str(r#"{"kind":"addRow","table":"books","cells":{"Tags":["linux","gpu"],"title":"Dune"}}"#).unwrap();
        let DatabaseEdit::AddRow { cells: c, .. } = &e else { panic!() };
        assert_eq!(c["Tags"], "linux\ngpu");
        let id = edit(&ctx, &db, e).unwrap().row_id.unwrap();
        let e: DatabaseEdit = serde_json::from_str(&format!(r#"{{"kind":"updateRow","table":"books","id":"{id}","cells":{{"Tags":"gpu"}}}}"#)).unwrap();
        edit(&ctx, &db, e).unwrap();
    }

    #[test]
    fn only_some_types_can_be_multiple() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        let err = update(&ctx, &db, "books", "pages", |p| p.multiple = Some(true)).unwrap_err();
        assert!(err.contains("several values"), "{err}");
    }

    #[test]
    fn a_number_unit_is_a_column_attribute_and_not_part_of_the_value() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        update(&ctx, &db, "books", "pages", |p| {
            p.unit = Some("GiB".into());
            p.unit_iri = Some("<http://qudt.org/vocab/unit/GigaBYTE>".into());
        })
        .unwrap();
        add_row(&ctx, &db, "books", &[("pages", "24")]).unwrap();
        assert!(csv(&ctx, &db, "books").contains(",24\n"), "{}", csv(&ctx, &db, "books"));
        let c = column(&ctx, &db, "books", "pages");
        assert_eq!(c.unit.as_deref(), Some("GiB"));
        assert!(add_row(&ctx, &db, "books", &[("pages", "24 GiB")]).is_err());
        // Clearing with an empty string; a unit on a text column is refused.
        update(&ctx, &db, "books", "pages", |p| p.unit = Some(String::new())).unwrap();
        assert_eq!(column(&ctx, &db, "books", "pages").unit, None);
        assert!(update(&ctx, &db, "books", "title", |p| p.unit = Some("EUR".into())).is_err());
    }

    #[test]
    fn a_column_gets_a_meaning_and_no_cell_changes() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_row(&ctx, &db, "books", &[("title", "Dune")]).unwrap();
        let before = csv(&ctx, &db, "books");
        add_column(&ctx, &db, "books", "GPU", "page", None).unwrap();
        let before_meaning = csv(&ctx, &db, "books");
        update(&ctx, &db, "books", "GPU", |p| {
            p.property = Some("hw:gpu".into());
            p.class = Some("hw:GPU".into());
        })
        .unwrap();
        let c = column(&ctx, &db, "books", "GPU");
        assert_eq!((c.property.as_deref(), c.class.as_deref()), (Some("hw:gpu"), Some("hw:GPU")));
        assert_eq!(csv(&ctx, &db, "books"), before_meaning);
        assert_ne!(before, before_meaning);
        let schema = fs::read_to_string(object_path(&ctx, &db).join(SCHEMA_FILE)).unwrap();
        assert!(schema.contains("property = \"hw:gpu\"") && schema.contains("class = \"hw:GPU\""), "{schema}");
        // A class belongs to ref, page, file and enum columns only.
        assert!(update(&ctx, &db, "books", "pages", |p| p.class = Some("hw:GPU".into())).is_err());
        // An unknown prefix is kept and reported, not refused.
        let read = update(&ctx, &db, "books", "GPU", |p| p.property = Some("zz:gpu".into())).unwrap().database;
        assert_eq!(read.tables[0].columns[2].property.as_deref(), Some("zz:gpu"));
        assert!(read.warnings.iter().any(|w| w.contains("zz")), "{:?}", read.warnings);
    }

    #[test]
    fn option_rules_non_empty_unique_without_line_break() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "level", "enum", None).unwrap();
        let try_options = |values: &[&str]| update(&ctx, &db, "books", "level", |p| p.options = Some(options(values)));
        let err = try_options(&["low", "low"]).unwrap_err();
        assert!(err.contains("\"low\"") && err.contains("twice"), "{err}");
        assert!(try_options(&["low", ""]).is_err());
        assert!(try_options(&["low", "  "]).is_err());
        assert!(try_options(&["lo\nw"]).is_err());
        assert!(column(&ctx, &db, "books", "level").options.is_empty());
        try_options(&["low", "high"]).unwrap();
        assert_eq!(column(&ctx, &db, "books", "level").options, options(&["low", "high"]));
        // Options belong to enum columns.
        assert!(update(&ctx, &db, "books", "title", |p| p.options = Some(options(&["x"]))).is_err());
    }

    #[test]
    fn a_text_column_becomes_an_enum_with_its_distinct_values() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "status", "string", None).unwrap();
        for v in ["open", "done", "open", ""] {
            add_row(&ctx, &db, "books", &[("status", v)]).unwrap();
        }
        let before = csv(&ctx, &db, "books");
        update(&ctx, &db, "books", "status", |p| p.column_type = Some("enum".into())).unwrap();
        let c = column(&ctx, &db, "books", "status");
        assert_eq!(c.column_type, "enum");
        assert_eq!(c.options, options(&["open", "done"]));
        assert_eq!(csv(&ctx, &db, "books"), before);
        // The alias does the same.
        add_column(&ctx, &db, "books", "kind", "string", None).unwrap();
        edit(
            &ctx,
            &db,
            DatabaseEdit::SetColumnType { table: "books".into(), column: "kind".into(), column_type: "enum".into(), references: None },
        )
        .unwrap();
        assert_eq!(column(&ctx, &db, "books", "kind").column_type, "enum");
    }

    #[test]
    fn a_retype_to_enum_with_options_that_miss_a_value_is_refused() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_row(&ctx, &db, "books", &[("title", "Dune")]).unwrap();
        let err = update(&ctx, &db, "books", "title", |p| {
            p.column_type = Some("enum".into());
            p.options = Some(options(&["Solaris"]));
        })
        .unwrap_err();
        assert!(err.contains("1 cells") && err.contains("\"Dune\""), "{err}");
        assert_eq!(column(&ctx, &db, "books", "title").column_type, "string");
    }

    #[test]
    fn multiple_cannot_be_turned_off_while_a_cell_has_several_values() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "notes", "page", None).unwrap();
        update(&ctx, &db, "books", "notes", |p| p.multiple = Some(true)).unwrap();
        let (a, b) = (crate::page::page_create(&ctx, "A".into()).unwrap(), crate::page::page_create(&ctx, "B".into()).unwrap());
        let id = add_row(&ctx, &db, "books", &[("notes", &format!("cerbo:///{a}\ncerbo:///{b}"))]).unwrap();
        let err = update(&ctx, &db, "books", "notes", |p| p.multiple = Some(false)).unwrap_err();
        assert!(err.contains("stays multiple") && err.contains(&id), "{err}");
        assert!(column(&ctx, &db, "books", "notes").multiple);
        edit(&ctx, &db, DatabaseEdit::UpdateRow { table: "books".into(), id, cells: cells(&[("notes", &format!("cerbo:///{a}"))]) }).unwrap();
        update(&ctx, &db, "books", "notes", |p| p.multiple = Some(false)).unwrap();
        assert!(!column(&ctx, &db, "books", "notes").multiple);
    }

    #[test]
    fn an_option_is_renamed_in_its_cells_in_one_write() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "GPU", "enum", None).unwrap();
        update(&ctx, &db, "books", "GPU", |p| {
            p.multiple = Some(true);
            p.options = Some(vec![
                EnumOption { value: "RX".into(), iri: None, ..Default::default() },
                EnumOption { value: "RTX4090".into(), iri: Some("hw:RTX4090".into()), ..Default::default() },
            ]);
        })
        .unwrap();
        for v in ["RTX4090", "RTX4090", "RX\nRTX4090", "RX"] {
            add_row(&ctx, &db, "books", &[("GPU", v)]).unwrap();
        }
        let rename = |name: &str| DatabaseEdit::RenameOption {
            table: "books".into(),
            column: "GPU".into(),
            option: "RTX4090".into(),
            name: name.into(),
        };
        assert!(edit(&ctx, &db, rename("RX")).is_err());
        assert!(edit(&ctx, &db, rename("")).is_err());
        let read = edit(&ctx, &db, rename("RTX 4090")).unwrap().database;
        let cells: Vec<_> = read.tables[0].rows.iter().map(|r| r[2].clone()).collect();
        assert_eq!(cells.iter().filter(|c| c.as_str() == "RTX 4090").count(), 2);
        assert!(cells.contains(&"RX\nRTX 4090".to_string()) && cells.contains(&"RX".to_string()), "{cells:?}");
        let c = &read.tables[0].columns[2];
        assert_eq!(c.options[1], EnumOption { value: "RTX 4090".into(), iri: Some("hw:RTX4090".into()), ..Default::default() });
        assert_eq!(c.options[0].value, "RX");
        let err = edit(
            &ctx,
            &db,
            DatabaseEdit::RenameOption { table: "books".into(), column: "title".into(), option: "a".into(), name: "b".into() },
        )
        .unwrap_err();
        assert!(err.contains("not an enum"), "{err}");
    }

    #[test]
    fn a_used_option_cannot_be_deleted() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "level", "enum", None).unwrap();
        update(&ctx, &db, "books", "level", |p| p.options = Some(options(&["low", "high"]))).unwrap();
        add_row(&ctx, &db, "books", &[("level", "low")]).unwrap();
        add_row(&ctx, &db, "books", &[("level", "low")]).unwrap();
        let err = update(&ctx, &db, "books", "level", |p| p.options = Some(options(&["high"]))).unwrap_err();
        assert!(err.contains("\"low\"") && err.contains("2 cells"), "{err}");
        assert_eq!(column(&ctx, &db, "books", "level").options, options(&["low", "high"]));
        // An unused option goes, and the others keep their order.
        update(&ctx, &db, "books", "level", |p| p.options = Some(options(&["low"]))).unwrap();
        assert_eq!(column(&ctx, &db, "books", "level").options, options(&["low"]));
    }

    #[test]
    fn unknown_option_and_top_level_keys_survive_an_update_with_options() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        add_column(&ctx, &db, "books", "level", "enum", None).unwrap();
        update(&ctx, &db, "books", "level", |p| p.options = Some(options(&["low", "high"]))).unwrap();
        // A newer Cerbo wrote a colour on an option and a key at the top.
        let path = object_path(&ctx, &db).join(SCHEMA_FILE);
        let schema = fs::read_to_string(&path).unwrap().replace("value = \"low\"", "value = \"low\"\ncolour = \"red\"");
        fs::write(&path, format!("future = 137\n{schema}")).unwrap();
        // The UI sends the whole list again, without the colour.
        update(&ctx, &db, "books", "level", |p| p.options = Some(options(&["low", "high", "mid"]))).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("colour = \"red\"") && text.contains("future = 137"), "{text}");
        assert_eq!(column(&ctx, &db, "books", "level").options.len(), 3);
    }

    #[test]
    fn a_table_class_is_set_and_cleared() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        let set = |class: Option<&str>| edit(&ctx, &db, DatabaseEdit::SetTableClass { table: "books".into(), class: class.map(Into::into) });
        let read = set(Some("schema:Product")).unwrap().database;
        assert_eq!(read.tables[0].class.as_deref(), Some("schema:Product"));
        let schema = fs::read_to_string(object_path(&ctx, &db).join(SCHEMA_FILE)).unwrap();
        assert!(schema.contains("class = \"schema:Product\""), "{schema}");
        assert_eq!(set(Some("  ")).unwrap().database.tables[0].class, None);
        set(Some("<https://schema.org/Book>")).unwrap();
        assert_eq!(set(None).unwrap().database.tables[0].class, None);
        assert!(edit(&ctx, &db, DatabaseEdit::SetTableClass { table: "nope".into(), class: None }).is_err());
    }

    #[test]
    fn unknown_schema_attributes_survive_an_edit_of_another_column() {
        let (_tmp, ctx) = vault();
        let db = library(&ctx);
        let path = object_path(&ctx, &db).join(SCHEMA_FILE);
        let text = fs::read_to_string(&path).unwrap().replacen("name = \"pages\"", "name = \"pages\"\nfuture = \"kept\"", 1);
        fs::write(&path, text).unwrap();
        edit(&ctx, &db, DatabaseEdit::RenameColumn { table: "books".into(), column: "title".into(), name: "name".into() }).unwrap();
        update(&ctx, &db, "books", "pages", |p| p.unit = Some("p".into())).unwrap();
        let schema = fs::read_to_string(&path).unwrap();
        assert!(schema.contains("future = \"kept\""), "{schema}");
    }

    #[test]
    fn edits_with_the_new_attributes_read_from_json() {
        let e: DatabaseEdit = serde_json::from_str(
            r#"{"kind":"updateColumn","table":"t","column":"c","type":"enum","multiple":true,"unitIri":"x:y","options":[{"value":"a","iri":"hw:A"},{"value":"b"}]}"#,
        )
        .unwrap();
        let DatabaseEdit::UpdateColumn { column_type, multiple, unit_iri, options, unit, .. } = e else { panic!() };
        assert_eq!((column_type.as_deref(), multiple, unit_iri.as_deref(), unit), (Some("enum"), Some(true), Some("x:y"), None));
        assert_eq!(options.unwrap()[0].iri.as_deref(), Some("hw:A"));
        let e: DatabaseEdit = serde_json::from_str(r#"{"kind":"renameOption","table":"t","column":"c","option":"a","name":"b"}"#).unwrap();
        assert!(matches!(e, DatabaseEdit::RenameOption { .. }));
        let e: DatabaseEdit = serde_json::from_str(r#"{"kind":"setTableClass","table":"t","class":"schema:Product"}"#).unwrap();
        assert!(matches!(e, DatabaseEdit::SetTableClass { class: Some(_), .. }));
    }
}
