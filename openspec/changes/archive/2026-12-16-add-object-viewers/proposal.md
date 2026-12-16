# Proposal

## Why

The editor area shows only Markdown pages. Other objects either open outside Cerbo (attachments go to the system's default application) or cannot be opened at all. The vault is getting new object types, starting with a database (tables of rows kept as plain data), and later PDF and image viewers for attachments. Each of these needs its own way to be shown, and adding one should not mean touching the routing, the store and the layout every time.

## What Changes

- **Viewer plugins.** A viewer is a folder `src/lib/viewers/<id>/` whose `viewer.ts` default-exports a `ViewerPlugin`: `id`, `label`, `matches(object)`, optional `priority`, and `load()` that lazily imports its Svelte component. Plugins are discovered at build time (`import.meta.glob`), so adding a viewer means adding a folder. Markdown pages keep the page editor and are not plugins.
- **Opening through viewers.** Opening a `cerbo:` object asks the registry first, after pages: an object a plugin matches is shown by that plugin in place of the page editor. Opening a page brings the editor back.
- **Database object.** New object type `Database` (`schema:Dataset`): `vault/<uuid>/` with `meta.ttl`, an optional `schema.toml` (tables, columns, types, `ref`) and `tables/<name>.csv` (header first, one row per line). Creating one writes no `page.md`. Git status and commit messages name it `database`.
- **Database viewer** (first plugin): read-only, one tab per table, a `page` cell holding `cerbo:///<uuid>` opens that object.

## Capabilities

### New Capabilities
- `object-viewers`: the viewer plugin contract and how objects are opened through it.
- `database-object`: the on-disk layout of a database and how it is read.

### Modified Capabilities
- None.

## Impact

- `core/src/database.rs` (new), `core/src/object.rs` (`ObjectType::Database`), `core/src/git/status.rs`, `core/src/git/message.rs`.
- `src-tauri/src/database.rs` (new command `database_read`).
- `src/lib/viewers/` (registry, host, database plugin), `src/lib/cerbo-open.ts`, `src/lib/stores.svelte.ts` (`app.viewer`), `src/routes/+page.svelte`.
- Not yet: creating or editing databases (CLI, MCP, UI), RDF triples for rows, a merge driver for CSV, databases in the sidebar, PDF and image plugins.
