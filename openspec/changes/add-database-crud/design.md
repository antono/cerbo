# Design

## Context

`core/src/database.rs` only reads a database (`database_read`): tables in schema order, then undeclared CSV files; columns from the schema, then from the CSV header; RFC 4180 parser without a dependency. The desktop shows it read-only in `src/lib/viewers/database/DatabaseViewer.svelte` through the `database_read` command. `object_create_typed` refuses `Database`. The file layout and reading rules are specified in change `add-object-viewers` (capability `database-object`), which is still open and is archived before this one.

Vault sync is git, merged in-process (also on Android), so no external merge driver runs: the file form itself must merge with a plain line-based three-way merge.

## Goals / Non-Goals

**Goals:**
- Every edit goes through core, applied to the files as they are now, so two windows, the agent or a sync between reads cannot be overwritten by a stale grid.
- One validator, used by core to refuse and by the UI to explain before sending.

**Non-Goals:**
- Undo, sorting, filtering, column reordering, multi-row selection, CSV import.
- `cerbo` CLI commands and MCP tools for databases.
- RDF/SPARQL mapping of rows.
- A conflict UI for tables: a cell changed differently on both sides is a text conflict, resolved as any file conflict today.

## Decisions

### D1. Edits are operations, applied in core
One Tauri command `database_edit(uuid, edit)` takes a tagged edit (`addTable`, `renameTable`, `deleteTable`, `addColumn`, `renameColumn`, `setColumnType`, `deleteColumn`, `addRow`, `updateRow {id, cells}`, `deleteRow {id}`) and returns the database as `database_read` does. Core re-reads `schema.toml` and the table, applies the edit, validates, and writes atomically (`fsio::write_atomic_str`), holding a per-database lock in the desktop process. `updateRow` carries only the changed cells, keyed by row id.
*Alternative:* the UI sends the whole table back. Rejected: a stale grid would undo another window's or a sync's rows.

### D2. Row ids are UUIDv7 in a first `id` column
`uuid` gains the `v7` feature. Ids sort by creation time, so sorting the file by id keeps rows in the order they were added and new rows append at the end of the file (no merge conflict between two devices that each add rows). `Table` gains `ids: Vec<String>`, and `columns`/`rows` keep holding only the visible columns, so the read API grows without changing shape for the viewer. A table without `id` gets ids at its first edit (spec "Ids for a table without them"); because UUIDv7 ids generated in one pass increase, file order is kept.
*Alternative:* row number as identity. Rejected by the person: concurrent edits shift numbers.

### D3. Canonical writer and line breaks
The writer emits `id` + schema columns, rows sorted by id, `\n` ends, quotes only for cells with `,` or `"` or leading/trailing spaces. A line break in a value is escaped as `\n` and a backslash as `\\`, and the reader unescapes both, so every row is one line. The schema writer re-emits `schema.toml` with every table and column declared, in order, through `toml` serialization.
*Alternative:* quoted multi-line cells (valid CSV). Rejected: a row spanning lines merges badly.

### D3a. Database files are git text, merged by row
`layout::is_lfs_path` sent every non-Cerbo file of an object folder to LFS, which included `schema.toml` and `tables/*.csv`: an LFS pointer cannot be merged, so no line merge would ever happen. Both become text files (the code rule and the `.gitattributes` rules, `!filter`). Two appended rows still collide in a plain line merge (both insert after the same last line), so the sync merge gets a step beside the Turtle merge: `tables/*.csv` changed on both sides is merged by row id and by cell (`database::merge_table_csv`), and anything it cannot merge cleanly stays a text conflict. Columns merge by name the same way (added on one side kept, removed on one side and unchanged on the other removed). `ensure_gitattributes` appends only the missing rules, so existing vaults are not given a second copy of the section.
*Alternative:* git's union merge for CSV. Rejected: two edits of one row would leave two lines with one id.

### D4. One set of type rules, two implementations, one fixture
Core validates (`column_value_valid(type, value)`) and refuses. The UI mirrors the rules in `src/lib/viewers/database/types.ts` to mark fields before sending and to mark invalid stored cells. Both test against one table of cases, `core/tests/fixtures/database-values.json`, read by a cargo test and by vitest, so the two cannot drift. `number`: `^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$`; `date`: real calendar dates only; `ref`: an id present in the referenced table; `page`: `cerbo:///<uuid>` of a page that exists.

### D5. Grid, form and dialogs
- Desktop: `DatabaseViewer` gets a cell grid with a selected cell and an editor per type (text input; number input as text; date input; bool checkbox; `ref`/`page` through `OptionSelect` with search). Keys as the spec says.
- Phone (narrow layout): a tap on a row opens `RowFormDialog` (same editors, labelled fields, Save/Cancel/Delete row), mounted like the other dialogs so `enlarge()` / `expectReachable()` apply.
- Table tabs get a menu (Rename, Delete) and a `+` tab; column headers get a menu (Rename, Change type, Delete) and a `+` column; dialogs reuse `RenameObjectDialog` for names and a new `ColumnDialog` (name + type + referenced table). Confirmations reuse the delete-dialog pattern.

### D6. New database and its title
`object_create_typed` accepts `Database`: it creates the object, then `schema.toml` and `tables/Table.csv` as the spec says. A `database` object kind (`src/lib/object-kinds/database/kind.ts`, order between View and Folder, in the tree) calls `object_create` and opens it with `openCerboObject`. `ViewerHeader` gets an editable title (click or the creation flag), saved through `object_rename`, so "title ready to edit" holds for every viewer.

### D7. Reloading
After an edit the viewer shows the returned database. It re-reads when the vault's objects change (the existing git-sync and agent object events) and when an edit is refused because the row is gone.

## Risks / Trade-offs

- [A hand-written CSV with a literal `\n` or `\\` reads differently after D3] → Rare in practice; the rule is in the spec of the file form, and a hand-written file is only rewritten on its first edit.
- [UI and core rules drift] → The shared fixture (D4).
- [A hand-written `id` column with other meaning] → Kept when unique and non-empty, otherwise the edit is refused with the duplicates named; nothing is rewritten silently.
- [Large tables: every edit rewrites the table file] → Fine for the sizes the app targets; the write is one atomic file replace.

## Migration Plan

No migration step: existing databases are read as before, and a table gets ids and the canonical form at its first edit. Rolling back leaves valid CSV with an extra `id` column, which the old reader shows as a column.
