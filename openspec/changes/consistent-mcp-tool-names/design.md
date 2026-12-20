## Context

The MCP server (`cerboid/src/mcp/mod.rs`, served by `cerbo mcp` and in-process to Agilo) names each tool after its Rust method (rmcp `#[tool]`). Tools grew over several changes, each picking its own order and verb. The daemon calls behind them (`Call::*` in `core/src/rpc`) already put the object first and are a separate, versioned protocol.

## Goals / Non-Goals

**Goals:** one predictable name per tool; memories updated as safely as pages; a written rule so future tools follow it.

**Non-Goals:** renaming daemon calls, Tauri commands or CLI subcommands; aliases for the old names; changing what any tool does apart from the memory split.

## Decisions

### D1: `<object>_<verb>`, object first

Most tools already have this order, it groups each object's tools together in a sorted list, and it matches the CLI (`cerbo page create`). A tool about a part of an object keeps the object first (`ontology_add_type`, `page_backlinks`).

### D2: A closed set of verbs

| Verb | Meaning |
|---|---|
| `list` | several objects, short entries |
| `read` | one object, whole (never `get`) |
| `create` | a new object; returns its uuid |
| `update` | replace an existing object as a whole; takes the `version` from `read` as `base_version` |
| `edit` | apply one small edit (an operation) to an object too large to resend |
| `delete` / `restore` | to the vault trash / back from it |
| `rename`, `move` | title / virtual path |

Files outside the vault (`host_*`) are files, not objects: `read`/`write` stay. Verbs that are their own object (`search_text`, `sparql_query`, `git_commit`, `index_rebuild`) stay. `page_links` and `page_backlinks` read like the panel they mirror; `page_add_link` adds one link.

### D3: No aliases

Pre-1.0, one main user, and agents read the tool list at every session start. Keeping old names would double the list every agent reads and keep the inconsistency in it.

### D4: Memory version

`memory_read` returns `version`, a fingerprint (same 16-hex form as a page's) of the memory's title, description, kind and body. `memory_update` sends it as `base_version`; the daemon compares it, under the vault's index guard, with the memory as it is now and refuses with `CODE_CONFLICT` when it differs. As for pages, `base_version` is optional but the tool says to always pass it. `memory_create` and `memory_update` both become `Call::MemoryWrite` (without and with `memory`); the call gains `base_version`, and the protocol version goes up so an older daemon cannot ignore it and overwrite.

### D5: Internal names stay

`Call::PageEdit`, `Call::MemoryWrite` and the action words (`edit`, `memory_write`) are in change logs, approval records and commit trailers already written; renaming them would need a migration for no gain to agents.

## Risks / Trade-offs

- Agents and skills written for the old names break: the skills, guides and vault `AGENTS.md` are updated in the same change; running agent sessions must reconnect.
- Other open changes mention old names in their texts; they are history and are not rewritten.
