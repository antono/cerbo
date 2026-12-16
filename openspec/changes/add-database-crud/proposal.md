# Proposal

## Why

A database (`Database` object: `schema.toml` + `tables/*.csv`) can only be read today: the viewer shows its tables, but nobody can create a database, change its tables or columns, or add and edit rows without editing files by hand. Object creation now has one New menu for every kind (`object-creation`), so databases can join it and become usable in the app, on the desktop and on a phone.

## What Changes

- New object kind **Database** in the New menu, the folder New items, the Add menu and the command palette ("New database"). It is created at once as "Untitled database" with one table and one text column, and opens in the database viewer.
- Tables: add, rename and delete a table of a database.
- Columns: add, rename, change the type of and delete a column. Types are `string`, `number`, `bool`, `date`, `ref` (row of another table) and `page` (a page of the vault).
- Rows: add a row, edit a cell, delete a row. On the desktop a cell is edited in place in the grid; on a phone a tap on a row opens a form with every field.
- Strict types: a value that does not fit its column's type is not saved; the editor says why. Cells already in a file that do not fit are shown and marked, never changed silently.
- Stable rows: every table gets an `id` column of time-ordered ids (UUIDv7), hidden in the grid. Files are written in one canonical form, sorted by id, so edits from two devices merge line by line in the vault's git sync. A table without ids gets them at its first edit. **BREAKING** for hand-written CSV that already uses a column named `id` for something else: such a column is taken as the row id where its values are unique, otherwise the edit is refused with an explanation.
- No CLI commands, no MCP tools and no RDF mapping of rows in this change.

## Capabilities

### New Capabilities
- `database-editing`: creating, changing and deleting tables, columns and rows of a database in the app, the strict column types, row ids and the canonical file form that edits write.

### Modified Capabilities
- `object-creation`: the set of object kinds gains Database (Page, View, Database, Folder).

## Impact

- Depends on change `add-object-viewers` (capability `database-object`: layout and reading of a database); that change is archived first.
- `core/src/database.rs`: writes (canonical CSV writer, schema writer, row ids, type checks), creation of a database in `object_create_typed`. `uuid` gains the `v7` feature.
- `src-tauri`: commands to edit a database; `object_create` accepts `Database`.
- `src/lib/viewers/database/`: editable grid, row form, table and column menus and dialogs; `src/lib/object-kinds/database/kind.ts`.
- Tests: core unit tests, vitest for the viewer logic, e2e `database-editing` on desktop and phone.
