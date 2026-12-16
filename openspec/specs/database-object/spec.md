# database-object Specification

## Purpose
Stores tables of rows as plain, git-friendly data in a vault object.

## Requirements

### Requirement: Database layout
A database SHALL be an object of type `Database` (class `schema:Dataset`) in `vault/<uuid>/` with `meta.ttl`, an optional `schema.toml` with `[[table]]` entries (`name`, `[[table.column]]` with `name`, `type` defaulting to `string`, and `ref` for `ref` columns), and one `tables/<name>.csv` per table, header first. It SHALL have no `page.md` and SHALL NOT be listed as a page.

#### Scenario: Created database
- **WHEN** a `Database` object is created
- **THEN** its folder has `meta.ttl` and no `page.md`

### Requirement: Reading a database
Tables SHALL be read in schema order, then CSV files the schema does not name in name order. A table's columns SHALL be the schema's columns, then CSV columns the schema lacks; a schema column the CSV lacks SHALL read as empty cells; a declared table without a file SHALL have no rows. A malformed `schema.toml` SHALL be an error naming the file.

#### Scenario: CSV with other columns
- **WHEN** the schema of `books` names `id, title, pages` and `books.csv` has `title,id,isbn`
- **THEN** the columns read are `id, title, pages, isbn` and `pages` is empty
