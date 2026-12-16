# Tasks

## 1. Core: file form, ids and types

- [x] 1.1 Enable the `uuid` `v7` feature; `Table` gains `ids`, reader treats a first `id` column as row ids and unescapes `\n` / `\\` (D2, D3); verify cargo tests for reading with and without `id`
- [x] 1.2 Canonical table writer and schema writer, atomic (D3); verify cargo tests: sorted by id, quoting, line break round trip
- [x] 1.3 Value validator per column type and the shared fixture `core/tests/fixtures/database-values.json` (D4); verify a cargo test runs every fixture case
- [x] 1.4 Ids for tables without them: new ids in file order, keep a unique non-empty `id`, refuse duplicates or empties naming them; verify cargo tests for the three cases
- [x] 1.5 Database files are git text: `is_lfs_path` and the `.gitattributes` rules for `schema.toml` and `tables/*.csv`; `ensure_gitattributes` appends only missing rules (D3a); verify cargo tests in `layout` and `git::init`
- [x] 1.6 `merge_table_csv` (rows by id, cells, columns by name) and the sync merge step for `tables/*.csv` (D3a); verify cargo tests: two devices append, different cells of one row, same cell conflict, delete vs edit conflict, and a sync test where both sides add a row

## 2. Core: edits and creation

- [x] 2.1 `database_edit` with row edits (add, update by id with changed cells only, delete; refuse invalid values and missing rows) (D1); verify cargo tests including an invalid stored cell left as is
- [x] 2.2 Table edits: add ("Table N" + `Name`), rename (file + `ref` columns), delete (refused while referenced); name rules; verify cargo tests per spec scenario
- [x] 2.3 Column edits: add, rename, set type (refused with count and first misfit), delete; `id` reserved; `ref` needs a table of the database; verify cargo tests per spec scenario
- [x] 2.4 `object_create_typed` creates a database with table `Table`, column `Name` and the header-only CSV (D6); update the old "pages and views only" test; verify cargo tests and `cargo clippy -p cerbo-core`

## 3. Desktop commands

- [x] 3.1 Tauri `database_edit` with a per-database lock, returning the database; `object_create` accepts `Database`; register both; verify `cargo clippy -p cerbo-desktop` and a core-level test of the command's edit enum (serde shape matches the TS type)

## 4. UI: types and creation

- [x] 4.1 `src/lib/viewers/database/types.ts`: validator mirror, expected-type messages, ref/page display and missing detection; verify vitest runs the shared fixture and ref resolution cases
- [x] 4.2 `database` object kind (between View and Folder, in the tree, "New database" command); `ViewerHeader` editable title via `object_rename`, ready to edit after creation (D6); verify vitest for registry order, menu items and palette command

## 5. UI: editing on the desktop

- [x] 5.1 Editable grid: selection, keys, editors per type, strict save with message, invalid stored cells marked with an accessible name; verify vitest for the grid's key and save logic
- [x] 5.2 Rows: Add row (first cell editing), delete with confirmation, reload when a row is gone; verify vitest
- [x] 5.3 Table tabs menu and `+` tab; column header menu and `+` column with `ColumnDialog` (OptionSelect for type and referenced table); confirmations; verify vitest for menus and dialog validation
- [x] 5.4 Reload on vault object events (D7); verify vitest with a stubbed event
- [x] 5.5 e2e `database-editing` on the desktop: create a database from the New menu, rename it, add a column of each type, add/edit/delete rows, a strict refusal, a `ref` cell, rename and delete tables, and the file contents through `database_read`; verify it passes

## 6. UI: phone

- [x] 6.1 `RowFormDialog` on the narrow layout: tap opens it, Add row writes only on Save, Delete row; verify vitest
- [x] 6.2 Phone run of e2e `database-editing`: New database reachable from the drawer, grid `expectScrollsToEnd`, table/column menus `expectOnScreen`, row form and column dialog buttons reachable with `enlarge()` + `expectReachable()`; verify it passes

## 7. Integration

- [ ] 7.1 Run `nix build .#cerbo .#cerbo-desktop`, `cargo test --workspace`, vitest and the full e2e suite; verify all pass

## Workflow follow-up

- Archive this change after implementation and review.
