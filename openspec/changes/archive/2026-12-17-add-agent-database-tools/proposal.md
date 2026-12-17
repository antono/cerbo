# Proposal

## Why

A vault can hold Database objects (tables of rows in `schema.toml` and
`tables/*.csv`), but an agent working through the `cerbo` MCP server cannot
see them: `list_pages` lists only objects with a `page.md`, and no tool reads
or changes a table. The desktop grid calls `cerbo_core::database` directly, so
the logic exists; only the daemon and MCP path is missing. An agent asked to
"add this book to my library table" today has to say it cannot.

## What Changes

- New read tools in the `cerbo` MCP server: `database_list` (every database as
  uuid, title, virtual path and table names) and `database_read` (one database
  with its tables, columns, row ids and rows).
- New write tools: `database_create` (a new database with its first table, in
  an optional folder) and `database_edit` (one edit of a table, a column or a
  row, the same edits the desktop grid sends: add, rename and delete a table;
  add, rename, retype and delete a column; add, update and delete a row; give a
  table its row ids). They are judged like every other write: hidden at
  `read`, waiting for a person at `approve`, applied at `auto`, entered in the
  agent change log and credited in the next commit.
- New daemon calls `database_list`, `database_read`, `database_create` and
  `database_edit` that carry them, with an approval summary that names the
  database, the table and what changes.
- `delete_page` keeps moving any object, a database included, to the vault
  trash; the guide says so.
- The `usage` and `management` guides, their skill files and the man page
  describe the new tools.

## Capabilities

### New Capabilities

- `agent-database-tools`: the MCP tools and daemon calls by which an agent
  lists, reads, creates and edits databases, and how those writes are
  permitted and described for approval.

### Modified Capabilities

(none: the database files and edit rules of `database-object` and
`database-editing` stay as they are; the tools apply them.)

## Non-goals

- `cerbo database …` commands in the command line tool.
- Querying rows with SPARQL or searching inside cells: rows are data, not
  graph nodes.
- Bulk import of a CSV file, or several edits in one call.
- Paging of very large tables in `database_read`.

## Impact

- `core`: four new `Call` variants in `rpc`, classified as reads or writes.
- `cerboid`: read and write dispatch, approval previews, file attribution of a
  database edit.
- `cli` (`cerbo mcp`): four tools, the write list, guide text and skill files;
  `cli/man/cerbo.md`.
- Tests: core RPC classification, MCP end to end through the daemon.
