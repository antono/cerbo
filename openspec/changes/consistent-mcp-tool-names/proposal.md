## Why

The vault's MCP tools are named two ways: the page tools put the verb first (`create_page`, `list_pages`, `read_page`), the rest the object first (`view_create`, `database_list`, `memory_read`). The verbs for changing an object do not say what the tool does: `edit_page` and `view_update` both replace the whole object, `database_edit` applies one small edit, `memory_write` creates or replaces. Reading is `read` for pages, databases and memories but `get` for views. An agent has to learn each tool by heart, and memories have no update that is safe against a concurrent change, as pages do.

## What Changes

- **BREAKING** Every MCP tool is named `<object>_<verb>`, with one set of verbs: `list`, `read`, `create`, `update` (replace as a whole, with `base_version`), `edit` (apply one small edit), `delete`, `restore`, `rename`, `move`. Renamed: `list_pages` → `page_list`, `read_page` → `page_read`, `create_page` → `page_create`, `edit_page` → `page_update`, `rename_page` → `page_rename`, `move_page` → `page_move`, `delete_page` → `page_delete`, `restore_page` → `page_restore`, `link_pages` → `page_add_link`, `backlinks` → `page_backlinks`, `outgoing_links` → `page_links`, `list_attachments` → `attachment_list`, `list_trash` → `trash_list`, `view_get` → `view_read`, `ontology_types` → `ontology_read`. The old names are not kept.
- **BREAKING** `memory_write` is split into `memory_create` and `memory_update`. `memory_read` returns a `version`; `memory_update` takes it as `base_version` and is refused with a conflict when the memory changed since, as `page_update` is.
- The rule is written down in the project's `CLAUDE.md`, so new tools follow it.
- Unchanged: `database_edit`, `view_update`, `git_*`, `index_*`, `search_*`, `sparql_query`, `guide`, `ontology_add_type`, and the `host_*` tools, which work on plain files and keep `read`/`write`.
- The daemon's own calls (`Call::PageEdit`, `Call::MemoryWrite`, action words in the change log and commit trailers) keep their names; only the names agents see change. `Call::MemoryWrite` gains an optional `base_version` (protocol version bump).

## Capabilities

### New Capabilities
- `mcp-tool-naming`: the naming rule, the tool names, and the memory create/update pair.

### Modified Capabilities
- `ontology-management`: "Listing an ontology's types" names `ontology_read`.
- `agent-database-tools`: "Deleting a database" names `page_delete` and `page_restore`.

## Impact

- `cerboid/src/mcp/mod.rs` (tool names, lists of write and host tools, instructions), `cerboid/src/mcp/guide/*.md`, `cerboid/src/mcp/guide.rs`.
- `core/src/rpc/mod.rs` (`base_version` on `MemoryWrite`, protocol 17 → 18), `cerboid/src/server.rs`, `cerboid/src/ops.rs`, `core/src/memory.rs` (memory version).
- Vault guide text (`core/src/guide.rs`, `test-vault/AGENTS.md`), skills in `.agents/skills/cerbo-*`, `cli/man/cerbo.md`, `docs/`, `README.md`, `CLAUDE.md`.
- Tests: `cli/tests/daemon_mcp.rs`, `cli/tests/agent_cli.rs`, `cerboid/tests/*`, e2e specs that script MCP calls.
- Agents connected before the switch keep the old tool list until they reconnect; vaults' `AGENTS.md` are rewritten from the new guide text.
