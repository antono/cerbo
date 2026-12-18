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
//! `schema.toml` is optional: a CSV file in `tables/` that the schema does not
//! name is still a table, with the columns of its header. A column of the CSV
//! that the schema does not name is shown after the schema's own columns, and
//! a column of the schema that the CSV lacks is empty.
//!
//! A column named `id` holds the row ids (spec `database-editing`, "Row ids"):
//! it is read into [`Table::ids`], never into the columns. Every write
//! ([`write_table`]) produces one canonical form, rows sorted by id and one
//! row per line, so edits from two devices merge line by line in git sync.
//! Changes go through [`crate::database_edit`].

use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::CerboContext;
use crate::object::{object_path, ObjectMeta, ObjectType};
use crate::prefix_map::PrefixMap;

/// File name of the schema inside a database's object directory.
pub const SCHEMA_FILE: &str = "schema.toml";
/// Folder of the table files inside a database's object directory.
pub const TABLES_DIR: &str = "tables";
/// Column type of a column that names none.
pub const DEFAULT_COLUMN_TYPE: &str = "string";

/// Name of the column that holds the row ids.
pub const ID_COLUMN: &str = "id";

/// The column types a database knows.
pub const COLUMN_TYPES: [&str; 12] = [
    "string", "number", "bool", "date", "datetime", "duration", "url", "email", "enum", "ref", "page", "file",
];

/// The column types whose cell may hold several values (`multiple = true`).
pub const MULTIPLE_TYPES: [&str; 4] = ["enum", "ref", "page", "file"];

/// The column types whose values have a `class` (spec `database-semantics`).
pub const CLASS_TYPES: [&str; 4] = ["enum", "ref", "page", "file"];

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct SchemaFile {
    /// Top-level keys this version does not know, kept for the next write (design D5).
    #[serde(flatten, skip_serializing_if = "toml::Table::is_empty")]
    extra: toml::Table,
    table: Vec<SchemaTable>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct SchemaTable {
    name: String,
    /// What each row is, as a prefixed name or `<IRI>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    class: Option<String>,
    #[serde(default)]
    column: Vec<Column>,
    /// Attributes this version does not know, kept for the next write (design D5).
    #[serde(flatten, default, skip_serializing_if = "toml::Table::is_empty")]
    extra: toml::Table,
}

/// One column of a table, as `schema.toml` declares it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    /// One of [`COLUMN_TYPES`]; shown as written.
    #[serde(rename = "type", default = "default_type")]
    pub column_type: String,
    /// The table a `ref` column points to.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub references: Option<String>,
    /// A cell holds several values, one per line (`enum`, `ref`, `page`, `file`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub multiple: bool,
    /// The symbol shown after a `number` value; not part of the value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// The unit's IRI in the graph, as a prefixed name or `<IRI>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_iri: Option<String>,
    /// What the column means, as a prefixed name or `<IRI>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub property: Option<String>,
    /// What the column's values are, as a prefixed name or `<IRI>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// The choices of an `enum` column, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<EnumOption>,
    /// Attributes this version does not know, kept for the next write (design D5).
    #[serde(flatten, default, skip_serializing_if = "toml::Table::is_empty")]
    pub extra: toml::Table,
}

/// One option of an `enum` column.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EnumOption {
    pub value: String,
    /// The individual the option stands for, as a prefixed name or `<IRI>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iri: Option<String>,
    /// Attributes this version does not know, such as a colour (design D5).
    #[serde(flatten, default, skip_serializing_if = "toml::Table::is_empty")]
    pub extra: toml::Table,
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn default_type() -> String {
    DEFAULT_COLUMN_TYPE.to_string()
}

impl Column {
    pub(crate) fn plain(name: &str) -> Self {
        Column {
            name: name.to_string(),
            column_type: default_type(),
            references: None,
            multiple: false,
            unit: None,
            unit_iri: None,
            property: None,
            class: None,
            options: Vec::new(),
            extra: toml::Table::new(),
        }
    }

    /// Whether `value` may be stored in this column as far as the column alone
    /// can tell (spec "Column types", "Multiple values"): the form of each
    /// value, an `enum` value among the options, and in a `multiple` column
    /// every line valid and none repeated. That a row or an object exists is
    /// checked by the edit.
    pub fn fits(&self, value: &str) -> bool {
        if value.is_empty() {
            return true;
        }
        if !self.multiple {
            return self.value_fits_one(value);
        }
        let mut seen = std::collections::HashSet::new();
        value.split('\n').all(|v| !v.is_empty() && self.value_fits_one(v) && seen.insert(v))
    }

    fn value_fits_one(&self, value: &str) -> bool {
        match self.column_type.as_str() {
            "enum" => self.options.iter().any(|o| o.value == value),
            t => value_fits(t, value),
        }
    }

    /// The values of a cell: one in a plain column, the lines of a `multiple`
    /// one; none when it is empty.
    pub fn values<'a>(&self, cell: &'a str) -> Vec<&'a str> {
        if cell.is_empty() {
            Vec::new()
        } else if self.multiple {
            cell.split('\n').collect()
        } else {
            vec![cell]
        }
    }
}

/// One table with its rows, cells in the order of `columns`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Table {
    pub name: String,
    /// What each row is, as a prefixed name or `<IRI>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// Attributes of the table this version does not know, kept on write.
    #[serde(skip)]
    pub extra: toml::Table,
    /// The visible columns: never the `id` column.
    pub columns: Vec<Column>,
    /// The id of each row, in the order of `rows`; empty strings when the
    /// file has no `id` column yet.
    pub ids: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// A database as the viewer shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Database {
    pub uuid: String,
    pub title: String,
    pub tables: Vec<Table>,
    /// Semantic names that do not resolve (spec `database-semantics`,
    /// "Unresolvable semantic names"); reading never fails because of them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl Table {
    pub(crate) fn new(name: &str, columns: Vec<Column>) -> Self {
        Table {
            name: name.to_string(),
            class: None,
            extra: toml::Table::new(),
            columns,
            ids: Vec::new(),
            rows: Vec::new(),
        }
    }
}

/// Resolve a semantic name, a prefixed name (`hw:GPU`, the vault's prefix map
/// and the well-known prefixes) or a full IRI in angle brackets. The error says
/// why it does not resolve, naming the unknown prefix (spec `database-semantics`).
pub fn resolve_semantic_name(prefixes: &PrefixMap, name: &str) -> Result<String, String> {
    let name = name.trim();
    if let Some(iri) = name.strip_prefix('<').and_then(|n| n.strip_suffix('>')) {
        return oxrdf::NamedNode::new(iri)
            .map(|n| n.into_string())
            .map_err(|e| format!("{name:?} is not an IRI: {e}"));
    }
    match name.split_once(':') {
        Some(("", _)) => Err(format!("{name:?} has no prefix")),
        Some((prefix, local)) => prefixes
            .resolve(prefix, local)
            .ok_or_else(|| format!("unknown prefix {prefix:?} in {name:?}")),
        None => Err(format!("{name:?} is neither a prefixed name nor an <IRI>")),
    }
}

/// The semantic names of `tables` that do not resolve, one message each.
fn semantic_warnings(prefixes: &PrefixMap, tables: &[Table]) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut check = |place: String, name: &Option<String>| {
        if let Some(Err(e)) = name.as_ref().map(|n| resolve_semantic_name(prefixes, n)) {
            warnings.push(format!("{place}: {e}"));
        }
    };
    for t in tables {
        check(format!("table {:?} class", t.name), &t.class);
        for c in &t.columns {
            let at = |what: &str| format!("table {:?} column {:?} {what}", t.name, c.name);
            check(at("property"), &c.property);
            check(at("class"), &c.class);
            check(at("unit_iri"), &c.unit_iri);
            for o in &c.options {
                check(at(&format!("option {:?} iri", o.value)), &o.iri);
            }
        }
    }
    warnings
}

/// Read database `uuid` of the vault: its title, tables, columns and rows.
pub fn database_read(ctx: &CerboContext, uuid: &str) -> Result<Database, String> {
    let uuid = Uuid::parse_str(uuid)
        .map_err(|_| format!("not a database id: {uuid}"))?
        .hyphenated()
        .to_string();
    let prefixes = PrefixMap::load(&ctx.config_dir).unwrap_or_default();
    database_read_at(&object_path(ctx, &uuid), &uuid, &prefixes)
}

/// Read the database `uuid` that lives in object directory `dir`, resolving
/// its semantic names with `prefixes`. The semantic index reads databases
/// this way, without a context.
pub fn database_read_at(dir: &Path, uuid: &str, prefixes: &PrefixMap) -> Result<Database, String> {
    let meta = ObjectMeta::read_from_file(&dir.join("meta.ttl"))
        .map_err(|e| format!("database {uuid}: {e}"))?;
    if meta.object_type != ObjectType::Database {
        return Err(format!("{uuid} is a {}, not a database", meta.object_type.as_str()));
    }

    let schema = read_schema(dir)?;
    let tables_dir = dir.join(TABLES_DIR);
    let mut tables = Vec::new();
    for declared in &schema.table {
        tables.push(read_table(&tables_dir, &declared.name, Some(declared))?);
    }
    for name in undeclared_tables(&tables_dir, &schema)? {
        tables.push(read_table(&tables_dir, &name, None)?);
    }
    let warnings = semantic_warnings(prefixes, &tables);
    Ok(Database { uuid: uuid.to_string(), title: meta.title, tables, warnings })
}

fn read_schema(dir: &Path) -> Result<SchemaFile, String> {
    match std::fs::read_to_string(dir.join(SCHEMA_FILE)) {
        Ok(text) => toml::from_str(&text).map_err(|e| format!("{SCHEMA_FILE}: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(SchemaFile::default()),
        Err(e) => Err(format!("{SCHEMA_FILE}: {e}")),
    }
}

/// The path of table `name`'s file in database directory `dir`.
pub fn table_path(dir: &Path, name: &str) -> std::path::PathBuf {
    dir.join(TABLES_DIR).join(format!("{name}.csv"))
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
fn read_table(tables_dir: &Path, name: &str, declared: Option<&SchemaTable>) -> Result<Table, String> {
    let mut columns = declared.map(|d| d.column.clone()).unwrap_or_default();
    columns.retain(|c| c.name != ID_COLUMN);
    let class = declared.and_then(|d| d.class.clone());
    let extra = declared.map(|d| d.extra.clone()).unwrap_or_default();
    let path = tables_dir.join(format!("{name}.csv"));
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Table { class, extra, ..Table::new(name, columns) });
        }
        Err(e) => return Err(format!("{TABLES_DIR}/{name}.csv: {e}")),
    };
    let mut records = parse_csv(&text).into_iter();
    let header = records.next().unwrap_or_default();
    for field in &header {
        if field != ID_COLUMN && !columns.iter().any(|c| &c.name == field) {
            columns.push(Column::plain(field));
        }
    }
    // Where each column's cell is in a CSV record, if the header has it.
    let positions: Vec<Option<usize>> =
        columns.iter().map(|c| header.iter().position(|h| h == &c.name)).collect();
    let id_position = header.iter().position(|h| h == ID_COLUMN);
    let cell = |record: &[String], p: Option<usize>| p.and_then(|i| record.get(i)).map(|c| unescape_cell(c)).unwrap_or_default();
    let (mut ids, mut rows) = (Vec::new(), Vec::new());
    for record in records {
        ids.push(cell(&record, id_position));
        rows.push(positions.iter().map(|p| cell(&record, *p)).collect());
    }
    Ok(Table { class, extra, ids, rows, ..Table::new(name, columns) })
}

// ── Writing (spec `database-editing`, "Canonical file form") ─────────────────

/// A cell as the file stores it: a backslash as `\\`, a line break as
/// `\n` and a carriage return as `\r`, so every row stays on one line.
pub fn escape_cell(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

/// The value of a stored cell: undoes [`escape_cell`]. A backslash before
/// any other character is kept as it is.
pub fn unescape_cell(stored: &str) -> String {
    let mut out = String::with_capacity(stored.len());
    let mut chars = stored.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            _ => {
                out.push('\\');
                continue;
            }
        }
        chars.next();
    }
    out
}

/// One field of a CSV record: quoted only when it holds a comma or a quote,
/// or starts or ends with white space.
fn csv_field(stored: &str) -> String {
    let needs_quotes = stored.contains([',', '"'])
        || stored.starts_with(char::is_whitespace)
        || stored.ends_with(char::is_whitespace);
    if needs_quotes { format!("\"{}\"", stored.replace('"', "\"\"")) } else { stored.to_string() }
}

/// The canonical text of `table`: header `id` and the columns, then the rows
/// sorted by id, each on one line ending in `\n`. Every row must have an id.
pub fn table_csv(table: &Table) -> String {
    let mut order: Vec<usize> = (0..table.rows.len()).collect();
    order.sort_by(|a, b| table.ids[*a].cmp(&table.ids[*b]));
    let line = |fields: Vec<String>| fields.join(",") + "\n";
    let mut out = line(
        std::iter::once(ID_COLUMN.to_string())
            .chain(table.columns.iter().map(|c| csv_field(&escape_cell(&c.name))))
            .collect(),
    );
    for i in order {
        out.push_str(&line(
            std::iter::once(csv_field(&escape_cell(&table.ids[i])))
                .chain(table.rows[i].iter().map(|v| csv_field(&escape_cell(v))))
                .collect(),
        ));
    }
    out
}

/// Write `table` to its file in database directory `dir`, atomically.
pub fn write_table(dir: &Path, table: &Table) -> Result<(), String> {
    let path = table_path(dir, &table.name);
    std::fs::create_dir_all(dir.join(TABLES_DIR)).map_err(|e| format!("{TABLES_DIR}: {e}"))?;
    crate::fsio::write_atomic_str(&path, &table_csv(table)).map_err(|e| format!("{TABLES_DIR}/{}.csv: {e}", table.name))
}

/// Write `schema.toml` of database directory `dir` declaring every table of
/// `tables` with all its columns, `id` first, atomically.
pub fn write_schema(dir: &Path, tables: &[Table]) -> Result<(), String> {
    let schema = SchemaFile {
        extra: read_schema(dir).map(|s| s.extra).unwrap_or_default(),
        table: tables
            .iter()
            .map(|t| SchemaTable {
                name: t.name.clone(),
                class: t.class.clone(),
                extra: t.extra.clone(),
                column: std::iter::once(Column::plain(ID_COLUMN)).chain(t.columns.iter().cloned()).collect(),
            })
            .collect(),
    };
    let text = toml::to_string(&schema).map_err(|e| format!("{SCHEMA_FILE}: {e}"))?;
    crate::fsio::write_atomic_str(&dir.join(SCHEMA_FILE), &text).map_err(|e| format!("{SCHEMA_FILE}: {e}"))
}

// ── Row ids (spec `database-editing`, "Row ids") ─────────────────────────────

/// A new row id: a UUIDv7, so ids sort in the order rows were made.
pub fn new_row_id() -> String {
    Uuid::now_v7().hyphenated().to_string()
}

/// Give `table` row ids if it has none, keeping the rows in their order.
/// Ids the file already has are kept when every row has one and none repeats;
/// otherwise the table cannot be edited and the error names the problem.
pub fn ensure_ids(table: &mut Table) -> Result<(), String> {
    if table.ids.iter().all(String::is_empty) {
        table.ids = table.rows.iter().map(|_| new_row_id()).collect();
        return Ok(());
    }
    let empty = table.ids.iter().filter(|id| id.is_empty()).count();
    if empty > 0 {
        return Err(format!("table {:?} cannot be edited: {empty} rows have an empty id", table.name));
    }
    let mut seen = std::collections::HashSet::new();
    let mut repeated: Vec<&str> = table.ids.iter().filter(|id| !seen.insert(id.as_str())).map(String::as_str).collect();
    repeated.dedup();
    if !repeated.is_empty() {
        return Err(format!("table {:?} cannot be edited: repeated id {}", table.name, repeated.join(", ")));
    }
    Ok(())
}

// ── Column types (spec `database-editing`, "Column types") ───────────────────

/// Whether `value` has the form `column_type` asks for. An empty value fits
/// every type. A `ref` value is any id here, an `enum` value any text (the
/// options are the column's: see [`Column::fits`]), and a `page` or `file`
/// value any `cerbo:///<uuid>` link: that the row, the page or the attachment
/// exists is checked by the edit, which can see the database and the vault.
pub fn value_fits(column_type: &str, value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    match column_type {
        "number" => number_regex().is_match(value),
        "bool" => matches!(value, "true" | "false"),
        "date" => {
            value.len() == 10
                && value.as_bytes()[4] == b'-'
                && value.as_bytes()[7] == b'-'
                && chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
        }
        "datetime" => datetime_fits(value),
        "duration" => duration_fits(value),
        "url" => url_regex().is_match(value),
        "email" => email_fits(value),
        "page" | "file" => page_link_uuid(value).is_some(),
        _ => true,
    }
}

/// `YYYY-MM-DDTHH:MM[:SS[.f+]]` with an optional `Z` or `±HH:MM`, a real date
/// and a real time (design D4).
fn datetime_fits(value: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(
            r"^([0-9]{4}-[0-9]{2}-[0-9]{2})T([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.[0-9]+)?)?(?:Z|[+-]([0-9]{2}):([0-9]{2}))?$",
        )
        .unwrap()
    });
    let Some(m) = re.captures(value) else { return false };
    let num = |i: usize| m.get(i).map_or(0, |g| g.as_str().parse::<u32>().unwrap_or(99));
    chrono::NaiveDate::parse_from_str(&m[1], "%Y-%m-%d").is_ok()
        && num(2) < 24
        && num(3) < 60
        && num(4) < 60
        && num(5) < 24
        && num(6) < 60
}

/// ISO 8601 `P[nY][nM][nW][nD][T[nH][nM][n[.f]S]]` with at least one part.
fn duration_fits(value: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(
            r"^P(?:[0-9]+Y)?(?:[0-9]+M)?(?:[0-9]+W)?(?:[0-9]+D)?(?:T(?:[0-9]+H)?(?:[0-9]+M)?(?:[0-9]+(?:\.[0-9]+)?S)?)?$",
        )
        .unwrap()
    });
    re.is_match(value) && value != "P" && !value.ends_with('T')
}

/// An absolute URL: a scheme, `:`, then something, no whitespace.
fn url_regex() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"^[A-Za-z][A-Za-z0-9+.-]*:[^\s]+$").unwrap())
}

/// One `@`, a local part, a domain with a dot, no whitespace.
fn email_fits(value: &str) -> bool {
    match value.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty() && !domain.contains('@') && domain.contains('.') && !value.chars().any(char::is_whitespace)
        }
        None => false,
    }
}

/// What a value of `column_type` must look like, for messages.
pub fn expected_value(column_type: &str) -> &'static str {
    match column_type {
        "number" => "a number, such as 137 or -1.5e3",
        "bool" => "true or false",
        "date" => "a date as YYYY-MM-DD",
        "datetime" => "a date and time such as 2026-12-18T09:30 or 2026-12-18T09:30:00+01:00",
        "duration" => "an ISO 8601 duration such as PT2H30M or P1Y2M10D",
        "url" => "an absolute URL such as https://example.org",
        "email" => "an email address such as name@example.org",
        "enum" => "one of the column's options",
        "ref" => "a row of the referenced table",
        "page" => "a page of the vault",
        "file" => "an attachment of the vault",
        _ => "any text",
    }
}

fn number_regex() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$").unwrap())
}

/// The page id of a `cerbo:///<uuid>` link, lowercase, or `None`.
pub fn page_link_uuid(value: &str) -> Option<String> {
    let id = value.strip_prefix("cerbo:///")?;
    Uuid::parse_str(id).ok().filter(|_| id.len() == 36).map(|u| u.hyphenated().to_string())
}

// ── Merging (spec `database-editing`, "Tables merge by row in sync") ────────

/// A table file as the merge sees it: column names and the stored cells of
/// each row by id, as they are in the file (escaped, not quoted).
struct StoredTable {
    columns: Vec<String>,
    rows: std::collections::BTreeMap<String, std::collections::HashMap<String, String>>,
}

fn stored_table(text: &str) -> Option<StoredTable> {
    let mut records = parse_csv(text).into_iter();
    let header = records.next()?;
    let id = header.iter().position(|h| h == ID_COLUMN)?;
    let columns: Vec<String> = header.iter().filter(|h| *h != ID_COLUMN).cloned().collect();
    let mut rows = std::collections::BTreeMap::new();
    for record in records {
        let key = record.get(id)?.clone();
        let cells = header
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != id)
            .map(|(i, h)| (h.clone(), record.get(i).cloned().unwrap_or_default()))
            .collect();
        if key.is_empty() || rows.insert(key, cells).is_some() {
            return None;
        }
    }
    Some(StoredTable { columns, rows })
}

/// Three-way choice between `ours` and `theirs` over `base`: the side that
/// changed, the shared value, or `None` when both changed differently.
fn pick<T: PartialEq + Clone>(base: Option<&T>, ours: Option<&T>, theirs: Option<&T>) -> Option<Option<T>> {
    if ours == theirs {
        Some(ours.cloned())
    } else if base == ours {
        Some(theirs.cloned())
    } else if base == theirs {
        Some(ours.cloned())
    } else {
        None
    }
}

/// Merge three versions of a table file row by row (by id) and cell by cell,
/// columns by name. `None` when they cannot be merged cleanly: a cell changed
/// differently on both sides, a row deleted on one side and changed on the
/// other, a table without ids or with repeated ids. The result is in the
/// canonical form.
pub fn merge_table_csv(base: Option<&str>, ours: &str, theirs: &str) -> Option<String> {
    let empty = StoredTable { columns: Vec::new(), rows: Default::default() };
    let base = match base {
        Some(text) => stored_table(text)?,
        None => empty,
    };
    let (ours, theirs) = (stored_table(ours)?, stored_table(theirs)?);

    // Columns: ours' order, then the ones only theirs has.
    let mut columns = Vec::new();
    for name in ours.columns.iter().chain(theirs.columns.iter()) {
        if columns.contains(name) {
            continue;
        }
        let has = |t: &StoredTable| t.columns.contains(name);
        let keep = pick(Some(&has(&base)), Some(&has(&ours)), Some(&has(&theirs)))?;
        if keep == Some(true) {
            columns.push(name.clone());
        }
    }

    let ids: std::collections::BTreeSet<&String> =
        base.rows.keys().chain(ours.rows.keys()).chain(theirs.rows.keys()).collect();
    let mut out = format!("{}\n", std::iter::once(ID_COLUMN.to_string()).chain(columns.iter().map(|c| csv_field(c))).collect::<Vec<_>>().join(","));
    for id in ids {
        let (b, o, t) = (base.rows.get(id), ours.rows.get(id), theirs.rows.get(id));
        // A row present on a side that left it unchanged follows the other side.
        let row = match (o, t) {
            (Some(o), Some(t)) => {
                let cell = |r: &std::collections::HashMap<String, String>, c: &String| r.get(c).cloned().unwrap_or_default();
                let mut cells = Vec::new();
                for c in &columns {
                    let bc = b.map(|b| cell(b, c));
                    cells.push(pick(bc.as_ref(), Some(&cell(o, c)), Some(&cell(t, c)))?.unwrap_or_default());
                }
                Some(cells)
            }
            (Some(_), None) | (None, Some(_)) => {
                let present = o.or(t).unwrap();
                match b {
                    // Deleted on one side: only if the other side left it as it was.
                    Some(b) if b == present => None,
                    Some(_) => return None,
                    None => Some(columns.iter().map(|c| present.get(c).cloned().unwrap_or_default()).collect()),
                }
            }
            (None, None) => None,
        };
        if let Some(cells) = row {
            out.push_str(&std::iter::once(csv_field(id)).chain(cells.iter().map(|c| csv_field(c))).collect::<Vec<_>>().join(","));
            out.push('\n');
        }
    }
    Some(out)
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
        assert_eq!(cols, [("title", "string"), ("author", "ref"), ("pages", "number"), ("isbn", "string")]);
        assert_eq!(books.columns[1].references.as_deref(), Some("authors"));
        assert_eq!(books.ids, ["b1"]);
        assert_eq!(books.rows, vec![vec!["Solaris", "a1", "", "137"]]);

        // A table without an `id` column has empty ids.
        assert_eq!(db.tables[2].ids, [""]);
        assert_eq!(db.tables[2].rows, vec![vec!["b1", "Anna"]]);
    }

    #[test]
    fn a_declared_table_without_a_file_is_empty() {
        let (_tmp, ctx) = vault();
        let uuid = database(&ctx, &[(SCHEMA_FILE, "[[table]]\nname = \"todo\"\n[[table.column]]\nname = \"task\"\n")]);
        let db = database_read(&ctx, &uuid).unwrap();
        assert_eq!(
            db.tables,
            vec![Table::new("todo", vec![Column::plain("task")])]
        );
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

    fn table(ids: &[&str], rows: &[&[&str]]) -> Table {
        let pages = Column { column_type: "number".into(), ..Column::plain("pages") };
        Table {
            ids: ids.iter().map(|s| s.to_string()).collect(),
            rows: rows.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect(),
            ..Table::new("books", vec![Column::plain("title"), pages])
        }
    }

    #[test]
    fn escapes_line_breaks_and_backslashes_and_reads_them_back() {
        for value in ["first\nsecond", "a\\b", "C:\\new", "\r\n", "\\n literally", "plain"] {
            let stored = escape_cell(value);
            assert!(!stored.contains('\n') && !stored.contains('\r'), "{stored:?}");
            assert_eq!(unescape_cell(&stored), value, "{stored:?}");
        }
        // A backslash before another character is kept.
        assert_eq!(unescape_cell("a\\tb"), "a\\tb");
    }

    #[test]
    fn writes_the_canonical_form() {
        let t = table(
            &["b", "a", "c"],
            &[&["Dune", "412"], &["Solaris, a novel", "137"], &["two\nlines", " x"]],
        );
        assert_eq!(
            table_csv(&t),
            "id,title,pages\na,\"Solaris, a novel\",137\nb,Dune,412\nc,two\\nlines,\" x\"\n"
        );
        let back = parse_csv(&table_csv(&t));
        assert_eq!(unescape_cell(&back[3][1]), "two\nlines");
    }

    #[test]
    fn writes_and_reads_a_table_and_its_schema() {
        let (_tmp, ctx) = vault();
        let uuid = database(&ctx, &[]);
        let dir = object_path(&ctx, &uuid);
        let t = table(&["019b0000-0000-7000-8000-000000000001"], &[&["Quote \"x\"\nnext", "137"]]);
        write_table(&dir, &t).unwrap();
        write_schema(&dir, std::slice::from_ref(&t)).unwrap();

        let schema = fs::read_to_string(dir.join(SCHEMA_FILE)).unwrap();
        assert!(schema.contains("name = \"id\""), "{schema}");
        let db = database_read(&ctx, &uuid).unwrap();
        assert_eq!(db.tables, vec![t]);
    }

    fn csv(rows: &[(&str, &str, &str)]) -> String {
        let t = Table {
            ids: rows.iter().map(|r| r.0.to_string()).collect(),
            rows: rows.iter().map(|r| vec![r.1.to_string(), r.2.to_string()]).collect(),
            ..Table::new("books", vec![Column::plain("title"), Column::plain("pages")])
        };
        table_csv(&t)
    }

    #[test]
    fn rows_added_on_two_devices_merge() {
        let base = csv(&[("01", "Solaris", "137")]);
        let ours = csv(&[("01", "Solaris", "137"), ("02", "Dune", "412")]);
        let theirs = csv(&[("01", "Solaris", "137"), ("03", "Eden", "")]);
        assert_eq!(
            merge_table_csv(Some(&base), &ours, &theirs).unwrap(),
            csv(&[("01", "Solaris", "137"), ("02", "Dune", "412"), ("03", "Eden", "")])
        );
    }

    #[test]
    fn different_cells_of_one_row_merge_and_the_same_cell_does_not() {
        let base = csv(&[("01", "Solaris", "137")]);
        let ours = csv(&[("01", "Solaris", "138")]);
        let theirs = csv(&[("01", "Solaris, a novel", "137")]);
        assert_eq!(merge_table_csv(Some(&base), &ours, &theirs).unwrap(), csv(&[("01", "Solaris, a novel", "138")]));

        let theirs = csv(&[("01", "Solaris", "200")]);
        assert_eq!(merge_table_csv(Some(&base), &ours, &theirs), None);
        // The same change on both sides is no conflict.
        assert_eq!(merge_table_csv(Some(&base), &ours, &ours).unwrap(), ours);
    }

    #[test]
    fn a_deleted_row_merges_unless_the_other_side_changed_it() {
        let base = csv(&[("01", "Solaris", "137"), ("02", "Dune", "412")]);
        let ours = csv(&[("01", "Solaris", "137")]);
        let theirs = csv(&[("01", "Solaris", "138"), ("02", "Dune", "412")]);
        assert_eq!(merge_table_csv(Some(&base), &ours, &theirs).unwrap(), csv(&[("01", "Solaris", "138")]));

        let theirs = csv(&[("01", "Solaris", "137"), ("02", "Dune", "413")]);
        assert_eq!(merge_table_csv(Some(&base), &ours, &theirs), None);
    }

    #[test]
    fn columns_merge_by_name() {
        let base = "id,title\n01,Solaris\n";
        let ours = "id,title,pages\n01,Solaris,137\n";
        let theirs = "id,title,year\n01,Solaris,1961\n02,Eden,\n";
        assert_eq!(
            merge_table_csv(Some(base), ours, theirs).unwrap(),
            "id,title,pages,year\n01,Solaris,137,1961\n02,Eden,,\n"
        );
        // A column removed on one side and unchanged on the other is removed.
        let ours = "id\n01\n";
        assert_eq!(merge_table_csv(Some(base), ours, base).unwrap(), "id\n01\n");
    }

    #[test]
    fn a_table_without_ids_is_not_merged() {
        assert_eq!(merge_table_csv(Some("title\nA\n"), "title\nB\n", "title\nC\n"), None);
        // Both sides adding the same file merge when their rows differ.
        assert_eq!(
            merge_table_csv(None, &csv(&[("01", "A", "")]), &csv(&[("02", "B", "")])).unwrap(),
            csv(&[("01", "A", ""), ("02", "B", "")])
        );
    }

    #[test]
    fn values_fit_their_types_as_the_shared_fixture_says() {
        #[derive(Deserialize)]
        struct Case {
            #[serde(rename = "type")]
            column_type: String,
            value: String,
            fits: bool,
            #[serde(default)]
            multiple: bool,
            #[serde(default)]
            options: Vec<String>,
        }
        let cases: Vec<Case> = serde_json::from_str(include_str!("../tests/fixtures/database-values.json")).unwrap();
        assert!(cases.len() > 60);
        for case in cases {
            let column = Column {
                column_type: case.column_type.clone(),
                multiple: case.multiple,
                options: case.options.iter().map(|o| EnumOption { value: o.clone(), iri: None, ..Default::default() }).collect(),
                ..Column::plain("c")
            };
            assert_eq!(column.fits(&case.value), case.fits, "{} {:?}", case.column_type, case.value);
        }
    }

    #[test]
    fn a_table_without_ids_gets_new_ones_in_its_order() {
        let mut t = table(&["", "", ""], &[&["c", ""], &["a", ""], &["b", ""]]);
        ensure_ids(&mut t).unwrap();
        assert!(t.ids.iter().all(|id| Uuid::parse_str(id).unwrap().get_version_num() == 7));
        assert!(t.ids.windows(2).all(|w| w[0] < w[1]), "{:?}", t.ids);
        let titles: Vec<_> = parse_csv(&table_csv(&t)).into_iter().skip(1).map(|r| r[1].clone()).collect();
        assert_eq!(titles, ["c", "a", "b"]);
    }

    #[test]
    fn unique_hand_written_ids_are_kept() {
        let mut t = table(&["b2", "b1"], &[&["x", ""], &["y", ""]]);
        ensure_ids(&mut t).unwrap();
        assert_eq!(t.ids, ["b2", "b1"]);
    }

    #[test]
    fn repeated_or_empty_ids_refuse_the_edit() {
        let mut t = table(&["7", "7", "8"], &[&["x", ""], &["y", ""], &["z", ""]]);
        let err = ensure_ids(&mut t).unwrap_err();
        assert!(err.contains("\"books\"") && err.contains("repeated id 7"), "{err}");
        let mut t = table(&["7", ""], &[&["x", ""], &["y", ""]]);
        assert!(ensure_ids(&mut t).unwrap_err().contains("empty id"));
    }

    const ANNOTATED: &str = r#"
[[table]]
name = "Hardware"
class = "schema:Product"
colour = "grey"

[[table.column]]
name = "GPU"
type = "enum"
property = "hw:gpu"
class = "hw:GPU"
multiple = true
future = { a = 1 }
options = [{ value = "RTX 4090", iri = "hw:RTX4090" }, { value = "RX 7900 XTX" }]

[[table.column]]
name = "VRAM"
type = "number"
unit = "GiB"
unit_iri = "<http://qudt.org/vocab/unit/GigaBYTE>"
"#;

    #[test]
    fn an_annotated_schema_reads_with_class_column_and_options() {
        let (_tmp, ctx) = vault();
        let uuid = database(&ctx, &[(SCHEMA_FILE, ANNOTATED)]);
        let db = database_read(&ctx, &uuid).unwrap();
        let t = &db.tables[0];
        assert_eq!(t.class.as_deref(), Some("schema:Product"));
        let gpu = &t.columns[0];
        assert_eq!(gpu.column_type, "enum");
        assert!(gpu.multiple);
        assert_eq!(gpu.property.as_deref(), Some("hw:gpu"));
        assert_eq!(gpu.class.as_deref(), Some("hw:GPU"));
        assert_eq!(
            gpu.options,
            vec![
                EnumOption { value: "RTX 4090".into(), iri: Some("hw:RTX4090".into()), ..Default::default() },
                EnumOption { value: "RX 7900 XTX".into(), iri: None, ..Default::default() }
            ]
        );
        let vram = &t.columns[1];
        assert_eq!((vram.unit.as_deref(), vram.unit_iri.as_deref()), (Some("GiB"), Some("<http://qudt.org/vocab/unit/GigaBYTE>")));
    }

    #[test]
    fn an_old_schema_reads_unchanged_and_writes_no_new_keys() {
        let (_tmp, ctx) = vault();
        let uuid = database(&ctx, &[(SCHEMA_FILE, "[[table]]\nname = \"t\"\n[[table.column]]\nname = \"a\"\ntype = \"date\"\n")]);
        let db = database_read(&ctx, &uuid).unwrap();
        assert_eq!(db.tables[0].columns, vec![Column { column_type: "date".into(), ..Column::plain("a") }]);
        let dir = object_path(&ctx, &uuid);
        write_schema(&dir, &db.tables).unwrap();
        let text = fs::read_to_string(dir.join(SCHEMA_FILE)).unwrap();
        for key in ["multiple", "unit", "property", "class", "options"] {
            assert!(!text.contains(key), "{key}: {text}");
        }
    }

    #[test]
    fn unknown_attributes_survive_a_write() {
        let (_tmp, ctx) = vault();
        let uuid = database(&ctx, &[(SCHEMA_FILE, ANNOTATED)]);
        let dir = object_path(&ctx, &uuid);
        let db = database_read(&ctx, &uuid).unwrap();
        write_schema(&dir, &db.tables).unwrap();
        let text = fs::read_to_string(dir.join(SCHEMA_FILE)).unwrap();
        let schema: toml::Table = toml::from_str(&text).unwrap();
        let table = &schema["table"][0];
        assert_eq!(table["colour"].as_str(), Some("grey"));
        assert_eq!(table["column"][1]["future"]["a"].as_integer(), Some(1));
        let again = database_read(&ctx, &uuid).unwrap();
        assert_eq!(again.tables, db.tables);
    }

    #[test]
    fn semantic_names_resolve_with_the_prefix_map_or_as_full_iris() {
        let mut map = PrefixMap::default();
        map.register("hw", "https://example.org/hw#", None);
        assert_eq!(resolve_semantic_name(&map, "hw:gpu").unwrap(), "https://example.org/hw#gpu");
        assert_eq!(resolve_semantic_name(&map, "schema:Product").unwrap(), "https://schema.org/Product");
        assert_eq!(resolve_semantic_name(&map, "<https://schema.org/Product>").unwrap(), "https://schema.org/Product");
        assert!(resolve_semantic_name(&map, "zz:gpu").unwrap_err().contains("zz"));
        assert!(resolve_semantic_name(&map, "gpu").is_err());
    }

    #[test]
    fn an_unknown_prefix_is_a_warning_and_never_an_error() {
        let (_tmp, ctx) = vault();
        let schema = "[[table]]\nname = \"t\"\n[[table.column]]\nname = \"GPU\"\nproperty = \"zz:gpu\"\nclass = \"schema:Thing\"\n";
        let uuid = database(&ctx, &[(SCHEMA_FILE, schema)]);
        let db = database_read(&ctx, &uuid).unwrap();
        assert_eq!(db.tables[0].columns[0].property.as_deref(), Some("zz:gpu"));
        assert_eq!(db.warnings.len(), 1, "{:?}", db.warnings);
        assert!(db.warnings[0].contains("GPU") && db.warnings[0].contains("zz"), "{:?}", db.warnings);
    }

    #[test]
    fn multiple_values_are_lines_and_none_repeat() {
        let tags = Column {
            column_type: "enum".into(),
            multiple: true,
            options: ["gpu", "linux"].map(|v| EnumOption { value: v.into(), iri: None, ..Default::default() }).to_vec(),
            ..Column::plain("Tags")
        };
        assert!(tags.fits("gpu\nlinux"));
        assert!(!tags.fits("gpu\ngpu"));
        assert!(!tags.fits("gpu\n"));
        assert!(!tags.fits("gpu\nwindows"));
        assert_eq!(tags.values("gpu\nlinux"), ["gpu", "linux"]);
        assert!(tags.values("").is_empty());
    }
}
