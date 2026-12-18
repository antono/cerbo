# Tasks

## 1. Schema model

- [x] 1.1 Extend `Column` in `core/src/database.rs` with `multiple`, `unit`, `unit_iri`, `property`, `class`, `options: Vec<{value, iri}>`, and the table entry with `class`; keep unknown keys with a flattened `extra` table (D5)
- [x] 1.2 Add `datetime`, `duration`, `url`, `email`, `enum`, `file` to `COLUMN_TYPES`; reading tests for an annotated schema and for unknown attributes surviving a write
- [x] 1.3 Resolve semantic names with the prefix map (prefixed name or `<IRI>`), returning the unknown prefix as a warning instead of an error

## 2. Value rules (core and UI)

- [x] 2.1 Add the new types and multiple-value cases to `core/tests/fixtures/database-values.json` (D4), including the spec scenarios
- [x] 2.2 Implement them in `check_value` (`core/src/database_edit.rs`): enum options, `file` must be a live Attachment, multiple lines without repeats
- [x] 2.3 Implement the same in `src/lib/viewers/database/types.ts` (`valueFits`, `expectedValue`, labels) and run both against the fixture

## 3. Edits

- [x] 3.1 `updateColumn` edit (type, multiple, unit, unit_iri, property, class, options, ref) with `setColumnType` as an alias; option rules (non-empty, unique, no line break)
- [x] 3.2 Type change to `enum` without options takes the distinct values; turning `multiple` off is refused while a cell has several values
- [x] 3.3 `renameOption` rewrites the cells in one write; deleting a used option is refused with the count
- [x] 3.4 `setTableClass` edit
- [x] 3.5 Multiple cells accepted as an array or a line-broken string from RPC and MCP
- [x] 3.6 Core tests for every edit scenario of the `database-editing` delta

## 4. Graph index

- [x] 4.1 Build a database's triples (rows, labels, values with XSD datatypes, enum option types, SHACL shapes) in `core/src/semantic/graph.rs` from `database_read` (D6)
- [x] 4.2 Add the combined `schema.toml` + `tables/*.csv` stamp to fingerprints, bump the format to `CFP3` (D7)
- [x] 4.3 Reindex a database after every `database_edit` and `database_create`, like a page write
- [x] 4.4 Tests: SPARQL over rows by property and by enum IRI, shapes, invalid cells left out, catch-up after a CSV changed on disk

## 5. RPC, Tauri and MCP

- [x] 5.1 Return the new attributes from `DatabaseRead` and add the new edits to the RPC (`core/src/rpc/mod.rs`) and `src-tauri/src/database.rs`
- [x] 5.2 A "pages of a class" query for the page picker, falling back to all pages when the index is busy
- [x] 5.3 MCP `database_read` / `database_edit` schemas and approval summaries for the new edits
- [x] 5.4 Agent guides in `cerboid/src/mcp/guide/*.md` (databases in the graph, column meaning) and regenerate the `.agents/skills/cerbo-mcp-*` skills
- [x] 5.5 Update `cli/man/cerbo.md` (MCP database tools, graph contents)

## 6. Desktop UI

- [x] 6.1 Column dialog: new types, Multiple switch, Unit, options editor with reorder and IRI, collapsed Meaning section with class/property pickers over the vault's ontology types (shadcn-svelte, after checking with the CLI which components are missing)
- [x] 6.2 Table menu: set the table's class
- [x] 6.3 Cells: enum picker, chips for multiple cells, url/email links, datetime picker in local time, duration in words with `h:mm` input, number with unit
- [x] 6.4 Page picker narrowed by class with "Create «title» as <class>"; cell marked when its page is not of the class
- [x] 6.5 File cells: choose an attachment or add a file as a new attachment, show the file name
- [x] 6.6 Phone row form with the same editors

## 7. Tests and checks

- [x] 7.1 e2e on desktop in `e2e/specs/vault/database-viewer-editing.e2e.ts`: each new type, multiple values, option rename, Meaning section, class picker with page creation
- [x] 7.2 e2e on a phone (`asPhone()`): row form with enum, multiple and duration fields; column dialog with Meaning open made taller than the screen (`enlarge()`, `expectReachable()`)
- [ ] 7.3 `cargo test`, `bun run check`, `nix build .#cerbo .#cerbo-desktop`, full e2e run
- [ ] 7.4 `openspec validate add-database-column-semantics --strict`
