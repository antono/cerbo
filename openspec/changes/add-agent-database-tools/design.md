# Design

## Context

See proposal.md for why. Today:

- `cerbo_core::database::database_read` reads a database and
  `cerbo_core::database_edit::{database_edit, database_create}` change it; the
  edit is a tagged enum `DatabaseEdit` (`kind`: `addTable`, `renameTable`,
  `deleteTable`, `addColumn`, `renameColumn`, `setColumnType`, `deleteColumn`,
  `addRow`, `updateRow`, `deleteRow`, `assignIds`) applied under a lock to the
  files as they are now. The desktop calls these in process (`src-tauri/src/database.rs`).
- The MCP server (`cli/src/mcp.rs`) is a shim: each tool sends one `Call` to
  cerboid, which judges it by the vault's agent permission (`Call::is_write`),
  queues writes, shows an approval card built by `ops::preview`, attributes
  file events with `target_page`, and runs the op in `ops.rs`.

```
agent ──MCP──▶ cerbo mcp (shim) ──Call──▶ cerboid ─┬─ read ──▶ ops::database_* ──▶ core::database
                                                   └─ write: gate ▶ approval ▶ queue ▶ ops ──▶ core::database_edit
```

```mermaid
flowchart LR
  A[agent] -- MCP --> S[cerbo mcp shim]
  S -- Call --> D[cerboid]
  D -- read --> R[ops::database_list / database_read]
  D -- write --> G{permission}
  G -- approve --> P[approval card: ops::preview]
  G -- auto --> Q[write queue]
  P --> Q --> W[ops::database_create / database_edit]
  R & W --> C[cerbo_core::database*]
```

## Goals / Non-Goals

**Goals:**

- Agents reach databases through the same daemon path, permission gate,
  approvals, change log and commit credit as pages.
- No second copy of the database rules: the daemon calls the core functions
  the desktop calls.

**Non-Goals:**

- See proposal.md, Non-goals. In addition: the desktop keeps calling core
  directly (moving it onto the daemon is a separate change); no new storage
  format.

## Decisions

1. **Four `Call` variants: `DatabaseList`, `DatabaseRead`, `DatabaseCreate`,
   `DatabaseEdit`.** `DatabaseEdit` carries `cerbo_core::database_edit::DatabaseEdit`
   itself, so the wire format is the one the desktop already uses. The two
   writes join `is_write` and `action` (`database_create`, `database_edit`)
   and so get the gate, queue and change log for free.
   *Alternative:* one `Call` per edit kind (11 variants) — more surface, no gain.

2. **One `database_edit` tool with an `edit` object, not a tool per kind.**
   Keeps the tool list short; the description lists the kinds and their
   fields. `core` has no `schemars`, so the MCP parameter is a JSON object
   that the shim parses into `DatabaseEdit` before sending: an unknown kind or
   a missing field fails at once with serde's message, which names the
   expected kinds.
   *Alternative:* add `schemars` to `core` for a full JSON schema — a new
   dependency of core for one parameter; the description is enough for agents.

3. **`database_list` from `object_list`, filtered to `ObjectType::Database`**,
   with table names read from each database. Databases have no `page.md`, so
   they are not in `list_pages`; a separate list keeps page tools unchanged.

4. **Approval summary names the database by title and the edit in words**
   ("Add a row to \"Books\" in \"Library\": Name = Dune, Year = 1965"). No diff:
   the edit is small and structured.

5. **`target_page` returns the database uuid for `DatabaseEdit`**, so file
   events are attributed to the agent before the files change, as for page edits.

6. **Deleting stays with `delete_page`.** `object_delete` and trash restore are
   type-agnostic already; a `database_delete` would duplicate them.

## Risks / Trade-offs

- [A large table makes `database_read` and every `database_edit` answer big]
  → accepted for now (non-goal); the edit answer is the database after the
  edit because the desktop needs it. If it hurts, a later change adds a
  table/row window.
- [The core edit lock is per process: desktop (in process) and cerboid could
  edit the same database at once] → each edit re-reads and writes atomically;
  the worst case is the same as two desktop windows today. Moving the desktop
  onto the daemon closes it.
- [Agents send malformed `edit` objects] → parsed in the shim with a clear
  error before any approval card is shown.
