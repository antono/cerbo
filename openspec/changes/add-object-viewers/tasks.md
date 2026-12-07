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

## 3. Later

- [ ] 3.1 Create and edit databases (MCP tools, editing in the viewer). The CLI edits only notes for now (decision 2026-12-07): no `cerbo db` commands
- [ ] 3.2 RDF triples for rows (CSVW-style) in the semantic index
- [ ] 3.3 Row/cell-level merge of `tables/*.csv` in vault sync
- [ ] 3.4 Databases in the sidebar and quick open
