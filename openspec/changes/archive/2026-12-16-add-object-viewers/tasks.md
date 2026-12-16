# Tasks

## 1. Core

- [x] 1.1 `ObjectType::Database` (`schema:Dataset`), no `page.md` on create; git kind `database`
- [x] 1.2 `core::database::database_read` with RFC 4180 CSV parser; unit tests

## 2. Desktop

- [x] 2.1 Tauri command `database_read`
- [x] 2.2 Viewer registry (`src/lib/viewers/registry.ts`), host `ObjectViewer.svelte`, `openTarget` kind `viewer`, `app.viewer`; vitest
- [x] 2.3 Database viewer plugin (tabs, table, `page` cells open objects)
- [x] 2.4 e2e `database-viewer`
- [x] 2.5 Image and PDF viewer plugins (pdf.js `pdfjs-dist`, bytes through the `attachment_bytes` command); shared `ViewerHeader` with "open in the default application"; e2e `attachment-viewers`
- [x] 2.6 Toolbar title names the type and title of what is open (`objectTypeLabel`): "Note", "Database", "PDF"…

## Later (not tracked here)

- Create and edit databases in the viewer: change `add-database-crud`. The CLI edits only notes for now (decision 2026-12-07): no `cerbo db` commands; MCP tools for databases are still open.
- RDF triples for rows (CSVW-style) in the semantic index: still open.
- Row/cell-level merge of `tables/*.csv` in vault sync: still open (`add-database-crud` keeps one row per line, sorted by id, so line merges stay clean).
- Databases in the sidebar: done by `add-object-creation` (spec `object-tree`). Databases and other objects in quick open (`Ctrl+P`, which lists pages only): still open.
