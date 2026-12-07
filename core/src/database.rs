//! Databases: an object of type `Database` (`schema:Dataset`) holding tables
//! of rows as plain data, in a git-friendly layout:
//!
//! ```text
//! vault/<uuid>/
//!   meta.ttl          title and type, like every object
//!   schema.toml       the tables and their columns
//!   tables/<name>.csv one file per table, one row per line, header first
//! ```
//!
//! This module only reads a database, for the desktop viewer. `schema.toml`
//! is optional: a CSV file in `tables/` that the schema does not name is still
//! a table, with the columns of its header. A column of the CSV that the
//! schema does not name is shown after the schema's own columns, and a column
//! of the schema that the CSV lacks is empty.

use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::CerboContext;
use crate::object::{object_path, ObjectMeta, ObjectType};

/// File name of the schema inside a database's object directory.
pub const SCHEMA_FILE: &str = "schema.toml";
/// Folder of the table files inside a database's object directory.
pub const TABLES_DIR: &str = "tables";
/// Column type of a column that names none.
pub const DEFAULT_COLUMN_TYPE: &str = "string";

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SchemaFile {
    table: Vec<SchemaTable>,
}

#[derive(Debug, Deserialize)]
struct SchemaTable {
    name: String,
    #[serde(default)]
    column: Vec<Column>,
}

/// One column of a table, as `schema.toml` declares it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    /// `string`, `number`, `bool`, `date`, `ref` or `page`; shown as written.
    #[serde(rename = "type", default = "default_type")]
    pub column_type: String,
    /// The table a `ref` column points to.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub references: Option<String>,
}

fn default_type() -> String {
    DEFAULT_COLUMN_TYPE.to_string()
}

impl Column {
    fn plain(name: &str) -> Self {
        Column { name: name.to_string(), column_type: default_type(), references: None }
    }
}

/// One table with its rows, cells in the order of `columns`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<String>>,
}

/// A database as the viewer shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Database {
    pub uuid: String,
    pub title: String,
    pub tables: Vec<Table>,
}

/// Read database `uuid` of the vault: its title, tables, columns and rows.
pub fn database_read(ctx: &CerboContext, uuid: &str) -> Result<Database, String> {
    let uuid = Uuid::parse_str(uuid)
        .map_err(|_| format!("not a database id: {uuid}"))?
        .hyphenated()
        .to_string();
    let dir = object_path(ctx, &uuid);
    let meta = ObjectMeta::read_from_file(&dir.join("meta.ttl"))
        .map_err(|e| format!("database {uuid}: {e}"))?;
    if meta.object_type != ObjectType::Database {
        return Err(format!("{uuid} is a {}, not a database", meta.object_type.as_str()));
    }

    let schema: SchemaFile = match std::fs::read_to_string(dir.join(SCHEMA_FILE)) {
        Ok(text) => toml::from_str(&text).map_err(|e| format!("{SCHEMA_FILE}: {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SchemaFile::default(),
        Err(e) => return Err(format!("{SCHEMA_FILE}: {e}")),
    };

    let tables_dir = dir.join(TABLES_DIR);
    let mut tables = Vec::new();
    for declared in &schema.table {
        tables.push(read_table(&tables_dir, &declared.name, declared.column.clone())?);
    }
    for name in undeclared_tables(&tables_dir, &schema)? {
        tables.push(read_table(&tables_dir, &name, Vec::new())?);
    }
    Ok(Database { uuid, title: meta.title, tables })
}

/// Names of the CSV files in `tables/` that the schema does not declare, sorted.
fn undeclared_tables(tables_dir: &Path, schema: &SchemaFile) -> Result<Vec<String>, String> {
    let entries = match std::fs::read_dir(tables_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{TABLES_DIR}: {e}")),
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".csv").map(str::to_string))
        .filter(|name| !crate::fsio::is_temp_name(name) && !schema.table.iter().any(|t| &t.name == name))
        .collect();
    names.sort();
    Ok(names)
}

/// Read `tables/<name>.csv` into the schema's columns (plus any the header
/// adds). A table without a file has no rows.
fn read_table(tables_dir: &Path, name: &str, mut columns: Vec<Column>) -> Result<Table, String> {
    let path = tables_dir.join(format!("{name}.csv"));
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Table { name: name.to_string(), columns, rows: Vec::new() });
        }
        Err(e) => return Err(format!("{TABLES_DIR}/{name}.csv: {e}")),
    };
    let mut records = parse_csv(&text).into_iter();
    let header = records.next().unwrap_or_default();
    for field in &header {
        if !columns.iter().any(|c| &c.name == field) {
            columns.push(Column::plain(field));
        }
    }
    // Where each column's cell is in a CSV record, if the header has it.
    let positions: Vec<Option<usize>> =
        columns.iter().map(|c| header.iter().position(|h| h == &c.name)).collect();
    let rows = records
        .map(|record| {
            positions
                .iter()
                .map(|p| p.and_then(|i| record.get(i).cloned()).unwrap_or_default())
                .collect()
        })
        .collect();
    Ok(Table { name: name.to_string(), columns, rows })
}

/// Parse CSV (RFC 4180): comma-separated fields, `"` quotes a field, `""` is a
/// quote inside one, records end at `\n` or `\r\n`. A quoted field may span
/// lines. A leading byte-order mark and blank lines are skipped.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    // Whether the current record has any content yet (a blank line has none).
    let mut started = false;
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' => {
                quoted = true;
                started = true;
            }
            ',' => {
                record.push(std::mem::take(&mut field));
                started = true;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' => {
                if started || !field.is_empty() {
                    record.push(std::mem::take(&mut field));
                    records.push(std::mem::take(&mut record));
                }
                started = false;
            }
            _ => {
                field.push(c);
                started = true;
            }
        }
    }
    if started || !field.is_empty() {
        record.push(field);
        records.push(record);
    }
    records
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn vault() -> (TempDir, CerboContext) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v");
        crate::layout::make_test_vault(&root);
        let ctx = CerboContext { config_dir: root, cache_dir: tmp.path().join("cache") };
        (tmp, ctx)
    }

    fn database(ctx: &CerboContext, files: &[(&str, &str)]) -> String {
        let uuid = crate::object::object_create(ctx, None, ObjectType::Database, "Library".into()).unwrap();
        let dir = object_path(ctx, &uuid);
        for (path, content) in files {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        uuid
    }

    #[test]
    fn parses_quotes_commas_and_crlf() {
        let csv = "\u{feff}id,title\r\n1,\"Solaris, novel\"\r\n2,\"He said \"\"hi\"\"\"\r\n\r\n3,\"two\nlines\"";
        assert_eq!(
            parse_csv(csv),
            vec![
                vec!["id", "title"],
                vec!["1", "Solaris, novel"],
                vec!["2", "He said \"hi\""],
                vec!["3", "two\nlines"],
            ]
        );
    }

    #[test]
    fn keeps_empty_fields() {
        assert_eq!(parse_csv("a,,c\n,\n"), vec![vec!["a", "", "c"], vec!["", ""]]);
        assert_eq!(parse_csv("\"\"\n"), vec![vec![""]]);
    }

    #[test]
    fn creating_a_database_writes_no_page() {
        let (_tmp, ctx) = vault();
        let uuid = database(&ctx, &[]);
        assert!(!object_path(&ctx, &uuid).join("page.md").exists());
        assert!(crate::page::page_list(&ctx).unwrap().iter().all(|p| p.uuid != uuid));
    }

    #[test]
    fn reads_tables_in_schema_order_with_schema_columns() {
        let (_tmp, ctx) = vault();
        let schema = r#"
[[table]]
name = "books"
[[table.column]]
name = "id"
[[table.column]]
name = "title"
[[table.column]]
name = "author"
type = "ref"
ref = "authors"
[[table.column]]
name = "pages"
type = "number"

[[table]]
name = "authors"
[[table.column]]
name = "id"
[[table.column]]
name = "name"
"#;
        let uuid = database(
            &ctx,
            &[
                (SCHEMA_FILE, schema),
                // The CSV's column order differs, lacks `pages` and adds `isbn`.
                ("tables/books.csv", "title,id,isbn,author\nSolaris,b1,137,a1\n"),
                ("tables/authors.csv", "id,name\na1,Stanisław Lem\n"),
                ("tables/loans.csv", "book,who\nb1,Anna\n"),
            ],
        );

        let db = database_read(&ctx, &uuid.to_uppercase()).unwrap();
        assert_eq!((db.uuid.as_str(), db.title.as_str()), (uuid.as_str(), "Library"));
        let names: Vec<_> = db.tables.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["books", "authors", "loans"]);

        let books = &db.tables[0];
        let cols: Vec<_> = books.columns.iter().map(|c| (c.name.as_str(), c.column_type.as_str())).collect();
        assert_eq!(cols, [("id", "string"), ("title", "string"), ("author", "ref"), ("pages", "number"), ("isbn", "string")]);
        assert_eq!(books.columns[2].references.as_deref(), Some("authors"));
        assert_eq!(books.rows, vec![vec!["b1", "Solaris", "a1", "", "137"]]);

        assert_eq!(db.tables[2].rows, vec![vec!["b1", "Anna"]]);
    }

    #[test]
    fn a_declared_table_without_a_file_is_empty() {
        let (_tmp, ctx) = vault();
        let uuid = database(&ctx, &[(SCHEMA_FILE, "[[table]]\nname = \"todo\"\n[[table.column]]\nname = \"task\"\n")]);
        let db = database_read(&ctx, &uuid).unwrap();
        assert_eq!(db.tables, vec![Table { name: "todo".into(), columns: vec![Column::plain("task")], rows: vec![] }]);
    }

    #[test]
    fn a_page_is_not_a_database() {
        let (_tmp, ctx) = vault();
        let page = crate::page::page_create(&ctx, "Notes".into()).unwrap();
        let err = database_read(&ctx, &page).unwrap_err();
        assert!(err.contains("not a database"), "{err}");
        assert!(database_read(&ctx, "nope").unwrap_err().contains("not a database id"));
    }

    #[test]
    fn a_bad_schema_is_an_error() {
        let (_tmp, ctx) = vault();
        let uuid = database(&ctx, &[(SCHEMA_FILE, "[[table]]\n")]);
        assert!(database_read(&ctx, &uuid).unwrap_err().starts_with(SCHEMA_FILE));
    }
}
