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

use crate::CerboContext;
use crate::database::{
    self, Column, Database, Table, COLUMN_TYPES, ID_COLUMN, ensure_ids, expected_value, new_row_id, page_link_uuid,
    table_path, value_fits, write_schema, write_table,
};
use crate::object::{object_path, ObjectType};

/// Name of the table and column of a new database.
pub const FIRST_TABLE: &str = "Table";
pub const FIRST_COLUMN: &str = "Name";
/// Longest table name.
const MAX_TABLE_NAME: usize = 100;

/// One edits at a time, so two edits never read the same file and both write.
static EDIT_LOCK: Mutex<()> = Mutex::new(());

/// One change to a database, as the desktop sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    SetColumnType {
        table: String,
        column: String,
        #[serde(rename = "type")]
        column_type: String,
        #[serde(rename = "ref", default)]
        references: Option<String>,
    },
    DeleteColumn { table: String, column: String },
    /// Cells by column name; columns not named are empty.
    AddRow { table: String, #[serde(default)] cells: BTreeMap<String, String> },
    /// Only the cells that changed, by column name.
    UpdateRow { table: String, id: String, cells: BTreeMap<String, String> },
    DeleteRow { table: String, id: String },
    /// Give a table without ids its ids (spec "Ids for a table without
    /// them"); sent before the first row edit of such a table.
    AssignIds { table: String },
}

/// The database after an edit, and the id of the row `AddRow` made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditResult {
    pub database: Database,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_id: Option<String>,
    /// The name of the table `AddTable` made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
}

/// Apply `edit` to database `uuid` and return the database as it is now.
pub fn database_edit(ctx: &CerboContext, uuid: &str, edit: DatabaseEdit) -> Result<EditResult, String> {
    let _guard = EDIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
            t.columns[c] = renamed;
            write_table(&dir, t)?;
            write_schema(&dir, &db.tables)?;
        }
        DatabaseEdit::SetColumnType { table, column, column_type, references } => {
            let i = table_index(&db, &table)?;
            let c = column_index(&db.tables[i], &column)?;
            let retyped = column_of(&db, &db.tables[i], Some(c), &column, &column_type, references)?;
            let misfits: Vec<&String> = db.tables[i]
                .rows
                .iter()
                .map(|row| &row[c])
                .filter(|v| check_value(ctx, &db, &retyped, v).is_err())
                .collect();
            if let Some(first) = misfits.first() {
                return Err(format!(
                    "column {column:?} keeps its type: {} cells do not fit {}, starting with {first:?}",
                    misfits.len(),
                    expected_value(&column_type)
                ));
            }
            let t = &mut db.tables[i];
            ensure_ids(t)?;
            t.columns[c] = retyped;
            write_table(&dir, t)?;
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
    if path.is_some() {
        crate::page::page_update_virtual_path(ctx, uuid.clone(), path)?;
    }
    Ok(uuid)
}

fn new_table(name: &str) -> Table {
    Table { name: name.to_string(), columns: vec![Column::plain(FIRST_COLUMN)], ids: Vec::new(), rows: Vec::new() }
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
    Ok(Column { name: name.to_string(), column_type: column_type.to_string(), references })
}

/// Whether `value` may be stored in `column`: its form (spec "Column types"),
/// and for `ref` and `page` that the row or the page exists.
fn check_value(ctx: &CerboContext, db: &Database, column: &Column, value: &str) -> Result<(), String> {
    let refused = || format!("{:?}: expected {}", column.name, expected_value(&column.column_type));
    if !value_fits(&column.column_type, value) || value.is_empty() {
        return if value.is_empty() { Ok(()) } else { Err(refused()) };
    }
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
        _ => {}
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
}
